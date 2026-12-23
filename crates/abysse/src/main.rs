//! Point d'entrée d'Abysse : le filet de sécurité, le masquage de la barre, éteint par défaut, la démonstration des
//! mouvements et le mode photo.

mod masquage;

use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;

use abysse_rendu::fenetre::declarer_dpi;
use abysse_rendu::theme::Theme;
use abysse_rendu::{demonstration, photo};
use abysse_systeme::attente::{Evenement, Guetteur, RACCOURCI, Verrou};
use abysse_systeme::contexte::Contexte;
use abysse_systeme::filet::{Filet, Retour, SansEtat};
use abysse_systeme::{build_windows, est_windows_11};

const FERMETURE_MS: u32 = 10_000;
/// Entre deux demandes de fermeture.
const RAPPEL_MS: u32 = 500;

const USAGE: &str = "Usage : abysse [--masquer-barre | --demonstration | --quitter | --photo <dossier> [--directions] [--fond <image>]]";

fn main() -> ExitCode {
    let issue = std::env::args_os()
        .skip(1)
        .map(OsString::into_string)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|argument| format!("argument illisible : {}", argument.display()).into())
        .and_then(|arguments| executer(&arguments));
    match issue {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn executer(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments[..] {
        [] => demarrer(Mode::Rien),
        ["--masquer-barre"] => demarrer(Mode::Masquer),
        ["--demonstration"] => demarrer(Mode::Demonstration),
        ["--quitter"] => quitter(),
        ["--photo", dossier, ref options @ ..] if !dossier.starts_with("--") => {
            photographier(dossier, options)
        }
        _ => Err(USAGE.into()),
    }
}

fn contexte() -> Result<Contexte, Box<dyn Error>> {
    Ok(Contexte::du_poste().ok_or("dossier de données introuvable")?)
}

/// Ne touche à rien de Windows : ni verrou d'instance ni filet.
fn photographier(dossier: &str, options: &[&str]) -> Result<(), Box<dyn Error>> {
    let (directions, fond) = match *options {
        [] => (false, None),
        ["--directions"] => (true, None),
        ["--fond", fond] => (false, Some(fond)),
        ["--directions", "--fond", fond] => (true, Some(fond)),
        _ => return Err(USAGE.into()),
    };
    let prendre = if directions {
        photo::prendre_directions
    } else {
        photo::prendre
    };
    for image in prendre(Path::new(dossier), fond.map(Path::new))? {
        println!("{}", image.display());
    }
    Ok(())
}

fn quitter() -> Result<(), Box<dyn Error>> {
    let contexte = contexte()?;
    let instance = Verrou::creer(&contexte.nom_objet("instance"))?;
    if instance.prendre(0).is_some() {
        println!("Abysse ne tourne pas.");
        return Ok(());
    }
    // Abysse efface ce signal en démarrant : une seule demande pourrait se perdre à ce moment-là.
    let demande = contexte.nom_objet("quitter");
    (0..FERMETURE_MS / RAPPEL_MS)
        .find_map(|_| {
            // Le plus souvent, un échec veut dire que l'événement n'existe pas encore.
            let _ = Evenement::signaler_existant(&demande);
            instance.prendre(RAPPEL_MS)
        })
        .ok_or("Abysse ne répond pas : utiliser le raccourci de secours")?;
    println!("Abysse est fermé.");
    Ok(())
}

/// Ce que fait la session une fois la reprise terminée.
#[derive(Clone, Copy)]
enum Mode {
    Rien,
    Masquer,
    Demonstration,
}

fn demarrer(mode: Mode) -> Result<(), Box<dyn Error>> {
    let build = build_windows().ok_or("version de Windows illisible")?;
    if !est_windows_11(build) {
        return Err(format!("build {build} : Windows 11 est requis").into());
    }
    let contexte = contexte()?;
    let instance = Verrou::creer(&contexte.nom_objet("instance"))?;
    let _prise = instance.prendre(0).ok_or("Abysse tourne déjà")?;
    let quitter = Evenement::creer(&contexte.nom_objet("quitter"))?;
    quitter.effacer()?;
    let filet = Rc::new(Filet::ouvrir(&contexte, "abysse")?);

    if matches!(mode, Mode::Demonstration) {
        // Avant toute fenêtre, celle du guetteur comprise.
        declarer_dpi()?;
    }

    // Reprise : ce qu'une session précédente a laissé se rend avant tout.
    let a_la_fin = Rc::clone(&filet);
    let guetteur = Guetteur::creer(Rc::new(move || {
        a_la_fin.arreter();
    }))?;
    match masquage::rendre_jusqu_au_bout(&filet, &guetteur, SansEtat::Laisser)? {
        Retour::Rien => {}
        retour => println!("Reprise : {retour}"),
    }
    match mode {
        Mode::Rien => {
            println!("Windows 11, build {build} : pris en charge. Masquage de la barre éteint.");
            Ok(())
        }
        Mode::Masquer => {
            filet.secours().effacer()?;
            masquage::tenir(&contexte, &filet, &quitter, &guetteur)
        }
        Mode::Demonstration => {
            filet.secours().effacer()?;
            if let Err(raison) = guetteur.enregistrer_raccourci() {
                eprintln!("{RACCOURCI} est déjà pris : {raison}");
            }
            let arrets = [&quitter, filet.secours()];
            Ok(demonstration::montrer(
                &Theme::charger(&contexte),
                &guetteur,
                &arrets,
            )?)
        }
    }
}
