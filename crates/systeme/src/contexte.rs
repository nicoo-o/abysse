//! Où Abysse range ses données, et comment il nomme ses objets Windows partagés.

use std::path::{Path, PathBuf};

use windows::core::HSTRING;

/// Dossier de données et noms d'objets, communs à Abysse et à son garde.
#[derive(Clone, Debug)]
pub struct Contexte {
    dossier: PathBuf,
    suffixe: String,
}

impl Contexte {
    /// Contexte réel : `%LOCALAPPDATA%\Abysse`. `None` si la variable manque.
    #[cfg(not(feature = "barre-factice"))]
    #[must_use]
    pub fn du_poste() -> Option<Self> {
        let locales = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty())?;
        Some(Self {
            dossier: PathBuf::from(locales).join("Abysse"),
            suffixe: String::new(),
        })
    }

    /// Contexte d'essai, imposé par `ABYSSE_ESSAI_DOSSIER` et `ABYSSE_ESSAI_NOM`.
    #[cfg(feature = "barre-factice")]
    #[must_use]
    pub fn du_poste() -> Option<Self> {
        let dossier = std::env::var_os("ABYSSE_ESSAI_DOSSIER").filter(|v| !v.is_empty())?;
        let nom = std::env::var("ABYSSE_ESSAI_NOM")
            .ok()
            .filter(|v| !v.is_empty())?;
        Some(Self {
            dossier: PathBuf::from(dossier),
            suffixe: format!("-essai-{nom}"),
        })
    }

    #[must_use]
    pub fn dossier(&self) -> &Path {
        &self.dossier
    }

    /// Nom d'un objet Windows (mutex, événement), limité à la session de l'utilisateur.
    #[must_use]
    pub fn nom_objet(&self, objet: &str) -> HSTRING {
        HSTRING::from(format!(r"Local\Abysse-{objet}{}", self.suffixe))
    }

    /// Classe de la fausse barre de cet essai.
    #[cfg(feature = "barre-factice")]
    #[must_use]
    pub fn classe_fausse_barre(&self) -> HSTRING {
        HSTRING::from(format!("AbysseFausseBarre{}", self.suffixe))
    }
}
