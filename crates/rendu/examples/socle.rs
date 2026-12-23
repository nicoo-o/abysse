//! Essai du socle : une fenêtre dessinée par Direct2D devant une mire, puis recréation forcée des périphériques.
//!
//! Usage : `cargo run -p abysse-rendu --example socle [-- <options>]`
//!
//! Options, qui remplacent ce que dit Windows sans rien y changer : `clair`, `sombre`, `uni` (transparence coupée),
//! `contraste`, `economie`, `logiciel` (rendu par le processeur), `echelle=150`, et `capture=<préfixe>` pour garder
//! les deux images. `verre` demande le vrai verre, éteint par défaut, à la place du flou de Windows.
//!
//! Couleurs, rayon et police viennent du thème en vigueur (`theme.toml`, sinon celui par défaut).
//!
//! La mire reste quelques secondes devant les autres fenêtres, sans prendre le focus, puis tout se ferme seul.
//! L'essai échoue si un trait d'un pixel n'est pas net, si l'image diffère après la recréation, ou si quelque chose
//! se redessine au repos. Avec `verre`, il échoue aussi si le vrai verre manque alors que Windows permet la
//! transparence et que la carte graphique dessine.

mod commun;

use std::os::windows::io::AsHandle;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use abysse_rendu::apparence::{Apparence, Veilleur};
use abysse_rendu::atelier::Atelier;
use abysse_rendu::fenetre::{Echelle, Fenetre, declarer_dpi};
use abysse_rendu::fond::Fond;
use abysse_rendu::oeil::Oeil;
use abysse_rendu::surface::Surface;
use abysse_rendu::theme::Theme;
use abysse_systeme::attente::{Evenement, Guetteur, Reveil};
use abysse_systeme::contexte::Contexte;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{D2D1_DRAW_TEXT_OPTIONS_NONE, ID2D1DeviceContext};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_MEASURING_MODE_NATURAL, IDWriteTextFormat,
};
use windows::core::{Error, HSTRING, Result, w};

use commun::{Capture, Resultat, centrer};

/// Le temps que DWM compose le fond, fondu d'apparition compris.
const AVANT_CAPTURE: Duration = Duration::from_secs(2);
/// Le temps que la fenêtre disparaisse vraiment.
const CACHEE: Duration = Duration::from_millis(300);
/// Le temps de regarder le résultat.
const APRES_CAPTURE: Duration = Duration::from_secs(2);

// Géométrie, en DIP.
const MIRE: (f32, f32) = (480.0, 300.0);
const BANDE: f32 = 10.0;
/// Marge de la fenêtre d'essai dans la mire.
const MARGE: f32 = 40.0;
/// Traits alternés d'un pixel, dans la fenêtre d'essai : gauche, haut, droite, bas.
const TRAITS: [f32; 4] = [24.0, 120.0, 224.0, 180.0];
/// Témoin, dans la fenêtre d'essai : sa couleur change à chaque génération de périphériques.
const TEMOIN: [f32; 4] = [300.0, 120.0, 360.0, 180.0];

const NOIR: D2D1_COLOR_F = couleur(0.0, 0.0, 0.0);
const BLANC: D2D1_COLOR_F = couleur(1.0, 1.0, 1.0);
const ROUGE: D2D1_COLOR_F = couleur(1.0, 0.0, 0.0);
const VERT: D2D1_COLOR_F = couleur(0.0, 1.0, 0.0);

const fn couleur(r: f32, g: f32, b: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a: 1.0 }
}

/// Ce que l'essai impose à la place des réglages de Windows.
#[derive(Default)]
struct Options {
    sombre: Option<bool>,
    uni: bool,
    contraste: bool,
    economie: bool,
    logiciel: bool,
    verre: bool,
    echelle: Option<Echelle>,
    capture: Option<String>,
}

impl Options {
    fn lire() -> Resultat<Self> {
        let mut options = Self::default();
        for mot in std::env::args().skip(1) {
            match mot.split_once('=') {
                None if mot == "clair" => options.sombre = Some(false),
                None if mot == "sombre" => options.sombre = Some(true),
                None if mot == "uni" => options.uni = true,
                None if mot == "contraste" => options.contraste = true,
                None if mot == "economie" => options.economie = true,
                None if mot == "logiciel" => options.logiciel = true,
                None if mot == "verre" => options.verre = true,
                Some(("echelle", pourcent)) => {
                    let pourcent: u32 = pourcent.parse()?;
                    if !(100..=300).contains(&pourcent) {
                        return Err("échelle attendue entre 100 et 300".into());
                    }
                    options.echelle = Some(Echelle::du_dpi(96 * pourcent / 100));
                }
                Some(("capture", prefixe)) => options.capture = Some(prefixe.to_owned()),
                _ => return Err(format!("option inconnue : {mot}").into()),
            }
        }
        Ok(options)
    }

    fn imposer(&self, lue: Apparence) -> Apparence {
        Apparence {
            sombre: self.sombre.unwrap_or(lue.sombre),
            transparence: lue.transparence && !self.uni,
            contraste_eleve: lue.contraste_eleve || self.contraste,
            economie: lue.economie || self.economie,
            ..lue
        }
    }
}

/// Les deux fenêtres et leur contenu.
struct Scene {
    motif: Surface,
    contenu: Surface,
    fond: Fond,
    /// Il regarde ce que le vrai verre recouvre. Lâché avant de recréer l'atelier.
    oeil: Option<Oeil>,
    arrivee: Arc<Evenement>,
    // Créée après la mire, donc devant elle.
    verre: Fenetre,
    mire: Fenetre,
    format: IDWriteTextFormat,
    theme: Theme,
    options: Options,
    apparence: Apparence,
    echelle: Echelle,
    zone: RECT,
    generation: u32,
}

impl Scene {
    fn creer(
        atelier: &Atelier,
        changement: &Arc<Evenement>,
        theme: Theme,
        options: Options,
        lue: Apparence,
    ) -> Result<Self> {
        let mire = Fenetre::creer(atelier, &HSTRING::from("Abysse : mire"), true, changement)?;
        let verre = Fenetre::creer(atelier, &HSTRING::from("Abysse : essai"), true, changement)?;
        let motif = Surface::creer(atelier, 1, 1)?;
        mire.racine().Children()?.InsertAtTop(motif.visuel())?;
        let fond = Fond::creer(atelier, &verre)?;
        let contenu = Surface::creer(atelier, 1, 1)?;
        verre.racine().Children()?.InsertAtTop(contenu.visuel())?;
        let famille = HSTRING::from(&theme.polices.famille);
        // SAFETY: les noms, terminés par un zéro, vivent pendant l'appel.
        let format = unsafe {
            atelier.gpu().ecriture().CreateTextFormat(
                &famille,
                None,
                DWRITE_FONT_WEIGHT(i32::from(theme.polices.graisse)),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                theme.polices.corps,
                w!("fr-FR"),
            )
        }?;
        Ok(Self {
            motif,
            contenu,
            fond,
            oeil: None,
            arrivee: Arc::new(Evenement::anonyme()?),
            verre,
            mire,
            format,
            theme,
            apparence: options.imposer(lue),
            options,
            echelle: Echelle::du_dpi(0),
            zone: RECT::default(),
            generation: 0,
        })
    }

    /// Recalcule tout pour l'échelle en cours, puis redessine.
    fn disposer(&mut self, atelier: &Atelier) -> Resultat<()> {
        let e = self.options.echelle.unwrap_or_else(|| self.mire.echelle());
        let (largeur, hauteur, marge) = (e.px(MIRE.0), e.px(MIRE.1), e.px(MARGE));
        let zone = centrer(largeur, hauteur)?;
        let (l, h) = (largeur - 2 * marge, hauteur - 2 * marge);
        self.mire.placer(zone)?;
        self.verre.placer(RECT {
            left: zone.left + marge,
            top: zone.top + marge,
            right: zone.left + marge + l,
            bottom: zone.top + marge + h,
        })?;
        self.motif.redimensionner(atelier, largeur, hauteur)?;
        self.contenu.redimensionner(atelier, l, h)?;
        self.fond
            .placer(0, 0, l, h, e.px(self.theme.formes.rayon))?;
        (self.echelle, self.zone) = (e, zone);
        self.dessiner(atelier)?;
        Ok(())
    }

    /// Pose le vrai verre demandé là où la fenêtre se trouve. La fenêtre doit être montrée.
    fn vitrer(&mut self, atelier: &Atelier) -> Result<()> {
        if self.options.verre
            && let Err(erreur) = self.poser_le_verre(atelier)
        {
            self.rendre_le_flou(&erreur)?;
        }
        Ok(())
    }

    fn poser_le_verre(&mut self, atelier: &Atelier) -> Result<()> {
        // L'ancien d'abord : il remet la fenêtre dans les captures, ce qui défairait le réglage du nouveau.
        self.oeil = None;
        self.oeil = Oeil::ouvrir(atelier, &self.verre, &self.apparence, &self.arrivee)?;
        self.fond.vitrer(
            atelier,
            &self.verre,
            self.oeil.as_ref(),
            &self.theme,
            self.echelle,
        )
    }

    /// Suit ce qui bouge derrière le verre.
    fn refleter(&mut self, atelier: &Atelier) -> Result<()> {
        self.arrivee.effacer()?;
        let Some(oeil) = &self.oeil else {
            return Ok(());
        };
        if let Some(vue) = oeil.regarder()? {
            self.fond.refleter(atelier, &vue)?;
        }
        Ok(())
    }

    fn rendre_le_flou(&mut self, erreur: &Error) -> Result<()> {
        println!("vrai verre refusé, flou de Windows rendu : {erreur}");
        self.oeil = None;
        self.fond.devitrer()
    }

    fn decrire_le_fond(&self) -> String {
        if self.fond.est_vitre() {
            let cache = self.oeil.as_ref().is_some_and(Oeil::cache_des_captures);
            let suite = if cache {
                ", absent des captures d'écran"
            } else {
                ""
            };
            return format!("vrai verre{suite}");
        }
        match self.fond.refus_du_flou() {
            Some(erreur) => format!("uni, flou refusé ({erreur})"),
            None if self.apparence.fond_flou() => "flou".to_owned(),
            None => "uni".to_owned(),
        }
    }

    fn dessiner(&self, atelier: &Atelier) -> Result<()> {
        self.fond
            .appliquer(&self.apparence, self.theme.fond(&self.apparence))?;
        let e = self.echelle;
        self.motif.dessiner(atelier, e, |contexte| {
            // Un fond opaque d'abord : là où deux bandes partagent un pixel, le bureau ne doit pas transparaître.
            remplir(contexte, [0.0, 0.0, MIRE.0, MIRE.1], BLANC)?;
            for rang in 0..(MIRE.0 / BANDE / 2.0) as i32 {
                let gauche = rang as f32 * 2.0 * BANDE;
                remplir(contexte, [gauche, 0.0, gauche + BANDE, MIRE.1], NOIR)?;
            }
            Ok(())
        })?;
        self.contenu
            .dessiner(atelier, e, |contexte| self.dessiner_contenu(contexte))
    }

    fn dessiner_contenu(&self, contexte: &ID2D1DeviceContext) -> Result<()> {
        let e = self.echelle;
        let encre = self.theme.palette(&self.apparence).encre.direct2d();
        let texte: Vec<u16> = "Abysse, phase 2 : le socle\nÉté, œuvre, 0123456789"
            .encode_utf16()
            .collect();
        let cadre = D2D_RECT_F {
            left: 24.0,
            top: 24.0,
            right: 380.0,
            bottom: 100.0,
        };
        // SAFETY: `encre` vit pendant l'appel.
        let pinceau = unsafe { contexte.CreateSolidColorBrush(&raw const encre, None) }?;
        // SAFETY: texte, format, cadre et pinceau vivent pendant l'appel, dans un dessin ouvert.
        unsafe {
            contexte.DrawText(
                &texte,
                &self.format,
                &raw const cadre,
                &pinceau,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            )
        };

        let [gauche, haut, droite, bas] = TRAITS.map(|dip| e.px(dip));
        for x in gauche..droite {
            let teinte = if (x - gauche) % 2 == 0 { NOIR } else { BLANC };
            remplir(contexte, [x, haut, x + 1, bas].map(|px| e.dip(px)), teinte)?;
        }
        let teinte = if self.generation == 0 { ROUGE } else { VERT };
        remplir(
            contexte,
            TEMOIN.map(|dip| e.px(dip)).map(|px| e.dip(px)),
            teinte,
        )
    }

    /// Rectangle de la fenêtre d'essai, en pixels de la capture : gauche, haut, droite, bas.
    fn dans_la_capture(&self, zone: [f32; 4]) -> [i32; 4] {
        let marge = self.echelle.px(MARGE);
        zone.map(|dip| marge + self.echelle.px(dip))
    }

    /// Plus grand écart entre les traits vus à l'écran et du noir et blanc parfaits, de 0 à 255.
    fn ecart_des_traits(&self, capture: &Capture) -> i32 {
        let [gauche, haut, droite, bas] = self.dans_la_capture(TRAITS);
        let mut pire = 0;
        for y in haut..bas {
            for x in gauche..droite {
                let attendu = if (x - gauche) % 2 == 0 { 0 } else { 255 };
                for canal in capture.pixel(x, y) {
                    pire = pire.max((canal - attendu).abs());
                }
            }
        }
        pire
    }

    /// Nombre de pixels qui diffèrent hors du témoin.
    fn differences(&self, avant: &Capture, apres: &Capture) -> usize {
        let [gauche, haut, droite, bas] = self.dans_la_capture(TEMOIN);
        let largeur = self.zone.right - self.zone.left;
        let hauteur = self.zone.bottom - self.zone.top;
        (0..hauteur)
            .flat_map(|y| (0..largeur).map(move |x| (x, y)))
            .filter(|(x, y)| !((gauche..droite).contains(x) && (haut..bas).contains(y)))
            .filter(|(x, y)| avant.pixel(*x, *y) != apres.pixel(*x, *y))
            .count()
    }

    fn temoin(&self, capture: &Capture) -> [i32; 3] {
        let [gauche, haut, droite, bas] = self.dans_la_capture(TEMOIN);
        capture.pixel(i32::midpoint(gauche, droite), i32::midpoint(haut, bas))
    }

    fn capturer(&self, nom: &str) -> Resultat<Capture> {
        let capture = Capture::prendre(self.zone)?;
        if let Some(prefixe) = &self.options.capture {
            capture.enregistrer(&format!("{prefixe}-{nom}.bmp"))?;
        }
        Ok(capture)
    }
}

/// Remplit un rectangle donné en DIP : gauche, haut, droite, bas.
fn remplir(
    contexte: &ID2D1DeviceContext,
    [left, top, right, bottom]: [f32; 4],
    couleur: D2D1_COLOR_F,
) -> Result<()> {
    let zone = D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    };
    // SAFETY: `couleur` vit pendant l'appel.
    let pinceau = unsafe { contexte.CreateSolidColorBrush(&raw const couleur, None) }?;
    // SAFETY: `zone` et `pinceau` vivent pendant l'appel, dans un dessin ouvert.
    unsafe { contexte.FillRectangle(&raw const zone, &pinceau) };
    Ok(())
}

/// Répond aux signaux pendant `duree`, comme le fera Abysse.
fn vivre(
    duree: Duration,
    guetteur: &Guetteur,
    atelier: &mut Atelier,
    veilleur: &mut Veilleur,
    changement: &Evenement,
    scene: &mut Scene,
) -> Resultat<()> {
    let fin = Instant::now() + duree;
    loop {
        let reste = fin.saturating_duration_since(Instant::now());
        let objets = [
            atelier.gpu().perte().as_handle(),
            changement.as_handle(),
            veilleur.registre().as_handle(),
            scene.arrivee.as_handle(),
        ];
        match guetteur.attendre(&objets, Some(u32::try_from(reste.as_millis())?))? {
            Reveil::Objet(0) => {
                scene.oeil = None;
                atelier.recreer()?;
                scene.generation += 1;
                // Tout, et pas seulement le dessin : la perte a pu interrompre un changement de taille.
                scene.disposer(atelier)?;
                scene.vitrer(atelier)?;
            }
            Reveil::Objet(3) => {
                if let Err(erreur) = scene.refleter(atelier) {
                    scene.rendre_le_flou(&erreur)?;
                }
            }
            Reveil::Objet(_) => {
                scene.apparence = scene.options.imposer(veilleur.lire()?);
                scene.disposer(atelier)?;
                scene.vitrer(atelier)?;
            }
            Reveil::Raccourci | Reveil::Suite | Reveil::BarreCreee => {}
            Reveil::Delai => return Ok(()),
        }
    }
}

fn essayer(guetteur: &Guetteur, atelier: &mut Atelier) -> Resultat<()> {
    let contexte = Contexte::du_poste().ok_or("LOCALAPPDATA manque")?;
    let theme = Theme::charger(&contexte);
    let changement = Arc::new(Evenement::anonyme()?);
    let mut veilleur = Veilleur::creer(Arc::clone(&changement))?;
    let lue = veilleur.lire()?;
    let mut scene = Scene::creer(atelier, &changement, theme, Options::lire()?, lue)?;
    scene.disposer(atelier)?;
    scene.mire.montrer();
    scene.verre.montrer();
    scene.vitrer(atelier)?;
    // Une barre se cache et revient : le verre ne doit pas se mettre à se voir lui-même.
    scene.verre.cacher();
    vivre(
        CACHEE,
        guetteur,
        atelier,
        &mut veilleur,
        &changement,
        &mut scene,
    )?;
    scene.verre.montrer();

    println!(
        "build {:?}, échelle {} %, rendu {}",
        abysse_systeme::build_windows(),
        scene.echelle.dpi() * 100 / 96,
        if atelier.gpu().est_logiciel() {
            "logiciel"
        } else {
            "matériel"
        }
    );
    println!("Windows : {lue:?}");
    println!("essai   : {:?}", scene.apparence);

    vivre(
        AVANT_CAPTURE,
        guetteur,
        atelier,
        &mut veilleur,
        &changement,
        &mut scene,
    )?;
    println!("fond    : {}", scene.decrire_le_fond());
    let avant = scene.capturer("avant")?;
    let images = atelier.images();

    // Même chemin qu'une vraie perte, à partir de son signal.
    atelier.gpu().perte().signaler()?;
    vivre(
        AVANT_CAPTURE,
        guetteur,
        atelier,
        &mut veilleur,
        &changement,
        &mut scene,
    )?;
    let apres = scene.capturer("apres")?;
    let redessinees = atelier.images() - images;

    let images = atelier.images();
    vivre(
        APRES_CAPTURE,
        guetteur,
        atelier,
        &mut veilleur,
        &changement,
        &mut scene,
    )?;
    let au_repos = atelier.images() - images;
    let vitre = scene.fond.est_vitre();
    let vitre_attendue =
        scene.options.verre && scene.apparence.fond_flou() && !atelier.gpu().est_logiciel();

    let ecarts = [&avant, &apres].map(|capture| scene.ecart_des_traits(capture));
    let temoins = [&avant, &apres].map(|capture| scene.temoin(capture));
    let differences = scene.differences(&avant, &apres);
    println!("traits d'un pixel, écart au noir et blanc : {ecarts:?} sur 255");
    println!("témoin : {temoins:?}, {} recréation(s)", scene.generation);
    println!("pixels différents hors du témoin : {differences}");
    println!("images : {redessinees} pour la recréation, {au_repos} au repos");
    println!("fond à la fin : {}", scene.decrire_le_fond());

    if scene.oeil.as_ref().is_some_and(Oeil::cache_des_captures) {
        return Err("le verre est caché des captures : seul l'œil peut juger".into());
    }
    let net = ecarts.iter().all(|ecart| *ecart <= 2);
    // La mire et le contenu, puis le verre et sa lumière. Le verre peut se dessiner deux fois : devant l'ancienne mire,
    // puis devant la nouvelle.
    let dessins = if vitre_attendue { 4..=5 } else { 2..=2 };
    let recree =
        temoins == [[255, 0, 0], [0, 255, 0]] && differences == 0 && dessins.contains(&redessinees);
    if !(net && recree && au_repos == 0 && vitre == vitre_attendue) {
        return Err("essai raté : voir les mesures".into());
    }
    println!("essai réussi");
    Ok(())
}

fn main() -> Resultat<()> {
    declarer_dpi()?;
    let logiciel = Options::lire()?.logiciel;
    let mut atelier = Atelier::creer(logiciel)?;
    let guetteur = Guetteur::creer(Rc::new(|| {}))?;
    let issue = essayer(&guetteur, &mut atelier);
    atelier.fermer(&guetteur)?;
    issue
}
