//! Essai en lecture seule : les applications ouvertes, regroupées, puis leurs changements pendant N secondes.
//!
//! `cargo run -p abysse-systeme --example identite_fenetres -- 30`. Affiche l'identité ou le nom de l'exécutable,
//! jamais le titre d'une fenêtre ni un chemin complet.

use std::error::Error;
use std::os::windows::io::AsHandle as _;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use abysse_systeme::attente::{Guetteur, Reveil};
use abysse_systeme::fenetres::{Application, Identite, Suivi};

fn decrire(application: &Application) -> String {
    let nom = match &application.identite {
        Identite::Aumid(aumid) => format!("AUMID {aumid}"),
        Identite::Executable(chemin) => {
            let nom = Path::new(chemin).file_name().unwrap_or_default();
            format!("exécutable {}", nom.to_string_lossy())
        }
        Identite::Inconnue(pid) => format!("processus {pid} illisible"),
    };
    format!("{nom} | {} fenêtre(s)", application.fenetres.len())
}

fn afficher(suivi: &Suivi) -> Result<(), Box<dyn Error>> {
    let debut = Instant::now();
    let applications = suivi.lire()?;
    let duree = debut.elapsed();
    println!(
        "-- {} application(s), lues en {duree:.2?}",
        applications.len()
    );
    for application in &applications {
        println!("{}", decrire(application));
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let secondes: u64 = std::env::args()
        .nth(1)
        .map_or(Ok(0), |texte| texte.parse())?;
    let suivi = Suivi::commencer()?;
    afficher(&suivi)?;
    if secondes == 0 {
        return Ok(());
    }
    let guetteur = Guetteur::creer(Rc::new(|| ()))?;
    let fin = Instant::now() + Duration::from_secs(secondes);
    let mut lectures = 0u32;
    loop {
        let reste = fin.saturating_duration_since(Instant::now());
        let reste = u32::try_from(reste.as_millis())?;
        match guetteur.attendre(&[suivi.as_handle()], Some(reste))? {
            Reveil::Objet(_) => {
                lectures += 1;
                afficher(&suivi)?;
            }
            Reveil::Delai => break,
            _ => {}
        }
    }
    println!("{lectures} relecture(s) en {secondes} s");
    Ok(())
}
