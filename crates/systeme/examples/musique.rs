//! Essai en lecture seule : la musique en cours est-elle lisible sans paquet MSIX ?
//!
//! Affiche le programme, l'état et les champs remplis, jamais le titre ni l'artiste.

use std::error::Error;

use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Gestionnaire;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

fn main() -> Result<(), Box<dyn Error>> {
    // SAFETY: premier appel COM de ce fil, qui vit jusqu'à la fin du programme.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
    let gestionnaire = Gestionnaire::RequestAsync()?.join()?;
    let sessions = gestionnaire.GetSessions()?;
    println!("accès accordé, {} session(s)", sessions.Size()?);
    for session in sessions {
        let etat = session.GetPlaybackInfo()?.PlaybackStatus()?;
        let morceau = session.TryGetMediaPropertiesAsync()?.join()?;
        println!(
            "{} | état {} | titre {} | artiste {} | pochette {}",
            session.SourceAppUserModelId()?,
            etat.0,
            rempli(!morceau.Title()?.is_empty()),
            rempli(!morceau.Artist()?.is_empty()),
            rempli(morceau.Thumbnail().is_ok()),
        );
    }
    Ok(())
}

fn rempli(oui: bool) -> &'static str {
    if oui { "présent" } else { "absent" }
}
