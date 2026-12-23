//! Démonstration des mouvements : un dock et une barre factices, jamais actifs, au-dessus du bureau.
//!
//! La vraie barre des tâches n'est pas touchée. Le raccourci `SUITE` joue le mouvement suivant.

use std::os::windows::io::{AsHandle, BorrowedHandle};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use abysse_systeme::attente::{Evenement, Guetteur, RACCOURCI, Reveil, SUITE};
use windows::Foundation::TimeSpan;
use windows::UI::Composition::{Compositor, ContainerVisual, CubicBezierEasingFunction, Visual};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETWORKAREA, SystemParametersInfoW};
use windows::core::{HSTRING, Interface, Result};
use windows_numerics::{Vector2, Vector3};

use crate::apparence::{Apparence, Veilleur};
use crate::atelier::Atelier;
use crate::fenetre::{Echelle, Fenetre};
use crate::fond::Fond;
use crate::icones::Icone;
use crate::maquette::{
    APPLICATIONS, Etat, Maquette, Morceau, cadre_icone, identifiants, morceaux_dock, taille_dock,
};
use crate::photo::{Com, contexte, fabrique_images, preparer};
use crate::surface::Surface;
use crate::theme::{Durees, Tailles, Theme};

const DUREE: Duration = Duration::from_secs(60);
/// Au-delà, des glyphes neutres remplacent les icônes.
const LECTURE: Duration = Duration::from_secs(5);
/// Le compositeur lance une animation à l'image suivante : elle finit un peu après sa durée.
const MARGE: Duration = Duration::from_millis(50);

/// Application au premier plan au repos.
const ACTIVE: usize = 0;
/// Application que le clavier survole, lance, ouvre et ferme.
const ESSAI: usize = 1;

const OPACITE: &str = "Opacity";
const GLISSEMENT: &str = "Offset.Y";
const LARGEUR: &str = "Scale.X";
const HAUTEUR: &str = "Scale.Y";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mouvement {
    Apparition,
    Survol,
    Lancement,
    Ouverture,
    Fermeture,
    FinDuSurvol,
    Disparition,
}

impl Mouvement {
    const fn suivant(self) -> Self {
        match self {
            Self::Apparition => Self::Survol,
            Self::Survol => Self::Lancement,
            Self::Lancement => Self::Ouverture,
            Self::Ouverture => Self::Fermeture,
            Self::Fermeture => Self::FinDuSurvol,
            Self::FinDuSurvol => Self::Disparition,
            Self::Disparition => Self::Apparition,
        }
    }

    const fn nom(self) -> &'static str {
        match self {
            Self::Apparition => "apparition",
            Self::Survol => "survol",
            Self::Lancement => "lancement",
            Self::Ouverture => "ouverture",
            Self::Fermeture => "fermeture",
            Self::FinDuSurvol => "fin du survol",
            Self::Disparition => "disparition",
        }
    }

    /// En millisecondes.
    const fn duree(self, durees: &Durees) -> u16 {
        match self {
            Self::Apparition | Self::Disparition => durees.apparition,
            Self::Survol | Self::FinDuSurvol => durees.survol,
            Self::Lancement => durees.lancement,
            Self::Ouverture => durees.ouverture,
            Self::Fermeture => durees.fermeture,
        }
    }
}

/// Où en est la démonstration, sans rien de graphique : survit à une recréation de la scène.
#[derive(Default)]
struct Jeu {
    visible: bool,
    survol_clavier: bool,
    souris: Option<usize>,
    ouverte: bool,
}

impl Jeu {
    fn etat(&self, rang: usize) -> Etat {
        match rang {
            ESSAI if self.ouverte => Etat::Active,
            ACTIVE if self.ouverte => Etat::Ouverte,
            _ => APPLICATIONS[rang].etat,
        }
    }

    fn survolee(&self, rang: usize) -> bool {
        self.souris == Some(rang) || (self.survol_clavier && rang == ESSAI)
    }

    /// Application nommée dans la barre.
    const fn au_premier_plan(&self) -> usize {
        if self.ouverte { ESSAI } else { ACTIVE }
    }

    const fn jouer(&mut self, mouvement: Mouvement) {
        match mouvement {
            Mouvement::Apparition => self.visible = true,
            Mouvement::Survol => self.survol_clavier = true,
            Mouvement::Lancement => {}
            Mouvement::Ouverture => self.ouverte = true,
            Mouvement::Fermeture => self.ouverte = false,
            Mouvement::FinDuSurvol => self.survol_clavier = false,
            Mouvement::Disparition => self.visible = false,
        }
    }
}

/// Lance les animations sur le compositeur : rien ne tourne ici ensuite.
struct Animateur {
    compositeur: Compositor,
    /// Un élément arrive.
    entree: CubicBezierEasingFunction,
    /// Un élément déjà là change.
    place: CubicBezierEasingFunction,
    /// Un élément part.
    sortie: CubicBezierEasingFunction,
    actif: bool,
}

impl Animateur {
    fn creer(atelier: &Atelier, actif: bool) -> Result<Self> {
        let compositeur = atelier.compositeur().clone();
        let courbe = |x1, y1, x2, y2| {
            compositeur.CreateCubicBezierEasingFunction(Vector2::new(x1, y1), Vector2::new(x2, y2))
        };
        // Les courbes conseillées par Fluent.
        let entree = courbe(0.0, 0.0, 0.0, 1.0)?;
        let place = courbe(0.55, 0.55, 0.0, 1.0)?;
        let sortie = courbe(1.0, 0.0, 1.0, 1.0)?;
        Ok(Self {
            compositeur,
            entree,
            place,
            sortie,
            actif,
        })
    }

    /// Mène `canal` à chaque étape `(instant de 0 à 1, valeur, courbe)`, depuis sa valeur en cours.
    fn passer(
        &self,
        visuel: &Visual,
        canal: &str,
        duree: u16,
        etapes: &[(f32, f32, &CubicBezierEasingFunction)],
    ) -> Result<()> {
        const UNITES_PAR_MS: i64 = 10_000;
        let animation = self.compositeur.CreateScalarKeyFrameAnimation()?;
        for &(instant, valeur, courbe) in etapes {
            animation.InsertKeyFrameWithEasingFunction(instant, valeur, courbe)?;
        }
        // Une animation dure au moins 1 ms : c'est le changement immédiat.
        let ms = if self.actif { duree.max(1) } else { 1 };
        animation.SetDuration(TimeSpan {
            Duration: i64::from(ms) * UNITES_PAR_MS,
        })?;
        visuel.StartAnimation(&HSTRING::from(canal), &animation)
    }

    fn vers(
        &self,
        visuel: &Visual,
        canal: &str,
        valeur: f32,
        duree: u16,
        courbe: &CubicBezierEasingFunction,
    ) -> Result<()> {
        self.passer(visuel, canal, duree, &[(1.0, valeur, courbe)])
    }

    fn rebondir(&self, visuel: &Visual, hauteur: f32, duree: u16) -> Result<()> {
        // Un saut n'a pas de sens s'il est instantané.
        if !self.actif {
            return Ok(());
        }
        let etapes = [(0.5, -hauteur, &self.entree), (1.0, 0.0, &self.sortie)];
        self.passer(visuel, GLISSEMENT, duree, &etapes)
    }
}

/// Aspect d'une application du dock à un instant donné.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    lueur: f32,
    icone: f32,
    point: f32,
    trait_actif: f32,
    largeur_trait: f32,
}

impl Pose {
    fn de(jeu: &Jeu, rang: usize, tailles: &Tailles) -> Self {
        let (lueur, point, trait_actif) = match jeu.etat(rang) {
            Etat::Fermee => (0.0, 0.0, 0.0),
            Etat::Ouverte => (0.0, 1.0, 0.0),
            Etat::Active => (1.0, 0.0, 1.0),
        };
        Self {
            lueur,
            icone: if jeu.survolee(rang) {
                tailles.survol / tailles.icone
            } else {
                1.0
            },
            point,
            trait_actif,
            // Replié, le trait a la largeur du point qu'il remplace.
            largeur_trait: if trait_actif > 0.0 {
                1.0
            } else {
                (tailles.temoin / tailles.temoin_actif).min(1.0)
            },
        }
    }
}

/// Une application du dock : une surface par partie qui bouge seule.
struct Cellule {
    lueur: Surface,
    icone: Surface,
    point: Surface,
    trait_actif: Surface,
}

impl Cellule {
    fn creer(
        atelier: &Atelier,
        echelle: Echelle,
        maquette: &Maquette,
        tailles: &Tailles,
        rang: usize,
        parent: &ContainerVisual,
        place: (i32, i32),
    ) -> Result<Self> {
        let cadre = cadre_icone(tailles, tailles.ecart);
        let cote = echelle.px(2.0f32.mul_add(tailles.ecart, tailles.icone));
        let conteneur = atelier.compositeur().CreateContainerVisual()?;
        conteneur.SetOffset(Vector3::new(place.0 as f32, place.1 as f32, 0.0))?;
        let visuels = conteneur.Children()?;
        // Dans l'ordre d'empilement.
        let surface = || -> Result<Surface> {
            let surface = Surface::creer(atelier, cote, cote)?;
            visuels.InsertAtTop(surface.visuel())?;
            Ok(surface)
        };
        let cellule = Self {
            lueur: surface()?,
            icone: surface()?,
            point: surface()?,
            trait_actif: surface()?,
        };
        cellule
            .lueur
            .dessiner(atelier, echelle, |ctx| maquette.lueur(ctx, &cadre))?;
        cellule
            .icone
            .dessiner(atelier, echelle, |ctx| maquette.icone(ctx, rang, &cadre))?;
        cellule.point.dessiner(atelier, echelle, |ctx| {
            maquette.marque(ctx, Etat::Ouverte, &cadre)
        })?;
        cellule.trait_actif.dessiner(atelier, echelle, |ctx| {
            maquette.marque(ctx, Etat::Active, &cadre)
        })?;
        let milieu = f32::midpoint(cadre.left, cadre.right) * echelle.facteur();
        // L'icône grandit depuis son pied, comme posée sur le dock.
        let pied = cadre.bottom * echelle.facteur();
        for surface in [&cellule.icone, &cellule.trait_actif] {
            surface
                .visuel()
                .SetCenterPoint(Vector3::new(milieu, pied, 0.0))?;
        }
        parent.Children()?.InsertAtTop(&conteneur)?;
        Ok(cellule)
    }

    /// Prend la pose tout de suite. Seulement sur une cellule neuve, qu'aucune animation ne tient.
    fn poser(&self, pose: Pose) -> Result<()> {
        self.lueur.visuel().SetOpacity(pose.lueur)?;
        self.point.visuel().SetOpacity(pose.point)?;
        self.trait_actif.visuel().SetOpacity(pose.trait_actif)?;
        self.icone
            .visuel()
            .SetScale(Vector3::new(pose.icone, pose.icone, 1.0))?;
        self.trait_actif
            .visuel()
            .SetScale(Vector3::new(pose.largeur_trait, 1.0, 1.0))
    }

    fn animer(&self, animateur: &Animateur, pose: Pose, duree: u16) -> Result<()> {
        let canaux = [
            (&self.lueur, OPACITE, pose.lueur),
            (&self.point, OPACITE, pose.point),
            (&self.trait_actif, OPACITE, pose.trait_actif),
            (&self.trait_actif, LARGEUR, pose.largeur_trait),
            (&self.icone, LARGEUR, pose.icone),
            (&self.icone, HAUTEUR, pose.icone),
        ];
        for (surface, canal, valeur) in canaux {
            let visuel: Visual = surface.visuel().cast()?;
            animateur.vers(&visuel, canal, valeur, duree, &animateur.place)?;
        }
        Ok(())
    }
}

/// Place du dock dans sa fenêtre, en DIP. La marge laisse grandir et sauter les icônes hors du plateau.
#[derive(Clone, Copy)]
struct Place {
    cote: f32,
    haut: f32,
    largeur: f32,
    hauteur: f32,
}

impl Place {
    fn de(tailles: &Tailles) -> Self {
        let (largeur, hauteur) = taille_dock(tailles);
        let grossi = (tailles.survol - tailles.icone).max(0.0);
        Self {
            cote: (grossi / 2.0 - tailles.ecart).max(0.0),
            haut: (tailles.rebond + grossi - tailles.ecart).max(0.0),
            largeur,
            hauteur,
        }
    }

    /// Application sous le point `(x, y)` de la fenêtre. Un point entre deux icônes va à la plus proche.
    fn sous(&self, tailles: &Tailles, x: f32, y: f32) -> Option<usize> {
        let (x, y) = (x - self.cote, y - self.haut);
        if !(0.0..self.largeur).contains(&x) || !(0.0..self.hauteur).contains(&y) {
            return None;
        }
        let rang = (x - tailles.ecart / 2.0) / (tailles.icone + tailles.ecart);
        // Les deux bouts du plateau reviennent à la première et à la dernière icône.
        Some((rang.max(0.0) as usize).min(APPLICATIONS.len() - 1))
    }
}

/// Zone de l'écran principal que la barre des tâches laisse libre, en pixels physiques.
fn zone_de_travail() -> Result<RECT> {
    let mut zone = RECT::default();
    // SAFETY: `SPI_GETWORKAREA` écrit un `RECT`, et `zone` en est un, vivant pendant l'appel.
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&raw mut zone).cast()),
            Default::default(),
        )
    }?;
    Ok(zone)
}

/// Fonds derrière des morceaux dessinés dans une surface posée en `(x, y)`.
fn placer_fonds(
    fonds: &[Fond],
    morceaux: &[Morceau],
    echelle: Echelle,
    (x, y): (i32, i32),
) -> Result<()> {
    for (fond, morceau) in fonds.iter().zip(morceaux) {
        let cadre = &morceau.cadre;
        let (gauche, haut) = (echelle.px(cadre.left), echelle.px(cadre.top));
        fond.placer(
            x + gauche,
            y + haut,
            echelle.px(cadre.right) - gauche,
            echelle.px(cadre.bottom) - haut,
            echelle.px(morceau.rayon),
        )?;
    }
    Ok(())
}

/// Ce qui ne change pas d'une scène à l'autre.
struct Plateau<'a> {
    theme: &'a Theme,
    icones: Vec<Option<Icone>>,
    barre: Fenetre,
    dock: Fenetre,
}

/// Tout ce qui dépend de l'échelle, de l'apparence ou de la carte : refait en entier quand l'un d'eux change.
struct Scene {
    echelle: Echelle,
    apparence: Apparence,
    animateur: Animateur,
    images: Vec<Option<ID2D1Bitmap1>>,
    // Gardés pour rester sous leur fenêtre : ils la quittent quand on les lâche.
    _fonds_dock: Vec<Fond>,
    _plateau: Surface,
    cellules: Vec<Cellule>,
    fonds_barre: Vec<Fond>,
    barre: Surface,
    largeur_barre: f32,
    retrait: i32,
    /// Glissement qui sort la barre, puis le dock, de sa fenêtre.
    caches: [f32; 2],
}

impl Plateau<'_> {
    fn monter(&self, atelier: &Atelier, apparence: Apparence, jeu: &Jeu) -> Result<Scene> {
        let theme = self.theme;
        let tailles = &theme.tailles;
        let echelle = self.dock.echelle();
        let place = Place::de(tailles);
        let travail = zone_de_travail()?;

        let ctx = contexte(atelier.gpu())?;
        let palette = theme.palette(&apparence);
        let images = preparer(&ctx, &self.icones, palette, theme.matiere.monochrome)?;
        let maquette = Maquette::new(theme, &apparence, atelier.gpu().ecriture(), &images);
        let couleurs = theme.fond(&apparence);
        let fonds = |fenetre: &Fenetre, morceaux: &[Morceau]| -> Result<Vec<Fond>> {
            let creer = |_: &Morceau| -> Result<Fond> {
                let fond = Fond::creer(atelier, fenetre)?;
                fond.appliquer(&apparence, couleurs)?;
                Ok(fond)
            };
            morceaux.iter().map(creer).collect()
        };

        // Le dock, centré, posé à `ecart` du bas de la zone de travail.
        let racine = self.dock.racine();
        racine.Children()?.RemoveAll()?;
        let largeur = echelle.px(2.0f32.mul_add(place.cote, place.largeur));
        let hauteur = echelle.px(place.haut + place.hauteur + tailles.ecart);
        let gauche = i32::midpoint(travail.left, travail.right) - largeur / 2;
        self.dock.placer(RECT {
            left: gauche,
            top: travail.bottom - hauteur,
            right: gauche + largeur,
            bottom: travail.bottom,
        })?;
        let coin = (echelle.px(place.cote), echelle.px(place.haut));
        let morceaux = morceaux_dock(theme);
        let fonds_dock = fonds(&self.dock, &morceaux)?;
        placer_fonds(&fonds_dock, &morceaux, echelle, coin)?;
        let plateau = Surface::creer(
            atelier,
            echelle.px(place.largeur),
            echelle.px(place.hauteur),
        )?;
        plateau.placer(coin.0, coin.1)?;
        plateau.dessiner(atelier, echelle, |ctx| maquette.plateau(ctx))?;
        racine.Children()?.InsertAtTop(plateau.visuel())?;
        let mut cellules = Vec::with_capacity(APPLICATIONS.len());
        for rang in 0..APPLICATIONS.len() {
            let decalage = echelle.px(rang as f32 * (tailles.icone + tailles.ecart));
            let cellule = Cellule::creer(
                atelier,
                echelle,
                &maquette,
                tailles,
                rang,
                racine,
                (coin.0 + decalage, coin.1),
            )?;
            cellule.poser(Pose::de(jeu, rang, tailles))?;
            cellules.push(cellule);
        }

        // La barre, en haut de la zone de travail.
        let racine = self.barre.racine();
        racine.Children()?.RemoveAll()?;
        let retrait = echelle.px(tailles.detachement);
        let haut_barre = echelle.px(tailles.barre);
        self.barre.placer(RECT {
            bottom: travail.top + retrait + haut_barre,
            ..travail
        })?;
        let largeur_px = travail.right - travail.left - 2 * retrait;
        let largeur_barre = echelle.dip(largeur_px);
        let fonds_barre = fonds(
            &self.barre,
            &maquette.morceaux_barre(largeur_barre, echelle.facteur())?,
        )?;
        let barre = Surface::creer(atelier, largeur_px, haut_barre)?;
        barre.placer(retrait, retrait)?;
        racine.Children()?.InsertAtTop(barre.visuel())?;

        let scene = Scene {
            echelle,
            apparence,
            animateur: Animateur::creer(atelier, apparence.animations)?,
            images,
            _fonds_dock: fonds_dock,
            _plateau: plateau,
            cellules,
            fonds_barre,
            barre,
            largeur_barre,
            retrait,
            caches: [-(retrait + haut_barre) as f32, hauteur as f32],
        };
        self.nommer(atelier, &scene, jeu)?;
        for (racine, cache) in self.racines().into_iter().zip(scene.caches) {
            racine.StopAnimation(&HSTRING::from(GLISSEMENT))?;
            let y = if jeu.visible { 0.0 } else { cache };
            racine.SetOffset(Vector3::new(0.0, y, 0.0))?;
        }
        Ok(scene)
    }

    const fn racines(&self) -> [&ContainerVisual; 2] {
        [self.barre.racine(), self.dock.racine()]
    }

    /// Dessine la barre au nom de l'application au premier plan.
    fn nommer(&self, atelier: &Atelier, scene: &Scene, jeu: &Jeu) -> Result<()> {
        let ecriture = atelier.gpu().ecriture();
        let maquette = Maquette::new(self.theme, &scene.apparence, ecriture, &scene.images)
            .au_nom_de(jeu.au_premier_plan());
        let largeur = scene.largeur_barre;
        let morceaux = maquette.morceaux_barre(largeur, scene.echelle.facteur())?;
        let coin = (scene.retrait, scene.retrait);
        placer_fonds(&scene.fonds_barre, &morceaux, scene.echelle, coin)?;
        scene
            .barre
            .dessiner(atelier, scene.echelle, |ctx| maquette.barre(ctx, largeur))
    }

    fn animer_cellules(&self, scene: &Scene, jeu: &Jeu, duree: u16) -> Result<()> {
        for (rang, cellule) in scene.cellules.iter().enumerate() {
            let pose = Pose::de(jeu, rang, &self.theme.tailles);
            cellule.animer(&scene.animateur, pose, duree)?;
        }
        Ok(())
    }

    /// Joue `mouvement`, déjà inscrit dans `jeu`.
    fn jouer(
        &self,
        atelier: &Atelier,
        scene: &Scene,
        jeu: &Jeu,
        mouvement: Mouvement,
    ) -> Result<()> {
        let duree = mouvement.duree(&self.theme.durees);
        let animateur = &scene.animateur;
        match mouvement {
            Mouvement::Apparition | Mouvement::Disparition => {
                // La souris a pu entrer ou sortir pendant que le dock était caché.
                self.animer_cellules(scene, jeu, self.theme.durees.survol)?;
                for (racine, cache) in self.racines().into_iter().zip(scene.caches) {
                    let visuel: Visual = racine.cast()?;
                    let (y, courbe) = if jeu.visible {
                        (0.0, &animateur.entree)
                    } else {
                        (cache, &animateur.sortie)
                    };
                    animateur.vers(&visuel, GLISSEMENT, y, duree, courbe)?;
                }
                Ok(())
            }
            Mouvement::Lancement => {
                let visuel: Visual = scene.cellules[ESSAI].icone.visuel().cast()?;
                let hauteur = self.theme.tailles.rebond * scene.echelle.facteur();
                animateur.rebondir(&visuel, hauteur, duree)
            }
            Mouvement::Ouverture | Mouvement::Fermeture => {
                self.nommer(atelier, scene, jeu)?;
                self.animer_cellules(scene, jeu, duree)
            }
            Mouvement::Survol | Mouvement::FinDuSurvol => self.animer_cellules(scene, jeu, duree),
        }
    }

    /// Application sous la souris de l'auteur.
    fn sous_la_souris(&self, scene: &Scene, jeu: &Jeu) -> Option<usize> {
        let (x, y) = self.dock.pointeur().filter(|_| jeu.visible)?;
        let tailles = &self.theme.tailles;
        let echelle = scene.echelle;
        Place::de(tailles).sous(tailles, echelle.dip(x), echelle.dip(y))
    }

    /// Passe au mouvement suivant. Sans scène, il est seulement inscrit : la prochaine en prendra l'état.
    ///
    /// Rend l'instant où cacher les fenêtres, une fois sorties de l'écran.
    fn enchainer(
        &self,
        atelier: &Atelier,
        scene: Option<&Scene>,
        jeu: &mut Jeu,
        mouvement: &mut Mouvement,
    ) -> Result<Option<Instant>> {
        *mouvement = mouvement.suivant();
        jeu.jouer(*mouvement);
        jeu.souris = scene.and_then(|scene| self.sous_la_souris(scene, jeu));
        let duree = mouvement.duree(&self.theme.durees);
        println!("{} : {duree} ms", mouvement.nom());
        if let Some(scene) = scene {
            self.jouer(atelier, scene, jeu, *mouvement)?;
        }
        let sortie = Duration::from_millis(duree.into()) + MARGE;
        Ok((!jeu.visible).then(|| Instant::now() + sortie))
    }
}

fn lire_icones() -> Result<Vec<Option<Icone>>> {
    let _com = Com::ouvrir()?;
    let images = fabrique_images()?;
    let lire = |application| {
        Icone::lire(&images, application)
            .inspect_err(|raison| {
                eprintln!("icône de {application} remplacée par un glyphe neutre : {raison}");
            })
            .ok()
    };
    Ok(identifiants().map(lire).collect())
}

/// Lit les icônes hors du fil d'interface, pendant `LECTURE` au plus. `None` si l'arrêt est demandé avant la fin.
fn attendre_icones(
    guetteur: &Guetteur,
    arrets: &[&Evenement],
) -> Result<Option<Vec<Option<Icone>>>> {
    let neutres = || APPLICATIONS.iter().map(|_| None).collect();
    let limite = Instant::now() + LECTURE;
    let pret = Arc::new(Evenement::anonyme()?);
    let signal = Arc::clone(&pret);
    // Trop lent ou arrêté, le fil n'est pas attendu : il ne fait que lire, et finit avec le programme.
    let lecture = thread::spawn(move || {
        let lues = lire_icones();
        // Un signal perdu revient à une lecture trop lente.
        let _ = signal.signaler();
        lues
    });
    let mut objets = vec![pret.as_handle()];
    objets.extend(arrets.iter().map(|arret| arret.as_handle()));
    loop {
        match guetteur.attendre(&objets, Some(reste(limite)))? {
            Reveil::Objet(0) => break,
            Reveil::Objet(_) | Reveil::Raccourci => return Ok(None),
            Reveil::Delai => {
                eprintln!("icônes trop lentes à lire, remplacées par des glyphes neutres");
                return Ok(Some(neutres()));
            }
            Reveil::Suite | Reveil::BarreCreee => {}
        }
    }
    let lues = lecture.join().unwrap_or_else(|_| Ok(neutres()));
    Ok(Some(lues.unwrap_or_else(|raison| {
        eprintln!("icônes remplacées par des glyphes neutres : {raison}");
        neutres()
    })))
}

fn reste(fin: Instant) -> u32 {
    // Arrondi au-dessus, pour ne pas se réveiller juste avant l'échéance.
    let ms = fin.saturating_duration_since(Instant::now()).as_micros();
    u32::try_from(ms.div_ceil(1000)).unwrap_or(u32::MAX)
}

/// Montre la démonstration jusqu'au raccourci de secours, à un signal de `arrets`, ou pendant 60 s.
///
/// # Errors
/// Windows refuse une fenêtre, un dessin ou une animation.
pub fn montrer(theme: &Theme, guetteur: &Guetteur, arrets: &[&Evenement]) -> Result<()> {
    let fin = Instant::now() + DUREE;
    let Some(icones) = attendre_icones(guetteur, arrets)? else {
        return Ok(());
    };
    match guetteur.enregistrer_suite() {
        Ok(()) => println!("Démonstration : {SUITE} joue le mouvement suivant."),
        Err(raison) => {
            eprintln!("{SUITE} est déjà pris, les mouvements ne s'enchaînent pas : {raison}")
        }
    }
    println!(
        "Fermeture : {RACCOURCI}, abysse --quitter, ou seule après {} s.",
        DUREE.as_secs()
    );
    let mut atelier = Atelier::creer(false)?;
    let issue = vivre(&mut atelier, theme, icones, guetteur, arrets, fin);
    let fermeture = atelier.fermer(guetteur);
    issue.and(fermeture)
}

fn vivre(
    atelier: &mut Atelier,
    theme: &Theme,
    icones: Vec<Option<Icone>>,
    guetteur: &Guetteur,
    arrets: &[&Evenement],
    fin: Instant,
) -> Result<()> {
    let changement = Arc::new(Evenement::anonyme()?);
    let mut veilleur = Veilleur::creer(Arc::clone(&changement))?;
    let fenetre = |titre| Fenetre::creer(atelier, &HSTRING::from(titre), true, &changement);
    let plateau = Plateau {
        theme,
        icones,
        barre: fenetre("Abysse, barre de démonstration")?,
        dock: fenetre("Abysse, dock de démonstration")?,
    };
    let mut jeu = Jeu::default();
    let mut mouvement = Mouvement::Disparition;
    // `None` tant que la carte est perdue : le réveil qui la recrée refait la scène.
    let mut scene = refaire(atelier, &plateau, &mut veilleur, &jeu)?;
    plateau.barre.montrer();
    plateau.dock.montrer();
    // Quand cacher les fenêtres : sorties de l'écran mais laissées là, elles prendraient encore les clics.
    let mut a_cacher = plateau.enchainer(atelier, scene.as_ref(), &mut jeu, &mut mouvement)?;

    // Les ordres d'arrêt sont en tête : aucun de nos signaux ne les fait attendre.
    let perte = arrets.len();
    let bouge = perte + 3;
    while Instant::now() < fin {
        let mut objets: Vec<BorrowedHandle> =
            arrets.iter().map(|arret| arret.as_handle()).collect();
        objets.extend([
            atelier.gpu().perte().as_handle(),
            changement.as_handle(),
            veilleur.registre().as_handle(),
            plateau.dock.bouge().as_handle(),
        ]);
        let echeance = a_cacher.map_or(fin, |instant| fin.min(instant));
        match guetteur.attendre(&objets, Some(reste(echeance)))? {
            Reveil::Raccourci => break,
            Reveil::Objet(rang) if rang < perte => break,
            Reveil::Objet(rang) if rang == bouge => {
                plateau.dock.bouge().effacer()?;
                let Some(scene) = &scene else { continue };
                let souris = plateau.sous_la_souris(scene, &jeu);
                if souris != jeu.souris {
                    jeu.souris = souris;
                    plateau.animer_cellules(scene, &jeu, theme.durees.survol)?;
                }
            }
            Reveil::Objet(rang) => {
                // L'ancienne scène part avant la nouvelle : elles partagent les mêmes fenêtres.
                drop(scene.take());
                if rang == perte {
                    atelier.recreer()?;
                }
                scene = refaire(atelier, &plateau, &mut veilleur, &jeu)?;
            }
            Reveil::Suite => {
                if !jeu.visible {
                    plateau.barre.montrer();
                    plateau.dock.montrer();
                }
                a_cacher = plateau.enchainer(atelier, scene.as_ref(), &mut jeu, &mut mouvement)?;
            }
            // Si c'est la fin, la boucle s'arrête ici.
            Reveil::Delai => {
                if a_cacher.take().is_some() {
                    plateau.barre.cacher();
                    plateau.dock.cacher();
                }
            }
            Reveil::BarreCreee => {}
        }
    }
    Ok(())
}

/// Rend `None` si la carte est perdue : `Gpu::perte` est alors signalé.
fn refaire(
    atelier: &Atelier,
    plateau: &Plateau,
    veilleur: &mut Veilleur,
    jeu: &Jeu,
) -> Result<Option<Scene>> {
    let apparence = veilleur.lire()?;
    let mut scene = None;
    let issue = plateau
        .monter(atelier, apparence, jeu)
        .map(|montee| scene = Some(montee));
    atelier.gpu().absorber_perte(issue)?;
    Ok(scene)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;

    const TOUS: [Mouvement; 7] = [
        Mouvement::Apparition,
        Mouvement::Survol,
        Mouvement::Lancement,
        Mouvement::Ouverture,
        Mouvement::Fermeture,
        Mouvement::FinDuSurvol,
        Mouvement::Disparition,
    ];

    #[test]
    fn un_tour_complet_revient_au_depart() {
        let mut jeu = Jeu::default();
        let mut mouvement = Mouvement::Disparition;
        for attendu in TOUS {
            mouvement = mouvement.suivant();
            assert_eq!(mouvement, attendu);
            jeu.jouer(mouvement);
        }
        assert_eq!(mouvement.suivant(), Mouvement::Apparition);
        assert!(!jeu.visible && !jeu.ouverte && !jeu.survol_clavier);
    }

    #[test]
    fn une_seule_application_est_au_premier_plan() {
        for ouverte in [false, true] {
            let jeu = Jeu {
                ouverte,
                ..Jeu::default()
            };
            let actives: Vec<usize> = (0..APPLICATIONS.len())
                .filter(|&rang| jeu.etat(rang) == Etat::Active)
                .collect();
            assert_eq!(actives, [jeu.au_premier_plan()]);
        }
    }

    #[test]
    fn la_souris_designe_l_icone_la_plus_proche() {
        let tailles = &Theme::defaut().tailles;
        let place = Place::de(tailles);
        let pas = tailles.icone + tailles.ecart;
        let milieu = place.haut + place.hauteur / 2.0;
        for rang in 0..APPLICATIONS.len() {
            let x = place.cote + tailles.ecart + rang as f32 * pas + tailles.icone / 2.0;
            assert_eq!(place.sous(tailles, x, milieu), Some(rang));
        }
        let droite = place.cote + place.largeur;
        assert_eq!(place.sous(tailles, place.cote, milieu), Some(0));
        assert_eq!(place.sous(tailles, droite - 0.1, milieu), Some(5));
        assert_eq!(place.sous(tailles, droite, milieu), None);
        assert_eq!(place.sous(tailles, droite / 2.0, place.haut - 0.1), None);
    }

    /// Fenêtres jamais montrées.
    #[test]
    fn chaque_mouvement_se_joue_avec_et_sans_animations() {
        let atelier = Atelier::creer(true).unwrap();
        let guetteur = Guetteur::creer(Rc::new(|| {})).unwrap();
        let changement = Arc::new(Evenement::anonyme().unwrap());
        let theme = Theme::defaut();
        let fenetre =
            || Fenetre::creer(&atelier, &HSTRING::from("essai"), false, &changement).unwrap();
        let plateau = Plateau {
            theme: &theme,
            icones: APPLICATIONS.iter().map(|_| None).collect(),
            barre: fenetre(),
            dock: fenetre(),
        };
        let mut veilleur = Veilleur::creer(Arc::clone(&changement)).unwrap();
        let lue = veilleur.lire().unwrap();
        let mut jeu = Jeu::default();
        for animations in [true, false] {
            let apparence = Apparence { animations, ..lue };
            let scene = plateau.monter(&atelier, apparence, &jeu).unwrap();
            let enfants = || plateau.dock.racine().Children().unwrap().Count().unwrap();
            let avant = enfants();
            let mut mouvement = Mouvement::Disparition;
            for _ in TOUS {
                let a_cacher = plateau
                    .enchainer(&atelier, Some(&scene), &mut jeu, &mut mouvement)
                    .unwrap();
                assert_eq!(a_cacher.is_some(), mouvement == Mouvement::Disparition);
            }
            drop(scene);
            // Refaire la scène ne laisse rien de l'ancienne.
            let scene = plateau.monter(&atelier, apparence, &jeu).unwrap();
            assert_eq!(enfants(), avant);
            drop(scene);
        }
        drop(plateau);
        drop(veilleur);
        atelier.fermer(&guetteur).unwrap();
    }
}
