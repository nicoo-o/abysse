//! Périphériques graphiques : Direct3D 11 dessous, Direct2D et DirectWrite dessus.

use std::marker::PhantomData;
use std::os::windows::io::{AsHandle, AsRawHandle};
use std::time::{Duration, Instant};

use abysse_systeme::attente::Evenement;
use windows::Win32::Foundation::E_POINTER;
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HANDLE, HMODULE};
use windows::Win32::Graphics::Direct2D::{
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory, ID2D1Device, ID2D1Factory1,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device4,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET,
    DXGI_ERROR_DRIVER_INTERNAL_ERROR, IDXGIDevice,
};
use windows::core::{Error, HRESULT, Interface, Result};

/// Erreurs qui se réparent en recréant les périphériques.
const PERTES: [HRESULT; 5] = [
    D2DERR_RECREATE_TARGET,
    DXGI_ERROR_DEVICE_REMOVED,
    DXGI_ERROR_DEVICE_HUNG,
    DXGI_ERROR_DEVICE_RESET,
    DXGI_ERROR_DRIVER_INTERNAL_ERROR,
];

/// Deux recréations plus proches que cela font partie de la même série.
const SERIE: Duration = Duration::from_secs(10);
/// Recréations d'une série faites sur la carte. Les suivantes passent au rendu logiciel.
const ESSAIS_MATERIELS: u32 = 3;
/// Au-delà, dessiner est ce qui provoque la perte : recommencer tournerait sans fin.
const ESSAIS: u32 = 6;

/// Compte les recréations rapprochées.
#[derive(Default)]
struct Serie {
    derniere: Option<Instant>,
    nombre: u32,
}

impl Serie {
    fn compter(&mut self, maintenant: Instant) -> u32 {
        let suite = self
            .derniere
            .is_some_and(|derniere| maintenant.saturating_duration_since(derniere) < SERIE);
        self.nombre = if suite {
            self.nombre.saturating_add(1)
        } else {
            1
        };
        self.derniere = Some(maintenant);
        self.nombre
    }
}

/// Ce qui disparaît avec la carte graphique.
struct Peripheriques {
    d3d: ID3D11Device4,
    d2d: ID2D1Device,
    logiciel: bool,
    /// Abonnement à la perte de la carte, retiré avant que l'événement ne se ferme.
    jeton: u32,
}

impl Peripheriques {
    /// Prend la carte, ou le rendu logiciel si une étape échoue (pilote en cours d'installation, bureau à distance).
    fn creer(fabrique: &ID2D1Factory1, perte: &Evenement, logiciel: bool) -> Result<Self> {
        if !logiciel && let Ok(materiel) = Self::essayer(fabrique, perte, false) {
            return Ok(materiel);
        }
        Self::essayer(fabrique, perte, true)
    }

    fn essayer(fabrique: &ID2D1Factory1, perte: &Evenement, logiciel: bool) -> Result<Self> {
        let d3d = creer_d3d(if logiciel {
            D3D_DRIVER_TYPE_WARP
        } else {
            D3D_DRIVER_TYPE_HARDWARE
        })?;
        let dxgi: IDXGIDevice = d3d.cast()?;
        // SAFETY: les deux objets sont vivants, et D3D a été créé avec la prise en charge du BGRA que D2D exige.
        let d2d = unsafe { fabrique.CreateDevice(&dxgi) }?;
        // SAFETY: l'événement vit plus longtemps que l'abonnement : voir l'ordre des champs de `Gpu`.
        let jeton =
            unsafe { d3d.RegisterDeviceRemovedEvent(HANDLE(perte.as_handle().as_raw_handle())) }?;
        Ok(Self {
            d3d,
            d2d,
            logiciel,
            jeton,
        })
    }
}

impl Drop for Peripheriques {
    fn drop(&mut self) {
        // SAFETY: jeton rendu par ce même périphérique, retiré une seule fois.
        unsafe { self.d3d.UnregisterDeviceRemoved(self.jeton) };
    }
}

fn creer_d3d(genre: D3D_DRIVER_TYPE) -> Result<ID3D11Device4> {
    let mut d3d = None;
    // SAFETY: seule sortie demandée, `d3d` est valide pendant l'appel ; aucun module logiciel n'est fourni.
    unsafe {
        D3D11CreateDevice(
            None,
            genre,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&raw mut d3d),
            None,
            None,
        )
    }?;
    d3d.ok_or_else(|| Error::from_hresult(E_POINTER))?.cast()
}

/// Périphériques de dessin, partagés par toutes les fenêtres. Ils ne changent pas de fil.
pub struct Gpu {
    // Avant `perte` : l'abonnement se retire avant la fermeture de l'événement.
    peripheriques: Peripheriques,
    fabrique: ID2D1Factory1,
    ecriture: IDWriteFactory,
    perte: Evenement,
    logiciel_impose: bool,
    serie: Serie,
    /// La fabrique Direct2D n'a pas de verrou : le compilateur refuse de l'envoyer à un autre fil.
    _fil: PhantomData<*const ()>,
}

impl Gpu {
    /// Prend la carte graphique, ou à défaut le rendu logiciel de Windows (WARP), imposé si `logiciel`.
    ///
    /// # Errors
    /// Direct3D, Direct2D ou DirectWrite est refusé.
    pub fn creer(logiciel: bool) -> Result<Self> {
        // SAFETY: aucune option ; la fabrique ne sert que sur ce fil.
        let fabrique: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }?;
        // SAFETY: appel sans pointeur.
        let ecriture: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }?;
        let perte = Evenement::anonyme()?;
        Ok(Self {
            peripheriques: Peripheriques::creer(&fabrique, &perte, logiciel)?,
            fabrique,
            ecriture,
            perte,
            logiciel_impose: logiciel,
            serie: Serie::default(),
            _fil: PhantomData,
        })
    }

    /// Remplace les périphériques, perdus ou non. Tout ce qui a été créé avec les anciens est à refaire.
    ///
    /// # Errors
    /// La création échoue, ou les pertes se suivent sans fin : les anciens restent en place et `perte` reste effacé.
    /// Redessiner quand même le signalerait de nouveau : l'appelant renonce ou attend.
    pub(crate) fn recreer(&mut self) -> Result<()> {
        // D'abord : le nouvel abonnement signale aussitôt si la nouvelle carte est déjà perdue.
        self.perte.effacer()?;
        let essai = self.serie.compter(Instant::now());
        if essai > ESSAIS {
            return Err(Error::from_hresult(DXGI_ERROR_DEVICE_REMOVED));
        }
        let logiciel = self.logiciel_impose || essai > ESSAIS_MATERIELS;
        self.peripheriques = Peripheriques::creer(&self.fabrique, &self.perte, logiciel)?;
        Ok(())
    }

    /// Change une erreur due à la perte de la carte en signal de `perte` : la recréation vient avec ce réveil.
    pub(crate) fn absorber_perte(&self, issue: Result<()>) -> Result<()> {
        match issue {
            Err(erreur) if self.est_perdu(&erreur) => self.perte.signaler(),
            autre => autre,
        }
    }

    /// Signalé quand la carte est perdue : appeler `Atelier::recreer`, puis refaire tailles et dessins.
    #[must_use]
    pub const fn perte(&self) -> &Evenement {
        &self.perte
    }

    /// Vrai si cette erreur vient de la perte de la carte.
    #[must_use]
    pub fn est_perdu(&self, erreur: &Error) -> bool {
        // SAFETY: périphérique vivant, appel sans paramètre.
        PERTES.contains(&erreur.code())
            || unsafe { self.peripheriques.d3d.GetDeviceRemovedReason() }.is_err()
    }

    #[must_use]
    pub const fn d2d(&self) -> &ID2D1Device {
        &self.peripheriques.d2d
    }

    #[must_use]
    pub const fn ecriture(&self) -> &IDWriteFactory {
        &self.ecriture
    }

    /// Vrai si le processeur dessine à la place de la carte.
    #[must_use]
    pub const fn est_logiciel(&self) -> bool {
        self.peripheriques.logiciel
    }
}

#[cfg(test)]
mod tests {
    use windows::Graphics::SizeInt32;
    use windows::Win32::Foundation::{E_INVALIDARG, POINT};
    use windows::Win32::Graphics::Direct2D::Common::{
        D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
    };
    use windows::Win32::Graphics::Direct2D::{
        D2D1_BITMAP_OPTIONS, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_CPU_READ,
        D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
        D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_MAP_OPTIONS_READ, ID2D1Bitmap1, ID2D1DeviceContext,
    };
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL,
        DWRITE_MEASURING_MODE_NATURAL,
    };
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    use windows::core::w;

    use super::*;
    use crate::fenetre::Echelle;
    use crate::surface::peindre;

    /// À cette échelle, un pixel n'est pas un nombre exact de DIP.
    const ECHELLE: Echelle = Echelle::du_dpi(144);

    fn image(
        contexte: &ID2D1DeviceContext,
        taille: D2D_SIZE_U,
        options: D2D1_BITMAP_OPTIONS,
    ) -> ID2D1Bitmap1 {
        let proprietes = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: options,
            ..Default::default()
        };
        // SAFETY: aucune donnée de départ ; `proprietes` vit pendant l'appel.
        unsafe { contexte.CreateBitmap(taille, None, 0, &raw const proprietes) }.unwrap()
    }

    /// Peint une zone placée en `origine` et rend les pixels, ligne par ligne, d'une image qui la dépasse de 2 px.
    fn dessiner(
        gpu: &Gpu,
        origine: POINT,
        zone: SizeInt32,
        dessin: impl FnOnce(&ID2D1DeviceContext) -> Result<()>,
    ) -> Vec<Vec<u32>> {
        let taille = D2D_SIZE_U {
            width: (origine.x + zone.Width + 2).cast_unsigned(),
            height: (origine.y + zone.Height + 2).cast_unsigned(),
        };
        // SAFETY: périphérique vivant.
        let contexte = unsafe {
            gpu.d2d()
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
        }
        .unwrap();
        let cible = image(&contexte, taille, D2D1_BITMAP_OPTIONS_TARGET);
        // SAFETY: image créée par ce contexte, avec l'option de cible.
        unsafe { contexte.SetTarget(&cible) };
        // SAFETY: la cible est posée.
        unsafe { contexte.BeginDraw() };
        peindre(&contexte, origine, zone, ECHELLE, dessin).unwrap();
        // SAFETY: ferme le `BeginDraw` ci-dessus.
        unsafe { contexte.EndDraw(None, None) }.unwrap();

        let copie = image(
            &contexte,
            taille,
            D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        );
        // SAFETY: images de même taille et de même format, copiées entières.
        unsafe { copie.CopyFromBitmap(None, &cible, None) }.unwrap();
        // SAFETY: image créée pour la lecture.
        let vue = unsafe { copie.Map(D2D1_MAP_OPTIONS_READ) }.unwrap();
        let largeur = taille.width as usize;
        (0..taille.height)
            .map(|y| {
                let debut = (y * vue.pitch) as usize;
                // SAFETY: la vue tient une ligne de `pitch` octets par ligne de l'image.
                let ligne = unsafe { vue.bits.add(debut) }.cast::<u32>();
                // SAFETY: une ligne tient `largeur` pixels alignés de quatre octets ; la vue vit autant que `copie`.
                unsafe { std::slice::from_raw_parts(ligne, largeur) }.to_vec()
            })
            .collect()
    }

    fn rougir(contexte: &ID2D1DeviceContext) -> Result<()> {
        let rouge = D2D1_COLOR_F {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
        // SAFETY: `rouge` vit pendant l'appel, entre `BeginDraw` et `EndDraw`.
        unsafe { contexte.Clear(Some(&raw const rouge)) };
        Ok(())
    }

    #[test]
    fn le_dessin_survit_a_une_recreation() {
        let origine = POINT { x: 2, y: 2 };
        let zone = SizeInt32 {
            Width: 4,
            Height: 4,
        };
        let mut gpu = Gpu::creer(true).unwrap();
        assert!(gpu.est_logiciel());
        let avant = dessiner(&gpu, origine, zone, rougir);
        for (y, ligne) in avant.iter().enumerate() {
            for (x, pixel) in ligne.iter().enumerate() {
                let dedans = (2..6).contains(&x) && (2..6).contains(&y);
                assert_eq!(*pixel, if dedans { 0xFFFF_0000 } else { 0 }, "({x}, {y})");
            }
        }

        let ancien = gpu.d2d().clone();
        gpu.recreer().unwrap();
        assert_ne!(&ancien, gpu.d2d());
        assert!(!gpu.perte().est_signale());
        assert_eq!(dessiner(&gpu, origine, zone, rougir), avant);
    }

    /// Composition place la surface où elle veut dans son image, et ailleurs après une recréation.
    #[test]
    fn le_texte_ne_depend_pas_de_la_place_de_la_surface() {
        let gpu = Gpu::creer(true).unwrap();
        // SAFETY: noms constants terminés par un zéro.
        let format = unsafe {
            gpu.ecriture().CreateTextFormat(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                20.0,
                w!("fr-FR"),
            )
        }
        .unwrap();
        let zone = SizeInt32 {
            Width: 90,
            Height: 60,
        };
        let ecrire = |contexte: &ID2D1DeviceContext| {
            let blanc = D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            };
            let cadre = D2D_RECT_F {
                left: 4.0,
                top: 4.0,
                right: 60.0,
                bottom: 40.0,
            };
            // SAFETY: `blanc` vit pendant l'appel.
            let pinceau = unsafe { contexte.CreateSolidColorBrush(&raw const blanc, None) }?;
            // SAFETY: tout vit pendant l'appel, entre `BeginDraw` et `EndDraw`.
            unsafe {
                contexte.DrawText(
                    &[0xC9, 0x74, 0xE9],
                    &format,
                    &raw const cadre,
                    &pinceau,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                    DWRITE_MEASURING_MODE_NATURAL,
                )
            };
            Ok(())
        };
        let vu = |x: i32, y: i32| -> Vec<Vec<u32>> {
            dessiner(&gpu, POINT { x, y }, zone, ecrire)
                .into_iter()
                .skip(y as usize)
                .map(|ligne| ligne[x as usize..].to_vec())
                .collect()
        };
        let reference = vu(0, 0);
        assert!(reference.iter().flatten().any(|pixel| *pixel == u32::MAX));
        let faux: Vec<_> = (0..12)
            .flat_map(|n| [(n, 0), (0, n), (500 + n, 700 + n)])
            .filter(|(x, y)| vu(*x, *y) != reference)
            .collect();
        assert!(faux.is_empty(), "texte différent en {faux:?}");
    }

    #[test]
    fn des_pertes_en_serie_finissent_par_une_erreur() {
        let mut gpu = Gpu::creer(true).unwrap();
        for _ in 0..ESSAIS {
            gpu.recreer().unwrap();
        }
        gpu.perte().signaler().unwrap();
        assert!(gpu.recreer().is_err());
        assert!(!gpu.perte().est_signale(), "un échec ne réveille pas");
    }

    #[test]
    fn une_serie_s_oublie_avec_le_temps() {
        let depart = Instant::now();
        let mut serie = Serie::default();
        assert_eq!(serie.compter(depart), 1);
        assert_eq!(serie.compter(depart + SERIE / 2), 2);
        assert_eq!(serie.compter(depart + SERIE), 3);
        assert_eq!(serie.compter(depart + SERIE * 2), 1);
    }

    #[test]
    fn une_perte_devient_un_signal_et_non_une_erreur() {
        let gpu = Gpu::creer(true).unwrap();
        let autre = Error::from_hresult(E_INVALIDARG);
        assert!(gpu.absorber_perte(Err(autre)).is_err());
        assert!(!gpu.perte().est_signale());
        gpu.absorber_perte(Err(Error::from_hresult(DXGI_ERROR_DEVICE_RESET)))
            .unwrap();
        assert!(gpu.perte().est_signale());
    }

    #[test]
    fn une_perte_se_distingue_d_une_autre_erreur() {
        let gpu = Gpu::creer(true).unwrap();
        for code in PERTES {
            assert!(gpu.est_perdu(&Error::from_hresult(code)));
        }
        assert!(!gpu.est_perdu(&Error::from_hresult(E_INVALIDARG)));
    }
}
