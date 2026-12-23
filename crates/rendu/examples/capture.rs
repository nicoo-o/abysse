//! Essai du vrai verre du socle : il suit ce qui bouge derrière lui, le déforme au bord, et ne fait rien au repos.
//!
//! Usage : `cargo run --release -p abysse-rendu --example capture [-- <options>]`
//!
//! Options : `duree=<secondes>` allonge chaque phase ; `flou=<DIP>` et `refraction=<DIP>` remplacent les valeurs du
//! thème ; `capture=<préfixe>` garde les images.
//!
//! La mire reste quelques secondes devant les autres fenêtres, sans prendre le focus, puis tout se ferme seul. L'écran
//! n'est lu que sous la mire, qui est à nous, et rien d'autre n'est enregistré.
//!
//! L'essai échoue si le bord du verre ne déforme pas le fond, ou si le verre se redessine quand rien ne bouge.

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
use commun::{Capture, Resultat, centrer};
use windows::Win32::Foundation::{FILETIME, RECT};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows::core::{HSTRING, Result};

/// Mire et verre, en DIP. Le verre est placé par rapport à la mire.
const MIRE: (f32, f32) = (900.0, 320.0);
const VERRE: (f32, f32, f32, f32) = (110.0, 80.0, 680.0, 160.0);
/// Largeur d'une colonne de la mire, qui se répète.
const MOTIF: f32 = 120.0;
/// Colonne rouge de `ROUGE` DIP au ras gauche du verre : la réfraction doit la faire disparaître.
const ROUGE: f32 = 14.0;
const TRAME: Duration = Duration::from_millis(16);
/// Trames entre deux relevés du retard : lire l'écran ralentit l'essai, il faut le laisser reprendre son rythme.
const RELEVE: u32 = 30;
/// Moments du relevé dans la trame, en millisecondes après le déplacement de la mire : toujours lire au même moment
/// montrerait toujours le même retard.
const PHASES: [u32; 4] = [0, 4, 8, 12];
/// Au-delà, le flou lirait l'écran hors de la mire.
const FLOU_MAX: f32 = 26.0;

/// Mire plus large que sa fenêtre d'un motif, pour glisser dessous sans jamais se redessiner.
fn peindre_mire(contexte: &ID2D1DeviceContext) -> Result<()> {
    let couleur = |r, g, b| D2D1_COLOR_F { r, g, b, a: 1.0 };
    let remplir = |zone: (f32, f32, f32, f32), teinte: D2D1_COLOR_F| -> Result<()> {
        // SAFETY: couleur valide pendant l'appel.
        let brosse = unsafe { contexte.CreateSolidColorBrush(&raw const teinte, None) }?;
        let zone = D2D_RECT_F {
            left: zone.0,
            top: zone.1,
            right: zone.0 + zone.2,
            bottom: zone.1 + zone.3,
        };
        // SAFETY: `Surface` a commencé le dessin ; la zone vit pendant l'appel.
        unsafe { contexte.FillRectangle(&raw const zone, &brosse) };
        Ok(())
    };
    let fond = couleur(0.10, 0.45, 0.35);
    // SAFETY: `Surface` a commencé le dessin.
    unsafe { contexte.Clear(Some(&raw const fond)) };
    let mut x = VERRE.0 - MOTIF;
    while x < MIRE.0 + MOTIF {
        remplir((x, 0.0, ROUGE, MIRE.1), couleur(0.95, 0.15, 0.10))?;
        remplir((x + 50.0, 0.0, 6.0, MIRE.1), couleur(1.0, 1.0, 1.0))?;
        remplir((x + 80.0, 0.0, 20.0, MIRE.1), couleur(0.10, 0.20, 0.75))?;
        x += MOTIF;
    }
    let mut y = 20.0;
    while y < MIRE.1 {
        remplir((0.0, y, MIRE.0 + MOTIF, 5.0), couleur(1.0, 0.85, 0.20))?;
        y += 40.0;
    }
    Ok(())
}

#[derive(Default)]
struct Bilan {
    reveils: u32,
    dessinees: u32,
    /// Retard du verre sur la mire, en DIP, relevé sur des captures de l'écran.
    retards: Vec<(u32, f32)>,
    duree: f64,
    processeur: f64,
}

impl Bilan {
    fn dire(&self, nom: &str) {
        println!(
            "{nom} : {:.1} s, {} réveils, {} verres dessinés ({:.0}/s), processeur {:.1} % d'un cœur",
            self.duree,
            self.reveils,
            self.dessinees,
            f64::from(self.dessinees) / self.duree,
            100.0 * self.processeur / self.duree,
        );
    }
}

/// Décalage, en DIP, entre la mire à nu et la mire vue au centre du verre : celui où les deux se ressemblent le plus.
fn retard(capture: &Capture, echelle: Echelle) -> f32 {
    let ligne = |y: f32, decalage: f32| -> Vec<f32> {
        (0..500)
            .flat_map(|x| {
                let x = VERRE.0 + 80.0 + x as f32 - decalage;
                capture.pixel(echelle.px(x), echelle.px(y))
            })
            .map(|v| v as f32)
            .collect()
    };
    // Trois canaux à la fois : chacun est ramené à sa moyenne, que le voile et la saturation déplacent.
    let centrer = |mut v: Vec<f32>| {
        for canal in 0..3 {
            let moyenne = v.iter().skip(canal).step_by(3).sum::<f32>() / 500.0;
            v.iter_mut()
                .skip(canal)
                .step_by(3)
                .for_each(|c| *c -= moyenne);
        }
        v
    };
    let vu = centrer(ligne(VERRE.1 + VERRE.3 / 2.0, 0.0));
    let accord = |decalage: f32| {
        let nu = centrer(ligne(42.0, decalage));
        let produit: f32 = nu.iter().zip(&vu).map(|(a, b)| a * b).sum();
        produit / nu.iter().map(|a| a * a).sum::<f32>().sqrt()
    };
    (-50_i16..=50)
        .map(f32::from)
        .max_by(|a, b| accord(*a).total_cmp(&accord(*b)))
        .unwrap_or(0.0)
}

/// Temps de processeur consommé par ce programme, en secondes.
fn processeur() -> Result<f64> {
    let [mut debut, mut fin, mut noyau, mut programme] = [FILETIME::default(); 4];
    // SAFETY: pseudo-handle du processus en cours, toujours valide.
    let moi = unsafe { GetCurrentProcess() };
    // SAFETY: quatre sorties valides pendant l'appel.
    unsafe {
        GetProcessTimes(
            moi,
            &raw mut debut,
            &raw mut fin,
            &raw mut noyau,
            &raw mut programme,
        )
    }?;
    let lire = |t: FILETIME| {
        f64::from(t.dwHighDateTime) * 429.496_729_6 + f64::from(t.dwLowDateTime) / 1e7
    };
    Ok(lire(noyau) + lire(programme))
}

struct Essai<'a> {
    guetteur: &'a Guetteur,
    atelier: &'a Atelier,
    fenetre: &'a Fenetre,
    apparence: Apparence,
    arrivee: Arc<Evenement>,
    oeil: Option<Oeil>,
    fond: Fond,
    echelle: Echelle,
    mire: Surface,
    place: RECT,
}

impl Essai<'_> {
    /// Taille un verre neuf selon `theme`. Il se dessine avec la première image.
    fn vitrer(&mut self, theme: &Theme) -> Resultat<()> {
        self.oeil = None;
        let oeil = Oeil::ouvrir(self.atelier, self.fenetre, &self.apparence, &self.arrivee)?
            .ok_or("Windows demande un fond uni : pas de vrai verre à essayer")?;
        if oeil.cache_des_captures() {
            return Err("le verre est caché des captures : seul l'œil peut juger".into());
        }
        self.fond
            .vitrer(self.atelier, self.fenetre, Some(&oeil), theme, self.echelle)?;
        self.oeil = Some(oeil);
        Ok(())
    }

    /// Suit la capture pendant `duree` ; `anime` fait glisser la mire de 2 DIP par trame.
    fn suivre(&mut self, duree: Duration, anime: bool) -> Resultat<Bilan> {
        let mut bilan = Bilan::default();
        let debut = Instant::now();
        let depart = processeur()?;
        let mut trame = 0_u32;
        let mut releve: Option<(Duration, u32)> = None;
        loop {
            let passe = debut.elapsed();
            if passe >= duree {
                break;
            }
            let attente = if anime {
                let suivante = TRAME * trame;
                releve
                    .map_or(suivante, |(quand, _)| quand.min(suivante))
                    .saturating_sub(passe)
            } else {
                duree - passe
            };
            let delai = u32::try_from(attente.as_micros().div_ceil(1000))?;
            match self
                .guetteur
                .attendre(&[self.arrivee.as_handle()], Some(delai))?
            {
                Reveil::Objet(_) => self.recevoir(&mut bilan)?,
                Reveil::Delai if anime => {
                    if let Some((_, phase)) = releve.take_if(|(quand, _)| debut.elapsed() >= *quand)
                    {
                        let capture = Capture::prendre(self.place)?;
                        bilan.retards.push((phase, retard(&capture, self.echelle)));
                        continue;
                    }
                    trame += 1;
                    let pas = (trame * 2) as f32 % MOTIF;
                    self.mire.placer(-self.echelle.px(pas), 0)?;
                    if trame.is_multiple_of(RELEVE) {
                        let phase = PHASES[(trame / RELEVE) as usize % PHASES.len()];
                        let quand = debut.elapsed() + Duration::from_millis(phase.into());
                        releve = Some((quand, phase));
                    }
                }
                _ => {}
            }
        }
        if anime {
            self.mire.placer(0, 0)?;
        }
        bilan.duree = debut.elapsed().as_secs_f64();
        bilan.processeur = processeur()? - depart;
        Ok(bilan)
    }

    fn recevoir(&mut self, bilan: &mut Bilan) -> Resultat<()> {
        self.arrivee.effacer()?;
        bilan.reveils += 1;
        if let Some(oeil) = &self.oeil
            && let Some(vue) = oeil.regarder()?
            && self.fond.refleter(self.atelier, &vue)?
        {
            bilan.dessinees += 1;
        }
        Ok(())
    }
}

fn essayer(guetteur: &Guetteur, atelier: &Atelier) -> Resultat<()> {
    let mut duree = Duration::from_secs(3);
    let mut prefixe = None;
    let mut theme = Theme::defaut();
    for option in std::env::args().skip(1) {
        match option.split_once('=') {
            Some(("duree", valeur)) => duree = Duration::from_secs(valeur.parse()?),
            Some(("flou", valeur)) => theme.tailles.flou = valeur.parse()?,
            Some(("refraction", valeur)) => theme.tailles.refraction = valeur.parse()?,
            Some(("capture", valeur)) => prefixe = Some(valeur.to_owned()),
            _ => return Err(format!("option inconnue : {option}").into()),
        }
    }
    if !(0.0..=FLOU_MAX).contains(&theme.tailles.flou) {
        return Err(format!("flou hors de 0 à {FLOU_MAX}").into());
    }
    println!("programme {}", std::process::id());

    let changement = Arc::new(Evenement::anonyme()?);
    let dessous = Fenetre::creer(atelier, &HSTRING::from("Mire d'Abysse"), true, &changement)?;
    let echelle = dessous.echelle();
    let place = centrer(echelle.px(MIRE.0), echelle.px(MIRE.1))?;
    dessous.placer(place)?;
    let mire = Surface::creer(atelier, echelle.px(MIRE.0 + MOTIF), echelle.px(MIRE.1))?;
    mire.dessiner(atelier, echelle, peindre_mire)?;
    dessous.racine().Children()?.InsertAtTop(mire.visuel())?;

    let dessus = Fenetre::creer(atelier, &HSTRING::from("Verre d'Abysse"), true, &changement)?;
    let zone = RECT {
        left: place.left + echelle.px(VERRE.0),
        top: place.top + echelle.px(VERRE.1),
        right: place.left + echelle.px(VERRE.0) + echelle.px(VERRE.2),
        bottom: place.top + echelle.px(VERRE.1) + echelle.px(VERRE.3),
    };
    dessus.placer(zone)?;
    let apparence = Veilleur::creer(Arc::clone(&changement))?.lire()?;
    let fond = Fond::creer(atelier, &dessus)?;
    fond.placer(
        0,
        0,
        zone.right - zone.left,
        zone.bottom - zone.top,
        echelle.px(theme.formes.rayon),
    )?;
    fond.appliquer(&apparence, theme.fond(&apparence))?;
    dessous.montrer();
    dessus.montrer();
    // SAFETY: sans paramètre.
    let active = unsafe { GetForegroundWindow() };
    if [dessous.hwnd(), dessus.hwnd()].contains(&active) {
        return Err("l'essai a pris le focus".into());
    }

    let mut essai = Essai {
        guetteur,
        atelier,
        fenetre: &dessus,
        apparence,
        arrivee: Arc::new(Evenement::anonyme()?),
        oeil: None,
        fond,
        echelle,
        mire,
        place,
    };
    let garder = |nom: &str| -> Resultat<Capture> {
        let capture = Capture::prendre(place)?;
        if let Some(prefixe) = &prefixe {
            capture.enregistrer(&format!("{prefixe}-{nom}.bmp"))?;
        }
        Ok(capture)
    };
    let pose = Duration::from_millis(700);

    let mut sans = theme.clone();
    sans.tailles.refraction = 0.0;
    essai.vitrer(&sans)?;
    essai.suivre(pose, false)?.dire("départ, sans déformation");
    let plat = garder("plat")?;
    essai.vitrer(&theme)?;
    essai.suivre(pose, false)?.dire("départ, avec déformation");
    let deforme = garder("verre")?;

    let repos = essai.suivre(duree, false)?;
    repos.dire("repos");
    let mouvement = essai.suivre(duree, true)?;
    mouvement.dire("mouvement");
    println!(
        "retard du verre, (ms après le déplacement, DIP), 2 DIP par trame : {:?} (immobile : {})",
        mouvement.retards,
        retard(&deforme, echelle)
    );
    essai.suivre(pose, false)?.dire("arrêt");
    let apres = essai.suivre(duree, false)?;
    apres.dire("repos de nouveau");
    let fin = garder("fin")?;

    // Entre deux traits horizontaux de la mire, au milieu de la hauteur du verre.
    let y = echelle.px(VERRE.1 + VERRE.3 / 2.0);
    let lire = |capture: &Capture, dip: f32| capture.pixel(echelle.px(VERRE.0 + dip), y);
    for dip in [6.0, 12.0, 24.0, 90.0, 340.0] {
        println!(
            "à {dip:>3} DIP du bord : plat {:?}, déformé {:?}, fin {:?}",
            lire(&plat, dip),
            lire(&deforme, dip),
            lire(&fin, dip)
        );
    }
    let ecart = |a: [i32; 3], b: [i32; 3]| {
        a.iter()
            .zip(b)
            .map(|(a, b)| (a - b).abs())
            .max()
            .unwrap_or(0)
    };
    // La capture a pu mourir en route : sans ce contrôle, un repos sans dessin ne prouverait rien.
    if mouvement.dessinees == 0 {
        return Err("le verre ne suit pas le mouvement".into());
    }
    if repos.dessinees + apres.dessinees > 2 {
        return Err("le verre se redessine au repos".into());
    }
    let bord = ecart(lire(&plat, 6.0), lire(&deforme, 6.0));
    let centre = ecart(lire(&plat, 340.0), lire(&deforme, 340.0));
    let stable = ecart(lire(&fin, 6.0), lire(&deforme, 6.0));
    println!("écart au bord {bord}, au centre {centre}, après mouvement {stable}");
    if bord < 60 || centre > 4 || stable > 4 {
        return Err(
            "le verre ne déforme pas le fond au bord, change au centre, ou ne revient pas".into(),
        );
    }
    Ok(())
}

fn main() -> Resultat<()> {
    declarer_dpi()?;
    let atelier = Atelier::creer(false)?;
    let guetteur = Guetteur::creer(Rc::new(|| {}))?;
    let issue = essayer(&guetteur, &atelier);
    atelier.fermer(&guetteur)?;
    issue
}
