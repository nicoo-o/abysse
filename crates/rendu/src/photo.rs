//! Mode photo : dock et barre d'exemple rendus hors écran, au-dessus d'un fond, puis écrits en PNG.
//!
//! Tout passe par le processeur (WARP) : deux passages sur le même poste donnent les mêmes octets, tant que les
//! polices, les réglages de texte de Windows et les icônes des applications installées ne changent pas.

use std::fs;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use windows::Graphics::SizeInt32;
use windows::UI::Color;
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, POINT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BORDER_MODE_HARD, D2D1_COLOR_F,
    D2D1_COMPOSITE_MODE_SOURCE_OVER, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1GaussianBlur, D2D1_BITMAP_OPTIONS, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_CPU_READ, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_GAUSSIANBLUR_PROP_BORDER_MODE,
    D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
    D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_MAP_OPTIONS_READ, D2D1_PROPERTY_TYPE_ENUM,
    D2D1_PROPERTY_TYPE_FLOAT, D2D1_ROUNDED_RECT, ID2D1Bitmap1, ID2D1Brush, ID2D1DeviceContext,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat24bppBGR,
    GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapEncoderNoCache, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::{Error, HRESULT, HSTRING, Interface, Result};
use windows_numerics::Matrix3x2;

use crate::apparence::Apparence;
use crate::fenetre::Echelle;
use crate::gpu::Gpu;
use crate::icones::Icone;
use crate::maquette::{Maquette, Morceau, identifiants, morceaux_dock, taille_dock};
use crate::surface::peindre;
use crate::theme::{Couleur, Palette, Theme};
use crate::verre::{self, Fond, Forme, Lentille};

/// Fond d'écran de Windows, lu sur place.
const FOND: &str = r"C:\Windows\Web\Wallpaper\Windows\img0.jpg";
const ECRAN: D2D_SIZE_U = D2D_SIZE_U {
    width: 1920,
    height: 1080,
};
/// `WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT`.
const FORMAT_REFUSE: HRESULT = HRESULT(0x8898_2F80_u32.cast_signed());

/// COM ouvert sur ce fil. À déclarer avant les objets qui en dépendent : il se ferme après eux.
pub(crate) struct Com(PhantomData<*const ()>);

impl Com {
    pub(crate) fn ouvrir() -> Result<Self> {
        // SAFETY: appel sans pointeur ; `Drop` le referme sur le même fil, le type n'étant pas `Send`.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        Ok(Self(PhantomData))
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: ferme l'ouverture réussie de `ouvrir`, sur le même fil.
        unsafe { CoUninitialize() };
    }
}

/// Écran simulé.
struct Prise {
    taille: D2D_SIZE_U,
    echelle: Echelle,
    sombre: bool,
}

/// Écrit dans `dossier`, créé au besoin, l'écran simulé en clair et en sombre, à 100 % et à 150 %.
///
/// Le thème est celui intégré à l'exécutable, pas celui de l'utilisateur. Des images du même nom sont remplacées.
///
/// # Errors
/// Un message pour l'utilisateur : dossier impossible à écrire, fond illisible ou rendu refusé par Windows.
pub fn prendre(dossier: &Path, fond: Option<&Path>) -> std::result::Result<Vec<PathBuf>, String> {
    let theme = Theme::defaut();
    let vues = [("-100", 96), ("-150", 144)];
    photographier(dossier, fond, &[("abysse", theme)], &vues)
}

/// Écrit dans `dossier` l'écran simulé de chaque direction visuelle, en clair et en sombre.
///
/// Chaque écran a son détail : le même, à 300 %, où un DIP couvre trois pixels.
///
/// # Errors
/// Les mêmes que `prendre`.
pub fn prendre_directions(
    dossier: &Path,
    fond: Option<&Path>,
) -> std::result::Result<Vec<PathBuf>, String> {
    let vues = [("", 96), ("-detail", 288)];
    photographier(dossier, fond, &Theme::directions(), &vues)
}

/// Écrit une image par thème, mode et vue ; une vue donne la fin du nom et les points par pouce.
fn photographier(
    dossier: &Path,
    fond: Option<&Path>,
    themes: &[(&str, Theme)],
    vues: &[(&str, u32)],
) -> std::result::Result<Vec<PathBuf>, String> {
    fs::create_dir_all(dossier).map_err(|e| {
        format!(
            "dossier « {} » impossible à écrire : {e}",
            dossier.display()
        )
    })?;
    let rendu = |e: Error| format!("rendu impossible : {e}");
    let _com = Com::ouvrir().map_err(rendu)?;
    let images = fabrique_images().map_err(rendu)?;
    let gpu = Gpu::creer(true).map_err(rendu)?;
    let contexte = contexte(&gpu).map_err(rendu)?;
    let fond = fond.unwrap_or(Path::new(FOND));
    let papier = lire_image(&images, &contexte, fond)
        .map_err(|e| format!("fond « {} » illisible : {e}", fond.display()))?;
    let icones: Vec<_> = identifiants()
        .map(|application| {
            Icone::lire(&images, application)
                .inspect_err(|raison| {
                    eprintln!("icône de {application} remplacée par un glyphe neutre : {raison}");
                })
                .ok()
        })
        .collect();

    let mut ecrites = Vec::new();
    for (nom, theme) in themes {
        for (sombre, mode) in [(false, "clair"), (true, "sombre")] {
            for &(suffixe, dpi) in vues {
                let prise = Prise {
                    taille: ECRAN,
                    echelle: Echelle::du_dpi(dpi),
                    sombre,
                };
                let pixels =
                    composer(&gpu, &contexte, theme, &papier, &icones, &prise).map_err(rendu)?;
                let chemin = dossier.join(format!("{nom}-{mode}{suffixe}.png"));
                enregistrer(&images, &chemin, ECRAN, &pixels).map_err(|e| {
                    format!("image « {} » impossible à écrire : {e}", chemin.display())
                })?;
                ecrites.push(chemin);
            }
        }
    }
    Ok(ecrites)
}

pub(crate) fn fabrique_images() -> Result<IWICImagingFactory> {
    // SAFETY: COM est ouvert sur ce fil par l'appelant.
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

pub(crate) fn contexte(gpu: &Gpu) -> Result<ID2D1DeviceContext> {
    // SAFETY: périphérique vivant.
    unsafe {
        gpu.d2d()
            .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
    }
}

/// Dessine le fond, puis chaque surface dessus, et rend les pixels.
fn composer(
    gpu: &Gpu,
    contexte: &ID2D1DeviceContext,
    theme: &Theme,
    papier: &ID2D1Bitmap1,
    icones: &[Option<Icone>],
    prise: &Prise,
) -> Result<Vec<u32>> {
    let &Prise {
        taille, echelle, ..
    } = prise;
    let apparence = Apparence {
        sombre: prise.sombre,
        transparence: true,
        animations: true,
        contraste_eleve: false,
        economie: false,
    };
    let palette = theme.palette(&apparence);
    let icones = preparer(contexte, icones, palette, theme.matiere.monochrome)?;
    let maquette = Maquette::new(theme, &apparence, gpu.ecriture(), &icones);
    let (largeur, hauteur) = (taille.width.cast_signed(), taille.height.cast_signed());

    // Sans détachement, la barre touche trois bords ; le dock flotte au milieu du bas.
    let retrait = echelle.px(theme.tailles.detachement);
    let place_barre = POINT {
        x: retrait,
        y: retrait,
    };
    let cadre_barre = SizeInt32 {
        Width: largeur - 2 * retrait,
        Height: echelle.px(theme.tailles.barre),
    };
    let barre = contenu(contexte, cadre_barre, echelle, |c| {
        maquette.barre(c, echelle.dip(cadre_barre.Width))
    })?;
    let (dock_l, dock_h) = taille_dock(&theme.tailles);
    let cadre_dock = SizeInt32 {
        Width: echelle.px(dock_l),
        Height: echelle.px(dock_h),
    };
    let dock = contenu(contexte, cadre_dock, echelle, |c| maquette.dock(c))?;
    let place_dock = POINT {
        x: (largeur - cadre_dock.Width) / 2,
        y: hauteur - cadre_dock.Height - echelle.px(theme.tailles.ecart),
    };
    let facteur = echelle.facteur();
    let morceaux_barre = maquette.morceaux_barre(echelle.dip(cadre_barre.Width), facteur)?;
    let verres: Vec<Forme> = morceaux_barre
        .iter()
        .map(|morceau| forme(place_barre, morceau, facteur))
        .chain(
            morceaux_dock(theme)
                .iter()
                .map(|morceau| forme(place_dock, morceau, facteur)),
        )
        .collect();

    let net = image(contexte, taille, D2D1_BITMAP_OPTIONS_TARGET)?;
    rendre(contexte, &net, |c| etaler(c, papier, taille))?;
    let flou = image(contexte, taille, D2D1_BITMAP_OPTIONS_TARGET)?;
    let etendue_flou = theme.tailles.flou * facteur;
    rendre(contexte, &flou, |c| {
        if etendue_flou > 0.0 {
            flouter(c, &net, etendue_flou)?;
        } else {
            poser(c, &net, POINT::default(), taille_signee(taille));
        }
        Ok(())
    })?;
    let fond = lire_pixels(contexte, &flou, taille)?;
    let fond = Fond {
        pixels: &fond,
        largeur,
        hauteur,
    };
    let bord = theme.tailles.bord * facteur;
    let lentille = Lentille {
        bord,
        refraction: theme.tailles.refraction * facteur,
        dispersion: theme.matiere.dispersion,
        saturation: theme.matiere.saturation,
    };
    let vu = televerser(contexte, taille, &verre::refracter(fond, &verres, lentille))?;
    let lumiere = verre::eclairer(
        (largeur, hauteur),
        &verres,
        theme.matiere.reflet,
        theme.formes.contour * facteur,
        bord,
    );
    let lumiere = televerser(contexte, taille, &lumiere)?;

    let etendue = facteur * theme.tailles.ombre;
    let ombre = image(contexte, taille, D2D1_BITMAP_OPTIONS_TARGET)?;
    rendre(contexte, &ombre, |c| {
        let brosse = brosse(c, palette.ombre.composition(theme.matiere.ombre))?;
        for verre in &verres {
            let descendu = Forme {
                y: verre.y + echelle.px(theme.tailles.chute),
                ..*verre
            };
            remplir(c, &descendu, &brosse);
        }
        Ok(())
    })?;

    let ecran = image(contexte, taille, D2D1_BITMAP_OPTIONS_TARGET)?;
    rendre(contexte, &ecran, |c| {
        poser(c, &net, POINT::default(), taille_signee(taille));
        if etendue > 0.0 {
            flouter(c, &ombre, etendue)?;
        }
        // SAFETY: image vivante ; propriétés par défaut.
        let matiere = unsafe { c.CreateBitmapBrush(&vu, None, None) }?.cast::<ID2D1Brush>()?;
        // SAFETY: idem.
        let reflet = unsafe { c.CreateBitmapBrush(&lumiere, None, None) }?.cast::<ID2D1Brush>()?;
        let teinte = brosse(c, theme.fond(&apparence).teinte)?;
        for verre in &verres {
            for couche in [&matiere, &teinte, &reflet] {
                remplir(c, verre, couche);
            }
        }
        poser(c, &barre, place_barre, cadre_barre);
        poser(c, &dock, place_dock, cadre_dock);
        Ok(())
    })?;
    lire_pixels(contexte, &ecran, taille)
}

/// Met les icônes aux couleurs du thème et les confie au contexte.
pub(crate) fn preparer(
    contexte: &ID2D1DeviceContext,
    icones: &[Option<Icone>],
    palette: &Palette,
    monochrome: f32,
) -> Result<Vec<Option<ID2D1Bitmap1>>> {
    let bgr = |teinte: Couleur| {
        let D2D1_COLOR_F { r, g, b, .. } = teinte.direct2d();
        [b, g, r]
    };
    let preparer = |icone: &Icone| {
        let icone = icone
            .clone()
            .monochrome(bgr(palette.encre), bgr(palette.tuile), monochrome);
        let taille = D2D_SIZE_U {
            width: icone.largeur,
            height: icone.hauteur,
        };
        let image = image(contexte, taille, D2D1_BITMAP_OPTIONS_NONE)?;
        // SAFETY: `pixels` tient `hauteur` lignes de `largeur` pixels de quatre octets, au format de l'image.
        unsafe { image.CopyFromMemory(None, icone.pixels.as_ptr().cast(), icone.largeur * 4) }?;
        Ok(image)
    };
    icones
        .iter()
        .map(|icone| icone.as_ref().map(preparer).transpose())
        .collect()
}

fn brosse(contexte: &ID2D1DeviceContext, teinte: Color) -> Result<ID2D1Brush> {
    let teinte = couleur(teinte);
    // SAFETY: `teinte` vit pendant l'appel.
    unsafe { contexte.CreateSolidColorBrush(&raw const teinte, None) }?.cast()
}

/// Contenu d'une surface sur fond transparent, dessiné par le même code qu'à l'écran.
fn contenu(
    contexte: &ID2D1DeviceContext,
    cadre: SizeInt32,
    echelle: Echelle,
    dessin: impl FnOnce(&ID2D1DeviceContext) -> Result<()>,
) -> Result<ID2D1Bitmap1> {
    let taille = D2D_SIZE_U {
        width: cadre.Width.cast_unsigned(),
        height: cadre.Height.cast_unsigned(),
    };
    let cible = image(contexte, taille, D2D1_BITMAP_OPTIONS_TARGET)?;
    rendre(contexte, &cible, |c| {
        peindre(c, POINT::default(), cadre, echelle, dessin)
    })?;
    Ok(cible)
}

/// Dessine dans `cible`, effacée, un DIP valant un pixel. Le contexte la lâche ensuite : elle peut servir de source.
fn rendre(
    contexte: &ID2D1DeviceContext,
    cible: &ID2D1Bitmap1,
    dessin: impl FnOnce(&ID2D1DeviceContext) -> Result<()>,
) -> Result<()> {
    // SAFETY: image créée par ce contexte, avec l'option de cible.
    unsafe { contexte.SetTarget(cible) };
    // SAFETY: la cible est posée.
    unsafe { contexte.BeginDraw() };
    let identite = Matrix3x2::identity();
    // SAFETY: `identite` vit pendant l'appel.
    unsafe { contexte.SetTransform(&raw const identite) };
    // SAFETY: `None` demande le noir transparent.
    unsafe { contexte.Clear(None) };
    let issue = dessin(contexte);
    // SAFETY: ferme le `BeginDraw` ci-dessus, même après un échec du dessin.
    let fin = unsafe { contexte.EndDraw(None, None) };
    // SAFETY: hors dessin.
    unsafe { contexte.SetTarget(None) };
    issue.and(fin)
}

/// Couvre toute la cible avec `papier`, sans le déformer.
fn etaler(contexte: &ID2D1DeviceContext, papier: &ID2D1Bitmap1, taille: D2D_SIZE_U) -> Result<()> {
    // SAFETY: image vivante.
    let source = couvrir(unsafe { papier.GetPixelSize() }, taille);
    let cadre = rectangle(POINT::default(), taille_signee(taille));
    let noir = D2D1_COLOR_F {
        a: 1.0,
        ..Default::default()
    };
    // SAFETY: `noir` vit pendant l'appel ; sans lui, un fond transparent laisserait voir le net sous le flou.
    unsafe { contexte.Clear(Some(&raw const noir)) };
    // SAFETY: les deux rectangles vivent pendant l'appel ; le contexte dessine.
    unsafe {
        contexte.DrawBitmap(
            papier,
            Some(&raw const cadre),
            1.0,
            D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
            Some(&raw const source),
            None,
        );
    };
    Ok(())
}

/// Plus grande partie centrée de `source` qui a les proportions de `cible`.
fn couvrir(source: D2D_SIZE_U, cible: D2D_SIZE_U) -> D2D_RECT_F {
    let (large, haut) = (source.width as f32, source.height as f32);
    let (cible_l, cible_h) = (cible.width as f32, cible.height as f32);
    let zoom = (cible_l / large).max(cible_h / haut);
    let marge_x = (large - cible_l / zoom) / 2.0;
    let marge_y = (haut - cible_h / zoom) / 2.0;
    D2D_RECT_F {
        left: marge_x,
        top: marge_y,
        right: large - marge_x,
        bottom: haut - marge_y,
    }
}

/// Copie `source` floutée dans la cible de même taille.
fn flouter(contexte: &ID2D1DeviceContext, source: &ID2D1Bitmap1, ecart_type: f32) -> Result<()> {
    // SAFETY: effet intégré à Direct2D.
    let effet = unsafe { contexte.CreateEffect(&CLSID_D2D1GaussianBlur) }?;
    // SAFETY: le flou a une entrée, la première.
    unsafe { effet.SetInput(0, source, true) };
    // SAFETY: propriété d'un flottant de quatre octets.
    unsafe {
        effet.SetValue(
            D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0.cast_unsigned(),
            D2D1_PROPERTY_TYPE_FLOAT,
            &ecart_type.to_ne_bytes(),
        )
    }?;
    // Les bords de l'écran se prolongent au lieu de se mêler à du vide.
    // SAFETY: propriété d'une énumération de quatre octets.
    unsafe {
        effet.SetValue(
            D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0.cast_unsigned(),
            D2D1_PROPERTY_TYPE_ENUM,
            &D2D1_BORDER_MODE_HARD.0.to_ne_bytes(),
        )
    }?;
    // SAFETY: effet vivant.
    let sortie = unsafe { effet.GetOutput() }?;
    // SAFETY: le contexte dessine ; ni décalage ni découpe.
    unsafe {
        contexte.DrawImage(
            &sortie,
            None,
            None,
            D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            D2D1_COMPOSITE_MODE_SOURCE_OVER,
        );
    };
    Ok(())
}

/// Place un morceau de verre sur l'écran, en pixels entiers.
#[expect(
    clippy::cast_possible_truncation,
    reason = "mesures d'écran, bien en deçà des bornes de i32"
)]
fn forme(place: POINT, morceau: &Morceau, facteur: f32) -> Forme {
    let px = |dip: f32| (dip * facteur).round() as i32;
    let cadre = &morceau.cadre;
    Forme {
        x: place.x + px(cadre.left),
        y: place.y + px(cadre.top),
        largeur: px(cadre.right) - px(cadre.left),
        hauteur: px(cadre.bottom) - px(cadre.top),
        rayon: morceau.rayon * facteur,
    }
}

/// Met sur la carte une image calculée ici, une ligne après l'autre en `0xAARRVVBB` prémultiplié.
fn televerser(
    contexte: &ID2D1DeviceContext,
    taille: D2D_SIZE_U,
    pixels: &[u32],
) -> Result<ID2D1Bitmap1> {
    assert_eq!(pixels.len(), taille.width as usize * taille.height as usize);
    let image = image(contexte, taille, D2D1_BITMAP_OPTIONS_NONE)?;
    // SAFETY: `pixels` tient `height` lignes de `width` pixels de quatre octets, vérifié au-dessus.
    unsafe { image.CopyFromMemory(None, pixels.as_ptr().cast(), taille.width * 4) }?;
    Ok(image)
}

/// Remplit un cadre aux coins arrondis. Une brosse d'image reste calée sur l'écran entier.
fn remplir(contexte: &ID2D1DeviceContext, forme: &Forme, brosse: &ID2D1Brush) {
    let place = POINT {
        x: forme.x,
        y: forme.y,
    };
    let cadre = SizeInt32 {
        Width: forme.largeur,
        Height: forme.hauteur,
    };
    let forme = D2D1_ROUNDED_RECT {
        rect: rectangle(place, cadre),
        radiusX: forme.rayon,
        radiusY: forme.rayon,
    };
    // SAFETY: `forme` vit pendant l'appel ; le contexte dessine.
    unsafe { contexte.FillRoundedRectangle(&raw const forme, brosse) };
}

/// Pose une image pixel pour pixel.
fn poser(contexte: &ID2D1DeviceContext, image: &ID2D1Bitmap1, place: POINT, cadre: SizeInt32) {
    let cadre = rectangle(place, cadre);
    // SAFETY: `cadre` vit pendant l'appel ; le contexte dessine.
    unsafe {
        contexte.DrawBitmap(
            image,
            Some(&raw const cadre),
            1.0,
            D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            None,
            None,
        );
    };
}

const fn taille_signee(taille: D2D_SIZE_U) -> SizeInt32 {
    SizeInt32 {
        Width: taille.width.cast_signed(),
        Height: taille.height.cast_signed(),
    }
}

const fn rectangle(place: POINT, cadre: SizeInt32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: place.x as f32,
        top: place.y as f32,
        right: (place.x + cadre.Width) as f32,
        bottom: (place.y + cadre.Height) as f32,
    }
}

fn couleur(couleur: Color) -> D2D1_COLOR_F {
    let canal = |valeur| f32::from(valeur) / 255.0;
    D2D1_COLOR_F {
        r: canal(couleur.R),
        g: canal(couleur.G),
        b: canal(couleur.B),
        a: canal(couleur.A),
    }
}

/// Image vide de ce contexte, un DIP valant un pixel.
pub(crate) fn image(
    contexte: &ID2D1DeviceContext,
    taille: D2D_SIZE_U,
    options: D2D1_BITMAP_OPTIONS,
) -> Result<ID2D1Bitmap1> {
    let proprietes = proprietes(options);
    // SAFETY: aucune donnée de départ ; `proprietes` vit pendant l'appel.
    unsafe { contexte.CreateBitmap(taille, None, 0, &raw const proprietes) }
}

/// Un pixel de l'image vaut toujours un DIP, même si un fichier annonce une autre résolution.
fn proprietes(options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: options,
        ..Default::default()
    }
}

/// Pixels de `source`, créée par `image` à cette taille : ligne après ligne, `0xAARRVVBB`.
pub(crate) fn lire_pixels(
    contexte: &ID2D1DeviceContext,
    source: &ID2D1Bitmap1,
    taille: D2D_SIZE_U,
) -> Result<Vec<u32>> {
    let copie = image(
        contexte,
        taille,
        D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    )?;
    // SAFETY: images de même taille et de même format, copiées entières.
    unsafe { copie.CopyFromBitmap(None, source, None) }?;
    // SAFETY: image créée pour la lecture ; `Unmap` la rend après la boucle.
    let vue = unsafe { copie.Map(D2D1_MAP_OPTIONS_READ) }?;
    let largeur = taille.width as usize;
    let mut pixels = Vec::with_capacity(largeur * taille.height as usize);
    for y in 0..taille.height as usize {
        // SAFETY: la vue tient une ligne de `pitch` octets par ligne de l'image.
        let ligne = unsafe { vue.bits.add(y * vue.pitch as usize) }.cast::<u32>();
        // SAFETY: une ligne tient `largeur` pixels alignés de quatre octets, copiés avant `Unmap`.
        pixels.extend_from_slice(unsafe { std::slice::from_raw_parts(ligne, largeur) });
    }
    // SAFETY: la vue de `Map` ne sert plus.
    unsafe { copie.Unmap() }?;
    Ok(pixels)
}

/// Lit une image de tout format connu de Windows.
fn lire_image(
    images: &IWICImagingFactory,
    contexte: &ID2D1DeviceContext,
    chemin: &Path,
) -> Result<ID2D1Bitmap1> {
    let nom = HSTRING::from(chemin);
    // SAFETY: `nom` vit pendant l'appel ; aucun décodeur préféré.
    let decodeur = unsafe {
        images.CreateDecoderFromFilename(&nom, None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)
    }?;
    // SAFETY: décodeur vivant ; une image en a au moins une.
    let vue = unsafe { decodeur.GetFrame(0) }?;
    // SAFETY: fabrique vivante.
    let convertisseur = unsafe { images.CreateFormatConverter() }?;
    // SAFETY: source vivante, format connu de WIC, aucune palette.
    unsafe {
        convertisseur.Initialize(
            &vue,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
    }?;
    let proprietes = proprietes(D2D1_BITMAP_OPTIONS_NONE);
    // SAFETY: source au format BGRA prémultiplié de `proprietes`, qui vit pendant l'appel.
    unsafe { contexte.CreateBitmapFromWicBitmap(&convertisseur, Some(&raw const proprietes)) }
}

/// Écrit l'image à côté, puis la met à sa place : un échec ne laisse ni image tronquée ni ancienne image perdue.
fn enregistrer(
    images: &IWICImagingFactory,
    chemin: &Path,
    taille: D2D_SIZE_U,
    pixels: &[u32],
) -> Result<()> {
    let provisoire = chemin.with_extension("png.tmp");
    let issue = ecrire_png(images, &provisoire, taille, pixels)
        .and_then(|()| Ok(fs::rename(&provisoire, chemin)?));
    if issue.is_err() {
        // L'erreur d'origine compte plus que ce ménage ; le fichier peut ne pas exister.
        let _ = fs::remove_file(&provisoire);
    }
    issue
}

/// Écrit des pixels opaques en PNG. Un fichier du même nom est remplacé.
fn ecrire_png(
    images: &IWICImagingFactory,
    chemin: &Path,
    taille: D2D_SIZE_U,
    pixels: &[u32],
) -> Result<()> {
    let octets: Vec<u8> = pixels
        .iter()
        .flat_map(|pixel| {
            let [bleu, vert, rouge, _] = pixel.to_le_bytes();
            [bleu, vert, rouge]
        })
        .collect();
    let nom = HSTRING::from(chemin);
    // SAFETY: fabrique vivante.
    let flux = unsafe { images.CreateStream() }?;
    // SAFETY: `nom` vit pendant l'appel.
    unsafe { flux.InitializeFromFilename(&nom, GENERIC_WRITE.0) }?;
    // SAFETY: format connu de WIC, aucun fournisseur préféré.
    let encodeur = unsafe { images.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null()) }?;
    // SAFETY: flux ouvert en écriture.
    unsafe { encodeur.Initialize(&flux, WICBitmapEncoderNoCache) }?;
    let mut vue = None;
    // SAFETY: `vue` reçoit l'image ; les options ne sont pas demandées.
    unsafe { encodeur.CreateNewFrame(&raw mut vue, std::ptr::null_mut()) }?;
    let vue = vue.ok_or_else(Error::empty)?;
    // SAFETY: première étape, sans option.
    unsafe { vue.Initialize(None) }?;
    // SAFETY: image préparée.
    unsafe { vue.SetSize(taille.width, taille.height) }?;
    let mut format = GUID_WICPixelFormat24bppBGR;
    // SAFETY: `format` vit pendant l'appel, qui y écrit le format retenu.
    unsafe { vue.SetPixelFormat(&raw mut format) }?;
    if format != GUID_WICPixelFormat24bppBGR {
        return Err(FORMAT_REFUSE.into());
    }
    // SAFETY: `octets` tient `height` lignes de `width` pixels de trois octets.
    unsafe { vue.WritePixels(taille.height, taille.width * 3, &octets) }?;
    // SAFETY: toutes les lignes sont écrites.
    unsafe { vue.Commit() }?;
    // SAFETY: la seule image est close.
    unsafe { encodeur.Commit() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::tests::Dossier;

    const PETIT: D2D_SIZE_U = D2D_SIZE_U {
        width: 480,
        height: 200,
    };

    const fn taille(width: u32, height: u32) -> D2D_SIZE_U {
        D2D_SIZE_U { width, height }
    }

    /// Bandes verticales de 8 px, noires et blanches.
    fn bandes(taille: D2D_SIZE_U) -> Vec<u32> {
        (0..taille.height)
            .flat_map(|_| 0..taille.width)
            .map(|x| {
                if x / 8 % 2 == 0 {
                    0xFF00_0000
                } else {
                    0xFFFF_FFFF
                }
            })
            .collect()
    }

    #[test]
    fn le_fond_couvre_l_ecran_sans_se_deformer() {
        let cadre = |source, cible| {
            let zone = couvrir(source, cible);
            (zone.left, zone.top, zone.right, zone.bottom)
        };
        assert_eq!(
            cadre(taille(400, 100), taille(200, 100)),
            (100.0, 0.0, 300.0, 100.0)
        );
        assert_eq!(
            cadre(taille(100, 400), taille(200, 100)),
            (0.0, 175.0, 100.0, 225.0)
        );
        assert_eq!(
            cadre(taille(384, 216), taille(192, 108)),
            (0.0, 0.0, 384.0, 216.0)
        );
    }

    #[test]
    fn un_png_ecrit_se_relit_au_pixel_pres() {
        let dossier = Dossier::nouveau("photo-relecture");
        let _com = Com::ouvrir().unwrap();
        let images = fabrique_images().unwrap();
        let gpu = Gpu::creer(true).unwrap();
        let contexte = contexte(&gpu).unwrap();
        let chemin = dossier.0.join("image.png");
        // Un ancien fichier plus long ne laisse rien derrière lui.
        fs::write(&chemin, vec![7; 100_000]).unwrap();
        let pixels = bandes(PETIT);
        ecrire_png(&images, &chemin, PETIT, &pixels).unwrap();
        assert!(fs::metadata(&chemin).unwrap().len() < 100_000);

        let relue = lire_image(&images, &contexte, &chemin).unwrap();
        let cible = image(&contexte, PETIT, D2D1_BITMAP_OPTIONS_TARGET).unwrap();
        rendre(&contexte, &cible, |c| etaler(c, &relue, PETIT)).unwrap();
        assert!(lire_pixels(&contexte, &cible, PETIT).unwrap() == pixels);
    }

    #[test]
    fn deux_prises_sont_identiques_et_montrent_les_surfaces() {
        let dossier = Dossier::nouveau("photo-prises");
        let _com = Com::ouvrir().unwrap();
        let images = fabrique_images().unwrap();
        let chemin = dossier.0.join("fond.png");
        let fond = bandes(PETIT);
        ecrire_png(&images, &chemin, PETIT, &fond).unwrap();
        let prise = |theme: &Theme, sombre| {
            let gpu = Gpu::creer(true).unwrap();
            let contexte = contexte(&gpu).unwrap();
            let papier = lire_image(&images, &contexte, &chemin).unwrap();
            let prise = Prise {
                taille: PETIT,
                echelle: Echelle::du_dpi(96),
                sombre,
            };
            composer(&gpu, &contexte, theme, &papier, &[], &prise).unwrap()
        };
        let mut theme = Theme::defaut();
        let clair = prise(&theme, false);
        assert!(clair == prise(&theme, false));
        assert!(clair != prise(&theme, true));

        // Sans ombre, rien ne dépasse des surfaces.
        theme.matiere.ombre = 0.0;
        let nue = prise(&theme, false);
        let tailles = &theme.tailles;
        let (_, dock) = taille_dock(tailles);
        let ligne = |pixels: &[u32], y: f32| {
            let debut = y as usize * PETIT.width as usize;
            pixels[debut..debut + PETIT.width as usize].to_vec()
        };
        // Entre les surfaces, le fond est intact ; dessous, il est flouté : ni noir ni blanc.
        let floute = |p: u32| p != 0xFF00_0000 && p != 0xFFFF_FFFF;
        let sous_la_barre = tailles.detachement + tailles.barre;
        assert!(ligne(&nue, sous_la_barre) == ligne(&fond, 0.0));
        // Juste sous le trait du haut, au premier point où le bord de la barre est droit.
        let droit = (tailles.detachement + theme.formes.rayon.min(tailles.barre / 2.0)) as usize;
        assert!(floute(ligne(&nue, tailles.detachement + 2.0)[droit]));
        let bas_du_dock = PETIT.height as f32 - tailles.ecart;
        // Une bande blanche : le verre clair, sans flou, la laisserait blanche.
        let milieu = PETIT.width as usize / 2;
        let nette = ligne(&fond, 0.0);
        let blanche = (milieu..).find(|&x| nette[x] == 0xFFFF_FFFF).unwrap();
        assert!(floute(ligne(&nue, bas_du_dock - dock + 2.0)[blanche]));
        assert!(ligne(&nue, bas_du_dock) == ligne(&fond, 0.0));
        // Avec l'ombre du thème, elle se voit sous le dock.
        assert!(ligne(&clair, bas_du_dock) != ligne(&fond, 0.0));
    }

    #[test]
    fn deux_passages_donnent_les_memes_fichiers() {
        let dossier = Dossier::nouveau("photo-passages");
        let fond = dossier.0.join("fond.png");
        {
            let _com = Com::ouvrir().unwrap();
            ecrire_png(&fabrique_images().unwrap(), &fond, PETIT, &bandes(PETIT)).unwrap();
        }
        let passage = |nom| {
            let sortie = dossier.0.join(nom);
            let images = prendre(&sortie, Some(&fond)).unwrap();
            // Aucun fichier provisoire ne reste.
            assert_eq!(fs::read_dir(&sortie).unwrap().count(), images.len());
            images
                .iter()
                .map(|image| fs::read(image).unwrap())
                .collect::<Vec<_>>()
        };
        let premier = passage("a");
        assert_eq!(premier.len(), 4);
        assert!(premier == passage("b"));
    }

    #[test]
    fn chaque_direction_a_son_image() {
        let dossier = Dossier::nouveau("photo-directions");
        let images = prendre_directions(&dossier.0, None).unwrap();
        assert_eq!(images.len(), 12);
        let contenus: Vec<_> = images.iter().map(|i| fs::read(i).unwrap()).collect();
        for (rang, contenu) in contenus.iter().enumerate() {
            assert!(
                !contenus[rang + 1..].contains(contenu),
                "{:?}",
                images[rang]
            );
        }
    }

    #[test]
    fn un_echec_d_ecriture_ne_laisse_rien() {
        let dossier = Dossier::nouveau("photo-echec");
        // Un dossier occupe le nom de l'image : la mise en place échoue.
        let chemin = dossier.0.join("image.png");
        fs::create_dir(&chemin).unwrap();
        let _com = Com::ouvrir().unwrap();
        let images = fabrique_images().unwrap();
        assert!(enregistrer(&images, &chemin, PETIT, &bandes(PETIT)).is_err());
        assert_eq!(fs::read_dir(&dossier.0).unwrap().count(), 1);
    }

    #[test]
    fn un_dossier_ou_un_fond_inutilisable_est_nomme() {
        let dossier = Dossier::nouveau("photo-erreurs");
        let fichier = dossier.0.join("fichier");
        fs::write(&fichier, "pas une image").unwrap();

        let erreur = prendre(&fichier, None).unwrap_err();
        assert!(erreur.contains("impossible à écrire"), "{erreur}");
        assert!(erreur.contains(&fichier.display().to_string()), "{erreur}");

        for fond in [fichier, dossier.0.join("absent.png")] {
            let erreur = prendre(&dossier.0, Some(&fond)).unwrap_err();
            assert!(erreur.contains("illisible"), "{erreur}");
            assert!(erreur.contains(&fond.display().to_string()), "{erreur}");
        }
    }
}
