//! Fond d'une fenêtre : le vrai verre, le flou de ce qui est derrière, ou une couleur unie.
//!
//! Le vrai verre est éteint tant que `Fond::vitrer` ne reçoit pas d'`Oeil`. Le flou de Windows le remplace en attendant sa
//! première image et dès qu'il échoue.

use std::cell::Cell;
use std::marker::PhantomData;

use windows::Graphics::{RectInt32, SizeInt32};
use windows::UI::Color;
use windows::UI::Composition::{CompositionColorBrush, ContainerVisual, SpriteVisual};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::core::{BOOL, Error, Result};
use windows_numerics::{Vector2, Vector3};

use crate::apparence::Apparence;
use crate::atelier::Atelier;
use crate::fenetre::{Echelle, Fenetre};
use crate::oeil::{Oeil, Vue};
use crate::theme::Theme;
use crate::vitre::Vitre;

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
    vitre: Option<Vitre>,
    /// Place dans la fenêtre et rayon des coins, en pixels.
    place: Cell<(RectInt32, i32)>,
    /// Dernier réglage reçu : transparence permise, et couleurs.
    reglage: Cell<Option<(bool, Couleurs)>>,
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
            vitre: None,
            place: Cell::default(),
            reglage: Cell::new(None),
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
        self.place.set((
            RectInt32 {
                X: x,
                Y: y,
                Width: largeur,
                Height: hauteur,
            },
            rayon,
        ));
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
        self.reglage.set(Some((apparence.fond_flou(), couleurs)));
        self.montrer()
    }

    /// Pose le vrai verre à la place du flou de Windows, ou l'enlève si `oeil` est `None`. Il apparaît avec la première
    /// image donnée à `refleter`.
    ///
    /// Appeler après `placer`, avec un `Oeil` neuf, et de nouveau dès que la place, l'échelle, l'écran, le thème ou
    /// l'atelier change : le verre est taillé pour un endroit.
    ///
    /// # Errors
    /// La carte refuse le verre. Le flou de Windows reste en place.
    pub fn vitrer(
        &mut self,
        atelier: &Atelier,
        fenetre: &Fenetre,
        oeil: Option<&Oeil>,
        theme: &Theme,
        echelle: Echelle,
    ) -> Result<()> {
        self.devitrer()?;
        let (place, rayon) = self.place.get();
        let Some(oeil) = oeil.filter(|_| place.Width > 0 && place.Height > 0) else {
            return Ok(());
        };
        let mut coin = POINT {
            x: place.X,
            y: place.Y,
        };
        // SAFETY: fenêtre vivante, `coin` valide pendant l'appel.
        unsafe { ClientToScreen(fenetre.hwnd(), &raw mut coin) }.ok()?;
        let taille = SizeInt32 {
            Width: place.Width,
            Height: place.Height,
        };
        let coin = (coin.x - oeil.origine().x, coin.y - oeil.origine().y);
        let issue = Vitre::creer(atelier, theme, echelle, coin, taille, rayon, oeil.taille())
            .and_then(|vitre| self.poser(vitre));
        if issue.is_err() {
            self.devitrer()?;
        }
        atelier.gpu().absorber_perte(issue)
    }

    /// Redessine le vrai verre si ce qu'il recouvre a changé. Rend vrai s'il l'a fait.
    ///
    /// # Errors
    /// Le verre n'a pas pu être dessiné. Le flou de Windows est déjà revenu : lâcher l'`Oeil` et continuer.
    pub fn refleter(&mut self, atelier: &Atelier, vue: &Vue) -> Result<bool> {
        let Some(vitre) = &self.vitre else {
            return Ok(false);
        };
        let prete = vitre.est_prete();
        let issue = vitre.refleter(atelier, vue).and_then(|dessine| {
            if dessine && !prete {
                self.montrer()?;
            }
            Ok(dessine)
        });
        match issue {
            Ok(dessine) => Ok(dessine),
            Err(erreur) => {
                self.devitrer()?;
                atelier.gpu().absorber_perte(Err(erreur)).map(|()| false)
            }
        }
    }

    /// Vrai si le vrai verre est à l'écran, et non le flou de Windows ou la couleur unie.
    #[must_use]
    pub fn est_vitre(&self) -> bool {
        self.reglage.get().is_some_and(|(permis, _)| permis)
            && self.vitre.as_ref().is_some_and(Vitre::est_prete)
    }

    /// Enlève le vrai verre et rend le flou de Windows.
    ///
    /// # Errors
    /// Composition refuse le changement.
    pub fn devitrer(&mut self) -> Result<()> {
        let Some(vitre) = self.vitre.take() else {
            return Ok(());
        };
        // Le flou d'abord : il revient même si le retrait échoue ensuite.
        let montre = self.montrer();
        let enfants = self.conteneur.Children()?;
        for surface in [vitre.surface(), vitre.lumiere()] {
            // Absent si la pose a échoué en chemin.
            let _ = enfants.Remove(surface.visuel());
        }
        montre
    }

    /// Le verre va sous la teinte, sa lumière au-dessus.
    fn poser(&mut self, vitre: Vitre) -> Result<()> {
        let vitre = self.vitre.insert(vitre);
        let enfants = self.conteneur.Children()?;
        for surface in [vitre.surface(), vitre.lumiere()] {
            surface.visuel().SetIsVisible(false)?;
        }
        enfants.InsertAtTop(vitre.lumiere().visuel())?;
        match &self.flou {
            Ok(flou) => enfants.InsertAbove(vitre.surface().visuel(), flou),
            Err(_) => enfants.InsertAtBottom(vitre.surface().visuel()),
        }
    }

    /// Montre un seul fond : le verre s'il a une image, sinon le flou, sinon la couleur unie.
    fn montrer(&self) -> Result<()> {
        let Some((permis, couleurs)) = self.reglage.get() else {
            return Ok(());
        };
        let prete = self.est_vitre();
        if let Some(vitre) = &self.vitre {
            vitre.surface().visuel().SetIsVisible(prete)?;
            vitre.lumiere().visuel().SetIsVisible(prete)?;
        }
        if let Ok(flou) = &self.flou {
            flou.SetIsVisible(permis && !prete)?;
        }
        let transparent = prete || permis && self.flou.is_ok();
        self.couleur.SetColor(if transparent {
            couleurs.teinte
        } else {
            couleurs.unie
        })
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

    #[test]
    fn un_verre_retire_rend_le_flou() {
        let atelier = Atelier::creer(true).unwrap();
        let guetteur = Guetteur::creer(Rc::new(|| {})).unwrap();
        let changement = Arc::new(Evenement::anonyme().unwrap());
        let fenetre =
            Fenetre::creer(&atelier, &HSTRING::from("essai"), false, &changement).unwrap();
        let theme = Theme::defaut();
        let apparence = Apparence {
            sombre: false,
            transparence: true,
            animations: true,
            contraste_eleve: false,
            economie: false,
        };
        let mut fond = Fond::creer(&atelier, &fenetre).unwrap();
        fond.appliquer(&apparence, theme.fond(&apparence)).unwrap();
        let visible = |fond: &Fond| fond.flou.as_ref().unwrap().IsVisible().unwrap();
        let nombre = |fond: &Fond| fond.conteneur.Children().unwrap().Count().unwrap();
        let avant = nombre(&fond);

        let taille = SizeInt32 {
            Width: 200,
            Height: 100,
        };
        let vitre = Vitre::creer(
            &atelier,
            &theme,
            fenetre.echelle(),
            (0, 0),
            taille,
            20,
            taille,
        )
        .unwrap();
        fond.poser(vitre).unwrap();
        fond.montrer().unwrap();
        // Sans image, le verre serait un trou : le flou reste.
        assert!(!fond.est_vitre() && visible(&fond));
        assert_eq!(nombre(&fond), avant + 2);
        fond.flou.as_ref().unwrap().SetIsVisible(false).unwrap();
        fond.devitrer().unwrap();
        assert!(visible(&fond));
        assert_eq!(nombre(&fond), avant);

        drop(fond);
        drop(fenetre);
        atelier.fermer(&guetteur).unwrap();
    }
}
