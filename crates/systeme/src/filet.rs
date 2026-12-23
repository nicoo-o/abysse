//! Filet de sécurité : masquer la barre, et surtout la rendre.
//!
//! Règle : l'état d'origine est sur disque avant tout changement, et n'en part qu'après un retour relu et confirmé.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::io;
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

use crate::attente::{Evenement, Verrou};
use crate::barre::{Barre, BarreFenetres, MASQUAGE_AUTO, Vue};
use crate::contexte::Contexte;
use crate::etat::{self, EtatOrigine, Lecture};
use crate::{build_windows, journal};

/// Builds où `tools/essai-retour.ps1 -Vraie` a été passé, ou est en cours d'essai avec l'accord de l'auteur.
const BUILDS_ESSAYES: &[u32] = &[26_300];

const ESSAIS_RETOUR: u32 = 10;
const PAUSE_RETOUR: Duration = Duration::from_millis(100);
/// Au-delà, celui qui tient le verrou est sans doute figé : le retour passe outre.
const ATTENTE_VERROU_MS: u32 = 2_000;

const PAUSE_COURTE_MS: u32 = 3_000;
const PAUSE_LONGUE_MS: u32 = 15_000;
const ECHECS_RAPPROCHES: u32 = 5;

/// Raison de ne pas masquer. La barre est alors intacte, ou déjà rendue.
#[derive(Debug, PartialEq, Eq)]
pub enum Refus {
    BuildInconnu(Option<u32>),
    BarreAbsente,
    BarreFigee,
    AutreOutil,
    EtatDejaEnregistre,
    Occupe,
    /// Le retour a été demandé pendant le masquage.
    Interrompu,
    Disque(String),
    /// Windows n'a pas appliqué le masquage.
    SansEffet,
}

impl fmt::Display for Refus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BuildInconnu(Some(b)) => write!(f, "build {b} de Windows jamais essayé"),
            Self::BuildInconnu(None) => f.write_str("version de Windows illisible"),
            Self::BarreAbsente => f.write_str("barre des tâches introuvable, Explorer est arrêté"),
            Self::BarreFigee => f.write_str("Explorer ne répond pas"),
            Self::AutreOutil => f.write_str("un autre programme modifie déjà la barre des tâches"),
            Self::EtatDejaEnregistre => f.write_str("un état d'origine est déjà enregistré"),
            Self::Occupe => f.write_str("un autre processus d'Abysse modifie la barre"),
            Self::Interrompu => f.write_str("retour demandé pendant le masquage"),
            Self::Disque(e) => write!(f, "état d'origine impossible à enregistrer : {e}"),
            Self::SansEffet => f.write_str("Windows n'a pas appliqué le masquage"),
        }
    }
}

/// Issue d'une demande de retour.
#[derive(Debug, PartialEq, Eq)]
pub enum Retour {
    /// Rien n'était modifié.
    Rien,
    /// Retour relu et confirmé.
    Rendue,
    /// Explorer est arrêté : recommencer quand il recrée sa barre. Le fichier est gardé.
    BarreAbsente,
    /// Retour non confirmé, ou fichier impossible à effacer. Le fichier est gardé.
    NonConfirme(String),
}

impl fmt::Display for Retour {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rien => f.write_str("rien à rendre"),
            Self::Rendue => f.write_str("barre rendue"),
            Self::BarreAbsente => {
                f.write_str("Explorer est arrêté, retour remis à son redémarrage")
            }
            Self::NonConfirme(cause) => write!(f, "retour non confirmé : {cause}"),
        }
    }
}

impl Retour {
    /// Délai avant de demander de nouveau le retour, `None` quand il est terminé. Tient le compte des échecs de suite.
    ///
    /// Il n'y a pas de dernier essai : tant que la barre n'est pas rendue, quelqu'un doit rester pour la rendre.
    #[must_use]
    pub fn nouvel_essai(&self, echecs: &mut u32) -> Option<u32> {
        if matches!(self, Self::Rien | Self::Rendue) {
            *echecs = 0;
            return None;
        }
        *echecs = echecs.saturating_add(1);
        // Le retour d'Explorer s'annonce par un message ; le délai sert si ce message n'arrive pas.
        if *self == Self::BarreAbsente || *echecs > ECHECS_RAPPROCHES {
            return Some(PAUSE_LONGUE_MS);
        }
        Some(PAUSE_COURTE_MS)
    }
}

/// Quand rendre la barre si aucun état n'est enregistré.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SansEtat {
    /// Ne toucher à rien : la transparence éventuelle vient d'un autre programme.
    Laisser,
    /// La montrer quand même : l'utilisateur le demande, ou Abysse sait qu'il l'a masquée.
    Montrer,
}

/// Qui d'autre peut toucher à la barre pendant un retour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Acces {
    /// Le verrou est tenu, et ce fil n'est pas déjà au milieu d'un masquage.
    Seul,
    /// Un masquage est peut-être en cours et finira après ce retour : le fichier doit lui survivre.
    Partage,
}

fn rendre(barre: &dyn Barre, dossier: &Path, sans_etat: SansEtat, acces: Acces) -> Retour {
    let lecture = etat::lire(dossier);
    let origine = match &lecture {
        Ok(Lecture::Absent) if sans_etat == SansEtat::Laisser => return Retour::Rien,
        Ok(Lecture::Absent) if barre.vue() == Vue::Visible => return Retour::Rien,
        Ok(Lecture::Present(e)) => Some(e.etat),
        // Origine inconnue : le masquage automatique reste, la barre est utilisable.
        Ok(_) | Err(_) => None,
    };

    let mut confirme = false;
    let mut derniere = (Vue::Figee, None);
    for essai in 0..ESSAIS_RETOUR {
        if essai > 0 {
            sleep(PAUSE_RETOUR);
        }
        derniere = (barre.vue(), None);
        match derniere.0 {
            Vue::Absente => return Retour::BarreAbsente,
            Vue::Figee => continue,
            Vue::Visible => {}
            Vue::Masquee | Vue::Partielle => barre.montrer(),
        }
        if let Some(etat) = origine
            && barre.etat() != etat
        {
            barre.regler_etat(etat);
        }
        // L'état se lit avant la vue : sans Explorer il vaut 0, et seule la vue le révèle.
        let etat = barre.etat();
        derniere = (barre.vue(), Some(etat));
        if origine.is_none_or(|origine| etat == origine) && derniere.0 == Vue::Visible {
            confirme = true;
            break;
        }
    }
    if !confirme {
        // Valeurs déjà lues : interroger de nouveau un Explorer figé bloquerait.
        let (vue, etat) = derniere;
        return Retour::NonConfirme(format!("barre {vue:?}, état {etat:?}, origine {origine:?}"));
    }
    if acces == Acces::Partage && !matches!(lecture, Ok(Lecture::Absent)) {
        return Retour::NonConfirme("barre visible, un masquage est peut-être en cours".into());
    }

    let rangement = match lecture {
        Ok(Lecture::Absent) => Ok(()),
        Ok(Lecture::Present(_)) => etat::effacer(dossier),
        Ok(Lecture::Illisible) => etat::ecarter(dossier),
        Err(e) => Err(e),
    };
    match rangement {
        Ok(()) => Retour::Rendue,
        Err(e) => Retour::NonConfirme(format!("barre visible, fichier d'état bloqué : {e}")),
    }
}

/// Cache la barre. `permis` devient faux dès qu'un retour est demandé : il est relu à chaque pas, et après coup.
fn cacher(barre: &dyn Barre, dossier: &Path, permis: &dyn Fn() -> bool) -> Result<(), Refus> {
    let permis = || permis() && etat::existe(dossier);
    // Une barre absente ou figée ne se questionne pas : la réponse serait fausse, ou n'arriverait pas.
    let repond = !injoignable(barre.vue());
    if repond && permis() {
        let etat = barre.etat();
        if etat & MASQUAGE_AUTO == 0 && permis() {
            barre.regler_etat(etat | MASQUAGE_AUTO);
        }
        // Jamais sans le masquage automatique : l'espace de la barre resterait réservé, et vide.
        if permis() {
            barre.cacher();
        }
    }
    let refus = match (permis(), barre.vue()) {
        (false, _) => Refus::Interrompu,
        (true, Vue::Absente) => Refus::BarreAbsente,
        (true, Vue::Masquee) if repond => return Ok(()),
        (true, vue) if !repond || vue == Vue::Figee => Refus::BarreFigee,
        (true, _) => Refus::SansEffet,
    };
    rendre(barre, dossier, SansEtat::Montrer, Acces::Seul);
    Err(refus)
}

fn injoignable(vue: Vue) -> bool {
    matches!(vue, Vue::Absente | Vue::Figee)
}

/// Masque de nouveau une barre recréée. Explorer démarre encore : tant qu'il ne répond pas, rien n'est touché et le
/// fichier d'état reste, ce qui permet un nouvel essai.
fn remasquer(barre: &dyn Barre, dossier: &Path, permis: &dyn Fn() -> bool) -> Result<(), Refus> {
    match barre.vue() {
        Vue::Absente => Err(Refus::BarreAbsente),
        Vue::Figee => Err(Refus::BarreFigee),
        _ => cacher(barre, dossier, permis),
    }
}

fn masquer(
    barre: &dyn Barre,
    dossier: &Path,
    build: Option<u32>,
    permis: &dyn Fn() -> bool,
) -> Result<(), Refus> {
    let build = build
        .filter(|b| BUILDS_ESSAYES.contains(b))
        .ok_or(Refus::BuildInconnu(build))?;
    let intacte = || match barre.vue() {
        Vue::Visible => Ok(()),
        Vue::Absente => Err(Refus::BarreAbsente),
        Vue::Figee => Err(Refus::BarreFigee),
        Vue::Masquee | Vue::Partielle => Err(Refus::AutreOutil),
    };
    // Avant l'état : un Explorer figé ne répondrait pas. Après : s'il est mort entre-temps, l'état lu est faux.
    intacte()?;
    let origine = barre.etat();
    intacte()?;
    etat::enregistrer(dossier, &EtatOrigine::nouveau(build, origine)).map_err(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            Refus::EtatDejaEnregistre
        } else {
            Refus::Disque(e.to_string())
        }
    })?;
    cacher(barre, dossier, permis)
}

/// Filet partagé par Abysse et son garde : même barre, même fichier, même verrou.
pub struct Filet {
    contexte: Contexte,
    qui: &'static str,
    barre: BarreFenetres,
    verrou: Verrou,
    secours: Evenement,
    /// Vrai pendant qu'une action de ce fil touche à la barre. Windows peut livrer la fin de session au milieu, et le
    /// verrou, qui appartient au fil, ne l'arrêterait pas.
    en_cours: Cell<bool>,
    /// Ce processus ne masque plus.
    arrete: Cell<bool>,
    dernier_echec: RefCell<String>,
}

impl Filet {
    /// # Errors
    /// Windows refuse de créer les objets partagés.
    pub fn ouvrir(contexte: &Contexte, qui: &'static str) -> windows::core::Result<Self> {
        Ok(Self {
            contexte: contexte.clone(),
            qui,
            barre: BarreFenetres::du_poste(contexte),
            verrou: Verrou::creer(&contexte.nom_objet("barre"))?,
            secours: Evenement::creer(&contexte.nom_objet("secours"))?,
            en_cours: Cell::new(false),
            arrete: Cell::new(false),
            dernier_echec: RefCell::default(),
        })
    }

    /// Événement signalé quand l'utilisateur demande le retour par le raccourci.
    #[must_use]
    pub const fn secours(&self) -> &Evenement {
        &self.secours
    }

    #[must_use]
    pub fn etat_enregistre(&self) -> bool {
        etat::existe(self.contexte.dossier())
    }

    pub fn noter(&self, texte: &str) {
        journal::noter(&self.contexte, self.qui, texte);
    }

    /// Enregistre l'état d'origine puis masque la barre.
    ///
    /// # Errors
    /// La raison du refus ; la barre est alors intacte ou rendue.
    pub fn masquer(&self) -> Result<(), Refus> {
        self.sous_verrou(|| {
            masquer(
                &self.barre,
                self.contexte.dossier(),
                build_windows(),
                &|| self.permis(),
            )
        })
    }

    /// Masque de nouveau une barre recréée par Explorer, sans toucher à l'état enregistré.
    ///
    /// # Errors
    /// La raison du refus. La barre est alors rendue, sauf si Explorer ne répond pas encore : l'état reste enregistré.
    pub fn remasquer(&self) -> Result<(), Refus> {
        self.sous_verrou(|| remasquer(&self.barre, self.contexte.dossier(), &|| self.permis()))
    }

    fn permis(&self) -> bool {
        !self.arrete.get() && !self.secours.est_signale()
    }

    fn sous_verrou(&self, action: impl FnOnce() -> Result<(), Refus>) -> Result<(), Refus> {
        let issue = match self.verrou.prendre(ATTENTE_VERROU_MS) {
            Some(_prise) => {
                let avant = self.en_cours.replace(true);
                let issue = action();
                self.en_cours.set(avant);
                issue
            }
            None => Err(Refus::Occupe),
        };
        match &issue {
            Ok(()) => self.noter("barre masquée"),
            Err(refus) => self.noter(&format!("masquage refusé : {refus}")),
        }
        issue
    }

    /// Rend la barre d'origine. Passe outre un verrou tenu trop longtemps, mais n'efface alors pas l'état : le retour
    /// reste à confirmer.
    pub fn rendre(&self, sans_etat: SansEtat) -> Retour {
        let prise = self.verrou.prendre(ATTENTE_VERROU_MS);
        let avant = self.en_cours.replace(true);
        let acces = if prise.is_some() && !avant {
            Acces::Seul
        } else {
            Acces::Partage
        };
        let retour = rendre(&self.barre, self.contexte.dossier(), sans_etat, acces);
        self.en_cours.set(avant);
        match &retour {
            Retour::Rien => {}
            Retour::Rendue => {
                self.dernier_echec.take();
                self.noter(&retour.to_string());
            }
            // Les essais se répètent sans limite : la même cause ne s'écrit qu'une fois de suite.
            Retour::BarreAbsente | Retour::NonConfirme(_) => {
                let texte = retour.to_string();
                if self.dernier_echec.replace(texte.clone()) != texte {
                    self.noter(&texte);
                }
            }
        }
        retour
    }

    /// Rend la barre, et ne la masque plus tant que ce processus vit. Pour la fin de session.
    pub fn arreter(&self) -> Retour {
        self.arrete.set(true);
        self.rendre(SansEtat::Laisser)
    }

    /// État lisible par `tools/essai-retour.ps1`. Lecture seule.
    #[must_use]
    pub fn resume(&self) -> String {
        let vue = self.barre.vue();
        // Un Explorer figé ne répondrait pas.
        let etat = if vue == Vue::Figee {
            "inconnu".to_owned()
        } else {
            self.barre.etat().to_string()
        };
        format!(
            "vue={vue:?} etat={etat} fichier={}",
            if self.etat_enregistre() { "oui" } else { "non" }
        )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::essai::Dossier;

    const BUILD: Option<u32> = Some(BUILDS_ESSAYES[0]);

    /// Barre en mémoire, avec les pannes que la vraie peut avoir.
    struct Memoire {
        vue: Cell<Vue>,
        etat: Cell<u32>,
        ignore_etat: Cell<bool>,
        ignore_styles: Cell<bool>,
        /// Appels qui bloqueraient si Explorer était figé.
        questions: Cell<u32>,
    }

    impl Memoire {
        fn nouvelle(etat: u32) -> Self {
            Self {
                vue: Cell::new(Vue::Visible),
                etat: Cell::new(etat),
                ignore_etat: Cell::new(false),
                ignore_styles: Cell::new(false),
                questions: Cell::new(0),
            }
        }
    }

    impl Barre for Memoire {
        fn vue(&self) -> Vue {
            self.vue.get()
        }
        fn etat(&self) -> u32 {
            self.questions.set(self.questions.get() + 1);
            self.etat.get()
        }
        fn regler_etat(&self, etat: u32) {
            self.questions.set(self.questions.get() + 1);
            if !self.ignore_etat.get() {
                self.etat.set(etat);
            }
        }
        fn cacher(&self) {
            if self.repond() && !self.ignore_styles.get() {
                self.vue.set(Vue::Masquee);
            }
        }
        fn montrer(&self) {
            if self.repond() && !self.ignore_styles.get() {
                self.vue.set(Vue::Visible);
            }
        }
    }

    impl Memoire {
        /// Comme la vraie barre, qui passe une fenêtre absente ou figée.
        fn repond(&self) -> bool {
            !matches!(self.vue.get(), Vue::Absente | Vue::Figee)
        }
    }

    fn toujours() -> bool {
        true
    }

    #[test]
    fn masquer_puis_rendre_redonne_les_deux_origines() {
        for origine in [0, 1] {
            let d = Dossier::nouveau();
            let barre = Memoire::nouvelle(origine);
            masquer(&barre, d.chemin(), BUILD, &toujours).unwrap();
            assert_eq!((barre.vue(), barre.etat()), (Vue::Masquee, 1));
            assert!(etat::existe(d.chemin()));
            assert_eq!(
                rendre(&barre, d.chemin(), SansEtat::Laisser, Acces::Seul),
                Retour::Rendue
            );
            assert_eq!((barre.vue(), barre.etat()), (Vue::Visible, origine));
            assert!(!etat::existe(d.chemin()));
            assert_eq!(
                rendre(&barre, d.chemin(), SansEtat::Laisser, Acces::Seul),
                Retour::Rien
            );
        }
    }

    #[test]
    fn une_barre_deja_modifiee_ou_hors_d_etat_n_est_pas_masquee() {
        for (vue, refus) in [
            (Vue::Masquee, Refus::AutreOutil),
            (Vue::Partielle, Refus::AutreOutil),
            (Vue::Absente, Refus::BarreAbsente),
            (Vue::Figee, Refus::BarreFigee),
        ] {
            let d = Dossier::nouveau();
            let barre = Memoire::nouvelle(0);
            barre.vue.set(vue);
            assert_eq!(masquer(&barre, d.chemin(), BUILD, &toujours), Err(refus));
            assert_eq!((barre.vue(), barre.etat()), (vue, 0));
            assert!(!etat::existe(d.chemin()));
        }
    }

    #[test]
    fn un_build_inconnu_est_refuse() {
        let d = Dossier::nouveau();
        let barre = Memoire::nouvelle(0);
        for build in [None, Some(1)] {
            assert_eq!(
                masquer(&barre, d.chemin(), build, &toujours),
                Err(Refus::BuildInconnu(build))
            );
        }
        assert_eq!((barre.vue(), barre.etat()), (Vue::Visible, 0));
    }

    #[test]
    fn un_etat_deja_enregistre_bloque_le_masquage() {
        let d = Dossier::nouveau();
        let barre = Memoire::nouvelle(1);
        etat::enregistrer(d.chemin(), &EtatOrigine::nouveau(1, 0)).unwrap();
        assert_eq!(
            masquer(&barre, d.chemin(), BUILD, &toujours),
            Err(Refus::EtatDejaEnregistre)
        );
        assert_eq!(barre.vue(), Vue::Visible);
        assert_eq!(
            etat::lire(d.chemin()).unwrap(),
            Lecture::Present(EtatOrigine::nouveau(1, 0))
        );
    }

    #[test]
    fn un_retour_non_confirme_garde_le_fichier() {
        for panne in ["etat", "styles"] {
            let d = Dossier::nouveau();
            let barre = Memoire::nouvelle(0);
            masquer(&barre, d.chemin(), BUILD, &toujours).unwrap();
            barre.ignore_etat.set(panne == "etat");
            barre.ignore_styles.set(panne == "styles");
            assert!(matches!(
                rendre(&barre, d.chemin(), SansEtat::Laisser, Acces::Seul),
                Retour::NonConfirme(_)
            ));
            assert!(etat::existe(d.chemin()), "{panne}");
        }
    }

    #[test]
    fn explorer_absent_garde_le_fichier() {
        let d = Dossier::nouveau();
        let barre = Memoire::nouvelle(0);
        masquer(&barre, d.chemin(), BUILD, &toujours).unwrap();
        barre.vue.set(Vue::Absente);
        barre.etat.set(0);
        assert_eq!(
            rendre(&barre, d.chemin(), SansEtat::Laisser, Acces::Seul),
            Retour::BarreAbsente
        );
        assert!(etat::existe(d.chemin()));
    }

    #[test]
    fn un_fichier_illisible_montre_la_barre_et_garde_le_masquage_auto() {
        let d = Dossier::nouveau();
        let barre = Memoire::nouvelle(0);
        masquer(&barre, d.chemin(), BUILD, &toujours).unwrap();
        std::fs::write(d.chemin().join("etat-origine.json"), "abîmé").unwrap();
        assert_eq!(
            rendre(&barre, d.chemin(), SansEtat::Laisser, Acces::Seul),
            Retour::Rendue
        );
        assert_eq!((barre.vue(), barre.etat()), (Vue::Visible, 1));
        assert!(!etat::existe(d.chemin()));
        assert!(d.chemin().join("etat-origine.json.illisible").exists());
    }

    #[test]
    fn sans_etat_la_barre_d_un_autre_outil_est_laissee_sauf_demande() {
        let d = Dossier::nouveau();
        let barre = Memoire::nouvelle(0);
        barre.vue.set(Vue::Masquee);
        assert_eq!(
            rendre(&barre, d.chemin(), SansEtat::Laisser, Acces::Seul),
            Retour::Rien
        );
        assert_eq!(barre.vue(), Vue::Masquee);
        assert_eq!(
            rendre(&barre, d.chemin(), SansEtat::Montrer, Acces::Seul),
            Retour::Rendue
        );
        assert_eq!(barre.vue(), Vue::Visible);
    }

    #[test]
    fn un_retour_demande_pendant_le_masquage_l_emporte() {
        // `refus_a` : rang de la lecture de `permis` à partir duquel le retour est demandé.
        for refus_a in 0..4 {
            let d = Dossier::nouveau();
            let barre = Memoire::nouvelle(0);
            let lectures = Cell::new(0);
            let permis = || {
                lectures.set(lectures.get() + 1);
                lectures.get() <= refus_a
            };
            assert_eq!(
                masquer(&barre, d.chemin(), BUILD, &permis),
                Err(Refus::Interrompu)
            );
            assert_eq!((barre.vue(), barre.etat()), (Vue::Visible, 0));
            assert!(!etat::existe(d.chemin()));
        }
    }

    #[test]
    fn un_masquage_sans_effet_est_defait() {
        let d = Dossier::nouveau();
        let barre = Memoire::nouvelle(0);
        barre.ignore_styles.set(true);
        assert_eq!(
            masquer(&barre, d.chemin(), BUILD, &toujours),
            Err(Refus::SansEffet)
        );
        assert_eq!((barre.vue(), barre.etat()), (Vue::Visible, 0));
        assert!(!etat::existe(d.chemin()));
    }

    #[test]
    fn une_barre_recreee_est_masquee_de_nouveau_seulement_si_l_etat_existe() {
        let d = Dossier::nouveau();
        let barre = Memoire::nouvelle(0);
        masquer(&barre, d.chemin(), BUILD, &toujours).unwrap();
        barre.vue.set(Vue::Visible);
        cacher(&barre, d.chemin(), &toujours).unwrap();
        assert_eq!(barre.vue(), Vue::Masquee);
        etat::effacer(d.chemin()).unwrap();
        assert_eq!(
            cacher(&barre, d.chemin(), &toujours),
            Err(Refus::Interrompu)
        );
        assert_eq!(barre.vue(), Vue::Visible);
    }

    #[test]
    fn un_retour_sans_exclusivite_montre_la_barre_mais_garde_le_fichier() {
        let d = Dossier::nouveau();
        let barre = Memoire::nouvelle(0);
        masquer(&barre, d.chemin(), BUILD, &toujours).unwrap();
        assert!(matches!(
            rendre(&barre, d.chemin(), SansEtat::Laisser, Acces::Partage),
            Retour::NonConfirme(_)
        ));
        assert_eq!((barre.vue(), barre.etat()), (Vue::Visible, 0));
        assert!(etat::existe(d.chemin()));
        // Le masquage interrompu finit après ce retour : l'état d'origine sert encore.
        barre.regler_etat(1);
        barre.cacher();
        assert_eq!(
            rendre(&barre, d.chemin(), SansEtat::Laisser, Acces::Seul),
            Retour::Rendue
        );
        assert_eq!((barre.vue(), barre.etat()), (Vue::Visible, 0));
        assert!(!etat::existe(d.chemin()));
    }

    #[test]
    fn un_explorer_fige_n_est_jamais_interroge() {
        let d = Dossier::nouveau();
        let barre = Memoire::nouvelle(0);
        masquer(&barre, d.chemin(), BUILD, &toujours).unwrap();
        barre.vue.set(Vue::Figee);
        barre.questions.set(0);
        assert!(matches!(
            rendre(&barre, d.chemin(), SansEtat::Laisser, Acces::Seul),
            Retour::NonConfirme(_)
        ));
        assert_eq!(
            cacher(&barre, d.chemin(), &toujours),
            Err(Refus::BarreFigee)
        );
        let neuf = Dossier::nouveau();
        assert_eq!(
            masquer(&barre, neuf.chemin(), BUILD, &toujours),
            Err(Refus::BarreFigee)
        );
        assert_eq!(barre.questions.get(), 0);
        assert!(etat::existe(d.chemin()));
    }

    #[test]
    fn une_barre_recreee_attend_qu_explorer_reponde() {
        let d = Dossier::nouveau();
        let barre = Memoire::nouvelle(0);
        masquer(&barre, d.chemin(), BUILD, &toujours).unwrap();
        // Explorer recrée sa barre, visible, sans répondre encore.
        for (vue, refus) in [
            (Vue::Absente, Refus::BarreAbsente),
            (Vue::Figee, Refus::BarreFigee),
        ] {
            barre.vue.set(vue);
            assert_eq!(remasquer(&barre, d.chemin(), &toujours), Err(refus));
            assert!(etat::existe(d.chemin()));
        }
        barre.vue.set(Vue::Visible);
        barre.etat.set(0);
        assert_eq!(remasquer(&barre, d.chemin(), &toujours), Ok(()));
        assert_eq!((barre.vue(), barre.etat()), (Vue::Masquee, 1));
    }

    #[test]
    fn un_retour_en_echec_se_redemande_sans_fin() {
        let echec = Retour::NonConfirme(String::new());
        let mut echecs = 0;
        for _ in 0..ECHECS_RAPPROCHES {
            assert_eq!(echec.nouvel_essai(&mut echecs), Some(PAUSE_COURTE_MS));
        }
        for _ in 0..100 {
            assert_eq!(echec.nouvel_essai(&mut echecs), Some(PAUSE_LONGUE_MS));
        }
        for fini in [Retour::Rien, Retour::Rendue] {
            assert_eq!(fini.nouvel_essai(&mut echecs), None);
            assert_eq!(echecs, 0);
        }
        assert_eq!(
            Retour::BarreAbsente.nouvel_essai(&mut echecs),
            Some(PAUSE_LONGUE_MS)
        );
    }
}
