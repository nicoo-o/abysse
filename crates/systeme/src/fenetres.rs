//! Applications ouvertes : les fenêtres qui ont leur place dans le dock, regroupées par application.
//!
//! Lecture seule. Le titre des fenêtres n'est pas lu.

use std::cell::RefCell;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::os::windows::io::{
    AsHandle, AsRawHandle as _, BorrowedHandle, FromRawHandle as _, OwnedHandle,
};
use std::rc::Rc;

use windows::Win32::Foundation::{E_UNEXPECTED, ERROR_SUCCESS, HANDLE, HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_OBJECT_SHOW,
    EVENT_OBJECT_UNCLOAKED, EnumWindows, GA_PARENT, GW_OWNER, GWL_EXSTYLE, GetAncestor,
    GetClassNameW, GetDesktopWindow, GetPropW, GetWindow, GetWindowLongPtrW,
    GetWindowThreadProcessId, IsWindowVisible, OBJID_WINDOW, WINEVENT_OUTOFCONTEXT,
    WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, BSTR, Error, PCWSTR, PWSTR, Result, w};

use crate::attente::Evenement;
use crate::com::garder_com;

/// Capacité d'un chemin long de Windows, zéro final compris.
const CHEMIN_MAXIMAL: usize = 32_768;

/// Posée par Windows sur une fenêtre dont le dessin est suspendu (`WM_SETREDRAW`).
const DESSIN_SUSPENDU: PCWSTR = w!("SysSetRedraw");

/// Posée par la barre des tâches sur une fenêtre que son programme en a retirée (`ITaskbarList::DeleteTab`).
/// Non documentée : si Windows cesse de la poser, ces fenêtres reviennent dans la liste, sans autre effet.
const RETIREE_DE_LA_BARRE: PCWSTR = w!("ITaskList_Deleted");

/// Classe des surfaces de Windows (recherche, saisie). Une application du Store n'est pas concernée : sa fenêtre
/// principale est un cadre d'une autre classe.
const SURFACE_DE_WINDOWS: &str = "Windows.UI.Core.CoreWindow";

/// Ce qui dit que deux fenêtres sont de la même application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Identite {
    /// Identité donnée par l'application ou par son paquet (AUMID).
    Aumid(String),
    /// Chemin complet de l'exécutable, à défaut d'AUMID.
    Executable(String),
    /// Processus que Windows refuse d'ouvrir : ses fenêtres vont ensemble, par numéro de processus.
    Inconnue(u32),
}

impl Identite {
    /// Windows ne distingue pas les majuscules, ni dans un AUMID ni dans un chemin.
    fn meme_application(&self, autre: &Self) -> bool {
        match (self, autre) {
            (Self::Aumid(a), Self::Aumid(b)) | (Self::Executable(a), Self::Executable(b)) => {
                a.to_lowercase() == b.to_lowercase()
            }
            (Self::Inconnue(a), Self::Inconnue(b)) => a == b,
            _ => false,
        }
    }
}

/// Une application et ses fenêtres, dans leur ordre d'arrivée.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Application {
    pub identite: Identite,
    pub fenetres: Vec<HWND>,
}

/// Ce que Windows dit d'une fenêtre, sans rien demander à son programme.
#[derive(Clone, Copy, Default)]
struct Faits {
    /// Vrai aussi pendant que le dessin est suspendu : la fenêtre reste à l'écran, et Windows n'annonce pas la fin.
    visible: bool,
    possedee: bool,
    /// Cachée par DWM : autre bureau virtuel, application du Store en sommeil, ou à la demande du programme.
    masquee: bool,
    /// Retirée de la barre par son programme, ou surface de Windows.
    refusee: bool,
    styles: u32,
}

impl Faits {
    fn lire(hwnd: HWND) -> Self {
        // SAFETY: lecture ; une fenêtre détruite entre-temps donne « faux ».
        let visible =
            unsafe { IsWindowVisible(hwnd) }.as_bool() || a_la_propriete(hwnd, DESSIN_SUSPENDU);
        // La plupart des fenêtres sont invisibles : le reste ne changerait rien pour elles.
        if !visible {
            return Self::default();
        }
        // SAFETY: même garantie ; une erreur signifie « pas de propriétaire ».
        let possedee = unsafe { GetWindow(hwnd, GW_OWNER) }.is_ok_and(|h| !h.is_invalid());
        // SAFETY: même garantie, 0 si la fenêtre n'existe plus.
        let styles = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
        let mut masque = 0u32;
        // SAFETY: `masque` est un DWORD, taille attendue par DWMWA_CLOAKED.
        let lu = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&raw mut masque).cast::<c_void>(),
                size_of::<u32>() as u32,
            )
        };
        Self {
            visible,
            possedee,
            masquee: lu.is_ok() && masque != 0,
            refusee: a_la_propriete(hwnd, RETIREE_DE_LA_BARRE) || est_une_surface(hwnd),
            styles,
        }
    }

    /// Règle de la barre des tâches : visible, et soit demandée par `WS_EX_APPWINDOW`, soit une fenêtre principale
    /// ordinaire.
    const fn a_sa_place(self) -> bool {
        let voulue = self.styles & WS_EX_APPWINDOW.0 != 0;
        let accessoire = self.styles & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0;
        self.visible
            && !self.masquee
            && !self.refusee
            && (voulue || (!self.possedee && !accessoire))
    }
}

/// Vrai si la fenêtre porte cette propriété avec une valeur non nulle.
fn a_la_propriete(hwnd: HWND, nom: PCWSTR) -> bool {
    // SAFETY: `nom` est un littéral terminé par zéro ; une fenêtre détruite donne une valeur nulle.
    !unsafe { GetPropW(hwnd, nom) }.0.is_null()
}

fn est_une_surface(hwnd: HWND) -> bool {
    // Un nom plus long est coupé, donc reste différent.
    let mut nom = [0u16; 32];
    // SAFETY: Windows écrit au plus la longueur de `nom` ; une fenêtre détruite donne 0.
    let lu = unsafe { GetClassNameW(hwnd, &mut nom) };
    let lu = nom.iter().take(usize::try_from(lu).unwrap_or(0)).copied();
    lu.eq(SURFACE_DE_WINDOWS.encode_utf16())
}

/// Ce que ce fil sait des fenêtres. Le rappel de Windows n'a pas de paramètre à lui, d'où une donnée par fil.
struct Veille {
    change: Rc<Evenement>,
    /// Fenêtres de la dernière lecture.
    affichees: Vec<HWND>,
    /// Ordre d'arrivée, y compris des fenêtres cachées depuis : elles retrouvent leur place en revenant.
    ordre: Vec<HWND>,
}

thread_local! {
    static VEILLE: RefCell<Option<Veille>> = const { RefCell::new(None) };
}

/// Suit les fenêtres ouvertes. Son signal se lève quand la liste a pu changer ; [`Suivi::lire`] le baisse.
///
/// Un seul par fil. Ce fil doit traiter ses messages, ce que fait [`crate::attente::Guetteur::attendre`].
pub struct Suivi {
    change: Rc<Evenement>,
    crochets: Vec<Crochet>,
    /// Les crochets se retirent sur le fil qui les a posés.
    _fil: PhantomData<*const ()>,
}

impl Suivi {
    /// # Errors
    /// Un suivi existe déjà sur ce fil, ou Windows refuse COM, l'événement ou un crochet.
    pub fn commencer() -> Result<Self> {
        garder_com()?;
        let change = Rc::new(Evenement::anonyme()?);
        change.signaler()?;
        VEILLE.with_borrow_mut(|veille| {
            if veille.is_some() {
                return Err(Error::new(E_UNEXPECTED, "un suivi existe déjà sur ce fil"));
            }
            *veille = Some(Veille {
                change: Rc::clone(&change),
                affichees: Vec::new(),
                ordre: Vec::new(),
            });
            Ok(())
        })?;
        // Dès ici, `Drop` rend tout, même si un crochet est refusé.
        let mut suivi = Self {
            change,
            crochets: Vec::with_capacity(2),
            _fil: PhantomData,
        };
        // Deux plages étroites : entre les deux passent les déplacements et les noms, bien trop nombreux.
        for (premier, dernier) in [
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ] {
            suivi.crochets.push(Crochet::poser(premier, dernier)?);
        }
        Ok(suivi)
    }

    /// Lit les applications ouvertes et baisse le signal.
    ///
    /// # Errors
    /// Windows refuse la liste des fenêtres. Le signal reste baissé jusqu'au prochain changement.
    pub fn lire(&self) -> Result<Vec<Application>> {
        self.change.effacer()?;
        let toutes = enumerer()?;
        let presentes: Vec<HWND> = toutes
            .iter()
            .copied()
            .filter(|&hwnd| Faits::lire(hwnd).a_sa_place())
            .collect();
        let affichees = VEILLE.with_borrow_mut(|veille| {
            let Some(veille) = veille else {
                return presentes.clone();
            };
            veille.ordre = ranger(&veille.ordre, &toutes, &presentes);
            veille.affichees = garder(&veille.ordre, &presentes);
            veille.affichees.clone()
        });
        Ok(regrouper(
            affichees
                .into_iter()
                .filter_map(|hwnd| Some((hwnd, identifier(hwnd)?))),
        ))
    }
}

impl AsHandle for Suivi {
    fn as_handle(&self) -> BorrowedHandle<'_> {
        (*self.change).as_handle()
    }
}

impl Drop for Suivi {
    fn drop(&mut self) {
        self.crochets.clear();
        let _ = VEILLE.try_with(|veille| veille.try_borrow_mut().map(|mut v| v.take()));
    }
}

/// Abonnement aux événements de toutes les fenêtres, retiré à la destruction.
struct Crochet(HWINEVENTHOOK);

impl Crochet {
    fn poser(premier: u32, dernier: u32) -> Result<Self> {
        // SAFETY: hors contexte, donc sans DLL ; `au_changement` vit autant que le programme.
        let crochet = unsafe {
            SetWinEventHook(
                premier,
                dernier,
                None,
                Some(au_changement),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if crochet.is_invalid() {
            return Err(Error::new(E_UNEXPECTED, "suivi des fenêtres refusé"));
        }
        Ok(Self(crochet))
    }
}

impl Drop for Crochet {
    fn drop(&mut self) {
        // SAFETY: crochet posé par ce fil, `Suivi` ne pouvant pas en changer.
        let _ = unsafe { UnhookWinEvent(self.0) };
    }
}

/// Appelé par Windows sur notre fil, pendant qu'il traite ses messages.
unsafe extern "system" fn au_changement(
    _crochet: HWINEVENTHOOK,
    evenement: u32,
    hwnd: HWND,
    objet: i32,
    enfant: i32,
    _fil: u32,
    _heure: u32,
) {
    // Le curseur, les barres de défilement et les contrôles passent aussi par ici.
    if objet != OBJID_WINDOW.0 || enfant != CHILDID_SELF as i32 || hwnd.is_invalid() {
        return;
    }
    let su = VEILLE.try_with(|veille| {
        let veille = veille.try_borrow().ok()?;
        let veille = veille.as_ref()?;
        Some((Rc::clone(&veille.change), veille.affichees.contains(&hwnd)))
    });
    let Ok(Some((change, affichee))) = su else {
        return;
    };
    if change_la_liste(evenement, affichee, || {
        est_principale(hwnd) && Faits::lire(hwnd).a_sa_place()
    }) {
        let _ = change.signaler();
    }
}

/// Vrai si l'événement peut changer la liste. Sans ce tri, chaque infobulle de Windows la ferait relire.
fn change_la_liste(evenement: u32, affichee: bool, a_sa_place: impl FnOnce() -> bool) -> bool {
    match evenement {
        EVENT_OBJECT_DESTROY | EVENT_OBJECT_HIDE | EVENT_OBJECT_CLOAKED => affichee,
        EVENT_OBJECT_SHOW | EVENT_OBJECT_UNCLOAKED => !affichee && a_sa_place(),
        _ => false,
    }
}

/// Vrai pour une fenêtre posée sur le bureau, faux pour un contrôle dans une fenêtre.
fn est_principale(hwnd: HWND) -> bool {
    // SAFETY: lecture ; une fenêtre détruite donne une poignée nulle.
    let parent = unsafe { GetAncestor(hwnd, GA_PARENT) };
    // SAFETY: lecture sans paramètre.
    parent == unsafe { GetDesktopWindow() }
}

/// Toutes les fenêtres principales, cachées comprises, de la plus haute à la plus basse.
fn enumerer() -> Result<Vec<HWND>> {
    unsafe extern "system" fn ajouter(hwnd: HWND, liste: LPARAM) -> BOOL {
        // SAFETY: `liste` est l'adresse du `Vec` d'`enumerer`, vivant et sans autre emprunt pendant `EnumWindows`.
        unsafe { &mut *(liste.0 as *mut Vec<HWND>) }.push(hwnd);
        true.into()
    }
    let mut toutes: Vec<HWND> = Vec::with_capacity(512);
    // SAFETY: `toutes` vit pendant tout l'appel et n'est pas empruntée ailleurs.
    unsafe { EnumWindows(Some(ajouter), LPARAM(&raw mut toutes as isize)) }?;
    Ok(toutes)
}

/// Ordre d'arrivée à jour : les fenêtres détruites en sortent, les nouvelles vont à la fin.
fn ranger(ordre: &[HWND], toutes: &[HWND], presentes: &[HWND]) -> Vec<HWND> {
    let mut suite = garder(ordre, toutes);
    for &hwnd in presentes {
        if !suite.contains(&hwnd) {
            suite.push(hwnd);
        }
    }
    suite
}

fn garder(ordre: &[HWND], parmi: &[HWND]) -> Vec<HWND> {
    ordre
        .iter()
        .copied()
        .filter(|hwnd| parmi.contains(hwnd))
        .collect()
}

fn regrouper(fenetres: impl IntoIterator<Item = (HWND, Identite)>) -> Vec<Application> {
    let mut applications: Vec<Application> = Vec::new();
    for (hwnd, identite) in fenetres {
        match applications
            .iter_mut()
            .find(|a| a.identite.meme_application(&identite))
        {
            Some(application) => application.fenetres.push(hwnd),
            None => applications.push(Application {
                identite,
                fenetres: vec![hwnd],
            }),
        }
    }
    applications
}

/// Identité de l'application d'une fenêtre, ou `None` si la fenêtre vient de disparaître.
///
/// La fenêtre passe avant le processus : c'est elle qui sépare les applications d'un même programme.
fn identifier(hwnd: HWND) -> Option<Identite> {
    let mut pid = 0;
    // SAFETY: `pid` est une variable locale ; une fenêtre détruite le laisse à 0.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut pid)) };
    if pid == 0 {
        return None;
    }
    if let Some(aumid) = aumid_fenetre(hwnd) {
        return Some(Identite::Aumid(aumid));
    }
    let Ok(processus) = ouvrir(pid) else {
        return Some(Identite::Inconnue(pid));
    };
    let processus = HANDLE(processus.as_raw_handle());
    Some(
        aumid_processus(processus)
            .map(Identite::Aumid)
            .or_else(|| executable(processus).map(Identite::Executable))
            .unwrap_or(Identite::Inconnue(pid)),
    )
}

fn aumid_fenetre(hwnd: HWND) -> Option<String> {
    // SAFETY: COM est ouvert par `Suivi::commencer` ; une fenêtre détruite donne une erreur.
    let proprietes: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(hwnd) }.ok()?;
    // SAFETY: la clé est une constante de la crate.
    let valeur = unsafe { proprietes.GetValue(&PKEY_AppUserModel_ID) }.ok()?;
    if valeur.is_empty() {
        return None;
    }
    let aumid = BSTR::try_from(&valeur).ok()?.to_string();
    (!aumid.is_empty()).then_some(aumid)
}

fn ouvrir(pid: u32) -> Result<OwnedHandle> {
    // SAFETY: échoue proprement si le processus n'existe plus.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }?;
    // SAFETY: handle neuf et valide, dont nous sommes les seuls propriétaires.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle.0) })
}

fn aumid_processus(processus: HANDLE) -> Option<String> {
    let mut texte = [0u16; 256];
    let mut taille = texte.len() as u32;
    // SAFETY: `taille` est la capacité de `texte`, en unités UTF-16.
    let code = unsafe {
        GetApplicationUserModelId(processus, &raw mut taille, Some(PWSTR(texte.as_mut_ptr())))
    };
    if code != ERROR_SUCCESS {
        return None;
    }
    // La taille rendue compte le zéro final.
    let lu = texte.get(..(taille as usize).checked_sub(1)?)?;
    (!lu.is_empty()).then(|| String::from_utf16_lossy(lu))
}

fn executable(processus: HANDLE) -> Option<String> {
    let mut texte = vec![0u16; CHEMIN_MAXIMAL];
    let mut taille = texte.len() as u32;
    // SAFETY: `taille` est la capacité de `texte`, en unités UTF-16.
    unsafe {
        QueryFullProcessImageNameW(
            processus,
            PROCESS_NAME_WIN32,
            PWSTR(texte.as_mut_ptr()),
            &raw mut taille,
        )
    }
    .ok()?;
    let lu = texte.get(..taille as usize)?;
    (!lu.is_empty()).then(|| String::from_utf16_lossy(lu))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{LRESULT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE,
        PeekMessageW, RegisterClassW, RemovePropW, SW_HIDE, SW_SHOWNOACTIVATE, SetPropW,
        ShowWindow, WINDOW_EX_STYLE, WM_SETREDRAW, WNDCLASSW, WS_POPUP,
    };

    use super::*;

    fn poignee(numero: usize) -> HWND {
        HWND(std::ptr::without_provenance_mut(numero))
    }

    fn poignees(numeros: &[usize]) -> Vec<HWND> {
        numeros.iter().copied().map(poignee).collect()
    }

    fn ordinaire() -> Faits {
        Faits {
            visible: true,
            ..Faits::default()
        }
    }

    #[test]
    fn une_fenetre_ordinaire_a_sa_place() {
        assert!(ordinaire().a_sa_place());
    }

    #[test]
    fn les_fenetres_invisibles_masquees_refusees_possedees_ou_accessoires_sont_ecartees() {
        let ecartees = [
            Faits::default(),
            Faits {
                masquee: true,
                ..ordinaire()
            },
            Faits {
                refusee: true,
                ..ordinaire()
            },
            Faits {
                possedee: true,
                ..ordinaire()
            },
            Faits {
                styles: WS_EX_TOOLWINDOW.0,
                ..ordinaire()
            },
            Faits {
                styles: WS_EX_NOACTIVATE.0,
                ..ordinaire()
            },
        ];
        assert!(ecartees.iter().all(|faits| !faits.a_sa_place()));
    }

    #[test]
    fn le_style_appwindow_force_la_place_sauf_si_la_fenetre_est_cachee() {
        let voulue = Faits {
            possedee: true,
            styles: WS_EX_APPWINDOW.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0,
            ..ordinaire()
        };
        assert!(voulue.a_sa_place());
        assert!(
            !Faits {
                masquee: true,
                ..voulue
            }
            .a_sa_place()
        );
        assert!(
            !Faits {
                visible: false,
                ..voulue
            }
            .a_sa_place()
        );
        assert!(
            !Faits {
                refusee: true,
                ..voulue
            }
            .a_sa_place()
        );
    }

    #[test]
    fn les_fenetres_se_regroupent_par_application_dans_l_ordre_d_arrivee() {
        let explorateur = |chemin: &str| Identite::Executable(chemin.into());
        let applications = regrouper([
            (poignee(1), explorateur(r"C:\Windows\explorer.exe")),
            (poignee(2), Identite::Aumid("Editeur.App".into())),
            (poignee(3), explorateur(r"C:\WINDOWS\Explorer.EXE")),
            (poignee(4), Identite::Aumid("editeur.app".into())),
        ]);
        let fenetres: Vec<_> = applications.iter().map(|a| a.fenetres.clone()).collect();
        assert_eq!(fenetres, [poignees(&[1, 3]), poignees(&[2, 4])]);
    }

    #[test]
    fn deux_identites_de_nature_differente_ne_se_melangent_pas() {
        let applications = regrouper([
            (poignee(1), Identite::Aumid("a".into())),
            (poignee(2), Identite::Executable("a".into())),
            (poignee(3), Identite::Inconnue(7)),
            (poignee(4), Identite::Inconnue(8)),
            (poignee(5), Identite::Inconnue(7)),
        ]);
        assert_eq!(applications.len(), 4);
        assert_eq!(applications[2].fenetres, poignees(&[3, 5]));
    }

    #[test]
    fn une_fenetre_cachee_retrouve_sa_place_et_une_fermee_la_perd() {
        let ordre = ranger(&[], &poignees(&[1, 2, 3]), &poignees(&[1, 2, 3]));
        // La fenêtre 1 passe sur un autre bureau, puis revient ; l'empilement a changé entre-temps.
        let ordre = ranger(&ordre, &poignees(&[3, 2, 1]), &poignees(&[3, 2]));
        assert_eq!(garder(&ordre, &poignees(&[3, 2])), poignees(&[2, 3]));
        let ordre = ranger(&ordre, &poignees(&[4, 3, 2, 1]), &poignees(&[4, 3, 2, 1]));
        assert_eq!(ordre, poignees(&[1, 2, 3, 4]));
        assert_eq!(
            ranger(&ordre, &poignees(&[1, 3, 4]), &poignees(&[1, 3, 4])),
            poignees(&[1, 3, 4])
        );
    }

    #[test]
    fn seuls_les_evenements_utiles_font_relire() {
        for depart in [
            EVENT_OBJECT_DESTROY,
            EVENT_OBJECT_HIDE,
            EVENT_OBJECT_CLOAKED,
        ] {
            assert!(change_la_liste(depart, true, || false));
            assert!(!change_la_liste(depart, false, || true));
        }
        for arrivee in [EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED] {
            assert!(change_la_liste(arrivee, false, || true));
            assert!(!change_la_liste(arrivee, false, || false));
            assert!(!change_la_liste(arrivee, true, || true));
        }
    }

    /// Fenêtre d'un pixel, hors de l'écran.
    struct Essai(HWND);

    impl Essai {
        fn creer(styles: WINDOW_EX_STYLE) -> Self {
            Self::de_classe(w!("STATIC"), styles)
        }

        fn de_classe(classe: PCWSTR, styles: WINDOW_EX_STYLE) -> Self {
            // SAFETY: classe du système ou de ce test, aucun paramètre de création.
            let hwnd = unsafe {
                CreateWindowExW(
                    styles, classe, None, WS_POPUP, -32_000, -32_000, 1, 1, None, None, None, None,
                )
            };
            Self(hwnd.unwrap())
        }

        fn montrer(&self, visible: bool) {
            let etat = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
            // SAFETY: fenêtre de ce fil.
            let _ = unsafe { ShowWindow(self.0, etat) };
        }

        fn masquer(&self, masquee: bool) {
            let valeur = BOOL::from(masquee);
            // SAFETY: fenêtre de ce fil ; `valeur` est un BOOL, taille attendue par DWMWA_CLOAK.
            unsafe {
                DwmSetWindowAttribute(
                    self.0,
                    DWMWA_CLOAK,
                    (&raw const valeur).cast(),
                    size_of::<BOOL>() as u32,
                )
            }
            .unwrap();
        }

        /// Ce que fait `DefWindowProcW` quand un programme suspend ou reprend son dessin.
        fn dessiner(&self, actif: bool) {
            // SAFETY: fenêtre de ce fil, message sans pointeur.
            let _ = unsafe {
                DefWindowProcW(self.0, WM_SETREDRAW, WPARAM(usize::from(actif)), LPARAM(0))
            };
        }
    }

    impl Drop for Essai {
        fn drop(&mut self) {
            // SAFETY: fenêtre de ce fil ; une erreur signifie qu'elle est déjà détruite.
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }

    /// Relit à chaque signal, jusqu'à ce que la fenêtre soit dans la liste (ou n'y soit plus).
    fn attendre(suivi: &Suivi, hwnd: HWND, voulue: bool) {
        let fin = Instant::now() + Duration::from_secs(10);
        while Instant::now() < fin {
            let mut message = MSG::default();
            // SAFETY: `message` est une variable locale.
            while unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                // SAFETY: message reçu à l'instant par ce fil.
                unsafe { DispatchMessageW(&raw const message) };
            }
            if suivi.change.est_signale() && contient(suivi, hwnd) == voulue {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("aucun signal n'a mené à « présente : {voulue} »");
    }

    fn contient(suivi: &Suivi, hwnd: HWND) -> bool {
        let applications = suivi.lire().unwrap();
        applications.iter().any(|a| a.fenetres.contains(&hwnd))
    }

    #[test]
    fn le_suivi_voit_une_fenetre_arriver_se_cacher_et_partir() {
        let suivi = Suivi::commencer().unwrap();
        let fenetre = Essai::creer(WINDOW_EX_STYLE::default());
        let hwnd = fenetre.0;
        assert!(!contient(&suivi, hwnd));
        fenetre.montrer(true);
        attendre(&suivi, hwnd, true);
        fenetre.masquer(true);
        attendre(&suivi, hwnd, false);
        fenetre.masquer(false);
        attendre(&suivi, hwnd, true);
        fenetre.montrer(false);
        attendre(&suivi, hwnd, false);
        fenetre.montrer(true);
        attendre(&suivi, hwnd, true);
        drop(fenetre);
        attendre(&suivi, hwnd, false);
    }

    #[test]
    fn une_fenetre_au_dessin_suspendu_reste_dans_la_liste() {
        let suivi = Suivi::commencer().unwrap();
        let fenetre = Essai::creer(WINDOW_EX_STYLE::default());
        fenetre.montrer(true);
        assert!(contient(&suivi, fenetre.0));
        fenetre.dessiner(false);
        // SAFETY: fenêtre de ce fil.
        let visible = unsafe { IsWindowVisible(fenetre.0) }.as_bool();
        assert!(!visible, "l'essai ne reproduit plus le cas");
        assert!(contient(&suivi, fenetre.0));
        fenetre.dessiner(true);
        assert!(contient(&suivi, fenetre.0));
        fenetre.montrer(false);
        assert!(!contient(&suivi, fenetre.0));
    }

    #[test]
    fn une_fenetre_retiree_de_la_barre_sort_de_la_liste() {
        let suivi = Suivi::commencer().unwrap();
        let fenetre = Essai::creer(WINDOW_EX_STYLE::default());
        fenetre.montrer(true);
        assert!(contient(&suivi, fenetre.0));
        let un = HANDLE(std::ptr::without_provenance_mut(1));
        // SAFETY: fenêtre de ce fil ; la valeur est un nombre, pas un handle à fermer.
        unsafe { SetPropW(fenetre.0, RETIREE_DE_LA_BARRE, Some(un)) }.unwrap();
        assert!(!contient(&suivi, fenetre.0));
        // SAFETY: propriété posée juste avant.
        unsafe { RemovePropW(fenetre.0, RETIREE_DE_LA_BARRE) }.unwrap();
        assert!(contient(&suivi, fenetre.0));
    }

    #[test]
    fn une_surface_de_windows_n_est_pas_une_application() {
        unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            // SAFETY: paramètres reçus de Windows, rendus tels quels.
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        let nom = w!("Windows.UI.Core.CoreWindow");
        let classe = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: nom,
            ..WNDCLASSW::default()
        };
        // SAFETY: classe propre à ce programme de test ; `classe` vit pendant l'appel.
        assert_ne!(unsafe { RegisterClassW(&raw const classe) }, 0);
        let surface = Essai::de_classe(nom, WINDOW_EX_STYLE::default());
        surface.montrer(true);
        let faits = Faits::lire(surface.0);
        assert!(faits.visible && faits.refusee && !faits.a_sa_place());
        assert!(!est_une_surface(Essai::creer(WINDOW_EX_STYLE::default()).0));
    }

    #[test]
    fn une_fenetre_d_essai_porte_l_executable_des_tests() {
        garder_com().unwrap();
        let fenetre = Essai::creer(WINDOW_EX_STYLE::default());
        let Some(Identite::Executable(chemin)) = identifier(fenetre.0) else {
            panic!("identité inattendue");
        };
        let attendu = std::env::current_exe().unwrap();
        assert_eq!(
            chemin.to_lowercase(),
            attendu.to_string_lossy().to_lowercase()
        );
        let hwnd = fenetre.0;
        drop(fenetre);
        assert_eq!(identifier(hwnd), None);
    }

    #[test]
    fn un_seul_suivi_par_fil_et_un_autre_apres_lui() {
        let premier = Suivi::commencer().unwrap();
        assert!(Suivi::commencer().is_err());
        // Le refus ne touche pas au premier.
        assert!(VEILLE.with_borrow(Option::is_some));
        drop(premier);
        assert!(VEILLE.with_borrow(Option::is_none));
        assert!(Suivi::commencer().is_ok());
    }
}
