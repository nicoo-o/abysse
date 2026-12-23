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
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS,
    DWRITE_WORD_WRAPPING_NO_WRAP, IDWriteFactory, IDWriteTextFormat,
};
use windows::core::{HSTRING, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use crate::apparence::Apparence;
use crate::chiffres;
use crate::theme::{Couleur, Palette, Tailles, Theme};

/// État d'une application du dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Etat {
    Fermee,
    Ouverte,
    Active,
}

/// Application d'exemple : son nom, son identifiant dans le Shell et son état.
pub(crate) struct Application {
    nom: &'static str,
    identifiant: &'static str,
    pub(crate) etat: Etat,
}

const fn application(nom: &'static str, identifiant: &'static str, etat: Etat) -> Application {
    Application {
        nom,
        identifiant,
        etat,
    }
}

/// Applications livrées avec Windows 11 ; celle qui manque sur un poste garde un glyphe neutre.
pub(crate) const APPLICATIONS: [Application; 6] = [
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

/// Morceau de verre d'une surface, en DIP depuis le coin haut gauche de celle-ci.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Morceau {
    pub cadre: D2D_RECT_F,
    pub rayon: f32,
}

impl Morceau {
    /// `rayon` se réduit à la moitié du plus petit côté : au-delà, le morceau est une gélule.
    fn new(cadre: D2D_RECT_F, rayon: f32) -> Self {
        let cote = (cadre.right - cadre.left).min(cadre.bottom - cadre.top);
        Self {
            cadre,
            rayon: rayon.min(cote / 2.0),
        }
    }

    /// Dit si un point est dans la forme, à `marge` au moins de son contour.
    fn contient(&self, x: f32, y: f32, marge: f32) -> bool {
        let rayon = (self.rayon - marge).max(0.0);
        let coeur = rentrer(&self.cadre, marge + rayon);
        let ecart_x = (coeur.left - x).max(x - coeur.right).max(0.0);
        let ecart_y = (coeur.top - y).max(y - coeur.bottom).max(0.0);
        ecart_x.hypot(ecart_y) <= rayon
    }
}

/// Rend les morceaux de verre du dock : un plateau, ou une bulle par application.
pub fn morceaux_dock(theme: &Theme) -> Vec<Morceau> {
    let tailles = &theme.tailles;
    if theme.formes.bulles {
        let pas = tailles.icone + tailles.ecart;
        return (0_u8..)
            .zip(&APPLICATIONS)
            .map(|(rang, _)| {
                let cadre = cadre_icone(tailles, f32::from(rang).mul_add(pas, tailles.ecart));
                Morceau::new(cadre, theme.formes.rayon)
            })
            .collect();
    }
    let (right, bottom) = taille_dock(tailles);
    let plateau = D2D_RECT_F {
        right,
        bottom,
        ..Default::default()
    };
    vec![Morceau::new(plateau, theme.formes.rayon)]
}

pub(crate) fn cadre_icone(tailles: &Tailles, gauche: f32) -> D2D_RECT_F {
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

/// Place le témoin d'une application sous le milieu de son icône, centré à cette hauteur.
fn temoin(tailles: &Tailles, icone: &D2D_RECT_F, hauteur: f32, largeur: f32) -> D2D1_ROUNDED_RECT {
    let centre = f32::midpoint(icone.left, icone.right);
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
    /// Application dont la barre porte le nom.
    active: Option<&'static str>,
}

impl<'a> Maquette<'a> {
    /// `icones` suit l'ordre de `identifiants` ; une icône absente laisse place à un glyphe neutre.
    pub fn new(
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
            active: APPLICATIONS
                .iter()
                .find(|application| application.etat == Etat::Active)
                .map(|application| application.nom),
        }
    }

    /// Fait porter à la barre le nom de l'application `rang`.
    pub(crate) fn au_nom_de(self, rang: usize) -> Self {
        Self {
            active: APPLICATIONS.get(rang).map(|application| application.nom),
            ..self
        }
    }

    /// Dessine le contenu du dock, dont le coin haut gauche est à l'origine.
    pub fn dock(&self, contexte: &ID2D1DeviceContext) -> Result<()> {
        self.plateau(contexte)?;
        let tailles = &self.theme.tailles;
        let mut gauche = tailles.ecart;
        for (rang, application) in APPLICATIONS.iter().enumerate() {
            let cadre = cadre_icone(tailles, gauche);
            gauche = cadre.right + tailles.ecart;
            if application.etat == Etat::Active {
                self.lueur(contexte, &cadre)?;
            }
            self.icone(contexte, rang, &cadre)?;
            self.marque(contexte, application.etat, &cadre)?;
        }
        Ok(())
    }

    /// Dessine ce qui reste immobile sous les icônes : la grille et le contour du verre.
    pub(crate) fn plateau(&self, contexte: &ID2D1DeviceContext) -> Result<()> {
        let filet = pinceau(contexte, self.palette.filet, self.theme.matiere.filet)?;
        for morceau in morceaux_dock(self.theme) {
            self.graver(contexte, &morceau)?;
            self.tracer(contexte, &morceau.cadre, morceau.rayon, &filet);
        }
        Ok(())
    }

    /// Dessine l'icône de l'application `rang`, et sa tuile si le thème en veut une.
    pub(crate) fn icone(
        &self,
        contexte: &ID2D1DeviceContext,
        rang: usize,
        cadre: &D2D_RECT_F,
    ) -> Result<()> {
        let (formes, tailles, matiere) =
            (&self.theme.formes, &self.theme.tailles, &self.theme.matiere);
        if matiere.tuile > 0.0 {
            let tuile = pinceau(contexte, self.palette.tuile, matiere.tuile)?;
            let filet = pinceau(contexte, self.palette.filet, matiere.filet)?;
            // Une tuile suit l'arrondi de son plateau ; dans une bulle, elle en prend la forme entière.
            let rayon = if formes.bulles {
                formes.rayon
            } else {
                (formes.rayon - tailles.ecart).max(0.0)
            };
            let forme = arrondi(*cadre, rayon);
            // SAFETY: le contexte est entre `BeginDraw` et `EndDraw`, la forme vit pendant l'appel.
            unsafe { contexte.FillRoundedRectangle(&raw const forme, &tuile) };
            self.tracer(contexte, cadre, rayon, &filet);
        }
        let dessin = cadre_dessin(cadre, tailles.dessin);
        match self.icones.get(rang).and_then(Option::as_ref) {
            // SAFETY: l'image appartient au périphérique de ce contexte, qui dessine ; le cadre vit pendant l'appel.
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
            None => {
                let encre = pinceau(contexte, self.palette.encre, 1.0)?;
                glyphe_neutre(contexte, &dessin, &encre);
            }
        }
        Ok(())
    }

    /// Dessine sous une icône le témoin de son état : rien, un point ou un trait.
    pub(crate) fn marque(
        &self,
        contexte: &ID2D1DeviceContext,
        etat: Etat,
        cadre: &D2D_RECT_F,
    ) -> Result<()> {
        let tailles = &self.theme.tailles;
        let (largeur, couleur) = match etat {
            Etat::Fermee => return Ok(()),
            Etat::Ouverte => (tailles.temoin, self.palette.encre),
            Etat::Active => (tailles.temoin_actif, self.palette.accent),
        };
        // Une bulle garde son témoin dans le verre, près de l'icône : plus bas, le rond se resserre.
        let hauteur = if self.theme.formes.bulles {
            cadre_dessin(cadre, tailles.dessin).bottom + tailles.temoin
        } else {
            tailles.ecart.mul_add(0.5, cadre.bottom)
        };
        let marque = temoin(tailles, cadre, hauteur, largeur);
        let pinceau = pinceau(contexte, couleur, 1.0)?;
        // SAFETY: le contexte est entre `BeginDraw` et `EndDraw`, la marque vit pendant l'appel.
        unsafe { contexte.FillRoundedRectangle(&raw const marque, &pinceau) };
        Ok(())
    }

    /// Rend les morceaux de verre de la barre : un seul, ou deux îlots à la largeur de leur texte.
    ///
    /// `echelle` est le nombre de pixels par DIP : les bords des îlots tombent sur des pixels entiers.
    pub fn morceaux_barre(&self, largeur: f32, echelle: f32) -> Result<Vec<Morceau>> {
        let tailles = &self.theme.tailles;
        // Collée au bord de l'écran, la barre n'a pas de coins ; un îlot en a toujours.
        let rayon = if tailles.detachement > 0.0 || self.theme.formes.ilots {
            self.theme.formes.rayon
        } else {
            0.0
        };
        let morceau = |left, right| {
            let cadre = D2D_RECT_F {
                left,
                top: 0.0,
                right,
                bottom: tailles.barre,
            };
            Morceau::new(cadre, rayon)
        };
        if !self.theme.formes.ilots {
            return Ok(vec![morceau(0.0, largeur)]);
        }
        let aligner = |position: f32| (position * echelle).round() / echelle;
        let heure = if tailles.point > 0.0 {
            let (_, colonnes) = chiffres::points(HEURE);
            let points = f32::from(colonnes) * pas_entier(tailles.point, echelle);
            self.mesurer(DATE)? + tailles.marge + points
        } else {
            self.mesurer(&format!("{DATE}  {HEURE}"))?
        };
        let mut morceaux = Vec::new();
        if let Some(nom) = self.active {
            let nom = self.mesurer(nom)?;
            morceaux.push(morceau(0.0, aligner(2.0_f32.mul_add(tailles.marge, nom))));
        }
        let gauche = aligner(2.0_f32.mul_add(-tailles.marge, largeur - heure));
        morceaux.push(morceau(gauche, largeur));
        Ok(morceaux)
    }

    /// Largeur d'un texte écrit dans la police du thème.
    fn mesurer(&self, texte: &str) -> Result<f32> {
        let format = self.format(DWRITE_TEXT_ALIGNMENT_LEADING)?;
        let texte: Vec<u16> = texte.encode_utf16().collect();
        // SAFETY: texte et format vivent pendant l'appel ; sans retour à la ligne, la largeur maximale ne joue pas.
        let trace = unsafe { self.ecriture.CreateTextLayout(&texte, &format, 0.0, 0.0) }?;
        let mut mesures = DWRITE_TEXT_METRICS::default();
        // SAFETY: la sortie est une structure locale valide.
        unsafe { trace.GetMetrics(&raw mut mesures) }?;
        Ok(mesures.widthIncludingTrailingWhitespace)
    }

    /// Grave dans un morceau de verre une grille de points de la couleur du texte.
    fn graver(&self, contexte: &ID2D1DeviceContext, morceau: &Morceau) -> Result<()> {
        let (pas, opacite) = (self.theme.tailles.grille, self.theme.matiere.grille);
        if pas <= 0.0 || opacite <= 0.0 {
            return Ok(());
        }
        let encre = pinceau(contexte, self.palette.encre, opacite)?;
        let echelle = facteur(contexte);
        let pas = pas_entier(pas, echelle);
        // Le rayon suit le pas, et la grille se centre : elle s'arrête à la même distance des deux bords.
        let rayon = pas * self.theme.formes.grain / 2.0;
        let cadre = &morceau.cadre;
        let rangees = |debut: f32, fin: f32| {
            let nombre = ((fin - debut) / pas).floor();
            let depart = (nombre - 1.0)
                .mul_add(-pas, fin - debut)
                .mul_add(0.5, debut);
            let depart = (depart * echelle).round() / echelle;
            (0_u16..)
                .map(f32::from)
                .take_while(move |rang| *rang < nombre)
                .map(move |rang| rang.mul_add(pas, depart))
        };
        for y in rangees(cadre.top, cadre.bottom) {
            for x in rangees(cadre.left, cadre.right) {
                if !morceau.contient(x, y, pas / 2.0) {
                    continue;
                }
                let grain = D2D1_ELLIPSE {
                    point: Vector2 { X: x, Y: y },
                    radiusX: rayon,
                    radiusY: rayon,
                };
                // SAFETY: le contexte est entre `BeginDraw` et `EndDraw`, le grain vit pendant l'appel.
                unsafe { contexte.FillEllipse(&raw const grain, &encre) };
            }
        }
        Ok(())
    }

    /// Dessine le contenu de la barre, dont le coin haut gauche est à l'origine.
    pub fn barre(&self, contexte: &ID2D1DeviceContext, largeur: f32) -> Result<()> {
        let tailles = &self.theme.tailles;
        let encre = pinceau(contexte, self.palette.encre, 1.0)?;
        let filet = pinceau(contexte, self.palette.filet, self.theme.matiere.filet)?;
        let morceaux = self.morceaux_barre(largeur, facteur(contexte))?;
        for morceau in &morceaux {
            self.graver(contexte, morceau)?;
        }
        if tailles.detachement > 0.0 || self.theme.formes.ilots {
            for morceau in &morceaux {
                self.tracer(contexte, &morceau.cadre, morceau.rayon, &filet);
            }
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
        if let Some(nom) = self.active {
            let format = self.format(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            ecrire(contexte, nom, &format, &cadre, &encre);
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
        let echelle = facteur(contexte);
        let pas = pas_entier(self.theme.tailles.point, echelle);
        let (allumes, colonnes) = chiffres::points(HEURE);
        let aligner = |position: f32| (position * echelle).round() / echelle;
        let gauche = aligner(f32::from(colonnes).mul_add(-pas, droite));
        let haut =
            aligner(f32::from(chiffres::LIGNES).mul_add(-pas, self.theme.tailles.barre) / 2.0);
        let rayon = pas * self.theme.formes.plein / 2.0;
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
    pub(crate) fn lueur(&self, contexte: &ID2D1DeviceContext, cadre: &D2D_RECT_F) -> Result<()> {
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

/// Nombre de pixels par DIP du dessin en cours.
fn facteur(contexte: &ID2D1DeviceContext) -> f32 {
    let mut transformation = Matrix3x2::default();
    // SAFETY: la sortie est une matrice locale valide.
    unsafe { contexte.GetTransform(&raw mut transformation) };
    transformation.M11
}

/// Arrondit un pas de points à un nombre entier de pixels, sans jamais l'annuler.
fn pas_entier(pas: f32, echelle: f32) -> f32 {
    (pas * echelle).round().max(1.0) / echelle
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
    // Un dessin, comme les icônes qu'il remplace : ses proportions suivent leur côté et ne se règlent pas.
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
        chute: 0.0,
        flou: 0.0,
        bord: 0.0,
        refraction: 0.0,
        grille: 0.0,
        survol: 40.0,
        rebond: 0.0,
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
        let rond = temoin(&TAILLES, &icone, 52.0, TAILLES.temoin);
        assert_eq!((rond.rect.left, rond.rect.right), (26.0, 30.0));
        assert_eq!((rond.rect.top, rond.rect.bottom), (50.0, 54.0));
        assert_eq!((rond.radiusX, rond.radiusY), (2.0, 2.0));
        let pastille = temoin(&TAILLES, &icone, 52.0, TAILLES.temoin_actif);
        assert_eq!((pastille.rect.left, pastille.rect.right), (21.0, 35.0));
        assert_eq!((pastille.radiusX, pastille.radiusY), (2.0, 2.0));
    }

    #[test]
    fn un_morceau_trop_arrondi_devient_une_gelule() {
        let cadre = D2D_RECT_F {
            right: 100.0,
            bottom: 40.0,
            ..Default::default()
        };
        let gelule = Morceau::new(cadre, 64.0);
        assert_eq!(gelule.rayon, 20.0);
        assert!(gelule.contient(50.0, 5.0, 4.0));
        assert!(!gelule.contient(50.0, 3.0, 4.0));
        assert!(gelule.contient(6.0, 20.0, 4.0));
        assert!(!gelule.contient(5.0, 5.0, 0.0));
    }

    #[test]
    fn les_bulles_couvrent_chaque_icone() {
        let mut theme = Theme::defaut();
        assert_eq!(morceaux_dock(&theme).len(), 1);
        theme.formes.bulles = true;
        let bulles = morceaux_dock(&theme);
        assert_eq!(bulles.len(), APPLICATIONS.len());
        let (largeur, _) = taille_dock(&theme.tailles);
        let derniere = bulles.last().map(|bulle| bulle.cadre.right);
        assert_eq!(derniere, Some(largeur - theme.tailles.ecart));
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
