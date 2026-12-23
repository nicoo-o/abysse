//! Essai en lecture seule : l'identité (AUMID) des fenêtres des autres programmes est-elle lisible ?
//!
//! Affiche l'exécutable et l'identité, jamais le titre de la fenêtre.

use std::error::Error;
use std::ffi::c_void;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::path::Path;

use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE, HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongPtrW, GetWindowThreadProcessId,
    IsWindowVisible, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, BSTR, PWSTR};

unsafe extern "system" fn ajouter(hwnd: HWND, liste: LPARAM) -> BOOL {
    // SAFETY: `liste` est l'adresse du `Vec` de `main`, vivant et sans autre emprunt pendant `EnumWindows`.
    unsafe { &mut *(liste.0 as *mut Vec<HWND>) }.push(hwnd);
    true.into()
}

/// Règle habituelle de la barre des tâches : visible, sans propriétaire ni style d'outil, et pas cachée par DWM.
fn va_dans_la_barre(hwnd: HWND) -> bool {
    // SAFETY: lecture ; une fenêtre détruite entre-temps donne « faux ».
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return false;
    }
    // SAFETY: même garantie, 0 si la fenêtre n'existe plus.
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    // SAFETY: même garantie, une erreur signifie « pas de propriétaire ».
    let possedee = unsafe { GetWindow(hwnd, GW_OWNER) }.is_ok_and(|h| !h.is_invalid());
    let mut masque = 0u32;
    // SAFETY: `masque` est un DWORD, taille attendue par DWMWA_CLOAKED.
    let lu = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut masque).cast::<c_void>(),
            size_of::<u32>() as u32,
        )
    };
    let voulue = style & WS_EX_APPWINDOW.0 != 0;
    let outil = style & WS_EX_TOOLWINDOW.0 != 0;
    (voulue || (!possedee && !outil)) && (lu.is_err() || masque == 0)
}

fn identite_fenetre(hwnd: HWND) -> windows::core::Result<Option<String>> {
    // SAFETY: COM est démarré sur ce fil ; une fenêtre détruite donne une erreur.
    let proprietes: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(hwnd) }?;
    // SAFETY: la clé est une constante de la crate.
    let valeur = unsafe { proprietes.GetValue(&PKEY_AppUserModel_ID) }?;
    if valeur.is_empty() {
        return Ok(None);
    }
    Ok(Some(BSTR::try_from(&valeur)?.to_string()).filter(|t| !t.is_empty()))
}

fn ouvrir(hwnd: HWND) -> windows::core::Result<OwnedHandle> {
    let mut pid = 0;
    // SAFETY: `pid` est une variable locale.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut pid)) };
    // SAFETY: échoue proprement si le processus n'existe plus.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }?;
    // SAFETY: handle neuf et valide, dont nous sommes les seuls propriétaires.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle.0) })
}

fn executable(processus: HANDLE) -> windows::core::Result<String> {
    let mut texte = [0u16; 1024];
    let mut taille = texte.len() as u32;
    // SAFETY: `taille` est la capacité de `texte`, en unités UTF-16.
    unsafe {
        QueryFullProcessImageNameW(
            processus,
            PROCESS_NAME_WIN32,
            PWSTR(texte.as_mut_ptr()),
            &raw mut taille,
        )
    }?;
    let chemin = String::from_utf16_lossy(&texte[..taille as usize]);
    Ok(Path::new(&chemin)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned())
}

fn identite_processus(processus: HANDLE) -> Option<String> {
    let mut texte = [0u16; 256];
    let mut taille = texte.len() as u32;
    // SAFETY: `taille` est la capacité de `texte`, en unités UTF-16.
    let code = unsafe {
        GetApplicationUserModelId(processus, &raw mut taille, Some(PWSTR(texte.as_mut_ptr())))
    };
    // La taille rendue compte le zéro final.
    (code == ERROR_SUCCESS)
        .then(|| String::from_utf16_lossy(&texte[..taille.saturating_sub(1) as usize]))
}

fn main() -> Result<(), Box<dyn Error>> {
    // SAFETY: premier appel COM de ce fil, qui vit jusqu'à la fin du programme.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
    let mut fenetres: Vec<HWND> = Vec::new();
    // SAFETY: `fenetres` vit pendant tout l'appel et n'est pas empruntée ailleurs.
    unsafe { EnumWindows(Some(ajouter), LPARAM(&raw mut fenetres as isize)) }?;
    fenetres.retain(|&h| va_dans_la_barre(h));

    let (mut par_fenetre, mut par_processus, mut sans) = (0, 0, 0);
    for &hwnd in &fenetres {
        let processus = ouvrir(hwnd);
        let handle = processus.as_ref().map(|p| HANDLE(p.as_raw_handle()));
        let nom = match &handle {
            Ok(h) => executable(*h).unwrap_or_else(|e| format!("nom illisible ({})", e.code())),
            Err(e) => format!("processus fermé à la lecture ({})", e.code()),
        };
        let fenetre = identite_fenetre(hwnd);
        let paquet = handle.ok().and_then(identite_processus);
        match (&fenetre, &paquet) {
            (Ok(Some(_)), _) => par_fenetre += 1,
            (_, Some(_)) => par_processus += 1,
            _ => sans += 1,
        }
        let fenetre = match fenetre {
            Ok(id) => id.unwrap_or_else(|| "-".into()),
            Err(e) => format!("erreur {}", e.code()),
        };
        println!(
            "{nom} | fenêtre : {fenetre} | paquet : {}",
            paquet.as_deref().unwrap_or("-")
        );
    }
    println!(
        "{} fenêtres : {par_fenetre} par la fenêtre, {par_processus} par le paquet, {sans} sans identité",
        fenetres.len()
    );
    Ok(())
}
