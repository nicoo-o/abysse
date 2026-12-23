//! Vrai verre : un morceau d'écran capturé par `Oeil`, flouté, avivé, courbé près des bords, et la lumière de son contour.

use std::cell::{Cell, RefCell};

use windows::Graphics::{RectInt32, SizeInt32};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_POINT_2U, D2D_RECT_F, D2D_RECT_U, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED,
    D2D1_BORDER_MODE_HARD, D2D1_COLORMATRIX_ALPHA_MODE_STRAIGHT, D2D1_COMPOSITE_MODE_PLUS,
    D2D1_COMPOSITE_MODE_SOURCE_COPY, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1Border, CLSID_D2D1ColorMatrix, CLSID_D2D1Composite, CLSID_D2D1Crop,
    CLSID_D2D1DisplacementMap, CLSID_D2D1GaussianBlur, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_CPU_READ, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1, D2D1_BORDER_EDGE_MODE_CLAMP, D2D1_BORDER_PROP_EDGE_MODE_X,
    D2D1_BORDER_PROP_EDGE_MODE_Y, D2D1_CHANNEL_SELECTOR_G, D2D1_CHANNEL_SELECTOR_R,
    D2D1_COLORMATRIX_PROP_ALPHA_MODE, D2D1_COLORMATRIX_PROP_COLOR_MATRIX, D2D1_COMPOSITE_PROP_MODE,
    D2D1_CROP_PROP_RECT, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DISPLACEMENTMAP_PROP_SCALE,
    D2D1_DISPLACEMENTMAP_PROP_X_CHANNEL_SELECT, D2D1_DISPLACEMENTMAP_PROP_Y_CHANNEL_SELECT,
    D2D1_GAUSSIANBLUR_PROP_BORDER_MODE, D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION,
    D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_MAP_OPTIONS_READ, D2D1_PROPERTY_TYPE_ENUM,
    D2D1_PROPERTY_TYPE_FLOAT, D2D1_PROPERTY_TYPE_MATRIX_5X4, D2D1_PROPERTY_TYPE_VECTOR4,
    ID2D1Bitmap1, ID2D1DeviceContext, ID2D1Effect, ID2D1Image,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_UNORM,
};
use windows::Win32::Graphics::Dxgi::IDXGISurface;
use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
use windows::core::{GUID, Interface, Result};

use crate::atelier::Atelier;
use crate::fenetre::Echelle;
use crate::oeil::Vue;
use crate::photo::image;
use crate::surface::Surface;
use crate::theme::Theme;
use crate::verre::{self, Forme};

/// Un verre et tout ce qu'il faut pour le redessiner sans rien créer de neuf.
///
/// Rectangle plein : `Fond` le découpe et le teinte.
pub struct Vitre {
    contexte: ID2D1DeviceContext,
    /// Morceau d'écran sous le verre, plus large que lui de chaque côté pour que le flou ait de quoi se nourrir.
    fond: ID2D1Bitmap1,
    /// Ce qu'on voit à travers, de la taille exacte du verre.
    vu: ID2D1Bitmap1,
    /// Copie de `fond` lisible par le processeur, et ce qu'elle contenait au dernier dessin.
    temoin: ID2D1Bitmap1,
    connu: RefCell<Vec<u8>>,
    resultat: ID2D1Image,
    /// Partie de `fond` qui tombe dans l'écran, ou `None` si le verre en est sorti.
    visible: Option<D2D_RECT_U>,
    /// Coin de `fond` et taille, en pixels de l'écran capturé.
    morceau: RectInt32,
    marge: i32,
    surface: Surface,
    lumiere: Surface,
    echelle: Echelle,
    prete: Cell<bool>,
}

impl Vitre {
    /// Verre de `taille` pixels, dont le coin est en `coin` dans un écran de `ecran` pixels.
    pub fn creer(
        atelier: &Atelier,
        theme: &Theme,
        echelle: Echelle,
        coin: (i32, i32),
        taille: SizeInt32,
        rayon: i32,
        ecran: SizeInt32,
    ) -> Result<Self> {
        let facteur = echelle.dip(1).recip();
        // SAFETY: périphérique vivant.
        let contexte = unsafe {
            atelier
                .gpu()
                .d2d()
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
        }?;
        let flou = theme.tailles.flou * facteur;
        let marge = (3.0 * flou).ceil() as i32;
        let large = taille.Width + 2 * marge;
        let haut = taille.Height + 2 * marge;
        let morceau = RectInt32 {
            X: coin.0 - marge,
            Y: coin.1 - marge,
            Width: large,
            Height: haut,
        };
        let visible = visible(morceau, ecran);
        let grand = non_signee(large, haut);
        let petit = non_signee(taille.Width, taille.Height);

        let forme = Forme {
            x: 0,
            y: 0,
            largeur: taille.Width,
            hauteur: taille.Height,
            rayon: rayon.min(taille.Width / 2).min(taille.Height / 2) as f32,
        };
        let bord = theme.tailles.bord * facteur;
        let bande = forme.bande(bord);
        // 0,5 veut dire « sans décalage ». Seize bits, car huit laisseraient des marches de plus d'un demi-pixel.
        let carte: Vec<u8> = (0..haut)
            .flat_map(|y| (0..large).map(move |x| (x - marge, y - marge)))
            .flat_map(|(x, y)| {
                let (distance, normale) = forme.contour(x, y);
                let pente = if distance < 0.0 {
                    0.0
                } else {
                    verre::courbure(distance, bande)
                };
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "valeur entre 0 et 1"
                )]
                let coder = |v: f32| ((0.5 - v * pente / 2.0) * 65535.0).round() as u16;
                [coder(normale.0), coder(normale.1), 0, u16::MAX]
            })
            .flat_map(u16::to_ne_bytes)
            .collect();
        let carte = remplie(
            &contexte,
            grand,
            DXGI_FORMAT_R16G16B16A16_UNORM,
            &carte,
            grand.width * 8,
        )?;
        let fond = image(&contexte, grand, D2D1_BITMAP_OPTIONS_NONE)?;
        let vu = image(&contexte, petit, D2D1_BITMAP_OPTIONS_TARGET)?;
        let temoin = image(
            &contexte,
            grand,
            D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        )?;

        // Au bord de l'écran, le flou prolonge les derniers pixels au lieu de mêler du noir.
        let coupe = effet(&contexte, &CLSID_D2D1Crop, &[&fond.cast()?])?;
        rectangle(&coupe, D2D1_CROP_PROP_RECT.0, visible.unwrap_or_default())?;
        let prolonge = effet(&contexte, &CLSID_D2D1Border, &[&sortie(&coupe)?])?;
        for sens in [D2D1_BORDER_PROP_EDGE_MODE_X, D2D1_BORDER_PROP_EDGE_MODE_Y] {
            choix(&prolonge, sens.0, D2D1_BORDER_EDGE_MODE_CLAMP.0)?;
        }
        let floute = effet(&contexte, &CLSID_D2D1GaussianBlur, &[&sortie(&prolonge)?])?;
        flottant(&floute, D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0, flou)?;
        choix(
            &floute,
            D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0,
            D2D1_BORDER_MODE_HARD.0,
        )?;
        let s = theme.matiere.saturation;
        let part = |clarte: f32, propre: usize| {
            let mut ligne = [-s * clarte, -s * clarte, -s * clarte, 0.0];
            ligne[propre] += 1.0 + s;
            ligne
        };
        let vif = couleurs(
            &contexte,
            &sortie(&floute)?,
            [
                part(0.2126, 0),
                part(0.7152, 1),
                part(0.0722, 2),
                [0.0, 0.0, 0.0, 1.0],
                [0.0; 4],
            ],
        )?;
        let vif = sortie(&vif)?;
        let carte: ID2D1Image = carte.cast()?;
        // La carte va de -0,5 à 0,5 : le plus fort décalage vaut la moitié de la force.
        let force = 2.0 * theme.tailles.refraction * facteur;
        let dispersion = theme.matiere.dispersion;
        let mut canaux = Vec::new();
        for (canal, part) in [1.0 - dispersion, 1.0, 1.0 + dispersion]
            .into_iter()
            .enumerate()
        {
            let deforme = effet(&contexte, &CLSID_D2D1DisplacementMap, &[&vif, &carte])?;
            choix(
                &deforme,
                D2D1_DISPLACEMENTMAP_PROP_X_CHANNEL_SELECT.0,
                D2D1_CHANNEL_SELECTOR_R.0,
            )?;
            choix(
                &deforme,
                D2D1_DISPLACEMENTMAP_PROP_Y_CHANNEL_SELECT.0,
                D2D1_CHANNEL_SELECTOR_G.0,
            )?;
            flottant(&deforme, D2D1_DISPLACEMENTMAP_PROP_SCALE.0, force * part)?;
            let mut lignes = [[0.0; 4]; 5];
            lignes[canal][canal] = 1.0;
            // Un seul canal porte l'opacité, pour que l'addition rende 1.
            lignes[3][3] = if canal == 1 { 1.0 } else { 0.0 };
            canaux.push(sortie(&couleurs(&contexte, &sortie(&deforme)?, lignes)?)?);
        }
        let somme = effet(
            &contexte,
            &CLSID_D2D1Composite,
            &[&canaux[0], &canaux[1], &canaux[2]],
        )?;
        choix(
            &somme,
            D2D1_COMPOSITE_PROP_MODE.0,
            D2D1_COMPOSITE_MODE_PLUS.0,
        )?;

        let eclat: Vec<u8> = verre::eclairer(
            (taille.Width, taille.Height),
            &[forme],
            theme.matiere.reflet,
            theme.formes.contour * facteur,
            bord,
        )
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
        let lumiere = Surface::creer(atelier, taille.Width, taille.Height)?;
        lumiere.dessiner_ou_echouer(atelier, echelle, |contexte| {
            let eclat = remplie(
                contexte,
                petit,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                &eclat,
                petit.width * 4,
            )?;
            poser(contexte, &eclat, echelle, taille);
            Ok(())
        })?;
        Ok(Self {
            resultat: sortie(&somme)?,
            contexte,
            fond,
            vu,
            temoin,
            connu: RefCell::default(),
            visible,
            morceau,
            marge,
            surface: Surface::creer(atelier, taille.Width, taille.Height)?,
            lumiere,
            echelle,
            prete: Cell::new(false),
        })
    }

    /// Ce qu'on voit à travers le verre.
    pub const fn surface(&self) -> &Surface {
        &self.surface
    }

    /// La lumière du contour, dessinée une fois pour toutes.
    pub const fn lumiere(&self) -> &Surface {
        &self.lumiere
    }

    /// Faux tant qu'aucune image de l'écran n'est dessinée.
    pub const fn est_prete(&self) -> bool {
        self.prete.get()
    }

    /// Redessine le verre si ce qu'il recouvre a changé. Rend vrai s'il l'a fait.
    pub fn refleter(&self, atelier: &Atelier, vue: &Vue) -> Result<bool> {
        let Some(visible) = self.visible else {
            return Ok(false);
        };
        // La première image sert toujours : ses zones changées ne disent rien de ce que ce verre a manqué.
        if self.est_prete() && !touche(&vue.zones, self.morceau) {
            return Ok(false);
        }
        let source = self.ouvrir(vue)?;
        if !self.prendre(&source, visible)? {
            return Ok(false);
        }
        self.traverser()?;
        let taille = self.surface.taille();
        self.surface
            .dessiner_ou_echouer(atelier, self.echelle, |contexte| {
                poser(contexte, &self.vu, self.echelle, taille);
                Ok(())
            })?;
        self.prete.set(true);
        Ok(true)
    }

    /// L'image de l'écran, telle que Direct2D la lit.
    fn ouvrir(&self, vue: &Vue) -> Result<ID2D1Bitmap1> {
        let acces: IDirect3DDxgiInterfaceAccess = vue.trame.Surface()?.cast()?;
        // SAFETY: la surface d'une capture est une texture à deux dimensions.
        let source: IDXGISurface = unsafe { acces.GetInterface() }?;
        // Le même format que `fond` : `CopyFromBitmap` en refuse deux différents.
        let proprietes = proprietes(DXGI_FORMAT_B8G8R8A8_UNORM);
        // SAFETY: surface du même périphérique, tenue par l'image rendue ; `proprietes` vit pendant l'appel.
        unsafe {
            self.contexte
                .CreateBitmapFromDxgiSurface(&source, Some(&raw const proprietes))
        }
    }

    /// Copie le morceau d'écran, de carte à carte. Rend faux s'il n'a pas changé depuis le dernier dessin.
    ///
    /// Dessiner le verre fait envoyer une image de plus par Windows, qui compte notre fenêtre dans les zones changées
    /// alors qu'elle est exclue de l'image. Sans cette comparaison, le verre se redessinerait sans fin.
    fn prendre(&self, ecran: &ID2D1Bitmap1, visible: D2D_RECT_U) -> Result<bool> {
        let dans_ecran = |v: u32, coin: i32| v.saturating_add_signed(coin);
        let zone = D2D_RECT_U {
            left: dans_ecran(visible.left, self.morceau.X),
            top: dans_ecran(visible.top, self.morceau.Y),
            right: dans_ecran(visible.right, self.morceau.X),
            bottom: dans_ecran(visible.bottom, self.morceau.Y),
        };
        let origine = D2D_POINT_2U {
            x: visible.left,
            y: visible.top,
        };
        // SAFETY: `visible` borne la zone à l'écran comme à `fond` ; les deux structures vivent pendant l'appel.
        unsafe {
            self.fond
                .CopyFromBitmap(Some(&raw const origine), ecran, Some(&raw const zone))
        }?;
        // SAFETY: images de même taille et de même format ; `visible` tient dans les deux.
        unsafe {
            self.temoin.CopyFromBitmap(
                Some(&raw const origine),
                &self.fond,
                Some(&raw const visible),
            )
        }?;
        // SAFETY: image créée lisible, sans autre accès en cours.
        let lu = unsafe { self.temoin.Map(D2D1_MAP_OPTIONS_READ) }?;
        let pas = lu.pitch as usize;
        let haut = self.morceau.Height.cast_unsigned() as usize;
        // SAFETY: `Map` rend `haut` lignes de `pas` octets, la dernière au moins jusqu'à la largeur utile, qui borne
        // `visible.right`. Elles restent valides jusqu'à `Unmap`.
        let octets = unsafe {
            std::slice::from_raw_parts(
                lu.bits,
                pas * (haut - 1) + self.morceau.Width.cast_unsigned() as usize * 4,
            )
        };
        let lignes = || {
            octets
                .chunks(pas)
                .take(visible.bottom as usize)
                .skip(visible.top as usize)
                .map(|ligne| &ligne[visible.left as usize * 4..visible.right as usize * 4])
        };
        let large = (visible.right - visible.left) as usize * 4;
        let mut connu = self.connu.borrow_mut();
        let change = connu.is_empty() || !lignes().eq(connu.chunks_exact(large));
        if change {
            connu.clear();
            lignes().for_each(|ligne| connu.extend_from_slice(ligne));
        }
        // SAFETY: image ouverte plus haut ; `octets` ne sert plus.
        unsafe { self.temoin.Unmap() }?;
        Ok(change)
    }

    /// Passe `fond` à travers le verre, dans `vu`.
    fn traverser(&self) -> Result<()> {
        let taille = self.surface.taille();
        let marge = self.marge as f32;
        let zone = D2D_RECT_F {
            left: marge,
            top: marge,
            right: marge + taille.Width as f32,
            bottom: marge + taille.Height as f32,
        };
        // SAFETY: `vu` est une cible du même périphérique.
        unsafe { self.contexte.SetTarget(&self.vu) };
        // SAFETY: contexte à nous, avec une cible.
        unsafe { self.contexte.BeginDraw() };
        // SAFETY: dessin commencé ; `zone` vit pendant l'appel.
        unsafe {
            self.contexte.DrawImage(
                &self.resultat,
                None,
                Some(&raw const zone),
                D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                D2D1_COMPOSITE_MODE_SOURCE_COPY,
            );
        };
        // SAFETY: dessin commencé plus haut.
        let issue = unsafe { self.contexte.EndDraw(None, None) };
        // Une cible liée ne peut pas servir de source.
        // SAFETY: contexte vivant.
        unsafe { self.contexte.SetTarget(None) };
        issue
    }
}

/// Partie du morceau qui tombe dans l'écran, comptée depuis le coin du morceau.
fn visible(morceau: RectInt32, ecran: SizeInt32) -> Option<D2D_RECT_U> {
    let gauche = (-morceau.X).max(0);
    let haut = (-morceau.Y).max(0);
    let droite = morceau.Width.min(ecran.Width - morceau.X);
    let bas = morceau.Height.min(ecran.Height - morceau.Y);
    (gauche < droite && haut < bas).then(|| D2D_RECT_U {
        left: gauche.cast_unsigned(),
        top: haut.cast_unsigned(),
        right: droite.cast_unsigned(),
        bottom: bas.cast_unsigned(),
    })
}

fn touche(zones: &[RectInt32], morceau: RectInt32) -> bool {
    zones.iter().any(|zone| {
        zone.X < morceau.X + morceau.Width
            && zone.X + zone.Width > morceau.X
            && zone.Y < morceau.Y + morceau.Height
            && zone.Y + zone.Height > morceau.Y
    })
}

/// Pose une image pixel pour pixel dans un dessin de `Surface` déjà ouvert, qui compte en DIP.
fn poser(
    contexte: &ID2D1DeviceContext,
    source: &ID2D1Bitmap1,
    echelle: Echelle,
    taille: SizeInt32,
) {
    let zone = D2D_RECT_F {
        left: 0.0,
        top: 0.0,
        right: echelle.dip(taille.Width),
        bottom: echelle.dip(taille.Height),
    };
    // SAFETY: dessin ouvert par `Surface`, image du même périphérique ; `zone` vit pendant l'appel.
    unsafe {
        contexte.DrawBitmap(
            source,
            Some(&raw const zone),
            1.0,
            D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            None,
            None,
        );
    };
}

const fn non_signee(largeur: i32, hauteur: i32) -> D2D_SIZE_U {
    D2D_SIZE_U {
        width: largeur.cast_unsigned(),
        height: hauteur.cast_unsigned(),
    }
}

/// Un pixel vaut un DIP.
fn proprietes(format: DXGI_FORMAT) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        ..Default::default()
    }
}

/// Image faite de ces octets, à raison de `pas` par ligne.
fn remplie(
    contexte: &ID2D1DeviceContext,
    taille: D2D_SIZE_U,
    format: DXGI_FORMAT,
    octets: &[u8],
    pas: u32,
) -> Result<ID2D1Bitmap1> {
    assert_eq!(octets.len(), pas as usize * taille.height as usize);
    let proprietes = proprietes(format);
    // SAFETY: les données couvrent toutes les lignes, contrôlé ci-dessus ; `proprietes` vit pendant l'appel.
    unsafe {
        contexte.CreateBitmap(
            taille,
            Some(octets.as_ptr().cast()),
            pas,
            &raw const proprietes,
        )
    }
}

fn rectangle(effet: &ID2D1Effect, propriete: i32, valeur: D2D_RECT_U) -> Result<()> {
    let octets: Vec<u8> = [valeur.left, valeur.top, valeur.right, valeur.bottom]
        .into_iter()
        .flat_map(|v| (v as f32).to_ne_bytes())
        .collect();
    // SAFETY: propriété de quatre flottants.
    unsafe {
        effet.SetValue(
            propriete.cast_unsigned(),
            D2D1_PROPERTY_TYPE_VECTOR4,
            &octets,
        )
    }
}

fn effet(
    contexte: &ID2D1DeviceContext,
    genre: &GUID,
    entrees: &[&ID2D1Image],
) -> Result<ID2D1Effect> {
    // SAFETY: effet intégré à Direct2D.
    let effet = unsafe { contexte.CreateEffect(genre) }?;
    if entrees.len() > 2 {
        // SAFETY: seul l'effet d'addition, qui accepte plus de deux entrées, en reçoit autant ici.
        unsafe { effet.SetInputCount(entrees.len() as u32) }?;
    }
    for (rang, entree) in entrees.iter().enumerate() {
        // SAFETY: rang inférieur au nombre d'entrées de l'effet.
        unsafe { effet.SetInput(rang as u32, *entree, true) };
    }
    Ok(effet)
}

fn flottant(effet: &ID2D1Effect, propriete: i32, valeur: f32) -> Result<()> {
    // SAFETY: propriété d'un flottant de quatre octets.
    unsafe {
        effet.SetValue(
            propriete.cast_unsigned(),
            D2D1_PROPERTY_TYPE_FLOAT,
            &valeur.to_ne_bytes(),
        )
    }
}

fn choix(effet: &ID2D1Effect, propriete: i32, valeur: i32) -> Result<()> {
    // SAFETY: propriété d'une énumération de quatre octets.
    unsafe {
        effet.SetValue(
            propriete.cast_unsigned(),
            D2D1_PROPERTY_TYPE_ENUM,
            &valeur.to_ne_bytes(),
        )
    }
}

/// Matrice de couleur ; `lignes[entrée][sortie]`, la dernière ligne est constante.
fn couleurs(
    contexte: &ID2D1DeviceContext,
    source: &ID2D1Image,
    lignes: [[f32; 4]; 5],
) -> Result<ID2D1Effect> {
    let effet = effet(contexte, &CLSID_D2D1ColorMatrix, &[source])?;
    let octets: Vec<u8> = lignes
        .iter()
        .flatten()
        .flat_map(|v| v.to_ne_bytes())
        .collect();
    // SAFETY: propriété d'une matrice de vingt flottants.
    unsafe {
        effet.SetValue(
            D2D1_COLORMATRIX_PROP_COLOR_MATRIX.0.cast_unsigned(),
            D2D1_PROPERTY_TYPE_MATRIX_5X4,
            &octets,
        )
    }?;
    choix(
        &effet,
        D2D1_COLORMATRIX_PROP_ALPHA_MODE.0,
        D2D1_COLORMATRIX_ALPHA_MODE_STRAIGHT.0,
    )?;
    Ok(effet)
}

fn sortie(effet: &ID2D1Effect) -> Result<ID2D1Image> {
    // SAFETY: effet vivant.
    unsafe { effet.GetOutput() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::photo::lire_pixels;

    const ECRAN: SizeInt32 = SizeInt32 {
        Width: 400,
        Height: 300,
    };
    const TAILLE: SizeInt32 = SizeInt32 {
        Width: 120,
        Height: 60,
    };

    /// Ce que montre, à travers le verre posé en `coin`, un écran peint par `couleur`.
    fn regarder(coin: (i32, i32), couleur: impl Fn(i32) -> u32) -> Vec<u32> {
        let atelier = Atelier::creer(true).unwrap();
        let theme = Theme::defaut();
        let echelle = Echelle::du_dpi(144);
        let vitre = Vitre::creer(&atelier, &theme, echelle, coin, TAILLE, 30, ECRAN).unwrap();
        let octets: Vec<u8> = (0..ECRAN.Height)
            .flat_map(|_| 0..ECRAN.Width)
            .flat_map(|x| couleur(x).to_le_bytes())
            .collect();
        let ecran = remplie(
            &vitre.contexte,
            non_signee(ECRAN.Width, ECRAN.Height),
            DXGI_FORMAT_B8G8R8A8_UNORM,
            &octets,
            ECRAN.Width.cast_unsigned() * 4,
        )
        .unwrap();
        let visible = vitre.visible.unwrap();
        assert!(vitre.prendre(&ecran, visible).unwrap());
        assert!(!vitre.prendre(&ecran, visible).unwrap());
        vitre.traverser().unwrap();
        lire_pixels(
            &vitre.contexte,
            &vitre.vu,
            non_signee(TAILLE.Width, TAILLE.Height),
        )
        .unwrap()
    }

    #[test]
    fn la_copie_ne_sort_pas_de_l_ecran() {
        let morceau = |x, y| RectInt32 {
            X: x,
            Y: y,
            Width: 100,
            Height: 50,
        };
        let zone = |left, top, right, bottom| {
            Some(D2D_RECT_U {
                left,
                top,
                right,
                bottom,
            })
        };
        assert_eq!(visible(morceau(10, 10), ECRAN), zone(0, 0, 100, 50));
        assert_eq!(visible(morceau(-20, -5), ECRAN), zone(20, 5, 100, 50));
        assert_eq!(visible(morceau(350, 280), ECRAN), zone(0, 0, 50, 20));
        assert_eq!(visible(morceau(400, 0), ECRAN), None);
        assert_eq!(visible(morceau(-100, 0), ECRAN), None);
    }

    #[test]
    fn seul_un_changement_sous_le_verre_compte() {
        let zone = |x, y| RectInt32 {
            X: x,
            Y: y,
            Width: 10,
            Height: 10,
        };
        assert!(touche(&[zone(0, 0), zone(95, 95)], zone(100, 100)));
        assert!(!touche(&[zone(0, 0), zone(90, 90)], zone(100, 100)));
        assert!(!touche(&[], zone(100, 100)));
    }

    /// Un écran uni reste uni, même là où le verre touche ou dépasse le bord de l'écran : aucun noir ne s'y mêle.
    #[test]
    fn le_bord_de_l_ecran_ne_noircit_pas_le_verre() {
        for coin in [
            (0, 0),
            (-40, 120),
            (ECRAN.Width - TAILLE.Width, ECRAN.Height - TAILLE.Height),
        ] {
            for pixel in regarder(coin, |_| 0xFF80_8080) {
                for octet in pixel.to_le_bytes().into_iter().take(3) {
                    assert!(octet.abs_diff(0x80) <= 1, "{coin:?} : {pixel:08x}");
                }
                assert_eq!(pixel >> 24, 0xFF);
            }
        }
    }

    /// Le bord montre ce qui est plus à l'intérieur ; le centre montre ce qui est vraiment dessous.
    #[test]
    fn le_verre_courbe_ses_bords_et_pas_son_centre() {
        let coin = (100, 100);
        let vu = regarder(coin, |x| {
            let gris = x.cast_unsigned() / 2;
            0xFF00_0000 | gris << 16 | gris << 8 | gris
        });
        // Au milieu de la hauteur. Le vert, sans dispersion, donne la colonne de l'écran.
        let colonne = |x: usize| {
            let pixel = vu[(TAILLE.Height * TAILLE.Width / 2) as usize + x];
            i32::from(pixel.to_le_bytes()[1]) * 2 - coin.0
        };
        assert!(colonne(1) > 5, "bord gauche : {}", colonne(1));
        assert!(colonne(118) < 114, "bord droit : {}", colonne(118));
        assert!(colonne(60).abs_diff(60) <= 3, "centre : {}", colonne(60));
    }
}
