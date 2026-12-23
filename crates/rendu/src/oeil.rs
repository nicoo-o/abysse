//! Capture de l'écran derrière une fenêtre, sans elle : ce que le vrai verre courbe et floute.
//!
//! Composition refuse de déformer le fond d'une fenêtre ; il faut donc l'image de l'écran. Rien ne quitte la carte
//! graphique, sauf une copie du morceau placé sous le verre, comparée à la précédente et jamais gardée ailleurs.

use std::ffi::c_void;
use std::marker::PhantomData;
use std::sync::Arc;

use abysse_systeme::attente::Evenement;
use abysse_systeme::build_windows;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::{RectInt32, SizeInt32};
use windows::UI::WindowId;
use windows::Win32::Foundation::{
    E_CHANGED_STATE, E_NOINTERFACE, ERROR_INVALID_STATE, HWND, POINT,
};
use windows::Win32::Graphics::Direct2D::ID2D1Device2;
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Multithread};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::{
    IsWindowVisible, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
};
use windows::core::{GUID, HRESULT, IUnknown, Interface, Result, factory};
use windows_core::IInspectable_Vtbl;

use crate::apparence::Apparence;
use crate::atelier::Atelier;
use crate::fenetre::Fenetre;

/// Versions de Windows où l'exclusion par liste, encore expérimentale, a été essayée.
const BUILDS_CONNUS: [u32; 1] = [26_300];

/// Table de `IDisplayGraphicsCaptureSession`, que la crate `windows` 0.62 ne décrit pas.
#[repr(C)]
struct TableEcran {
    base: IInspectable_Vtbl,
    exclure: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut u64) -> HRESULT,
    exclues: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

static SESSION_ECRAN: GUID = GUID::from_u128(0xbb91f61b_218a_587d_8580_2701a74c0525);

/// Retire `hwnd` de cette capture seulement. Échoue si Windows n'offre pas l'interface.
fn exclure(session: &GraphicsCaptureSession, hwnd: HWND) -> Result<u64> {
    let mut brut = std::ptr::null_mut();
    // SAFETY: `brut` reçoit une référence comptée, ou reste nul en cas d'échec.
    unsafe { session.query(&raw const SESSION_ECRAN, &raw mut brut) }.ok()?;
    // SAFETY: référence neuve rendue par `query`, libérée par ce type.
    let ecran = unsafe { IUnknown::from_raw(brut) };
    let fenetres: windows_collections::IIterable<WindowId> = vec![WindowId {
        Value: hwnd.0 as usize as u64,
    }]
    .into();
    let mut revision = 0;
    // SAFETY: un objet COM commence par l'adresse de sa table.
    let table = unsafe { *ecran.as_raw().cast::<*const TableEcran>() };
    // SAFETY: `query` garantit que cette table, qui vit autant que l'objet, est celle de l'interface.
    let table = unsafe { &*table };
    // SAFETY: l'objet et la liste vivent pendant l'appel, `revision` est une sortie valide.
    unsafe { (table.exclure)(ecran.as_raw(), fenetres.as_raw(), &raw mut revision) }.ok()?;
    Ok(revision)
}

/// Une image de l'écran, rendue à Windows à sa destruction, et ce qui a changé depuis le dernier `Oeil::regarder`.
pub struct Vue {
    pub(crate) trame: Direct3D11CaptureFrame,
    pub(crate) zones: Vec<RectInt32>,
}

impl Drop for Vue {
    fn drop(&mut self) {
        // Une image non rendue prive seulement la capture d'une de ses deux places.
        let _ = self.trame.Close();
    }
}

/// Capture de l'écran d'une fenêtre, sans cette fenêtre. Un seul par fenêtre, partagé par tous ses verres.
///
/// Il ne suit ni un changement d'écran, ni la recréation de l'atelier : le lâcher, puis en ouvrir un autre.
pub struct Oeil {
    reserve: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    taille: SizeInt32,
    /// Coin de l'écran capturé dans le bureau.
    origine: POINT,
    /// Fenêtre retirée de toutes les captures, à y remettre.
    cachee: Option<HWND>,
    /// Le périphérique Direct2D ne sert que sur le fil d'interface.
    _fil: PhantomData<*const ()>,
}

impl Drop for Oeil {
    fn drop(&mut self) {
        // Rien à faire d'un échec : la capture s'arrête aussi quand le processus se termine, et une fenêtre déjà
        // détruite n'est plus cachée à personne.
        let _ = self.session.Close();
        let _ = self.reserve.Close();
        if let Some(hwnd) = self.cachee {
            // SAFETY: un handle périmé est refusé sans effet.
            let _ = unsafe { SetWindowDisplayAffinity(hwnd, WDA_NONE) };
        }
    }
}

impl Oeil {
    /// Commence à capturer l'écran où se trouve `fenetre`. `arrivee` est signalé à chaque image : l'effacer, puis
    /// appeler `regarder`.
    ///
    /// La fenêtre doit déjà être montrée : Windows oublie sans rien dire d'exclure une fenêtre cachée, et le verre se
    /// verrait lui-même. La cacher et la remontrer ensuite ne change rien.
    ///
    /// Rend `None`, sans rien capturer, si la fenêtre doit garder un fond uni (`Apparence::fond_flou`), si le processeur
    /// dessine à la place de la carte, ou si la carte vient d'être perdue (`Gpu::perte` est alors signalé).
    ///
    /// # Errors
    /// Windows refuse la capture, ou refuse de la faire sans bordure jaune ou sans la fenêtre ; ou la fenêtre est cachée.
    /// Le flou de `Fond` suffit alors.
    pub fn ouvrir(
        atelier: &Atelier,
        fenetre: &Fenetre,
        apparence: &Apparence,
        arrivee: &Arc<Evenement>,
    ) -> Result<Option<Self>> {
        if !apparence.fond_flou() || atelier.gpu().est_logiciel() {
            return Ok(None);
        }
        // SAFETY: fenêtre vivante de ce fil.
        if !unsafe { IsWindowVisible(fenetre.hwnd()) }.as_bool() {
            return Err(ERROR_INVALID_STATE.to_hresult().into());
        }
        match Self::commencer(atelier, fenetre.hwnd(), arrivee) {
            Ok(oeil) => Ok(Some(oeil)),
            Err(erreur) => atelier.gpu().absorber_perte(Err(erreur)).map(|()| None),
        }
    }

    fn commencer(atelier: &Atelier, hwnd: HWND, arrivee: &Arc<Evenement>) -> Result<Self> {
        let d2d: ID2D1Device2 = atelier.gpu().d2d().cast()?;
        // SAFETY: périphérique vivant.
        let dxgi = unsafe { d2d.GetDxgiDevice() }?;
        let fils: ID3D11Multithread = dxgi.cast::<ID3D11Device>()?.cast()?;
        // Windows copie l'écran avec notre périphérique, depuis ses propres fils : chaque appel prend désormais un
        // verrou. Notre code n'appelle Direct3D et Direct2D que du fil d'interface, donc la fabrique Direct2D reste à un
        // seul fil ; `FrameArrived`, qui vient d'un autre fil, ne fait que signaler `arrivee`.
        // SAFETY: périphérique vivant ; le retour est l'ancien réglage.
        let _ = unsafe { fils.SetMultithreadProtected(true) };
        // SAFETY: périphérique vivant.
        let carte: IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }?.cast()?;

        // SAFETY: fenêtre vivante ; à défaut, l'écran le plus proche est rendu.
        let ecran = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        let origine = origine(ecran)?;
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        // SAFETY: écran rendu à l'instant par Windows.
        let cible: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(ecran) }?;
        let taille = cible.Size()?;
        let reserve = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &carte,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            taille,
        )?;
        let session = reserve.CreateCaptureSession(&cible)?;
        // Dès ici, `Drop` défait tout si la suite échoue.
        let mut oeil = Self {
            reserve,
            session,
            taille,
            origine,
            cachee: None,
            _fil: PhantomData,
        };
        let signal = Arc::clone(arrivee);
        oeil.reserve
            .FrameArrived(&TypedEventHandler::new(move |_, _| signal.signaler()))?;
        oeil.session.SetIsCursorCaptureEnabled(false)?;
        oeil.session.SetIsBorderRequired(false)?;
        // Dans l'image, le verre se verrait lui-même et se redessinerait sans fin.
        let connu = build_windows().is_some_and(|build| BUILDS_CONNUS.contains(&build));
        let exclue = if connu {
            exclure(&oeil.session, hwnd)
        } else {
            Err(E_NOINTERFACE.into())
        };
        if exclue.is_err() {
            // SAFETY: fenêtre vivante de ce processus.
            unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) }?;
            oeil.cachee = Some(hwnd);
        }
        oeil.session.StartCapture()?;
        Ok(oeil)
    }

    /// Vrai si, faute de mieux, la fenêtre a disparu de toutes les captures et partages d'écran.
    #[must_use]
    pub const fn cache_des_captures(&self) -> bool {
        self.cachee.is_some()
    }

    /// Dernière image arrivée, ou `None` si aucune n'attend. Passer la même à tous les verres de la fenêtre.
    ///
    /// # Errors
    /// La capture ne répond plus, ou l'écran a changé de taille. Retirer les verres (`Fond::devitrer`) et lâcher l'œil.
    pub fn regarder(&self) -> Result<Option<Vue>> {
        let mut vue: Option<Vue> = None;
        loop {
            let trame = match self.reserve.TryGetNextFrame() {
                Ok(trame) => trame,
                // Réserve vide : `windows` rend le pointeur nul comme une erreur qui porte un succès.
                Err(erreur) if erreur.code().is_ok() => return Ok(vue),
                Err(erreur) => return Err(erreur),
            };
            // L'image d'avant se ferme ici ; ses zones changées comptent toujours.
            let zones = vue
                .take()
                .map(|mut avant| std::mem::take(&mut avant.zones))
                .unwrap_or_default();
            let suivante = vue.insert(Vue { trame, zones });
            if suivante.trame.ContentSize()? != self.taille {
                return Err(E_CHANGED_STATE.into());
            }
            let changees = suivante.trame.DirtyRegions()?;
            for rang in 0..changees.Size()? {
                suivante.zones.push(changees.GetAt(rang)?);
            }
        }
    }

    pub(crate) const fn taille(&self) -> SizeInt32 {
        self.taille
    }

    pub(crate) const fn origine(&self) -> POINT {
        self.origine
    }
}

fn origine(ecran: HMONITOR) -> Result<POINT> {
    let mut infos = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `infos` porte sa taille et vit pendant l'appel.
    unsafe { GetMonitorInfoW(ecran, &raw mut infos) }.ok()?;
    Ok(POINT {
        x: infos.rcMonitor.left,
        y: infos.rcMonitor.top,
    })
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use abysse_systeme::attente::Guetteur;
    use windows::core::HSTRING;

    use super::*;

    #[test]
    fn une_fenetre_cachee_ne_se_capture_pas() {
        let atelier = Atelier::creer(false).unwrap();
        let guetteur = Guetteur::creer(Rc::new(|| {})).unwrap();
        let arrivee = Arc::new(Evenement::anonyme().unwrap());
        // Jamais montrée : Windows ne l'exclurait pas de l'image.
        let fenetre = Fenetre::creer(&atelier, &HSTRING::from("essai"), false, &arrivee).unwrap();
        let apparence = Apparence {
            sombre: false,
            transparence: true,
            animations: true,
            contraste_eleve: false,
            economie: false,
        };
        let ouvert = Oeil::ouvrir(&atelier, &fenetre, &apparence, &arrivee);
        // Sans carte graphique, aucun verre n'est tenté.
        assert!(matches!(ouvert, Ok(None)) == atelier.gpu().est_logiciel());
        assert!(!matches!(ouvert, Ok(Some(_))));
        drop(ouvert);
        drop(fenetre);
        atelier.fermer(&guetteur).unwrap();
    }
}
