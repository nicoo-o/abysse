//! Journal court des actions du filet, dans le dossier de données.

use std::fs::{self, OpenOptions};
use std::io::Write as _;

use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::contexte::Contexte;

/// Au-delà, le journal repart de zéro et le précédent reste en `.ancien`.
const TAILLE_MAX: u64 = 256 * 1024;

/// Ajoute une ligne datée. Un échec d'écriture est ignoré : le journal ne doit jamais empêcher un retour.
pub fn noter(contexte: &Contexte, qui: &str, texte: &str) {
    let chemin = contexte.dossier().join("journal.txt");
    if fs::metadata(&chemin).is_ok_and(|m| m.len() > TAILLE_MAX) {
        let _ = fs::rename(&chemin, contexte.dossier().join("journal.txt.ancien"));
    }
    // SAFETY: l'appel n'a aucune précondition et renvoie une structure par valeur.
    let t = unsafe { GetLocalTime() };
    let ligne = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03} {qui} {} : {texte}\r\n",
        t.wYear,
        t.wMonth,
        t.wDay,
        t.wHour,
        t.wMinute,
        t.wSecond,
        t.wMilliseconds,
        std::process::id(),
    );
    let _ = fs::create_dir_all(contexte.dossier());
    if let Ok(mut fichier) = OpenOptions::new().create(true).append(true).open(chemin) {
        let _ = fichier.write_all(ligne.as_bytes());
    }
}
