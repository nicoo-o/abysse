//! Dock et barre dessinés à partir de données d'exemple, pour juger un thème. Mesures en DIP.

use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_ROUNDED_RECT, ID2D1DeviceContext,
    ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_WORD_WRAPPING_NO_WRAP, IDWriteFactory, IDWriteTextFormat,
};
use windows::core::{HSTRING, Result, w};
use windows_numerics::Vector2;

use crate::apparence::Apparence;
use crate::theme::{Palette, Tailles, Theme};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Etat {
    Fermee,
    Ouverte,
    Active,
}

const APPLICATIONS: [(&str, Etat); 6] = [
    ("Fichiers", Etat::Active),
    ("Navigateur", Etat::Fermee),
    ("Terminal", Etat::Ouverte),
    ("Photos", Etat::Fermee),
    ("Musique", Etat::Ouverte),
    ("Réglages", Etat::Fermee),
];
const HORLOGE: &str = "mer. 14 janv.  10:24";

/// Largeur et hauteur du dock d'exemple.
#[must_use]
pub fn taille_dock(tailles: &Tailles) -> (f32, f32) {
    let largeur = APPLICATIONS
        .iter()
        .fold(tailles.ecart, |x, _| x + tailles.icone + tailles.ecart);
    (largeur, tailles.icone + 2.0 * tailles.ecart)
}

/// Place de l'icône dont le bord gauche est en `x`.
fn cadre_icone(tailles: &Tailles, x: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: tailles.ecart,
        right: x + tailles.icone,
        bottom: tailles.ecart + tailles.icone,
    }
}

/// Point centré sous l'icône, dans l'écart du bas.
fn temoin(tailles: &Tailles, icone: &D2D_RECT_F) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE {
        point: Vector2 {
            X: f32::midpoint(icone.left, icone.right),
            Y: icone.bottom + tailles.ecart / 2.0,
        },
        radiusX: tailles.temoin / 2.0,
        radiusY: tailles.temoin / 2.0,
    }
}

/// Dessine le contenu des surfaces, sans leur fond : il dépend de l'endroit où elles sont montrées.
pub struct Maquette<'a> {
    theme: &'a Theme,
    palette: &'a Palette,
    ecriture: &'a IDWriteFactory,
}

impl<'a> Maquette<'a> {
    #[must_use]
    pub const fn new(
        theme: &'a Theme,
        apparence: &Apparence,
        ecriture: &'a IDWriteFactory,
    ) -> Self {
        Self {
            theme,
            palette: theme.palette(apparence),
            ecriture,
        }
    }

    /// Dessine le dock dans un cadre de `taille_dock`, entre `BeginDraw` et `EndDraw`.
    ///
    /// # Errors
    /// Direct2D ou DirectWrite refuse une ressource.
    pub fn dock(&self, contexte: &ID2D1DeviceContext) -> Result<()> {
        let tailles = &self.theme.tailles;
        let contour = self.theme.formes.contour;
        // Les coins d'une icône suivent ceux du dock.
        let rayon = (self.theme.formes.rayon - tailles.ecart).max(0.0);
        let encre = pinceau(contexte, self.palette.encre.direct2d())?;
        let accent = pinceau(contexte, self.palette.accent.direct2d())?;
        let format = self.format(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        let mut x = tailles.ecart;
        for (nom, etat) in APPLICATIONS {
            let cadre = cadre_icone(tailles, x);
            x = cadre.right + tailles.ecart;
            // Le trait reste dans l'icône.
            let tuile = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cadre.left + contour / 2.0,
                    top: cadre.top + contour / 2.0,
                    right: cadre.right - contour / 2.0,
                    bottom: cadre.bottom - contour / 2.0,
                },
                radiusX: rayon,
                radiusY: rayon,
            };
            // SAFETY: tout vit pendant l'appel ; le contexte dessine.
            unsafe { contexte.DrawRoundedRectangle(&raw const tuile, &encre, contour, None) };
            ecrire(
                contexte,
                nom.get(..1).unwrap_or(nom),
                &format,
                &cadre,
                &encre,
            );
            let couleur = match etat {
                Etat::Fermee => continue,
                Etat::Ouverte => &encre,
                Etat::Active => &accent,
            };
            let point = temoin(tailles, &cadre);
            // SAFETY: tout vit pendant l'appel ; le contexte dessine.
            unsafe { contexte.FillEllipse(&raw const point, couleur) };
        }
        Ok(())
    }

    /// Dessine la barre sur cette largeur, entre `BeginDraw` et `EndDraw`.
    ///
    /// # Errors
    /// Direct2D ou DirectWrite refuse une ressource.
    pub fn barre(&self, contexte: &ID2D1DeviceContext, largeur: f32) -> Result<()> {
        let tailles = &self.theme.tailles;
        let cadre = D2D_RECT_F {
            left: tailles.marge,
            top: 0.0,
            right: largeur - tailles.marge,
            bottom: tailles.barre,
        };
        let encre = pinceau(contexte, self.palette.encre.direct2d())?;
        if let Some((nom, _)) = APPLICATIONS.iter().find(|(_, etat)| *etat == Etat::Active) {
            let gauche = self.format(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            ecrire(contexte, nom, &gauche, &cadre, &encre);
        }
        let droite = self.format(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
        ecrire(contexte, HORLOGE, &droite, &cadre, &encre);
        Ok(())
    }

    /// Texte du thème sur une ligne, centré en hauteur.
    fn format(&self, alignement: DWRITE_TEXT_ALIGNMENT) -> Result<IDWriteTextFormat> {
        let polices = &self.theme.polices;
        // SAFETY: les chaînes finissent par un zéro et vivent pendant l'appel.
        let format = unsafe {
            self.ecriture.CreateTextFormat(
                &HSTRING::from(&polices.famille),
                None,
                DWRITE_FONT_WEIGHT(i32::from(polices.graisse)),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                polices.corps,
                w!("fr-FR"),
            )
        }?;
        // SAFETY: format vivant, valeur de l'énumération.
        unsafe { format.SetTextAlignment(alignement) }?;
        // SAFETY: comme ci-dessus.
        unsafe { format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER) }?;
        // SAFETY: comme ci-dessus.
        unsafe { format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP) }?;
        Ok(format)
    }
}

fn pinceau(contexte: &ID2D1DeviceContext, couleur: D2D1_COLOR_F) -> Result<ID2D1SolidColorBrush> {
    // SAFETY: `couleur` vit pendant l'appel.
    unsafe { contexte.CreateSolidColorBrush(&raw const couleur, None) }
}

fn ecrire(
    contexte: &ID2D1DeviceContext,
    texte: &str,
    format: &IDWriteTextFormat,
    cadre: &D2D_RECT_F,
    pinceau: &ID2D1SolidColorBrush,
) {
    let texte: Vec<u16> = texte.encode_utf16().collect();
    // SAFETY: tout vit pendant l'appel ; le contexte dessine.
    unsafe {
        contexte.DrawText(
            &texte,
            format,
            cadre,
            pinceau,
            D2D1_DRAW_TEXT_OPTIONS_NONE,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAILLES: Tailles = Tailles {
        barre: 32.0,
        icone: 40.0,
        marge: 10.0,
        ecart: 8.0,
        temoin: 4.0,
    };

    #[test]
    fn le_dock_entoure_ses_icones_du_meme_ecart() {
        assert_eq!(taille_dock(&TAILLES), (296.0, 56.0));
        let derniere = cadre_icone(&TAILLES, 8.0 + 5.0 * 48.0);
        assert_eq!((derniere.top, derniere.right), (8.0, 288.0));
        assert_eq!(derniere.bottom, 48.0);
    }

    #[test]
    fn le_temoin_est_centre_sous_l_icone() {
        let point = temoin(&TAILLES, &cadre_icone(&TAILLES, 8.0));
        assert_eq!((point.point.X, point.point.Y), (28.0, 52.0));
        assert_eq!((point.radiusX, point.radiusY), (2.0, 2.0));
    }
}
