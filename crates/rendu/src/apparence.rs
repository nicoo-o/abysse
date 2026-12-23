//! Réglages d'apparence de Windows, et leur surveillance sans minuterie.

use std::os::windows::io::{AsHandle, AsRawHandle};
use std::sync::Arc;

use abysse_systeme::attente::Evenement;
use windows::Foundation::{EventHandler, TypedEventHandler};
use windows::System::Power::{EnergySaverStatus, PowerManager};
use windows::UI::ViewManagement::UISettings;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, KEY_QUERY_VALUE, REG_NOTIFY_CHANGE_LAST_SET,
    REG_NOTIFY_THREAD_AGNOSTIC, RRF_RT_REG_DWORD, RegCloseKey, RegGetValueW,
    RegNotifyChangeKeyValue, RegOpenKeyExW,
};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW};
use windows::core::{PCWSTR, Result, w};

use abysse_systeme::com::garder_com;

/// Ce que Windows demande à l'affichage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Apparence {
    /// Mode sombre du système : barre des tâches et menu Démarrer, pas celui des applications.
    pub sombre: bool,
    /// « Effets de transparence ».
    pub transparence: bool,
    /// « Effets d'animation ».
    pub animations: bool,
    pub contraste_eleve: bool,
    /// Économiseur d'énergie en marche.
    pub economie: bool,
}

impl Apparence {
    /// Vrai si un fond flou est permis.
    #[must_use]
    pub const fn fond_flou(&self) -> bool {
        self.transparence && !self.contraste_eleve && !self.economie
    }
}

/// Abonnement à un événement de Windows, retiré à la destruction.
struct Abonnement {
    reglages: UISettings,
    jeton: i64,
    retirer: fn(&UISettings, i64) -> Result<()>,
}

impl Drop for Abonnement {
    fn drop(&mut self) {
        let _ = (self.retirer)(&self.reglages, self.jeton);
    }
}

/// Où Windows écrit le mode clair ou sombre, pour cet utilisateur.
const PERSONNALISATION: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
const SYSTEME_CLAIR: PCWSTR = w!("SystemUsesLightTheme");

/// Clé du registre surveillée.
struct Clef(HKEY);

impl Clef {
    fn ouvrir(nom: PCWSTR) -> Result<Self> {
        let mut clef = HKEY::default();
        // SAFETY: les noms passés ici sont des constantes terminées par un zéro ; `clef` est valide pendant l'appel.
        unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                nom,
                None,
                KEY_NOTIFY | KEY_QUERY_VALUE,
                &raw mut clef,
            )
        }
        .ok()?;
        Ok(Self(clef))
    }

    /// Demande un signal, un seul, au prochain changement de valeur.
    fn armer(&self, evenement: &Evenement) -> Result<()> {
        let handle = HANDLE(evenement.as_handle().as_raw_handle());
        let filtre = REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_THREAD_AGNOSTIC;
        // SAFETY: clé ouverte avec `KEY_NOTIFY` ; `Veilleur` la ferme avant l'événement.
        unsafe { RegNotifyChangeKeyValue(self.0, false, filtre, Some(handle), true) }.ok()
    }

    /// Reprend la surveillance, qui ne sert qu'une fois. Une clé absente ou recréée depuis est rouverte.
    ///
    /// Sans clé, Windows est à son réglage d'usine : la prochaine lecture réessaiera.
    fn surveiller(
        ancienne: Option<Self>,
        nom: PCWSTR,
        evenement: &Evenement,
    ) -> Result<Option<Self>> {
        evenement.effacer()?;
        if let Some(clef) = ancienne {
            if clef.armer(evenement).is_ok() {
                return Ok(Some(clef));
            }
            // La fermer peut signaler l'événement.
            drop(clef);
            evenement.effacer()?;
        }
        Ok(Self::ouvrir(nom)
            .ok()
            .filter(|clef| clef.armer(evenement).is_ok()))
    }

    /// Une valeur absente ou d'un autre type vaut le réglage d'usine de Windows : clair.
    fn est_sombre(&self) -> bool {
        let mut valeur = 1_u32;
        let mut taille = size_of::<u32>() as u32;
        // SAFETY: clé ouverte en lecture ; `valeur` fait la taille annoncée, et seul un DWORD est accepté.
        let issue = unsafe {
            RegGetValueW(
                self.0,
                None,
                SYSTEME_CLAIR,
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut valeur).cast()),
                Some(&raw mut taille),
            )
        };
        issue.is_ok() && valeur == 0
    }
}

impl Drop for Clef {
    fn drop(&mut self) {
        // SAFETY: clé ouverte par `ouvrir`, fermée une seule fois.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// Signale les changements d'apparence.
pub struct Veilleur {
    reglages: UISettings,
    _abonnements: [Abonnement; 4],
    // Avant `registre` : fermer la clé signale une dernière fois l'événement.
    clef: Option<Clef>,
    registre: Evenement,
    changement: Arc<Evenement>,
}

impl Veilleur {
    /// S'abonne aux réglages. `changement` est signalé à chacun, sauf au mode sombre, qui passe par `registre`.
    ///
    /// Windows n'annonce le contraste élevé qu'aux fenêtres : donner le même `changement` à `Fenetre::creer`.
    ///
    /// # Errors
    /// Windows refuse un abonnement.
    pub fn creer(changement: Arc<Evenement>) -> Result<Self> {
        garder_com()?;
        let reglages = UISettings::new()?;
        let abonner = |jeton, retirer| Abonnement {
            reglages: reglages.clone(),
            jeton,
            retirer,
        };
        // Ces rappels arrivent sur un autre fil : ils ne font que signaler.
        let signal = Arc::clone(&changement);
        let couleurs = abonner(
            reglages.ColorValuesChanged(&TypedEventHandler::new(move |_, _| signal.signaler()))?,
            UISettings::RemoveColorValuesChanged,
        );
        let signal = Arc::clone(&changement);
        let effets = abonner(
            reglages.AdvancedEffectsEnabledChanged(&TypedEventHandler::new(move |_, _| {
                signal.signaler()
            }))?,
            UISettings::RemoveAdvancedEffectsEnabledChanged,
        );
        let signal = Arc::clone(&changement);
        let animations = abonner(
            reglages
                .AnimationsEnabledChanged(&TypedEventHandler::new(move |_, _| signal.signaler()))?,
            UISettings::RemoveAnimationsEnabledChanged,
        );
        let signal = Arc::clone(&changement);
        let energie = abonner(
            PowerManager::EnergySaverStatusChanged(&EventHandler::new(move |_, _| {
                signal.signaler()
            }))?,
            |_, jeton| PowerManager::RemoveEnergySaverStatusChanged(jeton),
        );

        let registre = Evenement::anonyme()?;
        let clef = Clef::surveiller(None, PERSONNALISATION, &registre)?;
        Ok(Self {
            reglages,
            _abonnements: [couleurs, effets, animations, energie],
            clef,
            registre,
            changement,
        })
    }

    /// Signalé quand le mode sombre a pu changer. `lire` l'efface.
    #[must_use]
    pub const fn registre(&self) -> &Evenement {
        &self.registre
    }

    /// Efface les signaux puis lit les réglages, dans cet ordre : un changement survenu entre les deux réveille encore.
    ///
    /// # Errors
    /// Un réglage est illisible.
    pub fn lire(&mut self) -> Result<Apparence> {
        self.changement.effacer()?;
        // Une surveillance encore en place ne se redemande pas.
        if self.clef.is_none() || self.registre.est_signale() {
            self.clef = Clef::surveiller(self.clef.take(), PERSONNALISATION, &self.registre)?;
        }
        Ok(Apparence {
            sombre: self.clef.as_ref().is_some_and(Clef::est_sombre),
            transparence: self.reglages.AdvancedEffectsEnabled()?,
            animations: self.reglages.AnimationsEnabled()?,
            contraste_eleve: lire_contraste_eleve()?,
            economie: PowerManager::EnergySaverStatus()? == EnergySaverStatus::On,
        })
    }
}

fn lire_contraste_eleve() -> Result<bool> {
    let mut contraste = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let sortie = Some((&raw mut contraste).cast());
    // SAFETY: `contraste` porte sa taille et vit pendant l'appel ; aucun réglage n'est changé.
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contraste.cbSize,
            sortie,
            Default::default(),
        )
    }?;
    Ok(contraste.dwFlags.contains(HCF_HIGHCONTRASTON))
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Registry::{
        REG_DWORD, REG_OPTION_NON_VOLATILE, RegCreateKeyExW, RegDeleteKeyW, RegSetKeyValueW,
    };

    use super::*;

    const NORMALE: Apparence = Apparence {
        sombre: true,
        transparence: true,
        animations: true,
        contraste_eleve: false,
        economie: false,
    };

    #[test]
    fn le_flou_cede_a_chaque_reglage_qui_l_interdit() {
        assert!(NORMALE.fond_flou());
        let sans_animation = Apparence {
            animations: false,
            ..NORMALE
        };
        assert!(sans_animation.fond_flou());
        for interdite in [
            Apparence {
                transparence: false,
                ..NORMALE
            },
            Apparence {
                contraste_eleve: true,
                ..NORMALE
            },
            Apparence {
                economie: true,
                ..NORMALE
            },
        ] {
            assert!(!interdite.fond_flou(), "{interdite:?}");
        }
    }

    #[test]
    fn lire_efface_le_signal() {
        let changement = Arc::new(Evenement::anonyme().unwrap());
        let mut veilleur = Veilleur::creer(Arc::clone(&changement)).unwrap();
        changement.signaler().unwrap();
        veilleur.lire().unwrap();
        assert!(!changement.est_signale());
    }

    /// Clé d'essai sous celle d'Abysse, effacée à la fin même si le test échoue.
    struct ClefEssai(PCWSTR);

    impl ClefEssai {
        fn creer(nom: PCWSTR) -> Self {
            let mut clef = HKEY::default();
            // SAFETY: nom constant ; `clef` est valide pendant l'appel.
            unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    nom,
                    None,
                    None,
                    REG_OPTION_NON_VOLATILE,
                    KEY_QUERY_VALUE,
                    None,
                    &raw mut clef,
                    None,
                )
            }
            .ok()
            .unwrap();
            drop(Clef(clef));
            Self(nom)
        }

        fn ecrire(&self, valeur: u32) {
            let donnee = Some((&raw const valeur).cast());
            let taille = size_of::<u32>() as u32;
            // SAFETY: noms constants ; `valeur` est un DWORD de la taille annoncée.
            unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    self.0,
                    SYSTEME_CLAIR,
                    REG_DWORD.0,
                    donnee,
                    taille,
                )
            }
            .ok()
            .unwrap();
        }
    }

    impl Drop for ClefEssai {
        fn drop(&mut self) {
            // SAFETY: nom constant d'une clé créée par ce test, sans sous-clé.
            let _ = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, self.0) };
        }
    }

    #[test]
    fn la_clef_signale_chaque_changement_du_mode() {
        let essai = ClefEssai::creer(w!(r"Software\Abysse\essai-apparence"));
        let evenement = Evenement::anonyme().unwrap();
        let clef = Clef::ouvrir(essai.0).unwrap();
        assert!(!clef.est_sombre(), "sans valeur, Windows est clair");
        for (valeur, sombre) in [(0, true), (1, false)] {
            evenement.effacer().unwrap();
            clef.armer(&evenement).unwrap();
            assert!(!evenement.est_signale());
            essai.ecrire(valeur);
            assert!(evenement.est_signale());
            assert_eq!(clef.est_sombre(), sombre);
        }
    }

    #[test]
    fn la_surveillance_survit_a_une_clef_recreee() {
        const NOM: PCWSTR = w!(r"Software\Abysse\essai-apparence-recreee");
        let evenement = Evenement::anonyme().unwrap();
        assert!(
            Clef::surveiller(None, NOM, &evenement).unwrap().is_none(),
            "clé absente"
        );
        let essai = ClefEssai::creer(NOM);
        let ancienne = Clef::surveiller(None, NOM, &evenement).unwrap();
        assert!(ancienne.is_some());
        drop(essai);
        assert!(evenement.est_signale(), "effacer la clé réveille");

        let essai = ClefEssai::creer(NOM);
        let clef = Clef::surveiller(ancienne, NOM, &evenement)
            .unwrap()
            .unwrap();
        assert!(!evenement.est_signale());
        essai.ecrire(0);
        assert!(evenement.est_signale());
        assert!(clef.est_sombre());
    }
}
