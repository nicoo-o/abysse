//! Fond d'une fenêtre : le flou de ce qui est derrière, teinté, ou une couleur unie.

use std::marker::PhantomData;

use windows::UI::Color;
use windows::UI::Composition::{CompositionColorBrush, ContainerVisual, SpriteVisual};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::core::{BOOL, Error, Result};
use windows_numerics::{Vector2, Vector3};

use crate::apparence::Apparence;
use crate::atelier::Atelier;
use crate::fenetre::Fenetre;

/// Couleurs du fond, tirées du thème par `Theme::fond`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Couleurs {
    /// Posée sur le flou : translucide.
    pub teinte: Color,
    /// Sans flou : opaque.
    pub unie: Color,
}

/// Fond aux coins arrondis, placé sous le contenu de sa fenêtre. Il disparaît de la fenêtre à sa destruction.
pub struct Fond {
    conteneur: ContainerVisual,
    flou: Result<SpriteVisual>,
    couleur: CompositionColorBrush,
    /// Comme l'atelier, il ne change pas de fil.
    _fil: PhantomData<*const ()>,
}

impl Drop for Fond {
    fn drop(&mut self) {
        // Sans parent, la fenêtre est déjà détruite : rien à retirer.
        let _ = self
            .conteneur
            .Parent()
            .and_then(|parent| parent.Children())
            .and_then(|enfants| enfants.Remove(&self.conteneur));
    }
}

impl Fond {
    /// Ajoute un fond invisible à la fenêtre : `placer` et `appliquer` le font apparaître.
    ///
    /// Un flou refusé par Windows n'est pas une erreur : voir `refus_du_flou`.
    ///
    /// # Errors
    /// Composition refuse un visuel.
    pub fn creer(atelier: &Atelier, fenetre: &Fenetre) -> Result<Self> {
        let compositeur = atelier.compositeur();
        let conteneur = compositeur.CreateContainerVisual()?;
        let couleur = compositeur.CreateColorBrush()?;
        let aplat = compositeur.CreateSpriteVisual()?;
        aplat.SetRelativeSizeAdjustment(Vector2::one())?;
        aplat.SetBrush(&couleur)?;
        conteneur.Children()?.InsertAtTop(&aplat)?;
        let flou = creer_flou(atelier, fenetre);
        if let Ok(flou) = &flou {
            conteneur.Children()?.InsertAtBottom(flou)?;
        }
        fenetre.racine().Children()?.InsertAtBottom(&conteneur)?;
        Ok(Self {
            conteneur,
            flou,
            couleur,
            _fil: PhantomData,
        })
    }

    /// Pourquoi Windows a refusé le flou, s'il l'a refusé : le fond reste alors uni.
    #[must_use]
    pub fn refus_du_flou(&self) -> Option<&Error> {
        self.flou.as_ref().err()
    }

    /// Place le fond, en pixels physiques dans la fenêtre.
    ///
    /// # Errors
    /// Composition refuse la forme.
    pub fn placer(&self, x: i32, y: i32, largeur: i32, hauteur: i32, rayon: i32) -> Result<()> {
        let taille = Vector2::new(largeur as f32, hauteur as f32);
        let coin = Vector2::new(rayon as f32, rayon as f32);
        let decoupe = self
            .conteneur
            .Compositor()?
            .CreateRectangleClipWithSidesAndRadius(
                0.0, 0.0, taille.X, taille.Y, coin, coin, coin, coin,
            )?;
        self.conteneur
            .SetOffset(Vector3::new(x as f32, y as f32, 0.0))?;
        self.conteneur.SetSize(taille)?;
        self.conteneur.SetClip(&decoupe)
    }

    /// Choisit entre le flou et la couleur unie selon les réglages de Windows.
    ///
    /// # Errors
    /// Composition refuse le changement.
    pub fn appliquer(&self, apparence: &Apparence, couleurs: Couleurs) -> Result<()> {
        let couleur = match &self.flou {
            Ok(flou) => {
                let visible = apparence.fond_flou();
                flou.SetIsVisible(visible)?;
                if visible {
                    couleurs.teinte
                } else {
                    couleurs.unie
                }
            }
            Err(_) => couleurs.unie,
        };
        self.couleur.SetColor(couleur)
    }
}

fn creer_flou(atelier: &Atelier, fenetre: &Fenetre) -> Result<SpriteVisual> {
    let actif = BOOL::from(true);
    // SAFETY: fenêtre vivante ; l'attribut lit un `BOOL`, valide pendant l'appel et de la taille annoncée.
    unsafe {
        DwmSetWindowAttribute(
            fenetre.hwnd(),
            DWMWA_USE_HOSTBACKDROPBRUSH,
            (&raw const actif).cast(),
            size_of::<BOOL>() as u32,
        )
    }?;
    let compositeur = atelier.compositeur();
    let flou = compositeur.CreateSpriteVisual()?;
    flou.SetRelativeSizeAdjustment(Vector2::one())?;
    flou.SetBrush(&compositeur.CreateHostBackdropBrush()?)?;
    Ok(flou)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::sync::Arc;

    use abysse_systeme::attente::{Evenement, Guetteur};
    use windows::core::HSTRING;

    use super::*;

    #[test]
    fn un_fond_detruit_quitte_sa_fenetre() {
        let atelier = Atelier::creer(true).unwrap();
        let guetteur = Guetteur::creer(Rc::new(|| {})).unwrap();
        let changement = Arc::new(Evenement::anonyme().unwrap());
        // Jamais montrée.
        let fenetre =
            Fenetre::creer(&atelier, &HSTRING::from("essai"), false, &changement).unwrap();
        let nombre = || fenetre.racine().Children().unwrap().Count().unwrap();
        let fond = Fond::creer(&atelier, &fenetre).unwrap();
        assert_eq!(nombre(), 1);
        drop(fond);
        assert_eq!(nombre(), 0);
        let survivant = Fond::creer(&atelier, &fenetre).unwrap();
        drop(fenetre);
        drop(survivant);
        atelier.fermer(&guetteur).unwrap();
    }
}
