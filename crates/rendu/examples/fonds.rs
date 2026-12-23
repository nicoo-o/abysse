//! Essai du fond : ce que montre une fenêtre jamais active placée devant une mire, avec trois techniques de flou.
//!
//! Usage : `cargo run -p abysse-rendu --example fonds [-- <capture.bmp>]`
//!
//! La mire reste cinq secondes devant les autres fenêtres, sans prendre le focus, puis tout se ferme seul. La capture
//! ne couvre que la mire, faite de quatre colonnes au même motif : un témoin nu, puis une technique par colonne. En
//! haut du motif, des bandes noires et blanches disent si le fond est net ; en bas, du rouge à gauche et du vert à
//! droite disent si le fond laisse passer ce qui est derrière.

use std::error::Error;
use std::time::{Duration, Instant};

use windows::System::DispatcherQueueController;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionBackdropBrush, Compositor};
use windows::UI::ViewManagement::UISettings;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_HOSTBACKDROPBRUSH,
    DWMWINDOWATTRIBUTE, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CreateCompatibleBitmap,
    CreateCompatibleDC, DC_BRUSH, DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint, FillRect,
    GetDC, GetDIBits, GetStockObject, HBITMAP, HBRUSH, HDC, PAINTSTRUCT, ReleaseDC, SRCCOPY,
    SelectObject, SetDCBrushColor,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, GetDpiForWindow,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow, MSG,
    MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, QS_ALLINPUT,
    RegisterClassExW, SPI_GETWORKAREA, SW_SHOWNOACTIVATE, ShowWindow, SystemParametersInfoW,
    WINDOW_EX_STYLE, WM_PAINT, WNDCLASSEXW, WNDPROC, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, Interface, PCWSTR, w};

/// Attente avant la capture : le temps que DWM compose les trois fonds, fondu d'apparition compris.
const AVANT_CAPTURE: Duration = Duration::from_secs(2);
/// Attente après la capture, pour regarder la mire.
const APRES_CAPTURE: Duration = Duration::from_secs(3);
/// Attente la plus longue de l'arrêt de la file de messages.
const ARRET_MAXIMAL: Duration = Duration::from_secs(2);

// Géométrie de la mire, en DIP. Une colonne porte un motif complet.
const COLONNES: i32 = 4;
const COLONNE: i32 = 240;
const HAUTEUR: i32 = 260;
const MILIEU: i32 = HAUTEUR / 2;
const BANDE: i32 = 10;
/// Fenêtre d'essai dans sa colonne : marge à gauche, marge en haut, largeur, hauteur.
const VERRE: (i32, i32, i32, i32) = (20, 40, 200, 180);

const NOIR: COLORREF = COLORREF(0x0000_0000);
const BLANC: COLORREF = COLORREF(0x00FF_FFFF);
const ROUGE: COLORREF = COLORREF(0x0000_00FF);
const VERT: COLORREF = COLORREF(0x0000_FF00);

type Resultat<T> = Result<T, Box<dyn Error>>;

/// Convertit des DIP en pixels physiques.
const fn px(dip: i32, dpi: u32) -> i32 {
    dip * dpi as i32 / 96
}

/// Fenêtre détruite avec sa valeur.
struct Fenetre(HWND);

impl Drop for Fenetre {
    fn drop(&mut self) {
        // SAFETY: fenêtre créée par ce fil et détruite une seule fois, ici.
        if let Err(erreur) = unsafe { DestroyWindow(self.0) } {
            eprintln!("fenêtre non détruite : {erreur}");
        }
    }
}

/// Fenêtre d'essai. La cible de composition se libère avant la fenêtre qu'elle dessine : l'ordre des champs compte.
struct Verre {
    _cible: Option<DesktopWindowTarget>,
    fenetre: Fenetre,
    technique: Technique,
    pose: bool,
}

unsafe extern "system" fn procedure_mire(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    if message == WM_PAINT {
        peindre_mire(hwnd);
        return LRESULT(0);
    }
    // SAFETY: paramètres reçus de Windows, transmis tels quels.
    unsafe { DefWindowProcW(hwnd, message, w, l) }
}

unsafe extern "system" fn procedure_verre(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    // SAFETY: paramètres reçus de Windows, transmis tels quels.
    unsafe { DefWindowProcW(hwnd, message, w, l) }
}

/// Peint les quatre colonnes de la mire.
fn peindre_mire(hwnd: HWND) {
    // SAFETY: fenêtre en cours de dessin, donc valide.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let mut dessin = PAINTSTRUCT::default();
    // SAFETY: appelé pendant `WM_PAINT` ; `dessin` est valide et modifiable.
    let hdc = unsafe { BeginPaint(hwnd, &raw mut dessin) };
    for colonne in 0..COLONNES {
        let gauche = colonne * COLONNE;
        for bande in 0..MILIEU / BANDE {
            let haut = bande * BANDE;
            let couleur = if bande % 2 == 0 { NOIR } else { BLANC };
            remplir(hdc, dpi, (gauche, haut, COLONNE, BANDE), couleur);
        }
        let moitie = COLONNE / 2;
        remplir(hdc, dpi, (gauche, MILIEU, moitie, MILIEU), ROUGE);
        remplir(hdc, dpi, (gauche + moitie, MILIEU, moitie, MILIEU), VERT);
    }
    // SAFETY: termine le `BeginPaint` ci-dessus, avec la même structure.
    let _ = unsafe { EndPaint(hwnd, &raw const dessin) };
}

/// Remplit un rectangle donné en DIP : gauche, haut, largeur, hauteur.
fn remplir(hdc: HDC, dpi: u32, (x, y, l, h): (i32, i32, i32, i32), couleur: COLORREF) {
    let zone = RECT {
        left: px(x, dpi),
        top: px(y, dpi),
        right: px(x + l, dpi),
        bottom: px(y + h, dpi),
    };
    // SAFETY: `hdc` vient de `BeginPaint`.
    unsafe { SetDCBrushColor(hdc, couleur) };
    // SAFETY: `DC_BRUSH` est un objet du système, à ne pas libérer.
    let brosse = HBRUSH(unsafe { GetStockObject(DC_BRUSH) }.0);
    // SAFETY: `hdc`, `zone` et `brosse` sont valides pendant l'appel.
    unsafe { FillRect(hdc, &raw const zone, brosse) };
}

fn enregistrer_classe(nom: PCWSTR, procedure: WNDPROC) -> Resultat<()> {
    // SAFETY: `None` désigne l'exécutable en cours, toujours chargé.
    let module = unsafe { GetModuleHandleW(None) }?;
    let classe = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: procedure,
        hInstance: module.into(),
        lpszClassName: nom,
        ..Default::default()
    };
    // SAFETY: `classe` est complète et son nom est une constante du programme.
    if unsafe { RegisterClassExW(&raw const classe) } == 0 {
        return Err(windows::core::Error::from_thread().into());
    }
    Ok(())
}

/// Crée une fenêtre sans cadre, au premier plan et jamais active, sans l'afficher.
fn creer_fenetre(classe: PCWSTR, style: WINDOW_EX_STYLE, zone: RECT) -> Resultat<Fenetre> {
    // SAFETY: `None` désigne l'exécutable en cours, toujours chargé.
    let module = unsafe { GetModuleHandleW(None) }?;
    // SAFETY: classe déjà enregistrée, aucun parent, menu ni paramètre.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | style,
            classe,
            w!("Essai du fond d'Abysse"),
            WS_POPUP,
            zone.left,
            zone.top,
            zone.right - zone.left,
            zone.bottom - zone.top,
            None,
            None,
            Some(module.into()),
            None,
        )
    }?;
    Ok(Fenetre(hwnd))
}

fn afficher(fenetre: &Fenetre) {
    // SAFETY: fenêtre vivante de ce fil. Le retour dit seulement si elle était déjà visible.
    let _ = unsafe { ShowWindow(fenetre.0, SW_SHOWNOACTIVATE) };
}

/// Écrit un attribut DWM de quatre octets.
fn regler_dwm(hwnd: HWND, attribut: DWMWINDOWATTRIBUTE, valeur: i32) -> windows::core::Result<()> {
    let taille = size_of::<i32>() as u32;
    // SAFETY: `valeur` vit pendant l'appel et fait la taille annoncée ; les attributs employés lisent quatre octets.
    unsafe { DwmSetWindowAttribute(hwnd, attribut, (&raw const valeur).cast(), taille) }
}

/// Couvre la fenêtre d'un visuel peint avec `brosse`.
fn composer(
    compositeur: &Compositor,
    hwnd: HWND,
    brosse: &CompositionBackdropBrush,
) -> windows::core::Result<DesktopWindowTarget> {
    let interop: ICompositorDesktopInterop = compositeur.cast()?;
    // SAFETY: fenêtre vivante de ce fil, qui n'a pas encore de cible.
    let cible = unsafe { interop.CreateDesktopWindowTarget(hwnd, false) }?;
    let visuel = compositeur.CreateSpriteVisual()?;
    let mut taille = visuel.RelativeSizeAdjustment()?;
    taille.X = 1.0;
    taille.Y = 1.0;
    visuel.SetRelativeSizeAdjustment(taille)?;
    visuel.SetBrush(brosse)?;
    cible.SetRoot(&visuel)?;
    Ok(cible)
}

#[derive(Clone, Copy)]
enum Technique {
    BrosseHote,
    FondDwm,
    PapierPeint,
}

impl Technique {
    const TOUTES: [Self; 3] = [Self::BrosseHote, Self::FondDwm, Self::PapierPeint];

    const fn nom(self) -> &'static str {
        match self {
            Self::BrosseHote => "CreateHostBackdropBrush",
            Self::FondDwm => "DWMSBT_TRANSIENTWINDOW",
            Self::PapierPeint => "TryCreateBlurredWallpaperBackdropBrush",
        }
    }

    /// Pose le fond sur la fenêtre et rend la cible de composition, s'il en faut une.
    fn poser(
        self,
        compositeur: &Compositor,
        hwnd: HWND,
    ) -> windows::core::Result<Option<DesktopWindowTarget>> {
        match self {
            Self::BrosseHote => {
                regler_dwm(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, BOOL::from(true).0)?;
                let brosse = compositeur.CreateHostBackdropBrush()?;
                composer(compositeur, hwnd, &brosse).map(Some)
            }
            Self::FondDwm => {
                let marges = MARGINS {
                    cxLeftWidth: -1,
                    cxRightWidth: -1,
                    cyTopHeight: -1,
                    cyBottomHeight: -1,
                };
                // SAFETY: fenêtre vivante ; `marges` est lue pendant l'appel seulement.
                unsafe { DwmExtendFrameIntoClientArea(hwnd, &raw const marges) }?;
                regler_dwm(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW.0)?;
                Ok(None)
            }
            Self::PapierPeint => {
                let brosse = compositeur.TryCreateBlurredWallpaperBackdropBrush()?;
                composer(compositeur, hwnd, &brosse).map(Some)
            }
        }
    }
}

/// Traite les messages jusqu'à la fin du délai, ou dès que `fini` est vrai.
fn pomper(delai: Duration, fini: impl Fn() -> bool) {
    let fin = Instant::now() + delai;
    loop {
        let mut message = MSG::default();
        // SAFETY: `message` est valide et modifiable pendant tout l'appel.
        while unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            // SAFETY: `message` vient d'être rempli par `PeekMessageW`.
            unsafe { DispatchMessageW(&raw const message) };
        }
        let reste = fin.saturating_duration_since(Instant::now());
        if reste.is_zero() || fini() {
            return;
        }
        let attente = u32::try_from(reste.as_millis() + 1).unwrap_or(u32::MAX);
        // SAFETY: aucun handle attendu, seulement les messages de ce fil.
        unsafe { MsgWaitForMultipleObjectsEx(None, attente, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    }
}

/// Image de la mire telle que l'écran la montre, en BGRX, première ligne en haut.
struct Capture {
    largeur: i32,
    hauteur: i32,
    pixels: Vec<u32>,
}

struct DcEcran(HDC);

impl Drop for DcEcran {
    fn drop(&mut self) {
        // SAFETY: contexte obtenu par `GetDC(None)` sur ce fil, rendu une seule fois.
        unsafe { ReleaseDC(None, self.0) };
    }
}

struct DcMemoire(HDC);

impl Drop for DcMemoire {
    fn drop(&mut self) {
        // SAFETY: contexte créé par `CreateCompatibleDC`, détruit une seule fois.
        let _ = unsafe { DeleteDC(self.0) };
    }
}

struct Image(HBITMAP);

impl Drop for Image {
    fn drop(&mut self) {
        // SAFETY: image créée par `CreateCompatibleBitmap`, libérée une seule fois et sortie de tout contexte.
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

impl Capture {
    fn prendre(zone: RECT) -> Resultat<Self> {
        let (largeur, hauteur) = (zone.right - zone.left, zone.bottom - zone.top);
        // SAFETY: `None` demande le contexte de tout l'écran.
        let ecran = DcEcran(unsafe { GetDC(None) });
        // SAFETY: contexte d'écran valide, ou nul : admis par l'appel, et refusé plus bas.
        let memoire = DcMemoire(unsafe { CreateCompatibleDC(Some(ecran.0)) });
        // SAFETY: idem ; les dimensions sont celles de la mire.
        let image = Image(unsafe { CreateCompatibleBitmap(ecran.0, largeur, hauteur) });
        if ecran.0.is_invalid() || memoire.0.is_invalid() || image.0.is_invalid() {
            return Err("contexte de capture refusé".into());
        }
        // SAFETY: contexte et image valides, vérifiés ci-dessus.
        let ancienne = unsafe { SelectObject(memoire.0, image.0.into()) };
        // SAFETY: les deux contextes sont valides ; seule la zone de la mire est lue.
        let copie = unsafe {
            let (x, y) = (zone.left, zone.top);
            BitBlt(
                memoire.0,
                0,
                0,
                largeur,
                hauteur,
                Some(ecran.0),
                x,
                y,
                SRCCOPY,
            )
        };
        // SAFETY: remet l'objet d'origine : `GetDIBits` veut une image hors de tout contexte.
        unsafe { SelectObject(memoire.0, ancienne) };
        copie?;

        let mut infos = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: largeur,
                biHeight: -hauteur,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0_u32; usize::try_from(largeur)? * usize::try_from(hauteur)?];
        // SAFETY: `pixels` a la place de `hauteur` lignes de `largeur` pixels de quatre octets, sans bourrage.
        let lignes = unsafe {
            GetDIBits(
                ecran.0,
                image.0,
                0,
                hauteur as u32,
                Some(pixels.as_mut_ptr().cast()),
                &raw mut infos,
                DIB_RGB_COLORS,
            )
        };
        if lignes != hauteur {
            return Err(format!("{lignes} lignes lues sur {hauteur}").into());
        }
        Ok(Self {
            largeur,
            hauteur,
            pixels,
        })
    }

    /// Rouge, vert et bleu d'un pixel ; noir hors de l'image.
    fn pixel(&self, x: i32, y: i32) -> [i32; 3] {
        let valeur = usize::try_from(y * self.largeur + x)
            .ok()
            .and_then(|rang| self.pixels.get(rang))
            .copied()
            .unwrap_or_default();
        let [bleu, vert, rouge, _] = valeur.to_le_bytes();
        [rouge.into(), vert.into(), bleu.into()]
    }

    /// Mesure le motif d'une colonne, toujours à l'intérieur de la fenêtre d'essai.
    fn mesurer(&self, colonne: i32, dpi: u32) -> Mesure {
        let gauche = colonne * COLONNE;
        let x = px(gauche + COLONNE / 2, dpi);
        let gris: Vec<i32> = (px(MILIEU - 70, dpi)..px(MILIEU - 20, dpi))
            .map(|y| self.pixel(x, y).iter().sum::<i32>() / 3)
            .collect();
        let saut = gris.windows(2).map(|p| (p[0] - p[1]).abs()).max();
        let y = px(MILIEU + 50, dpi);
        let a_gauche = self.pixel(px(gauche + 60, dpi), y);
        let a_droite = self.pixel(px(gauche + COLONNE - 60, dpi), y);
        Mesure {
            saut: saut.unwrap_or_default(),
            ecart: (a_gauche[0] - a_gauche[1]) - (a_droite[0] - a_droite[1]),
            a_gauche,
            a_droite,
        }
    }

    fn enregistrer(&self, chemin: &str) -> Resultat<()> {
        const ENTETES: u32 = 14 + 40;
        let taille = u32::try_from(self.pixels.len() * 4)?;
        let mut octets = Vec::with_capacity(self.pixels.len() * 4 + ENTETES as usize);
        octets.extend(b"BM");
        for champ in [ENTETES + taille, 0, ENTETES, 40] {
            octets.extend(champ.to_le_bytes());
        }
        octets.extend(self.largeur.to_le_bytes());
        octets.extend((-self.hauteur).to_le_bytes());
        octets.extend(1_u16.to_le_bytes());
        octets.extend(32_u16.to_le_bytes());
        for champ in [0, taille, 0, 0, 0, 0] {
            octets.extend(champ.to_le_bytes());
        }
        octets.extend(self.pixels.iter().flat_map(|pixel| pixel.to_le_bytes()));
        std::fs::write(chemin, octets)?;
        Ok(())
    }
}

/// Ce qu'une colonne laisse voir du motif.
struct Mesure {
    /// Plus grand écart de gris entre deux pixels voisins des bandes : 255 si elles sont nettes.
    saut: i32,
    /// Écart de rouge moins vert entre la gauche et la droite : 510 si les couleurs passent intactes.
    ecart: i32,
    a_gauche: [i32; 3],
    a_droite: [i32; 3],
}

impl Mesure {
    /// Compare au témoin. Une teinte affaiblit bandes et couleurs ensemble, un flou n'efface que les bandes. Sous un
    /// quart de l'écart du témoin, les couleurs peuvent venir d'ailleurs, du papier peint par exemple.
    fn verdict(&self, temoin: &Self) -> &'static str {
        let couleur = f64::from(self.ecart) / f64::from(temoin.ecart.max(1));
        let bandes = f64::from(self.saut) / f64::from(temoin.saut.max(1));
        if couleur < 0.25 {
            "la mire ne passe pas"
        } else if bandes > couleur / 2.0 {
            "net"
        } else {
            "flou"
        }
    }
}

/// Rectangle de la mire, centrée dans la zone de travail de l'écran principal.
fn placer_mire(dpi: u32) -> Resultat<RECT> {
    let mut travail = RECT::default();
    let sortie = Some((&raw mut travail).cast());
    // SAFETY: `SPI_GETWORKAREA` écrit un `RECT`, valide pendant l'appel ; aucun réglage n'est changé.
    unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, sortie, Default::default()) }?;
    let (largeur, hauteur) = (px(COLONNES * COLONNE, dpi), px(HAUTEUR, dpi));
    let left = i32::midpoint(travail.left, travail.right) - largeur / 2;
    let top = i32::midpoint(travail.top, travail.bottom) - hauteur / 2;
    if left < travail.left || top < travail.top {
        return Err("écran trop petit pour la mire".into());
    }
    Ok(RECT {
        left,
        top,
        right: left + largeur,
        bottom: top + hauteur,
    })
}

fn essayer(chemin: Option<&str>) -> Resultat<()> {
    // SAFETY: lecture sans paramètre.
    let dpi = unsafe { GetDpiForSystem() };
    let zone = placer_mire(dpi)?;
    let effets = UISettings::new()?.AdvancedEffectsEnabled()?;
    println!("build            {:?}", abysse_systeme::build_windows());
    println!("échelle          {} %", dpi * 100 / 96);
    println!("effets avancés   {effets}");

    enregistrer_classe(w!("AbysseEssaiMire"), Some(procedure_mire))?;
    enregistrer_classe(w!("AbysseEssaiVerre"), Some(procedure_verre))?;
    let compositeur = Compositor::new()?;
    let mire = creer_fenetre(w!("AbysseEssaiMire"), WINDOW_EX_STYLE(0), zone)?;
    afficher(&mire);

    let mut verres = Vec::new();
    for (colonne, technique) in (1..).zip(Technique::TOUTES) {
        let left = zone.left + px(colonne * COLONNE + VERRE.0, dpi);
        let top = zone.top + px(VERRE.1, dpi);
        let place = RECT {
            left,
            top,
            right: left + px(VERRE.2, dpi),
            bottom: top + px(VERRE.3, dpi),
        };
        let fenetre = creer_fenetre(w!("AbysseEssaiVerre"), WS_EX_NOREDIRECTIONBITMAP, place)?;
        // Un refus est un résultat : il se note et les autres techniques continuent.
        let (cible, pose) = match technique.poser(&compositeur, fenetre.0) {
            Ok(cible) => (cible, true),
            Err(erreur) => {
                println!("{} : refusé, {erreur}", technique.nom());
                (None, false)
            }
        };
        afficher(&fenetre);
        verres.push(Verre {
            _cible: cible,
            fenetre,
            technique,
            pose,
        });
    }

    pomper(AVANT_CAPTURE, || false);
    let capture = Capture::prendre(zone)?;
    // SAFETY: lecture sans paramètre.
    let active = unsafe { GetForegroundWindow() };
    let a_nous = active == mire.0 || verres.iter().any(|verre| verre.fenetre.0 == active);
    println!(
        "fenêtre active   {}",
        if a_nous { "à nous" } else { "pas à nous" }
    );

    let temoin = capture.mesurer(0, dpi);
    println!(
        "témoin           saut {}, écart {}",
        temoin.saut, temoin.ecart
    );
    if temoin.saut < 250 || temoin.ecart < 500 {
        return Err("la mire n'est pas visible telle quelle : mesures sans valeur".into());
    }
    for (colonne, verre) in (1..).zip(&verres).filter(|(_, verre)| verre.pose) {
        let mesure = capture.mesurer(colonne, dpi);
        println!("{} : {}", verre.technique.nom(), mesure.verdict(&temoin));
        println!(
            "    saut {}, écart {}, gauche {:?}, droite {:?}",
            mesure.saut, mesure.ecart, mesure.a_gauche, mesure.a_droite
        );
    }
    if let Some(chemin) = chemin {
        capture.enregistrer(chemin)?;
        println!("capture          {chemin}");
    }
    pomper(APRES_CAPTURE, || false);
    Ok(())
}

/// Arrête la file et traite les messages jusqu'à la fin : elle libère encore des objets pendant son arrêt.
fn arreter(file: &DispatcherQueueController) -> windows::core::Result<()> {
    let arret = file.ShutdownQueueAsync()?;
    let en_cours = Default::default();
    pomper(ARRET_MAXIMAL, || {
        arret.Status().is_ok_and(|etat| etat != en_cours)
    });
    // Une erreur ici dit que l'arrêt a échoué ou n'a pas fini à temps.
    arret.GetResults()?;
    println!("file arrêtée");
    Ok(())
}

fn main() -> Resultat<()> {
    // SAFETY: premier appel du programme, avant toute fenêtre.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }?;
    let chemin = std::env::args().nth(1);
    let options = DispatcherQueueOptions {
        dwSize: size_of::<DispatcherQueueOptions>() as u32,
        threadType: DQTYPE_THREAD_CURRENT,
        apartmentType: DQTAT_COM_STA,
    };
    // SAFETY: `options` est complète ; ce fil n'a pas encore de file ni d'appartement COM.
    let file = unsafe { CreateDispatcherQueueController(options) }?;
    let essai = essayer(chemin.as_deref());
    let arret = arreter(&file);
    essai?;
    arret?;
    Ok(())
}
