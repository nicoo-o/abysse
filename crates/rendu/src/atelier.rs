//! Ce que toutes les fenêtres partagent : la file du fil d'interface, le compositeur et les périphériques.

use std::cell::Cell;
use std::os::windows::io::AsHandle;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use abysse_systeme::attente::{Evenement, Guetteur, Reveil};
use windows::System::DispatcherQueueController;
use windows::UI::Composition::{CompositionGraphicsDevice, Compositor};
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::System::WinRT::Composition::{
    ICompositionGraphicsDeviceInterop, ICompositorInterop,
};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
};
use windows::core::{Interface, Result};
use windows_future::AsyncActionCompletedHandler;

use crate::gpu::Gpu;

/// Délai laissé à la file pour s'arrêter.
const ARRET_MAXIMAL: Duration = Duration::from_secs(2);

/// Garde COM ouvert jusqu'à la fin du programme. À appeler avant de créer un objet WinRT que l'on garde.
///
/// Sinon le fil d'interface emprunte COM au premier fil qui l'ouvre. Quand ce fil le ferme, Windows décharge les DLL
/// de nos objets encore vivants, et s'en servir plante le programme.
///
/// # Errors
/// Windows refuse d'ouvrir COM.
pub(crate) fn garder_com() -> Result<()> {
    static OUVERT: OnceLock<Result<()>> = OnceLock::new();
    OUVERT
        .get_or_init(|| {
            // SAFETY: appel sans condition. Le jeton rendu est abandonné exprès : COM ne se referme jamais.
            unsafe { CoIncrementMTAUsage() }.map(|_| ())
        })
        .clone()
}

/// Atelier du fil d'interface. Un seul par fil ; il ne change pas de fil.
///
/// Les fenêtres et les surfaces se libèrent avant lui.
pub struct Atelier {
    graphique: CompositionGraphicsDevice,
    compositeur: Compositor,
    gpu: Gpu,
    images: Cell<u64>,
    file: DispatcherQueueController,
}

impl Atelier {
    /// Prépare ce fil au dessin. Le rendu passe par le processeur si `logiciel`.
    ///
    /// # Errors
    /// Le fil a déjà une file, ou COM ou les périphériques sont refusés.
    pub fn creer(logiciel: bool) -> Result<Self> {
        garder_com()?;
        let gpu = Gpu::creer(logiciel)?;
        let options = DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        };
        // SAFETY: `options` est complète ; Windows refuse de lui-même un fil qui a déjà une file.
        let file = unsafe { CreateDispatcherQueueController(options) }?;
        let compositeur = Compositor::new()?;
        let interop: ICompositorInterop = compositeur.cast()?;
        // SAFETY: périphérique Direct2D vivant.
        let graphique = unsafe { interop.CreateGraphicsDevice(gpu.d2d()) }?;
        Ok(Self {
            graphique,
            compositeur,
            gpu,
            images: Cell::new(0),
            file,
        })
    }

    /// Remplace les périphériques. Les surfaces restent en place, mais leur taille et leur contenu sont à refaire.
    ///
    /// # Errors
    /// Aucun périphérique ne peut être créé, ou les pertes se suivent sans fin : renoncer, ou attendre pour redessiner.
    pub fn recreer(&mut self) -> Result<()> {
        self.gpu.recreer()?;
        let interop: ICompositionGraphicsDeviceInterop = self.graphique.cast()?;
        // SAFETY: périphérique Direct2D neuf et vivant ; aucun dessin n'est ouvert, car il emprunterait `self`.
        let issue = unsafe { interop.SetRenderingDevice(self.gpu.d2d()) };
        self.gpu.absorber_perte(issue)
    }

    #[must_use]
    pub const fn compositeur(&self) -> &Compositor {
        &self.compositeur
    }

    #[must_use]
    pub const fn gpu(&self) -> &Gpu {
        &self.gpu
    }

    pub(crate) const fn graphique(&self) -> &CompositionGraphicsDevice {
        &self.graphique
    }

    /// Nombre d'images dessinées : il ne bouge pas quand rien ne change.
    #[must_use]
    pub const fn images(&self) -> u64 {
        self.images.get()
    }

    pub(crate) fn compter_image(&self) {
        self.images.set(self.images.get() + 1);
    }

    /// Libère tout, puis arrête la file en laissant passer les messages dont elle a besoin.
    ///
    /// Les autres réveils du guetteur sont perdus : à n'appeler qu'en quittant.
    ///
    /// # Errors
    /// La file ne s'arrête pas à temps.
    pub fn fermer(self, guetteur: &Guetteur) -> Result<()> {
        let Self {
            graphique,
            compositeur,
            gpu,
            file,
            ..
        } = self;
        drop(graphique);
        drop(compositeur);
        drop(gpu);

        let fini = Arc::new(Evenement::anonyme()?);
        let arret = file.ShutdownQueueAsync()?;
        let signal = Arc::clone(&fini);
        arret.SetCompleted(&AsyncActionCompletedHandler::new(move |_, _| {
            signal.signaler()
        }))?;
        let fin = Instant::now() + ARRET_MAXIMAL;
        loop {
            let reste = fin.saturating_duration_since(Instant::now());
            let delai = u32::try_from(reste.as_millis()).unwrap_or(u32::MAX);
            match guetteur.attendre(&[fini.as_handle()], Some(delai))? {
                Reveil::Objet(_) | Reveil::Delai => break,
                Reveil::Raccourci | Reveil::Suite | Reveil::BarreCreee => {}
            }
        }
        // Échoue si l'arrêt a échoué ou n'est pas fini.
        arret.GetResults()
    }
}
