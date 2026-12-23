//! Description d'un effet Direct2D pour Composition, qui n'accepte un effet que par cette interface.

use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{
    IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl,
};
use windows::UI::Composition::{
    CompositionBrush, CompositionEffectBrush, CompositionEffectSourceParameter, Compositor,
};
use windows::Win32::Foundation::{E_BOUNDS, E_NOTIMPL};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_2DAFFINETRANSFORM_INTERPOLATION_MODE_LINEAR, D2D1_BORDER_MODE_HARD,
};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1DisplacementMap, CLSID_D2D12DAffineTransform, D2D1_CHANNEL_SELECTOR_G,
    D2D1_CHANNEL_SELECTOR_R,
};
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    GRAPHICS_EFFECT_PROPERTY_MAPPING, IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl,
};
use windows::core::{GUID, HSTRING, Interface, PCWSTR, Result, implement};

/// Un effet, ses propriétés dans l'ordre de leur indice Direct2D, et les noms des images qu'il reçoit.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Effet {
    identifiant: GUID,
    proprietes: Vec<IPropertyValue>,
    sources: Vec<HSTRING>,
}

impl IGraphicsEffectSource_Impl for Effet_Impl {}

impl IGraphicsEffect_Impl for Effet_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(HSTRING::new())
    }

    // Le nom ne sert qu'à animer une propriété : l'essai n'anime rien.
    fn SetName(&self, _nom: &HSTRING) -> Result<()> {
        Ok(())
    }
}

impl IGraphicsEffectD2D1Interop_Impl for Effet_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.identifiant)
    }

    fn GetNamedPropertyMapping(
        &self,
        _nom: &PCWSTR,
        _indice: *mut u32,
        _forme: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.proprietes.len() as u32)
    }

    fn GetProperty(&self, indice: u32) -> Result<IPropertyValue> {
        let propriete = self.proprietes.get(indice as usize);
        propriete.cloned().ok_or_else(|| E_BOUNDS.into())
    }

    fn GetSource(&self, indice: u32) -> Result<IGraphicsEffectSource> {
        let nom = self.sources.get(indice as usize).ok_or(E_BOUNDS)?;
        CompositionEffectSourceParameter::Create(nom)?.cast()
    }

    fn GetSourceCount(&self) -> Result<u32> {
        Ok(self.sources.len() as u32)
    }
}

fn brosse(
    compositeur: &Compositor,
    effet: Effet,
    fond: &CompositionBrush,
) -> Result<CompositionEffectBrush> {
    let sources = effet.sources.clone();
    let effet: IGraphicsEffect = effet.into();
    let brosse = compositeur.CreateEffectFactory(&effet)?.CreateBrush()?;
    for nom in &sources {
        brosse.SetSourceParameter(nom, fond)?;
    }
    Ok(brosse)
}

/// Le fond passé par une matrice 3×2, dans l'ordre M11, M12, M21, M22, dx, dy, en pixels de la fenêtre.
pub fn affine(
    compositeur: &Compositor,
    fond: &CompositionBrush,
    matrice: [f32; 6],
) -> Result<CompositionEffectBrush> {
    let effet = Effet {
        identifiant: CLSID_D2D12DAffineTransform,
        proprietes: vec![
            PropertyValue::CreateUInt32(D2D1_2DAFFINETRANSFORM_INTERPOLATION_MODE_LINEAR.0 as u32)?
                .cast()?,
            PropertyValue::CreateUInt32(D2D1_BORDER_MODE_HARD.0 as u32)?.cast()?,
            PropertyValue::CreateSingleArray(&matrice)?.cast()?,
            PropertyValue::CreateSingle(0.0)?.cast()?,
        ],
        sources: vec![HSTRING::from("fond")],
    };
    brosse(compositeur, effet, fond)
}

/// Le fond déplacé point par point d'après ses propres couleurs : la forme la plus simple d'une carte de déplacement.
pub fn deplacement(
    compositeur: &Compositor,
    fond: &CompositionBrush,
    force: f32,
) -> Result<CompositionEffectBrush> {
    let effet = Effet {
        identifiant: CLSID_D2D1DisplacementMap,
        proprietes: vec![
            PropertyValue::CreateSingle(force)?.cast()?,
            PropertyValue::CreateUInt32(D2D1_CHANNEL_SELECTOR_R.0 as u32)?.cast()?,
            PropertyValue::CreateUInt32(D2D1_CHANNEL_SELECTOR_G.0 as u32)?.cast()?,
        ],
        sources: vec![HSTRING::from("fond"), HSTRING::from("carte")],
    };
    brosse(compositeur, effet, fond)
}
