//! Point d'entrée d'Abysse. Squelette : vérifie seulement que le Windows en cours est pris en charge.

use std::process::ExitCode;

use abysse_systeme::{build_windows, est_windows_11};

fn main() -> ExitCode {
    match build_windows() {
        Some(build) if est_windows_11(build) => {
            println!("Windows 11, build {build} : pris en charge.");
            ExitCode::SUCCESS
        }
        Some(build) => {
            eprintln!("Build {build} : Windows 11 est requis.");
            ExitCode::FAILURE
        }
        None => {
            eprintln!("Version de Windows illisible.");
            ExitCode::FAILURE
        }
    }
}
