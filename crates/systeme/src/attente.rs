//! Objets nommés partagés entre Abysse et son garde, et attente sans minuterie.

use std::cell::{Cell, RefCell};
use std::os::windows::io::{AsHandle, AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle};
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    HANDLE, HWND, LPARAM, LRESULT, WAIT_ABANDONED_0, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT,
    WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, ReleaseMutex, ResetEvent,
    SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey,
    UnregisterHotKey, VK_F10, VK_F11,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, MWMO_INPUTAVAILABLE,
    MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, QS_ALLINPUT, RegisterClassExW,
    RegisterWindowMessageW, WM_ENDSESSION, WM_HOTKEY, WM_QUERYENDSESSION, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{Error, HSTRING, PCWSTR, Result, w};

/// Raccourci de secours. F12 est réservé au débogueur par Windows.
pub const RACCOURCI: &str = "Ctrl+Alt+Maj+F11";
const ID_RACCOURCI: i32 = 1;
/// Raccourci qui joue le mouvement suivant de la démonstration.
pub const SUITE: &str = "Ctrl+Alt+Maj+F10";
const ID_SUITE: i32 = 2;
const TOUCHES: HOT_KEY_MODIFIERS =
    HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_SHIFT.0 | MOD_NOREPEAT.0);

fn posseder(handle: HANDLE) -> OwnedHandle {
    // SAFETY: appelée seulement sur un handle neuf, non nul, que Windows vient de nous confier.
    unsafe { OwnedHandle::from_raw_handle(handle.0) }
}

fn brut(handle: BorrowedHandle<'_>) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}

/// Événement, nommé ou non, qui reste signalé jusqu'à `effacer`.
pub struct Evenement(OwnedHandle);

impl Evenement {
    /// Crée l'événement, ou ouvre celui qui porte déjà ce nom.
    ///
    /// # Errors
    /// Windows refuse la création.
    pub fn creer(nom: &HSTRING) -> Result<Self> {
        // SAFETY: le nom est une chaîne terminée par un zéro ; la sécurité par défaut est celle de l'utilisateur.
        let handle = unsafe { CreateEventW(None, true, false, nom) }?;
        Ok(Self(posseder(handle)))
    }

    /// Crée un événement sans nom, propre à ce processus.
    ///
    /// # Errors
    /// Windows refuse la création.
    pub fn anonyme() -> Result<Self> {
        // SAFETY: aucun nom ; la sécurité par défaut est celle de l'utilisateur.
        let handle = unsafe { CreateEventW(None, true, false, None) }?;
        Ok(Self(posseder(handle)))
    }

    /// Ouvre un événement déjà créé par un autre processus, seulement pour le signaler.
    ///
    /// # Errors
    /// Aucun événement ne porte ce nom.
    pub fn signaler_existant(nom: &HSTRING) -> Result<()> {
        // SAFETY: le nom est une chaîne terminée par un zéro.
        let handle = unsafe { OpenEventW(EVENT_MODIFY_STATE, false, nom) }?;
        Self(posseder(handle)).signaler()
    }

    /// # Errors
    /// Windows refuse le changement.
    pub fn signaler(&self) -> Result<()> {
        // SAFETY: le handle est ouvert tant que `self` vit.
        unsafe { SetEvent(brut(self.0.as_handle())) }
    }

    /// # Errors
    /// Windows refuse le changement.
    pub fn effacer(&self) -> Result<()> {
        // SAFETY: le handle est ouvert tant que `self` vit.
        unsafe { ResetEvent(brut(self.0.as_handle())) }
    }

    #[must_use]
    pub fn est_signale(&self) -> bool {
        // SAFETY: le handle est ouvert tant que `self` vit ; l'attente est nulle.
        let issue = unsafe { WaitForSingleObject(brut(self.0.as_handle()), 0) };
        issue == WAIT_OBJECT_0
    }
}

impl AsHandle for Evenement {
    fn as_handle(&self) -> BorrowedHandle<'_> {
        self.0.as_handle()
    }
}

/// Mutex nommé.
pub struct Verrou(OwnedHandle);

/// Verrou tenu par ce fil, rendu à la destruction.
pub struct Prise<'a> {
    verrou: &'a Verrou,
    /// Un mutex appartient au fil qui l'a pris : la prise ne change pas de fil.
    _fil: std::marker::PhantomData<*const ()>,
}

impl Verrou {
    /// # Errors
    /// Windows refuse la création.
    pub fn creer(nom: &HSTRING) -> Result<Self> {
        // SAFETY: le nom est une chaîne terminée par un zéro.
        let handle = unsafe { CreateMutexW(None, false, nom) }?;
        Ok(Self(posseder(handle)))
    }

    /// Prend le verrou, ou renonce après `delai_ms`. Un verrou laissé par un processus mort est pris.
    #[must_use]
    pub fn prendre(&self, delai_ms: u32) -> Option<Prise<'_>> {
        // SAFETY: le handle est ouvert tant que `self` vit.
        let issue = unsafe { WaitForSingleObject(brut(self.0.as_handle()), delai_ms) };
        (issue == WAIT_OBJECT_0 || issue == WAIT_ABANDONED_0).then(|| Prise {
            verrou: self,
            _fil: std::marker::PhantomData,
        })
    }
}

impl Drop for Prise<'_> {
    fn drop(&mut self) {
        // SAFETY: ce fil tient le mutex, et `verrou` vit au moins aussi longtemps que la prise.
        let _ = unsafe { ReleaseMutex(brut(self.verrou.0.as_handle())) };
    }
}

/// Attend le premier des objets, sans traiter de message. `None` après `delai_ms`, ou si l'attente échoue.
#[must_use]
pub fn attendre_objets(objets: &[BorrowedHandle<'_>], delai_ms: u32) -> Option<usize> {
    let handles: Vec<HANDLE> = objets.iter().map(|&o| brut(o)).collect();
    // SAFETY: les handles restent ouverts pendant l'attente, garanti par leur emprunt.
    let issue = unsafe { WaitForMultipleObjects(&handles, false, delai_ms) };
    let rang = issue.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
    (rang < handles.len()).then_some(rang)
}

/// Ce qui a mis fin à l'attente.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reveil {
    /// L'objet de ce rang est signalé.
    Objet(usize),
    /// Le raccourci de secours a été frappé.
    Raccourci,
    /// Le raccourci de la démonstration a été frappé.
    Suite,
    /// Explorer vient de recréer sa barre (ou l'échelle de l'écran principal a changé).
    BarreCreee,
    Delai,
}

thread_local! {
    static RACCOURCI_FRAPPE: Cell<bool> = const { Cell::new(false) };
    static SUITE_FRAPPEE: Cell<bool> = const { Cell::new(false) };
    static BARRE_CREEE: Cell<bool> = const { Cell::new(false) };
    static MESSAGE_BARRE_CREEE: Cell<u32> = const { Cell::new(0) };
    static FIN_DE_SESSION: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

/// Fenêtre cachée de premier niveau : seules ces fenêtres reçoivent `TaskbarCreated`.
///
/// Une seule par fil, car ses signaux sont gardés par fil.
pub struct Guetteur {
    hwnd: HWND,
}

impl Guetteur {
    /// Crée la fenêtre. `fin_de_session` est appelée quand Windows ferme la session : le processus peut être tué
    /// dès qu'elle rend la main.
    ///
    /// # Errors
    /// Windows refuse la fenêtre.
    pub fn creer(fin_de_session: Rc<dyn Fn()>) -> Result<Self> {
        const CLASSE: PCWSTR = w!("AbysseGuetteur");
        // SAFETY: nom constant terminé par un zéro.
        let message = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        if message == 0 {
            return Err(Error::from_thread());
        }
        MESSAGE_BARRE_CREEE.set(message);

        // SAFETY: `None` désigne l'exécutable en cours, toujours chargé.
        let module = unsafe { GetModuleHandleW(None) }?;
        let classe = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: module.into(),
            lpszClassName: CLASSE,
            ..Default::default()
        };
        // Un échec « classe déjà enregistrée » est normal ; tout autre fera échouer la création de la fenêtre.
        // SAFETY: `classe` est complète, et `procedure` vit autant que l'exécutable.
        unsafe { RegisterClassExW(&raw const classe) };
        // SAFETY: classe enregistrée ci-dessus, aucun parent, menu ni paramètre.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                CLASSE,
                w!("Abysse"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module.into()),
                None,
            )
        }?;
        FIN_DE_SESSION.set(Some(fin_de_session));
        Ok(Self { hwnd })
    }

    /// Enregistre le raccourci de secours, valable dans tout Windows.
    ///
    /// # Errors
    /// Un autre programme le tient déjà.
    pub fn enregistrer_raccourci(&self) -> Result<()> {
        // SAFETY: la fenêtre appartient à ce fil et vit tant que `self`.
        unsafe { RegisterHotKey(Some(self.hwnd), ID_RACCOURCI, TOUCHES, VK_F11.0.into()) }
    }

    /// Enregistre le raccourci de la démonstration, valable dans tout Windows.
    ///
    /// # Errors
    /// Un autre programme le tient déjà.
    pub fn enregistrer_suite(&self) -> Result<()> {
        // SAFETY: la fenêtre appartient à ce fil et vit tant que `self`.
        unsafe { RegisterHotKey(Some(self.hwnd), ID_SUITE, TOUCHES, VK_F10.0.into()) }
    }

    /// Dort jusqu'au prochain événement utile, en laissant passer les messages des fenêtres de ce fil.
    ///
    /// Ces messages ne repoussent pas la fin du délai.
    ///
    /// # Errors
    /// L'attente est impossible (handle fermé).
    pub fn attendre(&self, objets: &[BorrowedHandle<'_>], delai_ms: Option<u32>) -> Result<Reveil> {
        let handles: Vec<HANDLE> = objets.iter().map(|&o| brut(o)).collect();
        let fin = delai_ms
            .filter(|ms| *ms != INFINITE)
            .map(|ms| Instant::now() + Duration::from_millis(ms.into()));
        loop {
            vider_messages();
            if RACCOURCI_FRAPPE.take() {
                return Ok(Reveil::Raccourci);
            }
            if SUITE_FRAPPEE.take() {
                return Ok(Reveil::Suite);
            }
            if BARRE_CREEE.take() {
                return Ok(Reveil::BarreCreee);
            }
            let reste = fin.map_or(INFINITE, |fin| {
                // Arrondi au-dessus, pour ne pas se réveiller avant la fin.
                let micros = fin.saturating_duration_since(Instant::now()).as_micros();
                u32::try_from(micros.div_ceil(1000)).unwrap_or(INFINITE)
            });
            // SAFETY: les handles restent ouverts pendant l'attente, garanti par leur emprunt.
            let issue = unsafe {
                MsgWaitForMultipleObjectsEx(Some(&handles), reste, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
            };
            if issue == WAIT_FAILED {
                return Err(Error::from_thread());
            }
            if issue == WAIT_TIMEOUT {
                return Ok(Reveil::Delai);
            }
            let rang = issue.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
            if rang < handles.len() {
                return Ok(Reveil::Objet(rang));
            }
            // Un message est arrivé. Passé le délai, il attendra l'appel suivant.
            if reste == 0 {
                return Ok(Reveil::Delai);
            }
        }
    }
}

impl Drop for Guetteur {
    fn drop(&mut self) {
        for raccourci in [ID_RACCOURCI, ID_SUITE] {
            // SAFETY: la fenêtre appartient à ce fil ; l'appel échoue sans effet sur un raccourci non enregistré.
            let _ = unsafe { UnregisterHotKey(Some(self.hwnd), raccourci) };
        }
        // SAFETY: la fenêtre a été créée par ce fil et n'a pas encore été détruite.
        let _ = unsafe { DestroyWindow(self.hwnd) };
        FIN_DE_SESSION.set(None);
    }
}

fn vider_messages() {
    let mut message = MSG::default();
    // SAFETY: `message` est valide et modifiable pendant tout l'appel.
    while unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
        // `WM_HOTKEY` peut arriver sans fenêtre : il ne passerait pas par la procédure.
        if message.message == WM_HOTKEY {
            // `wParam` porte l'identifiant du raccourci ; les négatifs sont ceux de Windows.
            match message.wParam.0 as i32 {
                ID_RACCOURCI => RACCOURCI_FRAPPE.set(true),
                ID_SUITE => SUITE_FRAPPEE.set(true),
                _ => {}
            }
            continue;
        }
        // SAFETY: `message` vient d'être rempli par `PeekMessageW`.
        unsafe { DispatchMessageW(&raw const message) };
    }
}

/// Ne garde aucun emprunt pendant un appel, et n'utilise que `try_with` : une panique traverserait Windows.
unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_QUERYENDSESSION => return LRESULT(1),
        WM_ENDSESSION => {
            if w.0 != 0 {
                let action = FIN_DE_SESSION
                    .try_with(|f| f.try_borrow().ok().and_then(|f| f.clone()))
                    .ok()
                    .flatten();
                if let Some(action) = action {
                    action();
                }
            }
            return LRESULT(0);
        }
        _ => {}
    }
    if message != 0 && MESSAGE_BARRE_CREEE.try_with(Cell::get) == Ok(message) {
        let _ = BARRE_CREEE.try_with(|c| c.set(true));
        return LRESULT(0);
    }
    // SAFETY: paramètres reçus de Windows, transmis tels quels.
    unsafe { DefWindowProcW(hwnd, message, w, l) }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SendMessageW, WM_NULL};

    use super::*;

    fn nom(objet: &str) -> HSTRING {
        HSTRING::from(format!(r"Local\Abysse-test-{}-{objet}", std::process::id()))
    }

    #[test]
    fn un_evenement_anonyme_ne_se_partage_pas() {
        let (a, b) = (Evenement::anonyme().unwrap(), Evenement::anonyme().unwrap());
        a.signaler().unwrap();
        assert!(a.est_signale());
        assert!(!b.est_signale());
    }

    #[test]
    fn un_evenement_se_signale_par_son_nom() {
        let nom = nom("evenement");
        assert!(Evenement::signaler_existant(&nom).is_err());
        let e = Evenement::creer(&nom).unwrap();
        assert!(!e.est_signale());
        assert_eq!(attendre_objets(&[e.as_handle()], 0), None);
        Evenement::signaler_existant(&nom).unwrap();
        assert!(e.est_signale());
        assert_eq!(attendre_objets(&[e.as_handle()], 0), Some(0));
        e.effacer().unwrap();
        assert!(!e.est_signale());
    }

    #[test]
    fn un_verrou_exclut_un_autre_fil_puis_se_rend() {
        let nom = nom("verrou");
        let verrou = Verrou::creer(&nom).unwrap();
        let essayer = || {
            let nom = nom.clone();
            std::thread::spawn(move || Verrou::creer(&nom).unwrap().prendre(0).is_some())
                .join()
                .unwrap()
        };
        let prise = verrou.prendre(0).unwrap();
        assert!(!essayer());
        drop(prise);
        assert!(essayer());
    }

    #[test]
    fn un_verrou_abandonne_par_un_fil_mort_est_repris() {
        let nom = nom("abandon");
        let verrou = Verrou::creer(&nom).unwrap();
        let autre = nom.clone();
        std::thread::spawn(move || std::mem::forget(Verrou::creer(&autre).unwrap().prendre(0)))
            .join()
            .unwrap();
        assert!(verrou.prendre(0).is_some());
    }

    #[test]
    fn le_guetteur_voit_objets_barre_et_fin_de_session() {
        let finies = Rc::new(Cell::new(0));
        let compteur = Rc::clone(&finies);
        let guetteur = Guetteur::creer(Rc::new(move || compteur.set(compteur.get() + 1))).unwrap();
        let e = Evenement::creer(&nom("guetteur")).unwrap();
        let objets = [e.as_handle()];
        assert_eq!(guetteur.attendre(&objets, Some(0)).unwrap(), Reveil::Delai);
        e.signaler().unwrap();
        assert_eq!(guetteur.attendre(&objets, None).unwrap(), Reveil::Objet(0));

        let envoyer = |message: u32, w: usize| {
            // SAFETY: la fenêtre appartient à ce fil et vit pendant tout le test.
            unsafe { SendMessageW(guetteur.hwnd, message, Some(WPARAM(w)), None) }
        };
        envoyer(MESSAGE_BARRE_CREEE.get(), 0);
        assert_eq!(guetteur.attendre(&[], None).unwrap(), Reveil::BarreCreee);

        assert_eq!(envoyer(WM_QUERYENDSESSION, 0).0, 1);
        envoyer(WM_ENDSESSION, 0);
        assert_eq!(finies.get(), 0, "fermeture annulée");
        envoyer(WM_ENDSESSION, 1);
        assert_eq!(finies.get(), 1);
    }

    #[test]
    fn des_messages_rapproches_ne_repoussent_pas_le_delai() {
        let guetteur = Guetteur::creer(Rc::new(|| {})).unwrap();
        let fenetre = guetteur.hwnd.0 as isize;
        let messages = std::thread::spawn(move || {
            for _ in 0..100 {
                let hwnd = HWND(fenetre as *mut _);
                // SAFETY: message sans effet ni pointeur ; Windows refuse de lui-même une fenêtre détruite.
                let _ = unsafe { PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0)) };
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let depart = Instant::now();
        assert_eq!(guetteur.attendre(&[], Some(100)).unwrap(), Reveil::Delai);
        let duree = depart.elapsed();
        messages.join().unwrap();
        assert!(duree >= Duration::from_millis(100), "{duree:?}");
        assert!(duree < Duration::from_millis(700), "{duree:?}");
    }
}
