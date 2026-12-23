//! Tient la barre de Windows masquée, avec un garde vivant du début à la fin.

use std::error::Error;
use std::os::windows::io::AsHandle as _;
use std::process::Child;
use std::rc::Rc;
use std::time::{Duration, Instant};

use abysse_systeme::attente::{Evenement, Guetteur, Reveil, attendre_objets};
use abysse_systeme::contexte::Contexte;
use abysse_systeme::filet::{Filet, Retour, SansEtat};
use abysse_systeme::processus::lancer_detache;

/// Plus long que l'attente d'un garde qui finit (5 s, dans `abysse-garde`).
const GARDE_PRET_MS: u32 = 8_000;
const PAUSE_REMASQUAGE_MS: u32 = 3_000;
const ESSAIS_REMASQUAGE: u32 = 5;
const MORTS_DU_GARDE: usize = 3;
const FENETRE_DES_MORTS: Duration = Duration::from_secs(60);

/// Masque la barre jusqu'à « quitter », « secours », la fin de session ou la perte du garde, puis la rend.
pub fn tenir(
    contexte: &Contexte,
    filet: &Rc<Filet>,
    quitter: &Evenement,
) -> Result<(), Box<dyn Error>> {
    let a_la_fin = Rc::clone(filet);
    let guetteur = Guetteur::creer(Rc::new(move || {
        a_la_fin.rendre(SansEtat::Montrer);
    }))?;
    // Sans garde ni raccourci, pas de masquage.
    let garde = lancer_garde(contexte)?;
    filet.masquer().map_err(|e| {
        filet.noter(&format!("masquage refusé : {e}"));
        e.to_string()
    })?;
    println!("Barre masquée. Retour : abysse --quitter, ou le raccourci de secours.");

    let issue = veiller(contexte, filet, quitter, &guetteur, garde);
    if let Err(e) = &issue {
        filet.noter(&format!("fin du masquage : {e}"));
    }
    match filet.rendre(SansEtat::Montrer) {
        Retour::Rien | Retour::Rendue => issue,
        // Le fichier reste : le garde prend la suite dès la fin de ce processus.
        retour => Err(retour.to_string().into()),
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
                garde = lancer_garde(contexte)?;
            }
            Reveil::BarreCreee => {
                essais = 0;
                delai = remasquer(filet, &mut essais)?;
            }
            Reveil::Delai => delai = remasquer(filet, &mut essais)?,
            // Ce raccourci appartient au garde.
            Reveil::Raccourci => {}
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

/// Lance le garde et attend qu'il tienne le raccourci.
fn lancer_garde(contexte: &Contexte) -> Result<Child, Box<dyn Error>> {
    let pid = std::process::id().to_string();
    let pret = Evenement::creer(&contexte.nom_objet(&format!("pret-{pid}")))?;
    pret.effacer()?;
    let programme = std::env::current_exe()?.with_file_name("abysse-garde.exe");
    let mut garde = lancer_detache(&programme, &["--surveiller", &pid])
        .map_err(|e| format!("garde introuvable ({}) : {e}", programme.display()))?;
    match attendre_objets(&[pret.as_handle(), garde.as_handle()], GARDE_PRET_MS) {
        Some(0) => Ok(garde),
        Some(_) => Err("le garde s'est arrêté au démarrage : voir journal.txt".into()),
        None => {
            garde.kill()?;
            Err("le garde ne répond pas".into())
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
