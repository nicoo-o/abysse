//! Barre des tâches : lire son état, la cacher, la montrer.
//!
//! Cacher = `WS_EX_LAYERED | WS_EX_TRANSPARENT` avec une opacité nulle. Jamais `ShowWindow(SW_HIDE)`,
//! qu'Explorer annule.

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RedrawWindow,
};
#[cfg(not(feature = "barre-factice"))]
use windows::Win32::UI::Shell::{ABM_GETSTATE, ABM_SETSTATE, APPBARDATA, SHAppBarMessage};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GWL_EXSTYLE, GetLayeredWindowAttributes, GetWindowLongPtrW, IsHungAppWindow,
    LWA_ALPHA, SMTO_ABORTIFHUNG, SMTO_BLOCK, SendMessageTimeoutW, SetLayeredWindowAttributes,
    SetWindowLongPtrW, WM_NULL, WS_EX_LAYERED, WS_EX_TRANSPARENT,
};
use windows::core::{HSTRING, PCWSTR};

use crate::contexte::Contexte;

pub use windows::Win32::UI::Shell::ABS_AUTOHIDE as MASQUAGE_AUTO;

/// Une barre qui met plus de temps à répondre est traitée comme figée.
const REPONSE_MS: u32 = 300;

const STYLES: isize = (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as isize;

/// Ce que montrent toutes les barres réunies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vue {
    /// Aucune barre principale : Explorer est arrêté.
    Absente,
    /// Explorer ne répond plus : toucher aux styles bloquerait l'appelant.
    Figee,
    /// Aucune barre ne porte nos styles.
    Visible,
    /// Toutes les barres sont cachées comme le fait Abysse.
    Masquee,
    /// Certaines seulement, ou d'une autre façon.
    Partielle,
}

/// Ce que le filet de sécurité demande à une barre. Aucune méthode ne garantit l'effet : relire `vue` et `etat`.
pub trait Barre {
    fn vue(&self) -> Vue;
    /// Réponse de `ABM_GETSTATE`. Sans valeur si la barre est absente.
    fn etat(&self) -> u32;
    fn regler_etat(&self, etat: u32);
    fn cacher(&self);
    fn montrer(&self);
}

/// Barre de Windows, ou fausse barre d'essai avec la feature `barre-factice`.
pub struct BarreFenetres {
    principale: HSTRING,
    #[cfg(not(feature = "barre-factice"))]
    secondaire: HSTRING,
}

impl BarreFenetres {
    #[cfg(not(feature = "barre-factice"))]
    #[must_use]
    pub fn du_poste(_: &Contexte) -> Self {
        Self {
            principale: HSTRING::from("Shell_TrayWnd"),
            secondaire: HSTRING::from("Shell_SecondaryTrayWnd"),
        }
    }

    #[cfg(feature = "barre-factice")]
    #[must_use]
    pub fn du_poste(contexte: &Contexte) -> Self {
        Self {
            principale: contexte.classe_fausse_barre(),
        }
    }

    fn fenetres(&self) -> Vec<HWND> {
        #[cfg(not(feature = "barre-factice"))]
        let classes = [&self.principale, &self.secondaire];
        #[cfg(feature = "barre-factice")]
        let classes = [&self.principale];

        let mut trouvees = Vec::new();
        for classe in classes {
            let mut precedente = None;
            // SAFETY: la classe est une chaîne terminée par un zéro ; la fenêtre précédente vient de Windows, et
            // l'appel échoue proprement si elle a disparu entre-temps.
            while let Ok(hwnd) = unsafe { FindWindowExW(None, precedente, classe, PCWSTR::null()) }
            {
                if trouvees.contains(&hwnd) {
                    break;
                }
                trouvees.push(hwnd);
                precedente = Some(hwnd);
            }
        }
        trouvees
    }

    fn principale(&self) -> Option<HWND> {
        // SAFETY: la classe est une chaîne terminée par un zéro.
        unsafe { FindWindowExW(None, None, &self.principale, PCWSTR::null()) }.ok()
    }
}

fn styles(hwnd: HWND) -> isize {
    // SAFETY: lecture d'un style ; une fenêtre disparue renvoie 0.
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) }
}

fn changer_styles(hwnd: HWND, styles: isize) {
    // SAFETY: seuls les styles étendus changent, à partir de la valeur lue juste avant.
    unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, styles) };
}

/// Changer un style ou l'état de la barre attend la réponse d'Explorer, sans délai possible : on vérifie donc avant
/// qu'il répond. `IsHungAppWindow` seul ne voit un blocage qu'après cinq secondes.
fn est_figee(hwnd: HWND) -> bool {
    // SAFETY: simple question à Windows sur un handle, valide ou non.
    if unsafe { IsHungAppWindow(hwnd) }.as_bool() {
        return true;
    }
    // SAFETY: message vide, sans paramètre ni résultat, avec un délai.
    let reponse = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            REPONSE_MS,
            None,
        )
    };
    reponse.0 == 0
}

fn regler_opacite(hwnd: HWND, opacite: u8) {
    // SAFETY: l'appel échoue sans effet si la fenêtre n'est pas `WS_EX_LAYERED` ou a disparu.
    let _ = unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), opacite, LWA_ALPHA) };
}

fn opacite(hwnd: HWND) -> Option<u8> {
    let mut alpha = 0;
    // SAFETY: `alpha` est valide et modifiable pendant tout l'appel.
    unsafe { GetLayeredWindowAttributes(hwnd, None, Some(&raw mut alpha), None) }
        .ok()
        .map(|()| alpha)
}

impl Barre for BarreFenetres {
    fn vue(&self) -> Vue {
        let Some(principale) = self.principale() else {
            return Vue::Absente;
        };
        let fenetres = self.fenetres();
        // Explorer a pu mourir entre les deux lectures : une liste vide passerait pour une barre visible.
        if !fenetres.contains(&principale) {
            return Vue::Absente;
        }
        if fenetres.iter().any(|&f| est_figee(f)) {
            return Vue::Figee;
        }
        if fenetres.iter().all(|&f| styles(f) & STYLES == 0) {
            return Vue::Visible;
        }
        let cachee = |f: HWND| styles(f) & STYLES == STYLES && opacite(f) == Some(0);
        if fenetres.iter().all(|&f| cachee(f)) {
            Vue::Masquee
        } else {
            Vue::Partielle
        }
    }

    fn etat(&self) -> u32 {
        #[cfg(feature = "barre-factice")]
        return self.principale().map_or(0, factice::lire_etat);
        #[cfg(not(feature = "barre-factice"))]
        message_barre(ABM_GETSTATE, self.principale(), 0)
    }

    fn regler_etat(&self, etat: u32) {
        #[cfg(feature = "barre-factice")]
        if let Some(hwnd) = self.principale() {
            factice::ecrire_etat(hwnd, etat);
        }
        #[cfg(not(feature = "barre-factice"))]
        message_barre(ABM_SETSTATE, self.principale(), etat);
    }

    fn cacher(&self) {
        for hwnd in self.fenetres() {
            if !est_figee(hwnd) {
                changer_styles(hwnd, styles(hwnd) | STYLES);
                regler_opacite(hwnd, 0);
            }
        }
    }

    fn montrer(&self) {
        for hwnd in self.fenetres() {
            if est_figee(hwnd) {
                continue;
            }
            // Lus après l'attente ci-dessus : Explorer a pu les changer pendant ce temps.
            let actuels = styles(hwnd);
            if actuels & STYLES == 0 {
                continue;
            }
            // Opaque d'abord : si le retrait des styles échouait, la barre se verrait quand même.
            regler_opacite(hwnd, u8::MAX);
            changer_styles(hwnd, actuels & !STYLES);
            // SAFETY: demande de dessin sans rectangle ni région, sur un handle que Windows vérifie.
            let _ = unsafe {
                RedrawWindow(
                    Some(hwnd),
                    None,
                    None,
                    RDW_ERASE | RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN,
                )
            };
        }
    }
}

/// `SHAppBarMessage` pour les messages d'état. `ABM_SETSTATE` répond toujours « vrai » : relire après.
#[cfg(not(feature = "barre-factice"))]
fn message_barre(message: u32, principale: Option<HWND>, etat: u32) -> u32 {
    let mut donnees = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: principale.unwrap_or_default(),
        lParam: LPARAM(etat as isize),
        ..Default::default()
    };
    // SAFETY: `donnees` est valide, modifiable, et sa taille est renseignée comme l'API l'exige.
    let reponse = unsafe { SHAppBarMessage(message, &raw mut donnees) };
    reponse as u32
}

/// État de la fausse barre, gardé dans une propriété de sa fenêtre pour être commun à tous les processus.
#[cfg(feature = "barre-factice")]
pub mod factice {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::UI::WindowsAndMessaging::{GetPropW, SetPropW};

    use windows::core::w;

    use super::{HWND, PCWSTR};

    const PROPRIETE: PCWSTR = w!("AbysseEtat");

    #[must_use]
    pub fn lire_etat(hwnd: HWND) -> u32 {
        // SAFETY: la propriété est une chaîne constante ; une propriété absente renvoie un handle nul.
        let valeur = unsafe { GetPropW(hwnd, PROPRIETE) };
        valeur.0 as u32
    }

    pub fn ecrire_etat(hwnd: HWND, etat: u32) {
        let valeur = HANDLE(etat as usize as *mut core::ffi::c_void);
        // SAFETY: la valeur est un nombre, jamais utilisé comme pointeur.
        let _ = unsafe { SetPropW(hwnd, PROPRIETE, Some(valeur)) };
    }
}
