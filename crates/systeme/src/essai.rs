//! Outils des tests : dossier temporaire effacé à la fin.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

pub struct Dossier(PathBuf);

impl Dossier {
    pub fn nouveau() -> Self {
        static SUIVANT: AtomicU32 = AtomicU32::new(0);
        let numero = SUIVANT.fetch_add(1, Ordering::Relaxed);
        let chemin =
            std::env::temp_dir().join(format!("abysse-test-{}-{numero}", std::process::id()));
        std::fs::create_dir_all(&chemin).unwrap();
        Self(chemin)
    }

    pub fn chemin(&self) -> &Path {
        &self.0
    }
}

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
