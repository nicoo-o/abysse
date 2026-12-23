//! Fausse barre des tâches pour `tools/essai-retour.ps1` : une fenêtre jamais affichée, à la place de celle d'Explorer.
//!
//! Usage : `fausse_barre <état d'origine>`, avec `ABYSSE_ESSAI_DOSSIER` et `ABYSSE_ESSAI_NOM` définies.

use std::error::Error;

use abysse_systeme::barre::factice::ecrire_etat;
use abysse_systeme::contexte::Contexte;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, RegisterClassExW,
    WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{PCWSTR, w};

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: paramètres reçus de Windows, transmis tels quels.
    unsafe { DefWindowProcW(hwnd, message, w, l) }
}

fn main() -> Result<(), Box<dyn Error>> {
    let etat: u32 = std::env::args()
        .nth(1)
        .ok_or("état d'origine attendu")?
        .parse()?;
    let nom = Contexte::du_poste()
        .ok_or("variables ABYSSE_ESSAI_* absentes")?
        .classe_fausse_barre();
    // SAFETY: `None` désigne l'exécutable en cours, toujours chargé.
    let module = unsafe { GetModuleHandleW(None) }?;
    let classe = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(procedure),
        hInstance: module.into(),
        lpszClassName: PCWSTR(nom.as_ptr()),
        ..Default::default()
    };
    // SAFETY: `classe` est complète, son nom vit jusqu'à la fin de `main`.
    unsafe { RegisterClassExW(&raw const classe) };
    // SAFETY: classe enregistrée ci-dessus, aucun parent, menu ni paramètre.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            &nom,
            w!("Fausse barre"),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            Some(module.into()),
            None,
        )
    }?;
    ecrire_etat(hwnd, etat);
    println!("prete");

    let mut message = MSG::default();
    // SAFETY: `message` est valide et modifiable pendant tout l'appel.
    while unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 > 0 {
        // SAFETY: `message` vient d'être rempli par `GetMessageW`.
        unsafe { DispatchMessageW(&raw const message) };
    }
    Ok(())
}
