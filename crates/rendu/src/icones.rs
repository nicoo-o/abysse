//! Icônes des applications livrées avec Windows, lues par le Shell et teintées à la demande du thème.

use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{DeleteObject, HBITMAP, HPALETTE};
use windows::Win32::Graphics::Imaging::{
    IWICBitmapSource, IWICImagingFactory, WICBitmapUsePremultipliedAlpha,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
};
use windows::core::{HSTRING, Interface, Result};

/// Côté demandé au Shell : assez pour une icône de 40 DIP sur un écran à 400 %.
const COTE: i32 = 256;

/// Écart toléré entre une couleur prémultipliée et sa transparence.
const ARRONDI: u8 = 2;

/// Une icône carrée ou non, en BGRA prémultiplié.
#[derive(Clone)]
pub struct Icone {
    pub pixels: Vec<u8>,
    pub largeur: u32,
    pub hauteur: u32,
}

/// Image GDI rendue par le Shell, que l'appelant doit libérer.
struct ImageGdi(HBITMAP);

impl Drop for ImageGdi {
    fn drop(&mut self) {
        // SAFETY: l'image nous appartient, n'est sélectionnée dans aucun contexte et n'est libérée qu'ici.
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

impl Icone {
    /// Lit l'icône d'une application installée ; la raison en clair si elle est introuvable ou vide.
    ///
    /// COM doit être ouvert sur ce fil.
    pub fn lire(
        images: &IWICImagingFactory,
        application: &str,
    ) -> std::result::Result<Self, String> {
        let icone = Self::demander(images, application).map_err(|e| e.to_string())?;
        if icone.pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0) {
            Ok(icone)
        } else {
            Err("image entièrement transparente".to_owned())
        }
    }

    fn demander(images: &IWICImagingFactory, application: &str) -> Result<Self> {
        let chemin = HSTRING::from(format!(r"shell:AppsFolder\{application}"));
        // SAFETY: `chemin` vit pendant l'appel, COM est ouvert sur ce fil.
        let element: IShellItemImageFactory =
            unsafe { SHCreateItemFromParsingName(&chemin, None) }?;
        let taille = SIZE { cx: COTE, cy: COTE };
        // SAFETY: l'élément est valide ; l'image rendue passe aussitôt à `ImageGdi`, qui la libère.
        let image =
            ImageGdi(unsafe { element.GetImage(taille, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK) }?);
        // SAFETY: l'image GDI est valide et WIC en garde sa propre copie ; pas de palette en 32 bits.
        let copie = unsafe {
            images.CreateBitmapFromHBITMAP(
                image.0,
                HPALETTE::default(),
                WICBitmapUsePremultipliedAlpha,
            )
        }?;
        let source: IWICBitmapSource = copie.cast()?;
        let (mut largeur, mut hauteur) = (0, 0);
        // SAFETY: les deux sorties sont des entiers locaux valides.
        unsafe { source.GetSize(&raw mut largeur, &raw mut hauteur) }?;
        let mut pixels = vec![0; largeur as usize * hauteur as usize * 4];
        // SAFETY: le tampon contient exactement `hauteur` lignes de `largeur * 4` octets, taille d'un pixel 32 bits.
        unsafe { source.CopyPixels(std::ptr::null(), largeur * 4, &mut pixels) }?;
        premultiplier(&mut pixels);
        Ok(Self {
            pixels,
            largeur,
            hauteur,
        })
    }

    /// Rend l'icône ramenée aux deux couleurs du thème, à hauteur de `part` (0 : inchangée, 1 : entièrement).
    ///
    /// Les écarts de clarté de l'icône deviennent un dégradé de `encre` à `creux` ; la teinte la plus répandue
    /// prend l'encre, pour que la silhouette se détache toujours de la tuile. Les couleurs sont en BGR.
    #[must_use]
    pub fn monochrome(mut self, encre: [f32; 3], creux: [f32; 3], part: f32) -> Self {
        if part <= 0.0 {
            return self;
        }
        let clartes: Vec<(f32, f32)> = self
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[3] != 0)
            .map(|pixel| (clarte(pixel), f32::from(pixel[3])))
            .collect();
        let (bas, haut) = clartes
            .iter()
            .filter(|(_, alpha)| *alpha > 127.0)
            .fold((1.0_f32, 0.0_f32), |(bas, haut), &(valeur, _)| {
                (bas.min(valeur), haut.max(valeur))
            });
        let etendue = haut - bas;
        // Une icône d'une seule teinte n'a pas de relief à garder : elle est toute en encre.
        let part_encre = |valeur: f32| {
            if etendue < 0.05 {
                1.0
            } else {
                ((valeur - bas) / etendue).clamp(0.0, 1.0)
            }
        };
        let poids: f32 = clartes.iter().map(|(_, alpha)| alpha).sum();
        let moyenne = clartes
            .iter()
            .map(|&(valeur, alpha)| part_encre(valeur) * alpha)
            .sum::<f32>()
            / poids.max(1.0);
        for pixel in self.pixels.as_chunks_mut::<4>().0 {
            if pixel[3] == 0 {
                continue;
            }
            let alpha = f32::from(pixel[3]);
            let directe = part_encre(clarte(pixel));
            let force = if moyenne < 0.5 {
                1.0 - directe
            } else {
                directe
            };
            for canal in 0..3 {
                let cible = (encre[canal] - creux[canal]).mul_add(force, creux[canal]) * alpha;
                let origine = f32::from(pixel[canal]);
                pixel[canal] = octet((cible - origine).mul_add(part, origine));
            }
        }
        self
    }
}

/// Clarté d'un pixel visible, de 0 à 1, une fois sa transparence retirée.
fn clarte(pixel: &[u8]) -> f32 {
    let lumiere = 0.0722_f32.mul_add(
        f32::from(pixel[0]),
        0.7152_f32.mul_add(f32::from(pixel[1]), 0.2126 * f32::from(pixel[2])),
    );
    (lumiere / f32::from(pixel[3])).min(1.0)
}

/// Ramène une image à la forme prémultipliée quand le Shell l'a rendue autrement.
///
/// Une couleur nettement plus forte que sa transparence est impossible en prémultiplié : une seule suffit à
/// trancher. Un écart d'arrondi est seulement rogné.
fn premultiplier(pixels: &mut [u8]) {
    let deja = pixels.as_chunks::<4>().0.iter().all(|pixel| {
        pixel[..3]
            .iter()
            .all(|canal| *canal <= pixel[3].saturating_add(ARRONDI))
    });
    if deja {
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let alpha = pixel[3];
            for canal in &mut pixel[..3] {
                *canal = alpha.min(*canal);
            }
        }
        return;
    }
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = f32::from(pixel[3]) / 255.0;
        for canal in &mut pixel[..3] {
            *canal = octet(f32::from(*canal) * alpha);
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "la valeur est bornée à 0-255 juste avant"
)]
fn octet(valeur: f32) -> u8 {
    valeur.round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOIR: [f32; 3] = [0.0; 3];
    const BLANC: [f32; 3] = [1.0; 3];

    fn icone(pixels: &[[u8; 4]]) -> Icone {
        Icone {
            pixels: pixels.concat(),
            largeur: u32::try_from(pixels.len()).expect("petite image"),
            hauteur: 1,
        }
    }

    #[test]
    fn une_part_nulle_ne_change_rien() {
        let origine = icone(&[[10, 20, 30, 255], [1, 2, 3, 40]]);
        let rendue = origine.clone().monochrome(NOIR, BLANC, 0.0);
        assert_eq!(rendue.pixels, origine.pixels);
    }

    #[test]
    fn la_teinte_la_plus_repandue_prend_l_encre() {
        let sombre = [0, 0, 0, 255];
        let clair = [255, 255, 255, 255];
        for (majorite, detail) in [(sombre, clair), (clair, sombre)] {
            let rendue =
                icone(&[majorite, majorite, majorite, detail]).monochrome(NOIR, BLANC, 1.0);
            assert_eq!(rendue.pixels[..4], [0, 0, 0, 255]);
            assert_eq!(rendue.pixels[12..], [255, 255, 255, 255]);
        }
    }

    #[test]
    fn la_transparence_est_gardee_et_la_couleur_reste_premultipliee() {
        let rendue = icone(&[[0, 0, 0, 0], [50, 50, 50, 100], [100, 0, 0, 200]])
            .monochrome(BLANC, NOIR, 1.0);
        for (pixel, alpha) in rendue.pixels.as_chunks::<4>().0.iter().zip([0, 100, 200]) {
            assert_eq!(pixel[3], alpha);
            assert!(pixel[..3].iter().all(|canal| *canal <= alpha));
        }
    }

    #[test]
    fn un_ecart_d_arrondi_ne_fait_pas_remultiplier() {
        let mut pixels = vec![101, 100, 40, 100];
        premultiplier(&mut pixels);
        assert_eq!(pixels, [100, 100, 40, 100]);
    }

    #[test]
    fn une_image_non_premultipliee_est_corrigee_une_seule_fois() {
        let mut pixels = vec![255, 255, 255, 51, 0, 0, 0, 255];
        premultiplier(&mut pixels);
        assert_eq!(pixels, [51, 51, 51, 51, 0, 0, 0, 255]);
        premultiplier(&mut pixels);
        assert_eq!(pixels, [51, 51, 51, 51, 0, 0, 0, 255]);
    }
}
