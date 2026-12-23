//! Surface dessinée par Direct2D et montrée par Composition.

use std::marker::PhantomData;

use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::Graphics::SizeInt32;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, SpriteVisual};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, ID2D1DeviceContext,
};
use windows::Win32::System::WinRT::Composition::ICompositionDrawingSurfaceInterop;
use windows::core::{Interface, Result};
use windows_numerics::{Matrix3x2, Vector2, Vector3};

use crate::atelier::Atelier;
use crate::fenetre::Echelle;

/// Image transparente et le visuel qui la montre, pixel pour pixel.
pub struct Surface {
    surface: CompositionDrawingSurface,
    visuel: SpriteVisual,
    taille: SizeInt32,
    /// Comme l'atelier, elle ne change pas de fil.
    _fil: PhantomData<*const ()>,
}

impl Surface {
    /// Crée une surface vide de cette taille en pixels physiques, au moins un par côté.
    ///
    /// # Errors
    /// Windows refuse la surface, y compris parce que la carte est perdue : voir `Gpu::est_perdu`.
    pub fn creer(atelier: &Atelier, largeur: i32, hauteur: i32) -> Result<Self> {
        let taille = borner(largeur, hauteur);
        let surface = atelier.graphique().CreateDrawingSurface2(
            taille,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )?;
        let brosse = atelier
            .compositeur()
            .CreateSurfaceBrushWithSurface(&surface)?;
        // Un pixel de l'image pour un pixel de l'écran, calé en haut à gauche.
        brosse.SetStretch(CompositionStretch::None)?;
        brosse.SetHorizontalAlignmentRatio(0.0)?;
        brosse.SetVerticalAlignmentRatio(0.0)?;
        brosse.SetSnapToPixels(true)?;
        let visuel = atelier.compositeur().CreateSpriteVisual()?;
        visuel.SetBrush(&brosse)?;
        visuel.SetSize(vecteur(taille))?;
        Ok(Self {
            surface,
            visuel,
            taille,
            _fil: PhantomData,
        })
    }

    /// Visuel à insérer sous la racine d'une fenêtre.
    #[must_use]
    pub const fn visuel(&self) -> &SpriteVisual {
        &self.visuel
    }

    /// Taille en pixels physiques.
    #[must_use]
    pub const fn taille(&self) -> SizeInt32 {
        self.taille
    }

    /// Place le coin haut gauche, en pixels physiques dans la fenêtre.
    ///
    /// # Errors
    /// Windows refuse le déplacement.
    pub fn placer(&self, x: i32, y: i32) -> Result<()> {
        self.visuel.SetOffset(Vector3::new(x as f32, y as f32, 0.0))
    }

    /// Change la taille en pixels physiques. Le contenu est à redessiner.
    ///
    /// Si la carte est perdue, la taille ne change pas, `Gpu::perte` est signalé et l'appel réussit.
    ///
    /// # Errors
    /// Windows refuse la taille.
    pub fn redimensionner(&mut self, atelier: &Atelier, largeur: i32, hauteur: i32) -> Result<()> {
        let taille = borner(largeur, hauteur);
        if taille == self.taille {
            return Ok(());
        }
        let issue = self.changer_taille(taille);
        atelier.gpu().absorber_perte(issue)
    }

    fn changer_taille(&mut self, taille: SizeInt32) -> Result<()> {
        self.surface.Resize(taille)?;
        self.visuel.SetSize(vecteur(taille))?;
        self.taille = taille;
        Ok(())
    }

    /// Redessine toute la surface, en DIP depuis son coin haut gauche, sur un fond transparent.
    ///
    /// `dessin` ne garde pas le contexte et ne dessine dans aucune autre surface. S'il change la transformation,
    /// il compose la sienne avec celle qu'il a reçue.
    ///
    /// Si la carte est perdue, rien n'est dessiné, `Gpu::perte` est signalé et l'appel réussit : la recréation, qui
    /// redessine tout, vient avec ce réveil.
    ///
    /// # Errors
    /// Le dessin échoue pour une autre raison.
    pub fn dessiner(
        &self,
        atelier: &Atelier,
        echelle: Echelle,
        dessin: impl FnOnce(&ID2D1DeviceContext) -> Result<()>,
    ) -> Result<()> {
        atelier
            .gpu()
            .absorber_perte(self.dessiner_ou_echouer(atelier, echelle, dessin))
    }

    /// Comme `dessiner`, mais rend aussi la perte de la carte, pour qui doit savoir si l'image est vraiment là.
    pub(crate) fn dessiner_ou_echouer(
        &self,
        atelier: &Atelier,
        echelle: Echelle,
        dessin: impl FnOnce(&ID2D1DeviceContext) -> Result<()>,
    ) -> Result<()> {
        self.ouvrir_et_peindre(echelle, dessin)?;
        atelier.compter_image();
        Ok(())
    }

    fn ouvrir_et_peindre(
        &self,
        echelle: Echelle,
        dessin: impl FnOnce(&ID2D1DeviceContext) -> Result<()>,
    ) -> Result<()> {
        let interop: ICompositionDrawingSurfaceInterop = self.surface.cast()?;
        let mut origine = POINT::default();
        // SAFETY: `origine` est valide pendant l'appel. Un échec n'ouvre rien : pas d'`EndDraw` à faire.
        let contexte: ID2D1DeviceContext = unsafe { interop.BeginDraw(None, &raw mut origine) }?;
        let peinture = peindre(&contexte, origine, self.taille, echelle, dessin);
        // SAFETY: ferme le `BeginDraw` ci-dessus, même si le dessin a échoué : sinon tous les suivants échoueraient.
        let fermeture = unsafe { interop.EndDraw() };
        peinture.and(fermeture)
    }
}

/// Peint la zone de `taille` pixels placée en `origine`, dans un dessin déjà ouvert, sans en sortir.
pub(crate) fn peindre(
    contexte: &ID2D1DeviceContext,
    origine: POINT,
    taille: SizeInt32,
    echelle: Echelle,
    dessin: impl FnOnce(&ID2D1DeviceContext) -> Result<()>,
) -> Result<()> {
    // L'échelle passe par la transformation et non par `SetDpi` : Direct2D cale alors le texte sur les pixels. Avec
    // `SetDpi`, il le cale sur les DIP, et sa netteté dépend de la place que Composition donne à la surface.
    let facteur = echelle.facteur();
    let vers_les_pixels = Matrix3x2 {
        M11: facteur,
        M12: 0.0,
        M21: 0.0,
        M22: facteur,
        M31: origine.x as f32,
        M32: origine.y as f32,
    };
    let zone = D2D_RECT_F {
        left: 0.0,
        top: 0.0,
        right: echelle.dip(taille.Width),
        bottom: echelle.dip(taille.Height),
    };
    // SAFETY: contexte vivant, appel sans pointeur.
    unsafe { contexte.SetDpi(96.0, 96.0) };
    // ClearType a besoin d'un fond opaque, que ces surfaces n'ont pas.
    // SAFETY: idem.
    unsafe { contexte.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE) };
    // SAFETY: `vers_les_pixels` vit pendant l'appel.
    unsafe { contexte.SetTransform(&raw const vers_les_pixels) };
    // SAFETY: `zone` vit pendant l'appel ; la découpe est retirée plus bas.
    unsafe { contexte.PushAxisAlignedClip(&raw const zone, D2D1_ANTIALIAS_MODE_ALIASED) };
    // La surface reçue contient n'importe quoi.
    // SAFETY: `None` demande le noir transparent.
    unsafe { contexte.Clear(None) };
    let issue = dessin(contexte);
    // SAFETY: retire la découpe posée ci-dessus.
    unsafe { contexte.PopAxisAlignedClip() };
    issue
}

fn borner(largeur: i32, hauteur: i32) -> SizeInt32 {
    SizeInt32 {
        Width: largeur.max(1),
        Height: hauteur.max(1),
    }
}

fn vecteur(taille: SizeInt32) -> Vector2 {
    Vector2::new(taille.Width as f32, taille.Height as f32)
}
