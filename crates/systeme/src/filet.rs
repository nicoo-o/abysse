//! Filet de sécurité : masquer la barre, et surtout la rendre.
//!
//! Règle : l'état d'origine est sur disque avant tout changement, et n'en part qu'après un retour relu et confirmé.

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

/// Quand rendre la barre si aucun état n'est enregistré.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SansEtat {
    /// Ne toucher à rien : la transparence éventuelle vient d'un autre programme.
    Laisser,
    /// La montrer quand même : l'utilisateur le demande, ou Abysse sait qu'il l'a masquée.
    Montrer,
}

fn rendre(barre: &dyn Barre, dossier: &Path, sans_etat: SansEtat) -> Retour {
    let lecture = etat::lire(dossier);
    let origine = match &lecture {
        Ok(Lecture::Absent) if sans_etat == SansEtat::Laisser => return Retour::Rien,
        Ok(Lecture::Absent) if barre.vue() == Vue::Visible => return Retour::Rien,
        Ok(Lecture::Present(e)) => Some(e.etat),
        // Origine inconnue : le masquage automatique reste, la barre est utilisable.
        Ok(_) | Err(_) => None,
    };

    let mut confirme = false;
    for essai in 0..ESSAIS_RETOUR {
        if essai > 0 {
            sleep(PAUSE_RETOUR);
        }
        match barre.vue() {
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
        let etat_rendu = origine.is_none_or(|etat| barre.etat() == etat);
        if etat_rendu && barre.vue() == Vue::Visible {
            confirme = true;
            break;
        }
    }
    if !confirme {
        return Retour::NonConfirme(format!(
            "barre {:?}, état {}, origine {origine:?}",
            barre.vue(),
            barre.etat()
        ));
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
    if permis() {
        let etat = barre.etat();
        if etat & MASQUAGE_AUTO == 0 {
            barre.regler_etat(etat | MASQUAGE_AUTO);
        }
    }
    if permis() {
        barre.cacher();
    }
    let refus = match (permis(), barre.vue()) {
        (true, Vue::Masquee) => return Ok(()),
        (false, _) => Refus::Interrompu,
        (true, Vue::Absente) => Refus::BarreAbsente,
        (true, Vue::Figee) => Refus::BarreFigee,
        (true, _) => Refus::SansEffet,
    };
    rendre(barre, dossier, SansEtat::Montrer);
    Err(refus)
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
    let origine = barre.etat();
    // Lue après l'état : si Explorer meurt entre les deux, l'état faux n'est pas enregistré.
    match barre.vue() {
        Vue::Visible => {}
        Vue::Absente => return Err(Refus::BarreAbsente),
        Vue::Figee => return Err(Refus::BarreFigee),
        Vue::Masquee | Vue::Partielle => return Err(Refus::AutreOutil),
    }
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
                &|| !self.secours.est_signale(),
            )
        })
    }

    /// Masque de nouveau une barre recréée par Explorer, sans toucher à l'état enregistré.
    ///
    /// # Errors
    /// La raison du refus ; la barre est alors rendue.
    pub fn remasquer(&self) -> Result<(), Refus> {
        self.sous_verrou(|| {
            cacher(&self.barre, self.contexte.dossier(), &|| {
                !self.secours.est_signale()
            })
        })
    }

    fn sous_verrou(&self, action: impl FnOnce() -> Result<(), Refus>) -> Result<(), Refus> {
        let issue = match self.verrou.prendre(ATTENTE_VERROU_MS) {
            Some(_prise) => action(),
            None => Err(Refus::Occupe),
        };
        match &issue {
            Ok(()) => self.noter("barre masquée"),
            Err(refus) => self.noter(&format!("masquage refusé : {refus}")),
        }
        issue
    }

    /// Rend la barre d'origine. Passe outre un verrou tenu trop longtemps.
    pub fn rendre(&self, sans_etat: SansEtat) -> Retour {
        let prise = self.verrou.prendre(ATTENTE_VERROU_MS);
        if prise.is_none() {
            self.noter("verrou occupé, retour forcé");
        }
        let retour = rendre(&self.barre, self.contexte.dossier(), sans_etat);
        if retour != Retour::Rien {
            self.noter(&retour.to_string());
        }
        retour
    }

    /// État lisible par `tools/essai-retour.ps1`. Lecture seule.
    #[must_use]
    pub fn resume(&self) -> String {
        format!(
            "vue={:?} etat={} fichier={}",
            self.barre.vue(),
            self.barre.etat(),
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
    }

    impl Memoire {
        fn nouvelle(etat: u32) -> Self {
            Self {
                vue: Cell::new(Vue::Visible),
                etat: Cell::new(etat),
                ignore_etat: Cell::new(false),
                ignore_styles: Cell::new(false),
            }
        }
    }

    impl Barre for Memoire {
        fn vue(&self) -> Vue {
            self.vue.get()
        }
        fn etat(&self) -> u32 {
            self.etat.get()
        }
        fn regler_etat(&self, etat: u32) {
            if !self.ignore_etat.get() {
                self.etat.set(etat);
            }
        }
        fn cacher(&self) {
            if !self.ignore_styles.get() {
                self.vue.set(Vue::Masquee);
            }
        }
        fn montrer(&self) {
            if !self.ignore_styles.get() {
                self.vue.set(Vue::Visible);
            }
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
                rendre(&barre, d.chemin(), SansEtat::Laisser),
                Retour::Rendue
            );
            assert_eq!((barre.vue(), barre.etat()), (Vue::Visible, origine));
            assert!(!etat::existe(d.chemin()));
            assert_eq!(rendre(&barre, d.chemin(), SansEtat::Laisser), Retour::Rien);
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
                rendre(&barre, d.chemin(), SansEtat::Laisser),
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
            rendre(&barre, d.chemin(), SansEtat::Laisser),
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
            rendre(&barre, d.chemin(), SansEtat::Laisser),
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
        assert_eq!(rendre(&barre, d.chemin(), SansEtat::Laisser), Retour::Rien);
        assert_eq!(barre.vue(), Vue::Masquee);
        assert_eq!(
            rendre(&barre, d.chemin(), SansEtat::Montrer),
            Retour::Rendue
        );
        assert_eq!(barre.vue(), Vue::Visible);
    }

    #[test]
    fn un_retour_demande_pendant_le_masquage_l_emporte() {
        // `refus_a` : rang de la lecture de `permis` à partir duquel le retour est demandé.
        for refus_a in 0..3 {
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
}
