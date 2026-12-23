//! Lancer le garde et surveiller Abysse.

use std::io;
use std::os::windows::io::{FromRawHandle as _, OwnedHandle};
use std::os::windows::process::CommandExt as _;
use std::path::Path;
use std::process::{Child, Command, Stdio};

use windows::Win32::Foundation::ERROR_ACCESS_DENIED;
use windows::Win32::System::Threading::{
    CREATE_BREAKAWAY_FROM_JOB, DETACHED_PROCESS, OpenProcess, PROCESS_SYNCHRONIZE,
};

/// Ouvre un processus seulement pour attendre sa fin.
///
/// # Errors
/// Le processus n'existe plus.
pub fn ouvrir_pour_attendre(pid: u32) -> windows::core::Result<OwnedHandle> {
    // SAFETY: l'appel accepte n'importe quel numéro et échoue proprement si le processus n'existe pas.
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }?;
    // SAFETY: handle neuf et valide, dont nous sommes les seuls propriétaires.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle.0) })
}

/// Lance un programme qui survit au terminal et, si possible, au groupe de processus (job) d'Abysse.
///
/// # Errors
/// Le programme est introuvable ou refusé.
pub fn lancer_detache(programme: &Path, arguments: &[&str]) -> io::Result<Child> {
    let lancer = |options: u32| {
        Command::new(programme)
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(options)
            .spawn()
    };
    match lancer(DETACHED_PROCESS.0 | CREATE_BREAKAWAY_FROM_JOB.0) {
        // Le job interdit d'en sortir : le garde reste protégé d'un plantage, pas de la fermeture du job.
        Err(e) if e.raw_os_error() == Some(ERROR_ACCESS_DENIED.0 as i32) => {
            lancer(DETACHED_PROCESS.0)
        }
        issue => issue,
    }
}
