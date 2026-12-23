//! Garde d'Abysse : rend la barre des tâches d'origine si Abysse meurt, ou sur le raccourci de secours.
//!
//! - `--surveiller <pid>` : lancé par Abysse, dure autant que lui.
//! - `--rendre` : retour à la main.
//! - `--etat` : lecture seule, pour `tools/essai-retour.ps1`.

use std::error::Error;
use std::os::windows::io::{AsHandle, BorrowedHandle, OwnedHandle};
use std::process::ExitCode;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use abysse_systeme::attente::{Evenement, Guetteur, RACCOURCI, Reveil, Verrou};
use abysse_systeme::contexte::Contexte;
use abysse_systeme::filet::{Filet, Retour, SansEtat};
use abysse_systeme::processus::ouvrir_pour_attendre;

/// Le temps qu'un garde précédent finisse son retour et lâche le raccourci.
const ATTENTE_ANCIEN_GARDE_MS: u32 = 5_000;

const USAGE: &str = "Usage : abysse-garde --rendre | --etat | --surveiller <pid>";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let issue = match arguments[..] {
        ["--rendre"] => a_la_main(),
        ["--etat"] => afficher_etat(),
        ["--surveiller", pid] => surveiller(pid),
        _ => Err(USAGE.into()),
    };
    match issue {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn ouvrir() -> Result<(Contexte, Rc<Filet>), Box<dyn Error>> {
    let contexte = Contexte::du_poste().ok_or("dossier de données introuvable")?;
    let filet = Rc::new(Filet::ouvrir(&contexte, "garde")?);
    Ok((contexte, filet))
}

fn a_la_main() -> Result<ExitCode, Box<dyn Error>> {
    let (_, filet) = ouvrir()?;
    // Un Abysse encore vivant doit cesser de masquer.
    filet.secours().signaler()?;
    let retour = filet.rendre(SansEtat::Montrer);
    println!("{retour}");
    Ok(code(&retour))
}

fn afficher_etat() -> Result<ExitCode, Box<dyn Error>> {
    let (_, filet) = ouvrir()?;
    println!("{}", filet.resume());
    Ok(ExitCode::SUCCESS)
}

fn code(retour: &Retour) -> ExitCode {
    match retour {
        Retour::Rien | Retour::Rendue => ExitCode::SUCCESS,
        Retour::BarreAbsente | Retour::NonConfirme(_) => ExitCode::FAILURE,
    }
}

fn surveiller(pid: &str) -> Result<ExitCode, Box<dyn Error>> {
    let numero: u32 = pid.parse()?;
    // Ouvert avant tout le reste : Windows peut redonner le numéro d'un processus terminé.
    let abysse = ouvrir_pour_attendre(numero).ok();
    let (contexte, filet) = ouvrir()?;
    let issue = veiller(&contexte, &filet, abysse, pid);
    if let Err(e) = &issue {
        filet.noter(&format!("arrêt du garde : {e}"));
        // Sans garde, la barre ne reste pas masquée. Abysse, s'il vit encore, voit cette mort et relance un garde.
        let mut echecs = 0;
        while let Some(ms) = filet.rendre(SansEtat::Laisser).nouvel_essai(&mut echecs) {
            thread::sleep(Duration::from_millis(ms.into()));
        }
    }
    issue
}

fn veiller(
    contexte: &Contexte,
    filet: &Rc<Filet>,
    abysse: Option<OwnedHandle>,
    pid: &str,
) -> Result<ExitCode, Box<dyn Error>> {
    // Déclaré avant le guetteur, donc lâché après lui : le garde suivant trouve le raccourci libre.
    let verrou = Verrou::creer(&contexte.nom_objet("garde"))?;
    let _prise = verrou
        .prendre(ATTENTE_ANCIEN_GARDE_MS)
        .ok_or("un autre garde est déjà en place")?;

    let a_la_fin = Rc::clone(filet);
    let guetteur = Guetteur::creer(Rc::new(move || {
        a_la_fin.arreter();
    }))?;
    guetteur
        .enregistrer_raccourci()
        .map_err(|e| format!("raccourci {RACCOURCI} indisponible : {e}"))?;
    if abysse.is_some() {
        Evenement::signaler_existant(&contexte.nom_objet(&format!("pret-{pid}")))?;
    }

    let mut abysse = abysse;
    let mut echecs = 0;
    let mut delai = None;
    loop {
        // Abysse vivant et masquage voulu : c'est lui qui s'occupe de la barre.
        if abysse.is_none() || filet.secours().est_signale() {
            delai = filet.rendre(SansEtat::Laisser).nouvel_essai(&mut echecs);
            if delai.is_none() && abysse.is_none() {
                return Ok(ExitCode::SUCCESS);
            }
        }
        let objets: Vec<BorrowedHandle<'_>> = abysse.iter().map(AsHandle::as_handle).collect();
        match guetteur.attendre(&objets, delai)? {
            Reveil::Objet(_) => {
                abysse = None;
            }
            Reveil::Raccourci => {
                // Signalé avant le retour : Abysse ne peut plus masquer derrière nous.
                filet.secours().signaler()?;
                filet.noter("raccourci de secours");
                filet.rendre(SansEtat::Montrer);
            }
            Reveil::BarreCreee => echecs = 0,
            // Le garde n'enregistre pas le raccourci de la démonstration.
            Reveil::Suite | Reveil::Delai => {}
        }
    }
}
