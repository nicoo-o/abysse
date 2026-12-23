//! Tient la barre de Windows masquée, avec un garde vivant du début à la fin.

use std::error::Error;
use std::os::windows::io::AsHandle as _;
use std::process::Child;
use std::time::{Duration, Instant};

use abysse_systeme::attente::{Evenement, Guetteur, Reveil};
use abysse_systeme::contexte::Contexte;
use abysse_systeme::filet::{Filet, Retour, SansEtat};
use abysse_systeme::processus::lancer_detache;

/// Plus long que l'attente d'un garde qui finit (5 s, dans `abysse-garde`).
const GARDE_PRET: Duration = Duration::from_secs(8);
const PAUSE_REMASQUAGE_MS: u32 = 3_000;
const ESSAIS_REMASQUAGE: u32 = 5;
const MORTS_DU_GARDE: usize = 3;
const FENETRE_DES_MORTS: Duration = Duration::from_secs(60);

/// Masque la barre jusqu'à « quitter », « secours », la fin de session ou la perte du garde, puis la rend.
pub fn tenir(
    contexte: &Contexte,
    filet: &Filet,
    quitter: &Evenement,
    guetteur: &Guetteur,
) -> Result<(), Box<dyn Error>> {
    // Sans garde ni raccourci, pas de masquage.
    let Some(garde) = lancer_garde(contexte, filet, quitter, guetteur)? else {
        return Ok(());
    };
    if let Err(refus) = filet.masquer() {
        // Le retour fait par le refus a pu échouer. Sans fichier d'état, rien n'est à rendre.
        rendre_jusqu_au_bout(filet, guetteur, SansEtat::Laisser)?;
        return Err(refus.to_string().into());
    }
    println!("Barre masquée. Retour : abysse --quitter, ou le raccourci de secours.");

    let issue = veiller(contexte, filet, quitter, guetteur, garde.processus);
    if let Err(e) = &issue {
        filet.noter(&format!("fin du masquage : {e}"));
    }
    rendre_jusqu_au_bout(filet, guetteur, SansEtat::Montrer)?;
    issue
}

/// Rend la barre, et recommence tant que ce n'est pas confirmé : le garde peut être mort, ou n'avoir jamais existé.
pub fn rendre_jusqu_au_bout(
    filet: &Filet,
    guetteur: &Guetteur,
    sans_etat: SansEtat,
) -> Result<Retour, Box<dyn Error>> {
    let mut echecs = 0;
    loop {
        let retour = filet.rendre(sans_etat);
        let Some(delai) = retour.nouvel_essai(&mut echecs) else {
            return Ok(retour);
        };
        if echecs == 1 {
            eprintln!("{retour}. Nouveaux essais en cours : laisser Abysse ouvert.");
        }
        // Une barre recréée avance l'essai suivant.
        guetteur.attendre(&[], Some(delai))?;
    }
}

fn veiller(
    contexte: &Contexte,
    filet: &Filet,
    quitter: &Evenement,
    guetteur: &Guetteur,
    mut garde: Child,
) -> Result<(), Box<dyn Error>> {
    let mut morts = Morts::default();
    let mut essais = 0;
    let mut delai = None;
    loop {
        let objets = [
            filet.secours().as_handle(),
            quitter.as_handle(),
            garde.as_handle(),
        ];
        match guetteur.attendre(&objets, delai)? {
            Reveil::Objet(0 | 1) => return Ok(()),
            Reveil::Objet(_) => {
                if !filet.etat_enregistre() {
                    return Err("le garde s'est arrêté après avoir rendu la barre".into());
                }
                if morts.compter(Instant::now()) {
                    return Err("le garde s'arrête sans cesse".into());
                }
                filet.noter("garde arrêté, relancé");
                let Some(nouveau) = lancer_garde(contexte, filet, quitter, guetteur)? else {
                    return Ok(());
                };
                garde = nouveau.processus;
                if nouveau.barre_creee {
                    essais = 0;
                    delai = Some(0);
                }
            }
            Reveil::BarreCreee => {
                essais = 0;
                delai = remasquer(filet, &mut essais)?;
            }
            Reveil::Delai => delai = remasquer(filet, &mut essais)?,
            // Le raccourci de secours appartient au garde, l'autre à la démonstration.
            Reveil::Raccourci | Reveil::Suite => {}
        }
    }
}

/// Remasque la barre recréée par Explorer, qui peut encore être en plein démarrage. Rend le délai avant un nouvel essai.
fn remasquer(filet: &Filet, essais: &mut u32) -> Result<Option<u32>, Box<dyn Error>> {
    let Err(refus) = filet.remasquer() else {
        return Ok(None);
    };
    // « secours » vient d'être signalé : la boucle le voit au tour suivant.
    if filet.secours().est_signale() {
        return Ok(None);
    }
    *essais += 1;
    // Sans fichier d'état, l'échec a déjà rendu la barre : rien n'autorise un nouvel essai.
    if *essais > ESSAIS_REMASQUAGE || !filet.etat_enregistre() {
        return Err(refus.to_string().into());
    }
    Ok(Some(PAUSE_REMASQUAGE_MS))
}

struct Garde {
    processus: Child,
    /// Explorer a recréé sa barre pendant le lancement : elle est à masquer de nouveau.
    barre_creee: bool,
}

/// Lance le garde et attend qu'il tienne le raccourci, sans bloquer les messages. `None` si l'arrêt est demandé avant.
fn lancer_garde(
    contexte: &Contexte,
    filet: &Filet,
    quitter: &Evenement,
    guetteur: &Guetteur,
) -> Result<Option<Garde>, Box<dyn Error>> {
    let pid = std::process::id().to_string();
    let pret = Evenement::creer(&contexte.nom_objet(&format!("pret-{pid}")))?;
    pret.effacer()?;
    let programme = std::env::current_exe()?.with_file_name("abysse-garde.exe");
    let mut processus = lancer_detache(&programme, &["--surveiller", &pid])
        .map_err(|e| format!("garde introuvable ({}) : {e}", programme.display()))?;
    let depart = Instant::now();
    let mut barre_creee = false;
    loop {
        let objets = [
            pret.as_handle(),
            filet.secours().as_handle(),
            quitter.as_handle(),
            processus.as_handle(),
        ];
        let restant = GARDE_PRET.saturating_sub(depart.elapsed()).as_millis() as u32;
        match guetteur.attendre(&objets, Some(restant))? {
            Reveil::Objet(0) => {
                return Ok(Some(Garde {
                    processus,
                    barre_creee,
                }));
            }
            Reveil::Objet(1 | 2) => return Ok(None),
            Reveil::Objet(_) => {
                return Err("le garde s'est arrêté au démarrage : voir journal.txt".into());
            }
            Reveil::BarreCreee => barre_creee = true,
            Reveil::Raccourci | Reveil::Suite => {}
            Reveil::Delai => {
                processus.kill()?;
                return Err("le garde ne répond pas".into());
            }
        }
    }
}

/// Morts récentes du garde.
#[derive(Default)]
struct Morts(Vec<Instant>);

impl Morts {
    /// Ajoute une mort. Vrai quand elles sont trop rapprochées pour continuer.
    fn compter(&mut self, maintenant: Instant) -> bool {
        self.0
            .retain(|&mort| maintenant.duration_since(mort) < FENETRE_DES_MORTS);
        self.0.push(maintenant);
        self.0.len() >= MORTS_DU_GARDE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trois_morts_en_une_minute_arretent_le_masquage() {
        let debut = Instant::now();
        let a = |secondes| debut + Duration::from_secs(secondes);
        let mut morts = Morts::default();
        assert!(!morts.compter(a(0)));
        assert!(!morts.compter(a(50)));
        // La première a plus d'une minute : elle ne compte plus.
        assert!(!morts.compter(a(70)));
        assert!(morts.compter(a(80)));
    }
}
