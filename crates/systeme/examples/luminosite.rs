//! Essai en lecture seule : la luminosité de l'écran intégré est-elle lisible sans droit administrateur ?
//!
//! Deux voies : le périphérique `\\.\LCD`, dont la lecture est documentée comme retirée, et WMI, qui la remplace.

use std::error::Error;
use std::ffi::c_void;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::time::Instant;

use windows::Win32::Devices::Display::{DISPLAY_BRIGHTNESS, IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    CoSetProxyBlanket, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::{
    IWbemLocator, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_S_TIMEDOUT,
    WbemLocator,
};
use windows::core::{BSTR, w};

/// Délai laissé à WMI, en millisecondes.
const DELAI_WMI: i32 = 5_000;

fn par_peripherique() -> windows::core::Result<DISPLAY_BRIGHTNESS> {
    // SAFETY: nom constant terminé par un zéro ; aucun droit de lecture ni d'écriture demandé.
    let handle = unsafe {
        CreateFileW(
            w!(r"\\.\LCD"),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }?;
    // SAFETY: handle neuf et valide, dont nous sommes les seuls propriétaires.
    let ecran = unsafe { OwnedHandle::from_raw_handle(handle.0) };
    let mut valeur = DISPLAY_BRIGHTNESS::default();
    let mut rendus = 0;
    // SAFETY: `valeur` et sa taille correspondent ; `ecran` vit pendant l'appel.
    unsafe {
        DeviceIoControl(
            HANDLE(ecran.as_raw_handle()),
            IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS,
            None,
            0,
            Some((&raw mut valeur).cast::<c_void>()),
            size_of::<DISPLAY_BRIGHTNESS>() as u32,
            Some(&raw mut rendus),
            None,
        )
    }?;
    Ok(valeur)
}

fn par_wmi() -> windows::core::Result<Vec<u8>> {
    use windows::Win32::Foundation::E_FAIL;
    use windows::core::Error;

    // SAFETY: COM est démarré sur ce fil et la classe correspond à l'interface.
    let localisateur: IWbemLocator =
        unsafe { CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER) }?;
    let vide = BSTR::new();
    // SAFETY: chaînes valides ; vides, elles désignent l'utilisateur en cours.
    let services = unsafe {
        localisateur.ConnectServer(
            &BSTR::from(r"root\wmi"),
            &vide,
            &vide,
            &vide,
            0,
            &vide,
            None,
        )
    }?;
    // SAFETY: `services` est un proxy COM valide ; WMI refuse les appels sans ce niveau d'identité.
    unsafe {
        CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )
    }?;
    // SAFETY: requête constante et valide.
    let reponses = unsafe {
        services.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from("SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE"),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )
    }?;
    let mut valeurs = Vec::new();
    loop {
        let mut objets = [None];
        let mut rendus = 0;
        // SAFETY: `objets` a une place et `rendus` est une variable locale.
        let issue = unsafe { reponses.Next(DELAI_WMI, &mut objets, &raw mut rendus) };
        // Un délai dépassé est un code de succès : il passerait pour une liste finie.
        if issue.0 == WBEM_S_TIMEDOUT.0 {
            return Err(Error::new(E_FAIL, "WMI n'a pas répondu à temps"));
        }
        issue.ok()?;
        let [Some(objet)] = objets else {
            return Ok(valeurs);
        };
        let mut valeur = VARIANT::default();
        // SAFETY: `valeur` est un VARIANT vide, libéré par son `Drop`.
        unsafe { objet.Get(w!("CurrentBrightness"), 0, &raw mut valeur, None, None) }?;
        // WMI rend un uint8 sous le type VT_UI1.
        valeurs.push(u16::try_from(&valeur)? as u8);
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    // SAFETY: premier appel COM de ce fil, qui vit jusqu'à la fin du programme.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
    let depart = Instant::now();
    match par_peripherique() {
        Ok(v) => println!(
            "périphérique : source {}, secteur {} %, batterie {} % ({} µs)",
            v.ucDisplayPolicy,
            v.ucACBrightness,
            v.ucDCBrightness,
            depart.elapsed().as_micros()
        ),
        Err(e) => println!("périphérique : {e}"),
    }
    let depart = Instant::now();
    match par_wmi() {
        Ok(v) => println!("WMI : {v:?} % ({} ms)", depart.elapsed().as_millis()),
        Err(e) => println!("WMI : {e}"),
    }
    Ok(())
}
