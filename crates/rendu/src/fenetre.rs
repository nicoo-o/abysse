//! Fenêtre sans cadre, jamais active, entièrement dessinée par Composition.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use abysse_systeme::attente::Evenement;
use windows::UI::Composition::ContainerVisual;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetWindowLongPtrW, IDC_ARROW,
    LoadCursorW, RegisterClassExW, SPI_SETHIGHCONTRAST, SPI_SETWORKAREA, SW_HIDE,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    WINDOW_EX_STYLE, WM_CLOSE, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_MOUSEMOVE, WM_SETTINGCHANGE,
    WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};
use windows_numerics::Vector2;

use crate::atelier::Atelier;

/// DPI d'un écran à 100 %.
const DPI_NORMAL: u32 = 96;

/// Déclare le processus capable de suivre l'échelle de chaque écran. À appeler avant toute fenêtre.
///
/// # Errors
/// Le choix a déjà été fait, par un manifeste ou une fenêtre.
pub fn declarer_dpi() -> Result<()> {
    // SAFETY: appel sans pointeur.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }
}

/// Échelle d'affichage : passe des DIP aux pixels physiques et retour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Echelle(u32);

impl Echelle {
    /// Échelle d'un DPI rendu par Windows. Zéro, sa réponse en cas d'échec, vaut 100 %.
    #[must_use]
    pub const fn du_dpi(dpi: u32) -> Self {
        Self(if dpi == 0 { DPI_NORMAL } else { dpi })
    }

    #[must_use]
    pub const fn dpi(self) -> u32 {
        self.0
    }

    /// Pixels physiques les plus proches.
    #[must_use]
    pub fn px(self, dip: f32) -> i32 {
        (dip * self.facteur()).round() as i32
    }

    #[must_use]
    pub fn dip(self, px: i32) -> f32 {
        px as f32 / self.facteur()
    }

    pub(crate) fn facteur(self) -> f32 {
        self.0 as f32 / DPI_NORMAL as f32
    }
}

/// Ce que la procédure de la fenêtre laisse à son propriétaire.
struct Signaux {
    changement: Arc<Evenement>,
    /// La souris, en pixels depuis le coin de la fenêtre. `None` quand elle est ailleurs.
    pointeur: Cell<Option<(i32, i32)>>,
    /// Signalé quand `pointeur` change.
    bouge: Evenement,
}

/// La fenêtre de Windows et les signaux que sa procédure remplit.
struct Hote {
    hwnd: HWND,
    /// `GWLP_USERDATA` pointe dessus tant que la fenêtre existe.
    signaux: Rc<Signaux>,
}

impl Drop for Hote {
    fn drop(&mut self) {
        // Les derniers messages arrivent pendant la destruction : ils ne trouveront plus les signaux.
        // SAFETY: fenêtre vivante, créée par ce fil.
        unsafe { SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0) };
        // SAFETY: idem ; elle n'est détruite qu'ici, la procédure ignorant `WM_CLOSE`.
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// Fenêtre d'une surface de Windows, créée cachée et vide.
pub struct Fenetre {
    // La cible se libère avant la fenêtre qu'elle dessine : l'ordre des champs compte.
    _cible: DesktopWindowTarget,
    racine: ContainerVisual,
    hote: Hote,
}

impl Fenetre {
    /// Crée la fenêtre. `titre` ne s'affiche pas, il sert aux lecteurs d'écran.
    ///
    /// `changement` est signalé quand l'échelle, le contraste élevé, la zone de travail ou la disposition des écrans
    /// change.
    ///
    /// # Errors
    /// Windows refuse la fenêtre ou sa cible de composition.
    pub fn creer(
        atelier: &Atelier,
        titre: &HSTRING,
        au_dessus: bool,
        changement: &Arc<Evenement>,
    ) -> Result<Self> {
        const CLASSE: PCWSTR = w!("AbysseSurface");
        // Avant la fenêtre : un refus ici n'en laisse pas une sans propriétaire.
        let signaux = Rc::new(Signaux {
            changement: Arc::clone(changement),
            pointeur: Cell::new(None),
            bouge: Evenement::anonyme()?,
        });
        // SAFETY: `None` désigne l'exécutable en cours, toujours chargé.
        let module = unsafe { GetModuleHandleW(None) }?;
        // SAFETY: curseur fourni par Windows, partagé, jamais à libérer.
        let curseur = unsafe { LoadCursorW(None, IDC_ARROW) }?;
        let classe = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: module.into(),
            hCursor: curseur,
            lpszClassName: CLASSE,
            ..Default::default()
        };
        // Un échec « classe déjà enregistrée » est normal ; tout autre fera échouer la création de la fenêtre.
        // SAFETY: `classe` est complète, et `procedure` vit autant que l'exécutable.
        unsafe { RegisterClassExW(&raw const classe) };
        let niveau = if au_dessus {
            WS_EX_TOPMOST
        } else {
            WINDOW_EX_STYLE(0)
        };
        // SAFETY: classe enregistrée ci-dessus, aucun parent, menu ni paramètre.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP | niveau,
                CLASSE,
                titre,
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module.into()),
                None,
            )
        }?;
        let hote = Hote { hwnd, signaux };
        let adresse = Rc::as_ptr(&hote.signaux) as isize;
        // SAFETY: fenêtre de ce fil ; `hote` garde les signaux en vie et retire le pointeur avant de les lâcher.
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, adresse) };

        let interop: ICompositorDesktopInterop = atelier.compositeur().cast()?;
        // SAFETY: fenêtre vivante de ce fil, qui n'a pas encore de cible.
        let cible = unsafe { interop.CreateDesktopWindowTarget(hwnd, false) }?;
        let racine = atelier.compositeur().CreateContainerVisual()?;
        racine.SetRelativeSizeAdjustment(Vector2::one())?;
        cible.SetRoot(&racine)?;
        Ok(Self {
            _cible: cible,
            racine,
            hote,
        })
    }

    #[must_use]
    pub const fn hwnd(&self) -> HWND {
        self.hote.hwnd
    }

    /// La souris, en pixels depuis le coin de la fenêtre, ou `None` si elle est ailleurs.
    #[must_use]
    pub fn pointeur(&self) -> Option<(i32, i32)> {
        self.hote.signaux.pointeur.get()
    }

    /// Signalé quand `pointeur` change : à effacer avant de le relire.
    #[must_use]
    pub fn bouge(&self) -> &Evenement {
        &self.hote.signaux.bouge
    }

    /// Visuel sous lequel insérer le contenu, en pixels physiques.
    #[must_use]
    pub const fn racine(&self) -> &ContainerVisual {
        &self.racine
    }

    /// Échelle de l'écran où se trouve la fenêtre.
    #[must_use]
    pub fn echelle(&self) -> Echelle {
        // SAFETY: fenêtre vivante.
        Echelle::du_dpi(unsafe { GetDpiForWindow(self.hwnd()) })
    }

    /// Place la fenêtre, en pixels physiques de l'écran.
    ///
    /// Si elle passe sur un écran d'une autre échelle, Windows ajuste sa taille et `changement` est signalé : l'appelant
    /// recalcule et replace.
    ///
    /// # Errors
    /// Windows refuse le déplacement.
    pub fn placer(&self, zone: RECT) -> Result<()> {
        deplacer(self.hwnd(), zone)
    }

    /// Montre la fenêtre sans l'activer.
    pub fn montrer(&self) {
        // SAFETY: fenêtre vivante. Le retour dit seulement si elle était déjà visible.
        let _ = unsafe { ShowWindow(self.hwnd(), SW_SHOWNOACTIVATE) };
    }

    /// Cache la fenêtre. La souris n'y est plus, même si Windows ne le dit pas.
    pub fn cacher(&self) {
        // SAFETY: fenêtre vivante. Le retour dit seulement si elle était visible.
        let _ = unsafe { ShowWindow(self.hwnd(), SW_HIDE) };
        pointer(self.hwnd(), None);
    }
}

fn deplacer(hwnd: HWND, zone: RECT) -> Result<()> {
    // SAFETY: fenêtre vivante de ce fil ; l'ordre d'empilement et l'activation ne changent pas.
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            zone.left,
            zone.top,
            zone.right - zone.left,
            zone.bottom - zone.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
}

/// Ne garde ni verrou ni emprunt `RefCell`, et ne panique pas : une panique traverserait Windows.
unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_DPICHANGED => {
            // SAFETY: Windows fournit ici le rectangle conseillé, valide pendant ce message.
            if let Some(zone) = unsafe { (l.0 as *const RECT).as_ref() } {
                let _ = deplacer(hwnd, *zone);
            }
            signaler(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            // Deux coordonnées signées de 16 bits.
            pointer(
                hwnd,
                Some((i32::from(l.0 as i16), i32::from((l.0 >> 16) as i16))),
            );
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            pointer(hwnd, None);
            LRESULT(0)
        }
        // La fenêtre appartient à `Fenetre` : personne d'autre ne la ferme.
        WM_CLOSE => LRESULT(0),
        _ => {
            let reglages = [SPI_SETHIGHCONTRAST, SPI_SETWORKAREA].map(|reglage| reglage.0 as usize);
            if message == WM_DISPLAYCHANGE || message == WM_SETTINGCHANGE && reglages.contains(&w.0)
            {
                signaler(hwnd);
            }
            // SAFETY: paramètres reçus de Windows, transmis tels quels.
            unsafe { DefWindowProcW(hwnd, message, w, l) }
        }
    }
}

/// Les signaux de la fenêtre, le temps d'un message qu'elle reçoit.
fn signaux<'a>(hwnd: HWND) -> Option<&'a Signaux> {
    // SAFETY: fenêtre qui reçoit un message, donc vivante.
    let adresse = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    // SAFETY: zéro, ou les signaux que `Hote` garde en vie tant que cette adresse est posée.
    unsafe { (adresse as *const Signaux).as_ref() }
}

fn signaler(hwnd: HWND) {
    if let Some(signaux) = signaux(hwnd) {
        let _ = signaux.changement.signaler();
    }
}

fn pointer(hwnd: HWND, position: Option<(i32, i32)>) {
    let Some(signaux) = signaux(hwnd) else {
        return;
    };
    let avant = signaux.pointeur.replace(position);
    if avant.is_none() && position.is_some() {
        // Windows oublie la demande à chaque sortie : elle se refait à chaque entrée.
        let mut suivi = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        // SAFETY: `suivi` est complet et valide pendant l'appel ; la fenêtre est vivante.
        let _ = unsafe { TrackMouseEvent(&raw mut suivi) };
    }
    if avant != position {
        let _ = signaux.bouge.signaler();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_echelle_arrondit_au_pixel_le_plus_proche() {
        let e = Echelle::du_dpi(120);
        assert_eq!(e.px(8.0), 10);
        assert_eq!(e.px(1.0), 1);
        assert_eq!(e.px(2.0), 3);
        assert_eq!(e.px(-8.0), -10);
        assert!((e.dip(10) - 8.0).abs() < f32::EPSILON);
    }

    #[test]
    fn un_dpi_illisible_vaut_cent_pour_cent() {
        assert_eq!(Echelle::du_dpi(0), Echelle::du_dpi(96));
        assert_eq!(Echelle::du_dpi(0).px(7.0), 7);
    }
}
