//! Seul dans son programme : fermer COM y déchargerait les DLL dont se servent les autres tests.

use std::sync::{Arc, mpsc};
use std::thread;

use abysse_rendu::apparence::Veilleur;
use abysse_systeme::attente::Evenement;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

/// COM se ferme avec le dernier fil qui l'a ouvert et décharge alors ses DLL, même encore utilisées.
/// Si rien ne le retient, ce test plante au lieu d'échouer.
#[test]
fn un_fil_de_passage_ne_ferme_pas_com_sous_nos_abonnements() {
    let (ouvert, attendre_ouvert) = mpsc::channel();
    let (fermer, attendre_fermer) = mpsc::channel();
    let passage = thread::spawn(move || {
        // SAFETY: appel sans pointeur, refermé plus bas sur le même fil.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .ok()
            .unwrap();
        ouvert.send(()).unwrap();
        attendre_fermer.recv().unwrap();
        // SAFETY: ferme l'ouverture réussie plus haut.
        unsafe { CoUninitialize() };
    });
    attendre_ouvert.recv().unwrap();
    let mut veilleur = Veilleur::creer(Arc::new(Evenement::anonyme().unwrap())).unwrap();
    fermer.send(()).unwrap();
    passage.join().unwrap();
    veilleur.lire().unwrap();
    drop(veilleur);
}
