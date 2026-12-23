//! Ce que les essais de rendu partagent : placer une mire et lire l'écran.

use std::error::Error;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HBITMAP, HDC, ReleaseDC, SRCCOPY,
    SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETWORKAREA, SystemParametersInfoW};

pub type Resultat<T> = Result<T, Box<dyn Error>>;

/// Rectangle de cette taille en pixels, centré dans la zone de travail de l'écran principal.
pub fn centrer(largeur: i32, hauteur: i32) -> Resultat<RECT> {
    let mut travail = RECT::default();
    let sortie = Some((&raw mut travail).cast());
    // SAFETY: `SPI_GETWORKAREA` écrit un `RECT`, valide pendant l'appel ; aucun réglage n'est changé.
    unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, sortie, Default::default()) }?;
    let left = i32::midpoint(travail.left, travail.right) - largeur / 2;
    let top = i32::midpoint(travail.top, travail.bottom) - hauteur / 2;
    if left < travail.left || top < travail.top {
        return Err("écran trop petit pour la mire".into());
    }
    Ok(RECT {
        left,
        top,
        right: left + largeur,
        bottom: top + hauteur,
    })
}

/// Zone de l'écran telle que l'écran la montre, en BGRX, première ligne en haut.
pub struct Capture {
    largeur: i32,
    hauteur: i32,
    pixels: Vec<u32>,
}

struct DcEcran(HDC);

impl Drop for DcEcran {
    fn drop(&mut self) {
        // SAFETY: contexte obtenu par `GetDC(None)` sur ce fil, rendu une seule fois.
        unsafe { ReleaseDC(None, self.0) };
    }
}

struct DcMemoire(HDC);

impl Drop for DcMemoire {
    fn drop(&mut self) {
        // SAFETY: contexte créé par `CreateCompatibleDC`, détruit une seule fois.
        let _ = unsafe { DeleteDC(self.0) };
    }
}

struct Image(HBITMAP);

impl Drop for Image {
    fn drop(&mut self) {
        // SAFETY: image créée par `CreateCompatibleBitmap`, libérée une seule fois et sortie de tout contexte.
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

impl Capture {
    pub fn prendre(zone: RECT) -> Resultat<Self> {
        let (largeur, hauteur) = (zone.right - zone.left, zone.bottom - zone.top);
        // SAFETY: `None` demande le contexte de tout l'écran.
        let ecran = DcEcran(unsafe { GetDC(None) });
        // SAFETY: contexte d'écran valide, ou nul : admis par l'appel, et refusé plus bas.
        let memoire = DcMemoire(unsafe { CreateCompatibleDC(Some(ecran.0)) });
        // SAFETY: idem ; les dimensions sont celles de la zone.
        let image = Image(unsafe { CreateCompatibleBitmap(ecran.0, largeur, hauteur) });
        if ecran.0.is_invalid() || memoire.0.is_invalid() || image.0.is_invalid() {
            return Err("contexte de capture refusé".into());
        }
        // SAFETY: contexte et image valides, vérifiés ci-dessus.
        let ancienne = unsafe { SelectObject(memoire.0, image.0.into()) };
        // SAFETY: les deux contextes sont valides ; seule la zone demandée est lue.
        let copie = unsafe {
            let (x, y) = (zone.left, zone.top);
            BitBlt(
                memoire.0,
                0,
                0,
                largeur,
                hauteur,
                Some(ecran.0),
                x,
                y,
                SRCCOPY,
            )
        };
        // SAFETY: remet l'objet d'origine : `GetDIBits` veut une image hors de tout contexte.
        unsafe { SelectObject(memoire.0, ancienne) };
        copie?;

        let mut infos = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: largeur,
                biHeight: -hauteur,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0_u32; usize::try_from(largeur)? * usize::try_from(hauteur)?];
        // SAFETY: `pixels` a la place de `hauteur` lignes de `largeur` pixels de quatre octets, sans bourrage.
        let lignes = unsafe {
            GetDIBits(
                ecran.0,
                image.0,
                0,
                hauteur as u32,
                Some(pixels.as_mut_ptr().cast()),
                &raw mut infos,
                DIB_RGB_COLORS,
            )
        };
        if lignes != hauteur {
            return Err(format!("{lignes} lignes lues sur {hauteur}").into());
        }
        Ok(Self {
            largeur,
            hauteur,
            pixels,
        })
    }

    /// Rouge, vert et bleu d'un pixel ; noir hors de l'image.
    pub fn pixel(&self, x: i32, y: i32) -> [i32; 3] {
        let valeur = usize::try_from(y * self.largeur + x)
            .ok()
            .and_then(|rang| self.pixels.get(rang))
            .copied()
            .unwrap_or_default();
        let [bleu, vert, rouge, _] = valeur.to_le_bytes();
        [rouge.into(), vert.into(), bleu.into()]
    }

    pub fn enregistrer(&self, chemin: &str) -> Resultat<()> {
        const ENTETES: u32 = 14 + 40;
        let taille = u32::try_from(self.pixels.len() * 4)?;
        let mut octets = Vec::with_capacity(self.pixels.len() * 4 + ENTETES as usize);
        octets.extend(b"BM");
        for champ in [ENTETES + taille, 0, ENTETES, 40] {
            octets.extend(champ.to_le_bytes());
        }
        octets.extend(self.largeur.to_le_bytes());
        octets.extend((-self.hauteur).to_le_bytes());
        octets.extend(1_u16.to_le_bytes());
        octets.extend(32_u16.to_le_bytes());
        for champ in [0, taille, 0, 0, 0, 0] {
            octets.extend(champ.to_le_bytes());
        }
        octets.extend(self.pixels.iter().flat_map(|pixel| pixel.to_le_bytes()));
        std::fs::write(chemin, octets)?;
        Ok(())
    }
}
