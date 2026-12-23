//! L'écran d'exemple : une barre et un dock dessinés avec un thème, pour juger une direction visuelle.
//!
//! Tout est en DIP ; l'échelle est posée par l'appelant sur la transformation du contexte.

use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F, D2D1_GRADIENT_STOP};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BUFFER_PRECISION_8BPC_UNORM, D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
    D2D1_COLOR_SPACE_SRGB, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT, ID2D1Bitmap1, ID2D1DeviceContext, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_WORD_WRAPPING_NO_WRAP,
    IDWriteFactory, IDWriteTextFormat,
};
use windows::core::{HSTRING, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use crate::apparence::Apparence;
use crate::chiffres;
use crate::theme::{Couleur, Palette, Tailles, Theme};

/// État d'une application du dock.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Etat {
    Fermee,
    Ouverte,
    Active,
}

/// Application d'exemple : son nom, son identifiant dans le Shell et son état.
struct Application {
    nom: &'static str,
    identifiant: &'static str,
    etat: Etat,
}

const fn application(nom: &'static str, identifiant: &'static str, etat: Etat) -> Application {
    Application {
        nom,
        identifiant,
        etat,
    }
}

/// Applications livrées avec Windows 11 ; celle qui manque sur un poste garde un glyphe neutre.
const APPLICATIONS: [Application; 6] = [
    application("Fichiers", "Microsoft.Windows.Explorer", Etat::Active),
    application("Edge", "MSEdge", Etat::Fermee),
    application(
        "Terminal",
        "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App",
        Etat::Ouverte,
    ),
    application(
        "Calculatrice",
        "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
        Etat::Fermee,
    ),
    application(
        "Lecteur multimédia",
        "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic",
        Etat::Ouverte,
    ),
    application(
        "Paramètres",
        "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel",
        Etat::Fermee,
    ),
];

const DATE: &str = "mer. 14 janv.";
const HEURE: &str = "10:24";

/// Diamètre d'un point des chiffres, en part de leur pas.
const PLEIN: f32 = 0.8;

/// Identifiants des applications du dock, dans l'ordre où `Maquette` attend leurs icônes.
pub fn identifiants() -> impl Iterator<Item = &'static str> {
    APPLICATIONS
        .iter()
        .map(|application| application.identifiant)
}

/// Largeur et hauteur du dock.
#[expect(clippy::cast_precision_loss, reason = "six applications")]
pub fn taille_dock(tailles: &Tailles) -> (f32, f32) {
    let nombre = APPLICATIONS.len() as f32;
    (
        nombre.mul_add(tailles.icone + tailles.ecart, tailles.ecart),
        2.0_f32.mul_add(tailles.ecart, tailles.icone),
    )
}

/// Rayon des coins de la barre : nul quand elle est collée au bord de l'écran.
pub fn rayon_barre(theme: &Theme) -> f32 {
    if theme.tailles.detachement > 0.0 {
        theme.formes.rayon.min(theme.tailles.barre / 2.0)
    } else {
        0.0
    }
}

fn cadre_icone(tailles: &Tailles, gauche: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: gauche,
        top: tailles.ecart,
        right: gauche + tailles.icone,
        bottom: tailles.ecart + tailles.icone,
    }
}

/// Rend un rectangle de même centre que `cadre`, réduit au côté `dessin` sans jamais le dépasser.
fn cadre_dessin(cadre: &D2D_RECT_F, dessin: f32) -> D2D_RECT_F {
    let retrait = ((cadre.right - cadre.left - dessin) / 2.0).max(0.0);
    rentrer(cadre, retrait)
}

fn rentrer(cadre: &D2D_RECT_F, retrait: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: cadre.left + retrait,
        top: cadre.top + retrait,
        right: cadre.right - retrait,
        bottom: cadre.bottom - retrait,
    }
}

/// Place le témoin d'une application au milieu de l'espace sous son icône.
fn temoin(tailles: &Tailles, icone: &D2D_RECT_F, largeur: f32) -> D2D1_ROUNDED_RECT {
    let centre = f32::midpoint(icone.left, icone.right);
    let hauteur = tailles.ecart.mul_add(0.5, icone.bottom);
    let rayon = tailles.temoin / 2.0;
    D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: centre - largeur / 2.0,
            top: hauteur - rayon,
            right: centre + largeur / 2.0,
            bottom: hauteur + rayon,
        },
        radiusX: rayon.min(largeur / 2.0),
        radiusY: rayon,
    }
}

/// Dessine la barre et le dock d'exemple avec un thème.
pub struct Maquette<'a> {
    theme: &'a Theme,
    palette: &'a Palette,
    ecriture: &'a IDWriteFactory,
    icones: &'a [Option<ID2D1Bitmap1>],
}

impl<'a> Maquette<'a> {
    /// `icones` suit l'ordre de `identifiants` ; une icône absente laisse place à un glyphe neutre.
    pub const fn new(
        theme: &'a Theme,
        apparence: &Apparence,
        ecriture: &'a IDWriteFactory,
        icones: &'a [Option<ID2D1Bitmap1>],
    ) -> Self {
        Self {
            theme,
            palette: theme.palette(apparence),
            ecriture,
            icones,
        }
    }

    /// Dessine le contenu du dock, dont le coin haut gauche est à l'origine.
    pub fn dock(&self, contexte: &ID2D1DeviceContext) -> Result<()> {
        let (formes, tailles) = (&self.theme.formes, &self.theme.tailles);
        let encre = pinceau(contexte, self.palette.encre, 1.0)?;
        let accent = pinceau(contexte, self.palette.accent, 1.0)?;
        let tuile = pinceau(contexte, self.palette.tuile, self.theme.matiere.tuile)?;
        let filet = pinceau(contexte, self.palette.filet, self.theme.matiere.filet)?;
        let (largeur, hauteur) = taille_dock(tailles);
        let bord = D2D_RECT_F {
            right: largeur,
            bottom: hauteur,
            ..Default::default()
        };
        self.tracer(contexte, &bord, formes.rayon, &filet);
        let rayon = (formes.rayon - tailles.ecart).max(0.0);
        let mut gauche = tailles.ecart;
        for (rang, application) in APPLICATIONS.iter().enumerate() {
            let cadre = cadre_icone(tailles, gauche);
            gauche = cadre.right + tailles.ecart;
            if application.etat == Etat::Active {
                self.lueur(contexte, &cadre)?;
            }
            if self.theme.matiere.tuile > 0.0 {
                let forme = arrondi(cadre, rayon);
                // SAFETY: le contexte est entre `BeginDraw` et `EndDraw`, la forme vit pendant l'appel.
                unsafe { contexte.FillRoundedRectangle(&raw const forme, &tuile) };
                self.tracer(contexte, &cadre, rayon, &filet);
            }
            let dessin = cadre_dessin(&cadre, tailles.dessin);
            match self.icones.get(rang).and_then(Option::as_ref) {
                // SAFETY: l'image appartient à ce contexte, qui dessine ; le cadre vit pendant l'appel.
                Some(icone) => unsafe {
                    contexte.DrawBitmap(
                        icone,
                        Some(&raw const dessin),
                        1.0,
                        D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                        None,
                        None,
                    );
                },
                None => glyphe_neutre(contexte, &dessin, &encre),
            }
            let (largeur, couleur) = match application.etat {
                Etat::Fermee => continue,
                Etat::Ouverte => (tailles.temoin, &encre),
                Etat::Active => (tailles.temoin_actif, &accent),
            };
            let marque = temoin(tailles, &cadre, largeur);
            // SAFETY: le contexte est entre `BeginDraw` et `EndDraw`, la marque vit pendant l'appel.
            unsafe { contexte.FillRoundedRectangle(&raw const marque, couleur) };
        }
        Ok(())
    }

    /// Dessine le contenu de la barre, dont le coin haut gauche est à l'origine.
    pub fn barre(&self, contexte: &ID2D1DeviceContext, largeur: f32) -> Result<()> {
        let tailles = &self.theme.tailles;
        let encre = pinceau(contexte, self.palette.encre, 1.0)?;
        let filet = pinceau(contexte, self.palette.filet, self.theme.matiere.filet)?;
        if tailles.detachement > 0.0 {
            let bord = D2D_RECT_F {
                right: largeur,
                bottom: tailles.barre,
                ..Default::default()
            };
            self.tracer(contexte, &bord, rayon_barre(self.theme), &filet);
        } else {
            let trait_bas = D2D_RECT_F {
                left: 0.0,
                top: tailles.barre - self.theme.formes.contour,
                right: largeur,
                bottom: tailles.barre,
            };
            // SAFETY: le contexte est entre `BeginDraw` et `EndDraw`, le cadre vit pendant l'appel.
            unsafe { contexte.FillRectangle(&raw const trait_bas, &filet) };
        }
        let mut cadre = D2D_RECT_F {
            left: tailles.marge,
            top: 0.0,
            right: largeur - tailles.marge,
            bottom: tailles.barre,
        };
        if let Some(active) = APPLICATIONS.iter().find(|a| a.etat == Etat::Active) {
            let format = self.format(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            ecrire(contexte, active.nom, &format, &cadre, &encre);
        }
        let format = self.format(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
        if tailles.point > 0.0 {
            cadre.right = self.heure_en_points(contexte, cadre.right, &encre) - tailles.marge;
            ecrire(contexte, DATE, &format, &cadre, &encre);
        } else {
            let texte = format!("{DATE}  {HEURE}");
            ecrire(contexte, &texte, &format, &cadre, &encre);
        }
        Ok(())
    }

    /// Dessine l'heure en matrice de points, calée à `droite`, et rend son bord gauche.
    ///
    /// Le pas et l'origine tombent sur des pixels entiers : sinon chaque point serait flou à sa façon.
    fn heure_en_points(
        &self,
        contexte: &ID2D1DeviceContext,
        droite: f32,
        encre: &ID2D1SolidColorBrush,
    ) -> f32 {
        let mut transformation = Matrix3x2::default();
        // SAFETY: la sortie est une matrice locale valide.
        unsafe { contexte.GetTransform(&raw mut transformation) };
        let echelle = transformation.M11;
        let pas = (self.theme.tailles.point * echelle).round().max(1.0) / echelle;
        let (allumes, colonnes) = chiffres::points(HEURE);
        let aligner = |position: f32| (position * echelle).round() / echelle;
        let gauche = aligner(f32::from(colonnes).mul_add(-pas, droite));
        let haut =
            aligner(f32::from(chiffres::LIGNES).mul_add(-pas, self.theme.tailles.barre) / 2.0);
        let rayon = pas * PLEIN / 2.0;
        for (colonne, ligne) in allumes {
            let point = D2D1_ELLIPSE {
                point: Vector2 {
                    X: (f32::from(colonne) + 0.5).mul_add(pas, gauche),
                    Y: (f32::from(ligne) + 0.5).mul_add(pas, haut),
                },
                radiusX: rayon,
                radiusY: rayon,
            };
            // SAFETY: le contexte est entre `BeginDraw` et `EndDraw`, le point vit pendant l'appel.
            unsafe { contexte.FillEllipse(&raw const point, encre) };
        }
        gauche
    }

    /// Trace le contour d'une forme, tout entier à l'intérieur de `cadre`.
    fn tracer(
        &self,
        contexte: &ID2D1DeviceContext,
        cadre: &D2D_RECT_F,
        rayon: f32,
        filet: &ID2D1SolidColorBrush,
    ) {
        let contour = self.theme.formes.contour;
        if contour <= 0.0 || self.theme.matiere.filet <= 0.0 {
            return;
        }
        let forme = arrondi(
            rentrer(cadre, contour / 2.0),
            (rayon - contour / 2.0).max(0.0),
        );
        // SAFETY: le contexte est entre `BeginDraw` et `EndDraw`, la forme vit pendant l'appel.
        unsafe { contexte.DrawRoundedRectangle(&raw const forme, filet, contour, None) };
    }

    /// Pose derrière l'icône active un halo de la couleur d'accent, qui s'éteint avant l'icône voisine.
    fn lueur(&self, contexte: &ID2D1DeviceContext, cadre: &D2D_RECT_F) -> Result<()> {
        let opacite = self.theme.matiere.lueur;
        if opacite <= 0.0 {
            return Ok(());
        }
        let rayon = self.theme.tailles.icone / 2.0 + self.theme.tailles.ecart;
        let paliers = [(0.0, opacite), (1.0, 0.0)].map(|(position, alpha)| D2D1_GRADIENT_STOP {
            position,
            color: teinter(self.palette.accent, alpha),
        });
        // SAFETY: les paliers vivent pendant l'appel, qui les copie.
        let degrade = unsafe {
            contexte.CreateGradientStopCollection(
                &paliers,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_BUFFER_PRECISION_8BPC_UNORM,
                D2D1_EXTEND_MODE_CLAMP,
                D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
            )
        }?;
        let halo = D2D1_ELLIPSE {
            point: Vector2 {
                X: f32::midpoint(cadre.left, cadre.right),
                Y: f32::midpoint(cadre.top, cadre.bottom),
            },
            radiusX: rayon,
            radiusY: rayon,
        };
        let reglages = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
            center: halo.point,
            gradientOriginOffset: Vector2::default(),
            radiusX: rayon,
            radiusY: rayon,
        };
        // SAFETY: les réglages vivent pendant l'appel, le dégradé vient de ce contexte.
        let brosse =
            unsafe { contexte.CreateRadialGradientBrush(&raw const reglages, None, &degrade) }?;
        // SAFETY: le contexte est entre `BeginDraw` et `EndDraw`, le halo vit pendant l'appel.
        unsafe { contexte.FillEllipse(&raw const halo, &brosse) };
        Ok(())
    }

    fn format(&self, alignement: DWRITE_TEXT_ALIGNMENT) -> Result<IDWriteTextFormat> {
        let polices = &self.theme.polices;
        // SAFETY: les chaînes vivent pendant l'appel, `None` désigne les polices du système.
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
        // SAFETY: le format vient d'être créé et n'est partagé avec personne.
        unsafe { format.SetTextAlignment(alignement) }?;
        // SAFETY: idem.
        unsafe { format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER) }?;
        // SAFETY: idem.
        unsafe { format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP) }?;
        Ok(format)
    }
}

const fn arrondi(rect: D2D_RECT_F, rayon: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect,
        radiusX: rayon,
        radiusY: rayon,
    }
}

/// Dessine une petite fenêtre au trait, à la place d'une icône introuvable.
fn glyphe_neutre(contexte: &ID2D1DeviceContext, cadre: &D2D_RECT_F, encre: &ID2D1SolidColorBrush) {
    // Proportions du glyphe : elles suivent le côté de l'icône, seul réglage du thème.
    let cote = cadre.right - cadre.left;
    let trait_ = cote / 16.0;
    let fenetre = arrondi(rentrer(cadre, cote / 8.0), cote / 8.0);
    // SAFETY: le contexte est entre `BeginDraw` et `EndDraw`, la forme vit pendant l'appel.
    unsafe { contexte.DrawRoundedRectangle(&raw const fenetre, encre, trait_, None) };
    let titre = D2D_RECT_F {
        top: fenetre.rect.top + cote / 5.0,
        bottom: fenetre.rect.top + cote / 5.0 + trait_,
        ..fenetre.rect
    };
    // SAFETY: idem.
    unsafe { contexte.FillRectangle(&raw const titre, encre) };
}

fn teinter(couleur: Couleur, opacite: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        a: opacite,
        ..couleur.direct2d()
    }
}

fn pinceau(
    contexte: &ID2D1DeviceContext,
    couleur: Couleur,
    opacite: f32,
) -> Result<ID2D1SolidColorBrush> {
    let couleur = teinter(couleur, opacite);
    // SAFETY: la couleur vit pendant l'appel.
    unsafe { contexte.CreateSolidColorBrush(&raw const couleur, None) }
}

fn ecrire(
    contexte: &ID2D1DeviceContext,
    texte: &str,
    format: &IDWriteTextFormat,
    cadre: &D2D_RECT_F,
    pinceau: &ID2D1SolidColorBrush,
) {
    let texte = HSTRING::from(texte);
    // SAFETY: le contexte est entre `BeginDraw` et `EndDraw`, texte et cadre vivent pendant l'appel.
    unsafe {
        contexte.DrawText(
            &texte,
            format,
            &raw const *cadre,
            pinceau,
            D2D1_DRAW_TEXT_OPTIONS_NONE,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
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
        temoin_actif: 14.0,
        dessin: 32.0,
        detachement: 0.0,
        point: 0.0,
        ombre: 0.0,
    };

    #[test]
    fn le_dock_entoure_ses_icones_du_meme_ecart() {
        let (largeur, hauteur) = taille_dock(&TAILLES);
        assert_eq!((largeur, hauteur), (296.0, 56.0));
        let derniere = cadre_icone(&TAILLES, 5.0_f32.mul_add(48.0, 8.0));
        assert_eq!((derniere.right, derniere.bottom), (288.0, 48.0));
    }

    #[test]
    fn le_temoin_est_centre_sous_l_icone() {
        let icone = cadre_icone(&TAILLES, 8.0);
        let rond = temoin(&TAILLES, &icone, TAILLES.temoin);
        assert_eq!((rond.rect.left, rond.rect.right), (26.0, 30.0));
        assert_eq!((rond.rect.top, rond.rect.bottom), (50.0, 54.0));
        assert_eq!((rond.radiusX, rond.radiusY), (2.0, 2.0));
        let pastille = temoin(&TAILLES, &icone, TAILLES.temoin_actif);
        assert_eq!((pastille.rect.left, pastille.rect.right), (21.0, 35.0));
        assert_eq!((pastille.radiusX, pastille.radiusY), (2.0, 2.0));
    }

    #[test]
    fn le_dessin_reste_centre_dans_sa_case_sans_la_depasser() {
        let case = cadre_icone(&TAILLES, 8.0);
        let dessin = cadre_dessin(&case, 32.0);
        assert_eq!((dessin.left, dessin.top), (12.0, 12.0));
        assert_eq!((dessin.right, dessin.bottom), (44.0, 44.0));
        assert_eq!(cadre_dessin(&case, 100.0), case);
    }
}
