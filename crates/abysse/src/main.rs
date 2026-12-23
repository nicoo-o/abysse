//! Point d'entrée d'Abysse : le filet de sécurité, le masquage de la barre, éteint par défaut, et le mode photo.

mod masquage;

use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;

use abysse_rendu::photo;
use abysse_systeme::attente::{Evenement, Guetteur, Verrou};
use abysse_systeme::contexte::Contexte;
use abysse_systeme::filet::{Filet, Retour, SansEtat};
use abysse_systeme::{build_windows, est_windows_11};

const FERMETURE_MS: u32 = 10_000;

const USAGE: &str = "Usage : abysse [--masquer-barre | --quitter | --photo <dossier> [--directions] [--fond <image>]]";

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
        [] => demarrer(false),
        ["--masquer-barre"] => demarrer(true),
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
    Evenement::signaler_existant(&contexte.nom_objet("quitter"))?;
    instance
        .prendre(FERMETURE_MS)
        .ok_or("Abysse ne répond pas : utiliser le raccourci de secours")?;
    println!("Abysse est fermé.");
    Ok(())
}

fn demarrer(masquer: bool) -> Result<(), Box<dyn Error>> {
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

    // Reprise : ce qu'une session précédente a laissé se rend avant tout.
    let a_la_fin = Rc::clone(&filet);
    let guetteur = Guetteur::creer(Rc::new(move || {
        a_la_fin.arreter();
    }))?;
    match masquage::rendre_jusqu_au_bout(&filet, &guetteur, SansEtat::Laisser)? {
        Retour::Rien => {}
        retour => println!("Reprise : {retour}"),
    }
    if !masquer {
        println!("Windows 11, build {build} : pris en charge. Masquage de la barre éteint.");
        return Ok(());
    }
    filet.secours().effacer()?;
    masquage::tenir(&contexte, &filet, &quitter, &guetteur)
}
