//! État d'origine de la barre, gardé sur disque tant qu'Abysse la masque.
//!
//! Le fichier existe si et seulement si la barre est, ou a pu être, modifiée par Abysse.

use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use windows::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
use windows::core::HSTRING;

const NOM: &str = "etat-origine.json";
const VERSION: u32 = 1;
/// `ABS_AUTOHIDE | ABS_ALWAYSONTOP` : tout autre bit vient d'un fichier abîmé.
const BITS_CONNUS: u32 = 0b11;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EtatOrigine {
    version: u32,
    /// Build de Windows au moment du masquage, pour comprendre un incident.
    pub build: u32,
    /// Réponse de `ABM_GETSTATE` avant le masquage.
    pub etat: u32,
}

impl EtatOrigine {
    #[must_use]
    pub const fn nouveau(build: u32, etat: u32) -> Self {
        Self {
            version: VERSION,
            build,
            etat,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Lecture {
    Absent,
    Illisible,
    Present(EtatOrigine),
}

fn chemin(dossier: &Path) -> PathBuf {
    dossier.join(NOM)
}

/// Vrai si un état est enregistré. Dans le doute (accès refusé), répond vrai : la barre sera rendue.
#[must_use]
pub fn existe(dossier: &Path) -> bool {
    chemin(dossier).try_exists().unwrap_or(true)
}

/// Lit l'état enregistré.
///
/// # Errors
/// Le fichier existe mais Windows refuse de l'ouvrir.
pub fn lire(dossier: &Path) -> io::Result<Lecture> {
    let octets = match fs::read(chemin(dossier)) {
        Ok(octets) => octets,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Lecture::Absent),
        Err(e) => return Err(e),
    };
    Ok(match serde_json::from_slice::<EtatOrigine>(&octets) {
        Ok(etat) if etat.version == VERSION && etat.etat & !BITS_CONNUS == 0 => {
            Lecture::Present(etat)
        }
        _ => Lecture::Illisible,
    })
}

/// Enregistre l'état d'origine, de façon atomique et sans jamais en écraser un autre.
///
/// # Errors
/// `AlreadyExists` si un état est déjà enregistré ; sinon l'erreur du disque.
pub fn enregistrer(dossier: &Path, etat: &EtatOrigine) -> io::Result<()> {
    fs::create_dir_all(dossier)?;
    let temporaire = dossier.join(format!("{NOM}.tmp"));
    let mut fichier = File::create(&temporaire)?;
    fichier.write_all(&serde_json::to_vec(etat)?)?;
    fichier.sync_all()?;
    drop(fichier);

    let source = HSTRING::from(temporaire.as_os_str());
    let cible = HSTRING::from(chemin(dossier).as_os_str());
    // SAFETY: les deux chaînes sont terminées par un zéro et vivent pendant tout l'appel.
    let deplace = unsafe { MoveFileExW(&source, &cible, MOVEFILE_WRITE_THROUGH) };
    deplace.map_err(|e| {
        let _ = fs::remove_file(&temporaire);
        // Les 16 bits bas du HRESULT portent le code Win32, que `io::Error` sait classer.
        io::Error::from_raw_os_error(e.code().0 & 0xFFFF)
    })
}

/// Efface l'état. À n'appeler qu'après un retour relu et confirmé.
///
/// # Errors
/// Le fichier existe et ne peut pas être effacé.
pub fn effacer(dossier: &Path) -> io::Result<()> {
    match fs::remove_file(chemin(dossier)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Écarte un fichier illisible, gardé à côté pour comprendre l'incident.
///
/// # Errors
/// Le fichier ne peut pas être renommé.
pub fn ecarter(dossier: &Path) -> io::Result<()> {
    fs::rename(chemin(dossier), dossier.join("etat-origine.json.illisible"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::essai::Dossier;

    #[test]
    fn un_etat_ecrit_se_relit() {
        let d = Dossier::nouveau();
        assert_eq!(lire(d.chemin()).unwrap(), Lecture::Absent);
        assert!(!existe(d.chemin()));
        let etat = EtatOrigine::nouveau(26_300, 1);
        enregistrer(d.chemin(), &etat).unwrap();
        assert!(existe(d.chemin()));
        assert_eq!(lire(d.chemin()).unwrap(), Lecture::Present(etat));
        effacer(d.chemin()).unwrap();
        assert_eq!(lire(d.chemin()).unwrap(), Lecture::Absent);
        effacer(d.chemin()).unwrap();
    }

    #[test]
    fn un_etat_present_n_est_jamais_ecrase() {
        let d = Dossier::nouveau();
        let premier = EtatOrigine::nouveau(26_300, 0);
        enregistrer(d.chemin(), &premier).unwrap();
        let refus = enregistrer(d.chemin(), &EtatOrigine::nouveau(26_300, 1)).unwrap_err();
        assert_eq!(refus.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(lire(d.chemin()).unwrap(), Lecture::Present(premier));
        assert_eq!(fs::read_dir(d.chemin()).unwrap().count(), 1);
    }

    #[test]
    fn un_fichier_abime_est_illisible_puis_ecarte() {
        let d = Dossier::nouveau();
        for contenu in [
            "",
            "{",
            r#"{"version":2,"build":1,"etat":0}"#,
            r#"{"version":1,"build":1,"etat":57}"#,
        ] {
            fs::write(chemin(d.chemin()), contenu).unwrap();
            assert_eq!(lire(d.chemin()).unwrap(), Lecture::Illisible, "{contenu}");
        }
        ecarter(d.chemin()).unwrap();
        assert!(!existe(d.chemin()));
    }
}
