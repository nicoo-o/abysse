//! COM, ouvert une fois pour tout le programme.

use std::sync::OnceLock;

use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::core::Result;

/// Garde COM ouvert jusqu'à la fin du programme. À appeler avant de créer un objet COM ou WinRT que l'on garde.
///
/// Sinon le fil d'interface emprunte COM au premier fil qui l'ouvre. Quand ce fil le ferme, Windows décharge les DLL
/// de nos objets encore vivants, et s'en servir plante le programme.
///
/// # Errors
/// Windows refuse d'ouvrir COM.
pub fn garder_com() -> Result<()> {
    static OUVERT: OnceLock<Result<()>> = OnceLock::new();
    OUVERT
        .get_or_init(|| {
            // SAFETY: appel sans condition. Le jeton rendu est abandonné exprès : COM ne se referme jamais.
            unsafe { CoIncrementMTAUsage() }.map(|_| ())
        })
        .clone()
}
