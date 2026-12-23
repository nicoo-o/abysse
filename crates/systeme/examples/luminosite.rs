//! Essai : la luminosité de l'écran intégré est-elle lisible et réglable sans droit administrateur ?
//!
//! Deux voies de lecture : le périphérique `\\.\LCD`, dont la lecture est documentée comme retirée, et WMI, qui la
//! remplace. Sans argument, l'essai ne fait que lire. Avec `--ecrire`, il réécrit par WMI la valeur lue juste avant :
//! il prouve que l'appel passe sans erreur, pas qu'une autre valeur change l'écran.
//!
//! Avec `--baisser`, il baisse la luminosité de 10 points pendant 2 s, puis rend l'origine. Un second processus,
//! `--filet <origine>`, attend sur son entrée standard : si elle se ferme sans « rendu » (erreur, plantage, arrêt
//! forcé de l'essai), il rend l'origine lui-même.

use std::error::Error;
use std::ffi::c_void;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::os::windows::process::CommandExt as _;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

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
use windows::Win32::System::Threading::DETACHED_PROCESS;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE, WBEM_S_TIMEDOUT, WbemLocator,
};
use windows::core::{BSTR, w};

/// Baisse essayée, en points, et sa durée.
const BAISSE: u8 = 10;
const DUREE: Duration = Duration::from_secs(2);
/// Délai laissé à l'écran pour annoncer la valeur écrite.
const DELAI_RELECTURE: Duration = Duration::from_secs(1);
/// Durée pendant laquelle le filet réessaie de rendre l'origine.
const DELAI_FILET: Duration = Duration::from_secs(60);
const PAUSE_FILET: Duration = Duration::from_secs(1);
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

fn services_wmi() -> windows::core::Result<IWbemServices> {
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
    Ok(services)
}

fn objets_wmi(
    services: &IWbemServices,
    requete: &str,
) -> windows::core::Result<Vec<IWbemClassObject>> {
    use windows::Win32::Foundation::E_FAIL;
    use windows::core::Error;

    // SAFETY: `services` est un proxy valide et les deux chaînes vivent pendant l'appel.
    let reponses = unsafe {
        services.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from(requete),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )
    }?;
    let mut trouves = Vec::new();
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
            return Ok(trouves);
        };
        trouves.push(objet);
    }
}

fn par_wmi() -> windows::core::Result<Vec<u8>> {
    let requete = "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE";
    let mut valeurs = Vec::new();
    for objet in objets_wmi(&services_wmi()?, requete)? {
        let mut valeur = VARIANT::default();
        // SAFETY: `valeur` est un VARIANT vide, libéré par son `Drop`.
        unsafe { objet.Get(w!("CurrentBrightness"), 0, &raw mut valeur, None, None) }?;
        // WMI rend un uint8 sous le type VT_UI1.
        valeurs.push(u16::try_from(&valeur)? as u8);
    }
    Ok(valeurs)
}

/// Valeur en place, si les deux voies sont d'accord pour un écran unique. Sinon, rien ne doit être écrit.
fn valeur_sure() -> Result<u8, Box<dyn Error>> {
    let lue = par_peripherique()?;
    let peripherique = match lue.ucDisplayPolicy {
        1 => lue.ucACBrightness,
        2 => lue.ucDCBrightness,
        autre => return Err(format!("source d'alimentation inattendue : {autre}").into()),
    };
    match par_wmi()?[..] {
        [wmi] if wmi == peripherique => Ok(wmi),
        ref autres => Err(format!("périphérique {peripherique} %, WMI {autres:?} %").into()),
    }
}

/// Écrit `demandee`, ou la valeur déjà en place si rien n'est demandé, puis rend la valeur écrite.
fn ecrire(demandee: Option<u8>) -> Result<u8, Box<dyn Error>> {
    let services = services_wmi()?;
    let requete = "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE";
    let ecrans = objets_wmi(&services, requete)?;
    let [ecran] = &ecrans[..] else {
        return Err(format!("{} écrans réglables au lieu d'un", ecrans.len()).into());
    };
    let mut chemin = VARIANT::default();
    // SAFETY: `chemin` est un VARIANT vide, libéré par son `Drop`.
    unsafe { ecran.Get(w!("__PATH"), 0, &raw mut chemin, None, None) }?;
    let chemin = BSTR::try_from(&chemin)?;

    let mut classe = None;
    // SAFETY: nom de classe constant ; `classe` est une variable locale vide.
    unsafe {
        services.GetObject(
            &BSTR::from("WmiMonitorBrightnessMethods"),
            WBEM_GENERIC_FLAG_TYPE(0),
            None,
            Some(&raw mut classe),
            None,
        )
    }?;
    let classe: IWbemClassObject = classe.ok_or("classe WMI absente")?;
    let (mut entree, mut sortie) = (None, None);
    // SAFETY: nom de méthode constant ; `entree` et `sortie` sont des variables locales vides.
    unsafe { classe.GetMethod(w!("WmiSetBrightness"), 0, &raw mut entree, &raw mut sortie) }?;
    // SAFETY: `SpawnInstance` ne demande que l'indicateur réservé à zéro.
    let parametres = unsafe {
        entree
            .ok_or("WmiSetBrightness sans paramètres")?
            .SpawnInstance(0)
    }?;

    // Lue au dernier moment, pour ne pas défaire un réglage que l'auteur viendrait de changer.
    let valeur = match demandee {
        Some(valeur) => valeur,
        None => valeur_sure()?,
    };
    for (nom, nombre) in [(w!("Timeout"), 1), (w!("Brightness"), i32::from(valeur))] {
        // SAFETY: nom constant ; le VARIANT vit pendant l'appel, qui le copie.
        unsafe { parametres.Put(nom, 0, &VARIANT::from(nombre), 0) }?;
    }
    let mut resultat: Option<IWbemClassObject> = None;
    let depart = Instant::now();
    // SAFETY: `services` et `parametres` sont valides ; `resultat` est une variable locale vide.
    unsafe {
        services.ExecMethod(
            &chemin,
            &BSTR::from("WmiSetBrightness"),
            WBEM_GENERIC_FLAG_TYPE(0),
            None,
            &parametres,
            Some(&raw mut resultat),
            None,
        )
    }?;
    let duree = depart.elapsed().as_millis();
    // Le HRESULT dit seulement que WMI a lancé la méthode : son propre résultat est à part.
    let retour = match &resultat {
        None => "aucun objet".to_owned(),
        Some(objet) => {
            let mut retour = VARIANT::default();
            // SAFETY: `retour` est un VARIANT vide, libéré par son `Drop`.
            unsafe { objet.Get(w!("ReturnValue"), 0, &raw mut retour, None, None) }?;
            format!("{retour:?}")
        }
    };
    // Pas de `println!` : il panique si l'essai est mort et que le filet écrit dans un tube fermé.
    let _ = writeln!(
        std::io::stdout(),
        "écriture : {valeur} % ({duree} ms), sortie déclarée : {}, retour : {retour}",
        sortie.is_some()
    );
    Ok(valeur)
}

fn lire() {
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
}

/// Attend que les deux voies annoncent `cible`, et rend le temps que cela a pris.
fn attendre(cible: u8) -> Result<Duration, Box<dyn Error>> {
    let depart = Instant::now();
    loop {
        let lue = valeur_sure();
        if matches!(lue, Ok(valeur) if valeur == cible) {
            return Ok(depart.elapsed());
        }
        if depart.elapsed() > DELAI_RELECTURE {
            return Err(format!("{cible} % attendus, lu : {lue:?}").into());
        }
        sleep(Duration::from_millis(20));
    }
}

/// Second processus : rend `origine` si l'essai disparaît sans avoir dit « rendu ».
fn filet(origine: u8) -> Result<(), Box<dyn Error>> {
    println!("pret");
    let mut recu = String::new();
    // Une lecture en échec compte comme un essai disparu.
    let _ = std::io::stdin().read_to_string(&mut recu);
    if recu.trim() == "rendu" {
        return Ok(());
    }
    // L'écran peut être inactif un moment (capot fermé, Win+P) : un seul essai le laisserait assombri.
    let depart = Instant::now();
    loop {
        let issue = ecrire(Some(origine)).and_then(|_| attendre(origine));
        match issue {
            Ok(_) => return Ok(()),
            Err(e) if depart.elapsed() > DELAI_FILET => return Err(e),
            Err(_) => sleep(PAUSE_FILET),
        }
    }
}

/// Baisse la luminosité, attend, puis rend l'origine.
fn baisser_puis_rendre(origine: u8, cible: u8) -> Result<(), Box<dyn Error>> {
    let depart = Instant::now();
    ecrire(Some(cible))?;
    println!(
        "{cible} % annoncés après {} ms",
        attendre(cible)?.as_millis()
    );
    sleep(DUREE.saturating_sub(depart.elapsed()));
    ecrire(Some(origine))?;
    println!(
        "{origine} % annoncés après {} ms",
        attendre(origine)?.as_millis()
    );
    Ok(())
}

fn baisser() -> Result<(), Box<dyn Error>> {
    let origine = valeur_sure()?;
    let cible = origine
        .checked_sub(BAISSE)
        .filter(|cible| *cible >= BAISSE)
        .ok_or("luminosité déjà trop basse pour l'essai")?;
    // Avant la baisse : si les deux processus meurent, l'auteur sait quelle valeur remettre.
    println!("origine : {origine} %");
    // Détaché du terminal : un Ctrl+C ne l'arrête pas avec l'essai.
    let mut veilleur = Command::new(std::env::current_exe()?)
        .args(["--filet", &origine.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .creation_flags(DETACHED_PROCESS.0)
        .spawn()?;
    let mut entree = veilleur.stdin.take().ok_or("filet sans entrée")?;
    // Gardée jusqu'à la fin : le filet écrit dedans.
    let mut sortie = BufReader::new(veilleur.stdout.take().ok_or("filet sans sortie")?);
    let mut ligne = String::new();
    sortie.read_line(&mut ligne)?;
    if ligne.trim() != "pret" {
        return Err("le filet n'est pas prêt : rien n'est baissé".into());
    }
    let essai = baisser_puis_rendre(origine, cible);
    if essai.is_ok() {
        entree.write_all(b"rendu")?;
    }
    // Ferme l'entrée du filet : sans « rendu », il rend l'origine.
    drop(entree);
    let fin = veilleur.wait()?;
    if !fin.success() {
        return Err(format!(
            "{origine} % non confirmés, à remettre à la main (filet : {fin}, essai : {essai:?})"
        )
        .into());
    }
    essai?;
    println!("relecture : {} %, origine {origine} %", valeur_sure()?);
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    // SAFETY: premier appel COM de ce fil, qui vit jusqu'à la fin du programme.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
    match arguments[..] {
        [] => lire(),
        ["--ecrire"] => {
            lire();
            let ecrite = ecrire(None)?;
            attendre(ecrite)?;
            println!("relecture : {ecrite} %, inchangée");
        }
        ["--baisser"] => baisser()?,
        ["--filet", origine] => filet(origine.parse()?)?,
        _ => return Err(format!("arguments inconnus : {arguments:?}").into()),
    }
    Ok(())
}
