//! Accès à Windows partagés par tout le projet.

pub mod attente;
pub mod barre;
pub mod com;
pub mod contexte;
#[cfg(test)]
mod essai;
pub mod etat;
pub mod fenetres;
pub mod filet;
pub mod journal;
pub mod processus;

use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;

/// Première version (build) de Windows 11.
const BUILD_WINDOWS_11: u32 = 22_000;

/// Numéro de build du Windows en cours, ou `None` si le système refuse de répondre.
///
/// `RtlGetVersion` dit la vraie version ; `GetVersionEx` ment aux programmes sans manifeste.
#[must_use]
pub fn build_windows() -> Option<u32> {
    let mut infos = OSVERSIONINFOW {
        dwOSVersionInfoSize: u32::try_from(size_of::<OSVERSIONINFOW>()).ok()?,
        ..Default::default()
    };
    // SAFETY: `infos` est valide, modifiable, et sa taille est renseignée comme l'API l'exige.
    let statut = unsafe { RtlGetVersion(&raw mut infos) };
    statut.is_ok().then_some(infos.dwBuildNumber)
}

/// Vrai si ce build est un Windows 11.
#[must_use]
pub const fn est_windows_11(build: u32) -> bool {
    build >= BUILD_WINDOWS_11
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_11_commence_au_build_22000() {
        assert!(!est_windows_11(19_045));
        assert!(!est_windows_11(21_999));
        assert!(est_windows_11(22_000));
    }

    #[test]
    fn le_build_du_poste_est_lisible() {
        assert!(build_windows().is_some_and(|build| build > 10_000));
    }
}
