//! Fenêtre principale `RustPizStudio` : menu, onglets, barre de transport,
//! barre d'état, commandes, fichiers, installation dans RustPiz, boucle de
//! messages.
//!
//! Boucle de messages : accélérateurs (`commandes::ACCELERATEURS`), puis
//! `IsDialogMessageW` sur la fenêtre principale (Tab / Maj+Tab entre les
//! contrôles, Entrée = commande `IDOK` traitée selon le focus, Échap =
//! `IDCANCEL`), sauf Tab sans Ctrl dans l'éditeur du shader (tabulation
//! insérée). Le minuteur de lecture (~16 ms) n'existe que pendant la
//! lecture.

use std::cell::Cell;
use std::path::{Path, PathBuf};

use rustpiz_rpfx::hlsl;
use rustpiz_rpfx::{Cible, EffetEdition, Interp, Sens};
use rustpiz_studio::apparence::est_changement_theme;
use rustpiz_studio::commandes::{texte_annuler, texte_retablir, Commande, ACCELERATEURS};
use rustpiz_studio::diagnostics::{self, Diagnostic, GraviteDiag};
use rustpiz_studio::disposition::{disposer_onglet, taille_initiale, taille_min, Disposition};
use rustpiz_studio::edition::{nom_interp, nom_piste};
use rustpiz_studio::fichiers::{chemin_installation, dossier_effets, est_rpfx, nom_affiche, DOSSIER_RUSTPIZ};
use rustpiz_studio::gabarits::Gabarit;
use rustpiz_studio::geometrie::{dpi, facteur_dpi, Rect};
use rustpiz_studio::lecture::VITESSES;
use rustpiz_studio::panneau::ChampPanneau;
use rustpiz_studio::saisie;
use rustpiz_studio::texte::nombre_fr;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, RedrawWindow, SetBkColor, SetBkMode, SetTextColor, UpdateWindow,
    HDC, MONITORINFO, MONITOR_DEFAULTTOPRIMARY, PAINTSTRUCT, RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{InitCommonControlsEx, DRAWITEMSTRUCT, ICC_STANDARD_CLASSES, ICC_WIN95_CLASSES, INITCOMMONCONTROLSEX};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, GetKeyState, SetFocus, VK_CONTROL, VK_TAB};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, ChangeWindowMessageFilterEx, CheckMenuItem, CreateAcceleratorTableW, CreateMenu, CreatePopupMenu, CreateWindowExW,
    DefWindowProcW, DestroyAcceleratorTable, DestroyMenu, DestroyWindow, DispatchMessageW, DrawMenuBar, EnableMenuItem, GetClientRect,
    GetCursorPos, GetMenu, GetMessageW, GetWindowRect, IsDialogMessageW, KillTimer, LoadCursorW, LoadIconW,
    ModifyMenuW, PostQuitMessage, RegisterClassW, SetMenu, SetTimer, SetWindowPos, SetWindowTextW, ShowWindow, TrackPopupMenu,
    TranslateAcceleratorW, TranslateMessage, ACCEL, BS_OWNERDRAW, CS_DBLCLKS, ES_AUTOHSCROLL, FCONTROL, FSHIFT, FVIRTKEY,
    HACCEL, HMENU, IDCANCEL, IDC_ARROW, IDNO, IDOK, IDYES, MB_DEFBUTTON2, MB_ICONERROR, MB_ICONINFORMATION,
    MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_YESNO, MB_YESNOCANCEL, MF_BYCOMMAND, MF_CHECKED, MF_ENABLED, MF_GRAYED, MF_POPUP,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MINMAXINFO, MSG, MSGFLT_ALLOW, SWP_NOACTIVATE, SWP_NOZORDER,
    SW_HIDE, SW_SHOWDEFAULT, SW_SHOWNA, TPM_RETURNCMD, WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_CLOSE, WM_COMMAND,
    WM_CREATE, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DPICHANGED, WM_DRAWITEM, WM_DROPFILES,
    WM_ENDSESSION, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_INITMENUPOPUP, WM_KEYDOWN, WM_PAINT, WM_QUERYENDSESSION, WM_SETFONT,
    WM_SETTINGCHANGE, WM_SIZE, WM_TIMER, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN, WS_EX_ACCEPTFILES, WS_OVERLAPPEDWINDOW, WS_TABSTOP,
    WS_VISIBLE,
};

use super::etat::{self, avec, installer, noter_poignee, poignee, App, Fenetre, GardeModale, Gravite, Onglet};
use super::gdi::{self, Dib, Fond};
use super::shader::{self, But, Issue, MINUTEUR_COMPILATION, WM_COMPILATION};
use super::{apercu, boite, boutons, chrono, definir_texte, fichiers, large, panneau, texte_fenetre, theme, SS_LEFT, SS_NOPREFIX};

pub(crate) const CLASSE: PCWSTR = w!("RustPizStudio");

/// Minuteur de lecture (~60 images/s, seulement pendant la lecture).
const MINUTEUR_LECTURE: usize = 1;
const PERIODE_LECTURE_MS: u32 = 16;
/// Minuteur du panneau pendant un glisser (synchronisation regroupée).
const MINUTEUR_PANNEAU: usize = 3;
const PERIODE_PANNEAU_MS: u32 = 120;
/// Rafraîchissement de la timeline pendant la lecture (ms).
const PERIODE_CHRONO_MS: f64 = 33.0;
/// Nombre maximal d'effets installés dans RustPiz (`registre::EFFETS_MAX`).
const EFFETS_MAX: usize = 64;

// Contrôles de la fenêtre principale.
const ID_LECTURE: i32 = 1001;
const ID_BOUCLE: i32 = 1002;
const ID_SENS: i32 = 1003;
const ID_VITESSE: i32 = 1004;
const ID_LIB_TEMPS: i32 = 1005;
const ID_CHAMP_TEMPS: i32 = 1006;
const ID_LIB_VALEUR: i32 = 1007;
const ID_CHAMP_VALEUR: i32 = 1008;
const ID_APPLIQUER: i32 = 1009;
const ID_ONGLET_META: i32 = 1010;
const ID_ONGLET_SHADER: i32 = 1011;
const IDS_TRANSPORT: [i32; 9] =
    [ID_LECTURE, ID_BOUCLE, ID_SENS, ID_VITESSE, ID_LIB_TEMPS, ID_CHAMP_TEMPS, ID_LIB_VALEUR, ID_CHAMP_VALEUR, ID_APPLIQUER];

/// Origine d'une modification du document (contrôle à ne pas réécrire).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origine {
    Champ(ChampPanneau),
    Shader,
}

thread_local! {
    static DISP: Cell<Option<Disposition>> = const { Cell::new(None) };
    static FOCUS_SAUVE: Cell<isize> = const { Cell::new(0) };
    static TAMPON: std::cell::RefCell<Option<Dib>> = const { std::cell::RefCell::new(None) };
    static INSTANCE: Cell<isize> = const { Cell::new(0) };
}

fn h(brut: isize) -> HWND {
    HWND(brut as *mut core::ffi::c_void)
}

fn fenetre() -> HWND {
    poignee(Fenetre::Principale)
}

unsafe fn ctrl(id: i32) -> HWND {
    windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(fenetre()), id).unwrap_or_default()
}

fn maintenant() -> f64 {
    avec(|a| a.maintenant_ms()).unwrap_or(0.0)
}

// ---------------------------------------------------------------------------
// Démarrage et boucle de messages
// ---------------------------------------------------------------------------

/// DPI et zone de travail du moniteur de la souris.
unsafe fn moniteur_souris() -> (u32, Rect) {
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    let m = MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY);
    let (mut x, mut y) = (96u32, 96u32);
    if GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y).is_err() || x == 0 {
        x = 96;
    }
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let travail = if GetMonitorInfoW(m, &mut info).as_bool() { gdi::rect_de(info.rcWork) } else { Rect::new(0, 0, 1280, 800) };
    (x, travail)
}

/// Taille de fenêtre (cadre et menu compris) pour une zone cliente.
unsafe fn taille_fenetre(client: (i32, i32), dpi: u32) -> (i32, i32) {
    let mut r = RECT { left: 0, top: 0, right: client.0, bottom: client.1 };
    if AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, true, WINDOW_EX_STYLE(0), dpi).is_err() {
        return (client.0 + 16, client.1 + 60);
    }
    (r.right - r.left, r.bottom - r.top)
}

unsafe fn table_accelerateurs() -> Option<HACCEL> {
    let table: Vec<ACCEL> = ACCELERATEURS
        .iter()
        .map(|a| {
            let mut f = FVIRTKEY;
            if a.ctrl {
                f |= FCONTROL;
            }
            if a.maj {
                f |= FSHIFT;
            }
            ACCEL { fVirt: f, key: a.touche, cmd: a.commande.id() }
        })
        .collect();
    CreateAcceleratorTableW(&table).ok()
}

/// Crée la fenêtre, ouvre `fichier` s'il est donné, puis tourne la boucle.
pub(crate) unsafe fn executer_application(fichier: Option<PathBuf>) -> i32 {
    let instance: HINSTANCE = GetModuleHandleW(None).map(|m| HINSTANCE(m.0)).unwrap_or_default();
    INSTANCE.with(|i| i.set(instance.0 as isize));
    let icc = INITCOMMONCONTROLSEX { dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_STANDARD_CLASSES | ICC_WIN95_CLASSES };
    let _ = InitCommonControlsEx(&icc);

    let theme_initial = theme::theme_systeme();
    let accent = theme::accent_rustpiz();
    let _ = gdi::installer_pinceaux(theme_initial, accent);
    let (dpi_moniteur, travail) = moniteur_souris();
    if let Some(anciennes) = gdi::installer_polices(dpi_moniteur) {
        gdi::detruire_polices(anciennes);
    }
    installer(App::new(Gabarit::Vide.document(), theme_initial, accent, dpi_moniteur));

    let classe = WNDCLASSW {
        style: CS_DBLCLKS,
        lpfnWndProc: Some(procedure),
        hInstance: instance,
        lpszClassName: CLASSE,
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        // MAKEINTRESOURCEW(1) : icône déclarée dans assets/ressources.rc.
        hIcon: LoadIconW(Some(instance), PCWSTR(std::ptr::without_provenance::<u16>(1))).unwrap_or_default(),
        ..Default::default()
    };
    if RegisterClassW(&classe) == 0 {
        boite(HWND::default(), "Impossible d'enregistrer la classe de la fenêtre principale.", MB_OK | MB_ICONERROR);
        return 1;
    }
    panneau::enregistrer(instance);
    apercu::enregistrer(instance);
    chrono::enregistrer(instance);

    let f = facteur_dpi(dpi_moniteur);
    let client = taille_initiale(f, (travail.largeur(), travail.hauteur()));
    let (l, ht) = taille_fenetre(client, dpi_moniteur);
    let x = travail.gauche + ((travail.largeur() - l) / 2).max(0);
    let y = travail.haut + ((travail.hauteur() - ht) / 2).max(0);
    let titre = large("RustPiz Studio");
    let Ok(hwnd) = CreateWindowExW(
        WS_EX_ACCEPTFILES,
        CLASSE,
        PCWSTR(titre.as_ptr()),
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        x,
        y,
        l,
        ht,
        None,
        None,
        Some(instance),
        None,
    ) else {
        boite(HWND::default(), "Impossible de créer la fenêtre principale.", MB_OK | MB_ICONERROR);
        return 1;
    };
    // DPI réel de la fenêtre (peut différer du moniteur de la souris).
    let dpi_reel = GetDpiForWindow(hwnd);
    if dpi_reel != 0 && dpi_reel != dpi_moniteur {
        changer_dpi(hwnd, dpi_reel, None);
    }
    let _ = ShowWindow(hwnd, SW_SHOWDEFAULT);
    let _ = UpdateWindow(hwnd);
    tout_rafraichir();
    chrono::invalider();
    if let Some(f) = fichier {
        ouvrir_chemin(&f);
    }
    let accel = table_accelerateurs();
    let mut msg = MSG::default();
    loop {
        let r = GetMessageW(&mut msg, None, 0, 0).0;
        if r == 0 || r == -1 {
            break;
        }
        if let Some(a) = accel {
            if TranslateAcceleratorW(hwnd, a, &msg) != 0 {
                continue;
            }
        }
        // Tab (sans Ctrl) dans l'éditeur du shader : tabulation insérée.
        let tab_editeur = msg.message == WM_KEYDOWN
            && msg.wParam.0 as u16 == VK_TAB.0
            && GetKeyState(VK_CONTROL.0 as i32) >= 0
            && panneau::est_editeur_shader(msg.hwnd);
        if !tab_editeur && IsDialogMessageW(hwnd, &msg).as_bool() {
            continue;
        }
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    if let Some(a) = accel {
        let _ = DestroyAcceleratorTable(a);
    }
    etat::retirer();
    gdi::liberer_polices();
    gdi::liberer_pinceaux();
    msg.wParam.0 as i32
}

// ---------------------------------------------------------------------------
// Création des enfants, menu
// ---------------------------------------------------------------------------

unsafe fn creer_enfant(parent: HWND, classe: PCWSTR, texte: &str, style: WINDOW_STYLE, id: i32) -> HWND {
    let t = large(texte);
    let instance = HINSTANCE(INSTANCE.with(|i| i.get()) as *mut core::ffi::c_void);
    CreateWindowExW(
        WINDOW_EX_STYLE(0),
        classe,
        PCWSTR(t.as_ptr()),
        WS_CHILD | WS_VISIBLE | style,
        0,
        0,
        10,
        10,
        Some(parent),
        Some(HMENU(id as isize as *mut core::ffi::c_void)),
        Some(instance),
        None,
    )
    .unwrap_or_default()
}

unsafe fn creer_enfants(hwnd: HWND) {
    noter_poignee(Fenetre::Principale, hwnd);
    let instance = HINSTANCE(INSTANCE.with(|i| i.get()) as *mut core::ffi::c_void);
    let bouton = WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32);
    // Ordre de création = ordre de tabulation.
    creer_enfant(hwnd, w!("BUTTON"), "Métadonnées", bouton, ID_ONGLET_META);
    creer_enfant(hwnd, w!("BUTTON"), "Shader", bouton, ID_ONGLET_SHADER);
    panneau::creer(hwnd, instance);
    let ap = creer_enfant(hwnd, apercu::CLASSE, "Aperçu", WS_TABSTOP, 3002);
    noter_poignee(Fenetre::Apercu, ap);
    let statique = WINDOW_STYLE(SS_LEFT.0 | SS_NOPREFIX.0);
    creer_enfant(hwnd, w!("BUTTON"), "Lecture", bouton, ID_LECTURE);
    creer_enfant(hwnd, w!("BUTTON"), "Boucle", bouton, ID_BOUCLE);
    creer_enfant(hwnd, w!("BUTTON"), "Sens : Fermeture", bouton, ID_SENS);
    creer_enfant(hwnd, w!("BUTTON"), "Vitesse : 1×", bouton, ID_VITESSE);
    creer_enfant(hwnd, w!("STATIC"), "Temps (ms)", statique, ID_LIB_TEMPS);
    creer_enfant(hwnd, w!("EDIT"), "", WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32), ID_CHAMP_TEMPS);
    creer_enfant(hwnd, w!("STATIC"), "Valeur", statique, ID_LIB_VALEUR);
    creer_enfant(hwnd, w!("EDIT"), "", WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32), ID_CHAMP_VALEUR);
    creer_enfant(hwnd, w!("BUTTON"), "Appliquer", bouton, ID_APPLIQUER);
    let ch = creer_enfant(hwnd, chrono::CLASSE, "Timeline", WS_TABSTOP | windows::Win32::UI::WindowsAndMessaging::WS_HSCROLL | windows::Win32::UI::WindowsAndMessaging::WS_VSCROLL, 3003);
    noter_poignee(Fenetre::Chrono, ch);
    appliquer_polices();
    if let Ok(menu) = construire_menu() {
        let _ = SetMenu(hwnd, Some(menu));
    }
    DragAcceptFiles(hwnd, true);
    // Glisser-déposer depuis un processus de niveau d'intégrité inférieur.
    for m in [WM_DROPFILES, 0x0049] {
        let _ = ChangeWindowMessageFilterEx(hwnd, m, MSGFLT_ALLOW, None);
    }
    if let Some(t) = avec(|a| a.theme) {
        theme::barre_de_titre(hwnd, t);
        panneau::appliquer_theme(t);
        theme::habiller(ch, theme::Habit::Defilement, t);
    }
    avec(|a| {
        a.piste_choisie = a.doc.pistes().first().copied();
    });
}

/// Polices courantes pour les contrôles de la fenêtre principale.
unsafe fn appliquer_polices() {
    let p = gdi::polices();
    for id in IDS_TRANSPORT.iter().chain([ID_ONGLET_META, ID_ONGLET_SHADER].iter()) {
        let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(ctrl(*id), WM_SETFONT, Some(WPARAM(p.interface.0 as usize)), Some(LPARAM(1)));
    }
    panneau::appliquer_polices();
}

fn ajouter(menu: HMENU, cmd: Commande) {
    let t = large(&cmd.texte_menu());
    unsafe {
        let _ = AppendMenuW(menu, MF_STRING, cmd.id() as usize, PCWSTR(t.as_ptr()));
    }
}

fn separateur(menu: HMENU) {
    unsafe {
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    }
}

fn sous_menu(menu: HMENU, libelle: &str, sous: HMENU) {
    let t = large(libelle);
    unsafe {
        let _ = AppendMenuW(menu, MF_POPUP, sous.0 as usize, PCWSTR(t.as_ptr()));
    }
}

unsafe fn construire_menu() -> windows::core::Result<HMENU> {
    let barre = CreateMenu()?;
    let fichier = CreatePopupMenu()?;
    let nouveau = CreatePopupMenu()?;
    for k in 0..Gabarit::TOUS.len() {
        ajouter(nouveau, Commande::Nouveau(k));
    }
    sous_menu(fichier, "&Nouveau", nouveau);
    for c in [Commande::Ouvrir, Commande::Enregistrer, Commande::EnregistrerSous] {
        ajouter(fichier, c);
    }
    separateur(fichier);
    ajouter(fichier, Commande::Installer);
    separateur(fichier);
    ajouter(fichier, Commande::Quitter);
    sous_menu(barre, "&Fichier", fichier);

    let edition = CreatePopupMenu()?;
    ajouter(edition, Commande::Annuler);
    ajouter(edition, Commande::Retablir);
    separateur(edition);
    ajouter(edition, Commande::SupprimerImage);
    ajouter(edition, Commande::AjouterImageTete);
    let interp = CreatePopupMenu()?;
    for k in 0..Interp::TOUTES.len() {
        ajouter(interp, Commande::Interpolation(k));
    }
    sous_menu(edition, "&Interpolation de l'image clé", interp);
    separateur(edition);
    let pistes = CreatePopupMenu()?;
    for k in 0..Cible::TOUTES.len() {
        ajouter(pistes, Commande::AjouterPiste(k));
    }
    sous_menu(edition, "Ajouter une &piste", pistes);
    ajouter(edition, Commande::SupprimerPiste);
    separateur(edition);
    ajouter(edition, Commande::AjouterShader);
    ajouter(edition, Commande::RetirerShader);
    sous_menu(barre, "É&dition", edition);

    let lecture = CreatePopupMenu()?;
    ajouter(lecture, Commande::LectureBasculer);
    ajouter(lecture, Commande::Boucle);
    separateur(lecture);
    ajouter(lecture, Commande::SensFermeture);
    ajouter(lecture, Commande::SensOuverture);
    separateur(lecture);
    let vitesse = CreatePopupMenu()?;
    for k in 0..VITESSES.len() {
        ajouter(vitesse, Commande::Vitesse(k));
    }
    sous_menu(lecture, "&Vitesse", vitesse);
    separateur(lecture);
    for c in [Commande::ToutVoir, Commande::ZoomPlus, Commande::ZoomMoins] {
        ajouter(lecture, c);
    }
    sous_menu(barre, "&Lecture", lecture);

    let aide = CreatePopupMenu()?;
    ajouter(aide, Commande::APropos);
    sous_menu(barre, "&Aide", aide);
    Ok(barre)
}

/// État des menus (à l'ouverture d'un menu).
unsafe fn maj_menus() {
    let menu = GetMenu(fenetre());
    if menu.0.is_null() {
        return;
    }
    let Some(e) = avec(|a| {
        let sel = a.selection;
        let interp = sel.filter(|s| s.index > 0).and_then(|s| a.doc.image(s)).map(|i| i.interp);
        (
            a.doc.libelle_annuler().map(str::to_string),
            a.doc.libelle_retablir().map(str::to_string),
            sel.is_some_and(|s| s.index > 0),
            interp,
            a.piste_choisie.is_some(),
            a.doc.pistes_ajoutables(),
            a.doc.a_shader(),
            a.lecture.boucle,
            a.lecture.sens,
            a.lecture.vitesse(),
            a.lecture.en_lecture(),
        )
    }) else {
        return;
    };
    let (annuler, retablir, image_sup, interp, piste, ajoutables, a_shader, boucle, sens, vitesse, en_lecture) = e;
    let actif = |b: bool| if b { MF_ENABLED } else { MF_GRAYED };
    for (cmd, texte, ok) in [
        (Commande::Annuler, texte_annuler(annuler.as_deref()), annuler.is_some()),
        (Commande::Retablir, texte_retablir(retablir.as_deref()), retablir.is_some()),
        (
            Commande::LectureBasculer,
            Commande::LectureBasculer.texte_menu().replacen("&Lecture / Pause", if en_lecture { "&Pause" } else { "&Lecture" }, 1),
            true,
        ),
    ] {
        let t = large(&texte);
        let _ = ModifyMenuW(menu, cmd.id() as u32, MF_BYCOMMAND | MF_STRING | actif(ok), cmd.id() as usize, PCWSTR(t.as_ptr()));
    }
    let _ = EnableMenuItem(menu, Commande::SupprimerImage.id() as u32, MF_BYCOMMAND | actif(image_sup));
    let _ = EnableMenuItem(menu, Commande::AjouterImageTete.id() as u32, MF_BYCOMMAND | actif(piste));
    let _ = EnableMenuItem(menu, Commande::SupprimerPiste.id() as u32, MF_BYCOMMAND | actif(piste));
    let _ = EnableMenuItem(menu, Commande::AjouterShader.id() as u32, MF_BYCOMMAND | actif(!a_shader));
    let _ = EnableMenuItem(menu, Commande::RetirerShader.id() as u32, MF_BYCOMMAND | actif(a_shader));
    for (k, i) in Interp::TOUTES.iter().enumerate() {
        let id = Commande::Interpolation(k).id() as u32;
        let _ = EnableMenuItem(menu, id, MF_BYCOMMAND | actif(image_sup));
        let _ = CheckMenuItem(menu, id, (MF_BYCOMMAND | if interp == Some(*i) { MF_CHECKED } else { MF_UNCHECKED }).0);
    }
    for (k, c) in Cible::TOUTES.iter().enumerate() {
        let _ = EnableMenuItem(menu, Commande::AjouterPiste(k).id() as u32, MF_BYCOMMAND | actif(ajoutables.contains(c)));
    }
    let coche = |b: bool| (MF_BYCOMMAND | if b { MF_CHECKED } else { MF_UNCHECKED }).0;
    let _ = CheckMenuItem(menu, Commande::Boucle.id() as u32, coche(boucle));
    let _ = CheckMenuItem(menu, Commande::SensFermeture.id() as u32, coche(sens == Sens::Fermeture));
    let _ = CheckMenuItem(menu, Commande::SensOuverture.id() as u32, coche(sens == Sens::Ouverture));
    for (k, v) in VITESSES.iter().enumerate() {
        let _ = CheckMenuItem(menu, Commande::Vitesse(k).id() as u32, coche((v - vitesse).abs() < 1e-9));
    }
    let _ = DrawMenuBar(fenetre());
}

// ---------------------------------------------------------------------------
// Disposition, dessin
// ---------------------------------------------------------------------------

/// Place les enfants selon la taille, le DPI et l'onglet.
unsafe fn disposer_fenetre() {
    let hwnd = fenetre();
    if hwnd.0.is_null() {
        return;
    }
    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    let Some((f, shader)) = avec(|a| (a.facteur(), a.onglet == Onglet::Shader)) else { return };
    let d = disposer_onglet(rc.right - rc.left, rc.bottom - rc.top, f, shader);
    DISP.with(|x| x.set(Some(d)));
    let placer = |hw: HWND, r: Rect| {
        if hw.0.is_null() {
            return;
        }
        if r.est_vide() {
            let _ = ShowWindow(hw, SW_HIDE);
        } else {
            let _ = SetWindowPos(hw, None, r.gauche, r.haut, r.largeur(), r.hauteur(), SWP_NOZORDER | SWP_NOACTIVATE);
            let _ = ShowWindow(hw, SW_SHOWNA);
        }
    };
    placer(ctrl(ID_ONGLET_META), d.onglet_meta);
    placer(ctrl(ID_ONGLET_SHADER), d.onglet_shader);
    placer(poignee(Fenetre::Panneau), d.panneau);
    placer(poignee(Fenetre::Apercu), d.apercu);
    placer(poignee(Fenetre::Chrono), d.chrono);
    let e = d.elements;
    let ligne = gdi::polices().ligne;
    let interieur = |r: Rect| {
        if r.est_vide() {
            return r;
        }
        let m = dpi(6.0, f).min(r.largeur() / 4);
        let hc = (ligne + dpi(2.0, f)).min(r.hauteur());
        let haut = r.haut + (r.hauteur() - hc) / 2;
        Rect::new(r.gauche + m, haut, r.droite - m, haut + hc)
    };
    let centre_v = |r: Rect| {
        if r.est_vide() {
            return r;
        }
        let haut = r.haut + (r.hauteur() - ligne) / 2;
        Rect::new(r.gauche, haut, r.droite, haut + ligne)
    };
    for (id, r) in [
        (ID_LECTURE, e.lecture),
        (ID_BOUCLE, e.boucle),
        (ID_SENS, e.sens),
        (ID_VITESSE, e.vitesse),
        (ID_LIB_TEMPS, centre_v(e.lib_temps)),
        (ID_CHAMP_TEMPS, interieur(e.champ_temps)),
        (ID_LIB_VALEUR, centre_v(e.lib_valeur)),
        (ID_CHAMP_VALEUR, interieur(e.champ_valeur)),
        (ID_APPLIQUER, e.appliquer),
    ] {
        placer(ctrl(id), r);
    }
    panneau::disposer();
    let _ = InvalidateRect(Some(hwnd), None, false);
}

unsafe fn peindre(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    if hdc.0.is_null() {
        let _ = EndPaint(hwnd, &ps);
        return;
    }
    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    let (l, ht) = (rc.right - rc.left, rc.bottom - rc.top);
    let Some(d) = DISP.with(|x| x.get()) else {
        let _ = EndPaint(hwnd, &ps);
        return;
    };
    let p = gdi::palette();
    let polices = gdi::polices();
    let infos = avec(|a| {
        let message = a.message.clone();
        let n = panneau::nombre_problemes();
        let droite = match a.selection.and_then(|s| a.doc.image(s).map(|i| (s, i))) {
            Some((s, i)) => format!(
                "{} · image clé {} : {} ms, valeur {}  |  {}",
                nom_piste(s.cible),
                s.index + 1,
                nombre_fr(i.t_ms, 1),
                nombre_fr(i.v, 4),
                if n == 0 { "prêt à enregistrer".to_string() } else { format!("{n} problème(s)") }
            ),
            None => format!(
                "Durée {} ms  |  {}",
                nombre_fr(a.doc.duree_ms(), 0),
                if n == 0 { "prêt à enregistrer".to_string() } else { format!("{n} problème(s)") }
            ),
        };
        (message, droite)
    });
    TAMPON.with(|t| {
        let Ok(mut t) = t.try_borrow_mut() else { return };
        let Some(dib) = Dib::assurer(&mut t, l, ht) else { return };
        let hd = dib.hdc;
        gdi::remplir(hd, Rect::new(0, 0, l, ht), p.fond_barre);
        gdi::remplir(hd, d.separateur, p.separateur);
        let un = dpi(1.0, d.facteur).max(1);
        // Barre de transport : filets et cadres des champs.
        gdi::remplir(hd, Rect::new(d.transport.gauche, d.transport.haut, d.transport.droite, d.transport.haut + un), p.separateur);
        gdi::remplir(hd, Rect::new(d.transport.gauche, d.transport.bas - un, d.transport.droite, d.transport.bas), p.separateur);
        let focus = GetFocus();
        for (r, id) in [(d.elements.champ_temps, ID_CHAMP_TEMPS), (d.elements.champ_valeur, ID_CHAMP_VALEUR)] {
            if r.est_vide() {
                continue;
            }
            gdi::remplir(hd, r, p.fond_champ);
            let a_focus = focus == ctrl(id) && !focus.0.is_null();
            gdi::cadre(hd, r, if a_focus { dpi(2.0, d.facteur).max(2) } else { un }, if a_focus { p.accent } else { p.bord });
        }
        // Barre d'état.
        let e = d.etat;
        gdi::remplir(hd, Rect::new(e.gauche, e.haut, e.droite, e.haut + un), p.separateur);
        if let Some((message, droite)) = &infos {
            let m = dpi(10.0, d.facteur);
            let largeur_droite = (e.largeur() * 2 / 5).max(0);
            let zone_droite = Rect::new((e.droite - m - largeur_droite).max(e.gauche), e.haut, e.droite - m, e.bas);
            let zone_gauche = Rect::new(e.gauche + m, e.haut, zone_droite.gauche - m, e.bas);
            if let Some((texte, gravite)) = message {
                let (c, t) = match gravite {
                    Gravite::Erreur => (p.erreur, format!("Erreur : {texte}")),
                    Gravite::Info => (p.texte, texte.clone()),
                };
                gdi::ecrire(hd, &t, zone_gauche, c, polices.interface, gdi::UNE_LIGNE);
            }
            gdi::ecrire(
                hd,
                droite,
                zone_droite,
                p.texte_secondaire,
                polices.interface,
                windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT(gdi::UNE_LIGNE.0 & !windows::Win32::Graphics::Gdi::DT_LEFT.0 | windows::Win32::Graphics::Gdi::DT_RIGHT.0),
            );
        }
        dib.copier(hdc, 0, 0);
    });
    let _ = EndPaint(hwnd, &ps);
}

/// Redessine la barre d'état.
unsafe fn invalider_etat() {
    if let Some(d) = DISP.with(|x| x.get()) {
        let _ = InvalidateRect(Some(fenetre()), Some(&gdi::rect_win(d.etat)), false);
    }
}

/// Note un message dans la barre d'état.
pub(crate) fn noter_message(texte: &str, gravite: Gravite) {
    avec(|a| a.noter(texte, gravite));
    unsafe { invalider_etat() };
}

// ---------------------------------------------------------------------------
// Rafraîchissements
// ---------------------------------------------------------------------------

/// Titre de la fenêtre.
unsafe fn maj_titre() {
    if let Some(t) = avec(|a| format!("{} — RustPiz Studio", a.doc.titre())) {
        let hwnd = fenetre();
        if texte_fenetre(hwnd) != t {
            let w = large(&t);
            let _ = SetWindowTextW(hwnd, PCWSTR(w.as_ptr()));
        }
    }
}

/// Textes et états de la barre de transport ; champs de l'image choisie
/// (sauf celui qui a le focus, sauf si `forcer`).
unsafe fn maj_transport(forcer: bool) {
    let Some((lecture, sens, vitesse, sel)) = avec(|a| {
        let sel = a.selection.and_then(|s| a.doc.image(s).map(|i| (saisie::texte_temps(i.t_ms), saisie::texte_nombre(i.v), s.index == 0)));
        (a.lecture.en_lecture(), a.lecture.sens, a.lecture.vitesse(), sel)
    }) else {
        return;
    };
    definir_texte(ctrl(ID_LECTURE), if lecture { "Pause" } else { "Lecture" });
    definir_texte(ctrl(ID_SENS), if sens == Sens::Fermeture { "Sens : Fermeture" } else { "Sens : Ouverture" });
    definir_texte(ctrl(ID_VITESSE), &format!("Vitesse : {}", rustpiz_studio::commandes::libelle_vitesse(vitesse)));
    let focus = GetFocus();
    let (t, v, actif) = match &sel {
        Some((t, v, _)) => (t.as_str(), v.as_str(), true),
        None => ("", "", false),
    };
    for (id, texte) in [(ID_CHAMP_TEMPS, t), (ID_CHAMP_VALEUR, v)] {
        let c = ctrl(id);
        if forcer || focus != c || !actif {
            definir_texte(c, texte);
        }
        let _ = EnableWindow(c, actif);
    }
    let _ = EnableWindow(ctrl(ID_APPLIQUER), actif);
    for id in [ID_LECTURE, ID_BOUCLE, ID_SENS, ID_VITESSE, ID_APPLIQUER, ID_ONGLET_META, ID_ONGLET_SHADER] {
        let _ = InvalidateRect(Some(ctrl(id)), None, false);
    }
    invalider_etat();
}

/// Le document a changé (`origine` : contrôle à ne pas réécrire).
/// Pendant un glisser dans la timeline, le panneau (validation complète du
/// document, mesures des textes) n'est resynchronisé que toutes les
/// [`PERIODE_PANNEAU_MS`] ms, puis à la fin du glisser.
pub(crate) fn document_change(origine: Option<Origine>) {
    unsafe {
        let glisser = avec(|a| {
            a.verifier_selection();
            let d = a.doc.duree_ms();
            a.lecture.definir_duree(d);
            a.glisser.is_some()
        })
        .unwrap_or(false);
        chrono::adapter_vue();
        if glisser {
            let _ = SetTimer(Some(fenetre()), MINUTEUR_PANNEAU, PERIODE_PANNEAU_MS, None);
        } else {
            let _ = KillTimer(Some(fenetre()), MINUTEUR_PANNEAU);
            panneau::synchroniser(false, origine);
        }
        maj_titre();
        maj_transport(false);
        apercu::invalider();
        chrono::invalider();
    }
}

/// Tout réécrire d'après le document (ouverture, annuler, rétablir).
pub(crate) fn tout_rafraichir() {
    unsafe {
        avec(|a| {
            a.verifier_selection();
            let d = a.doc.duree_ms();
            a.lecture.definir_duree(d);
            a.erreurs_saisie = Default::default();
        });
        chrono::adapter_vue();
        panneau::synchroniser(true, None);
        maj_titre();
        maj_transport(true);
        apercu::invalider();
        chrono::invalider();
    }
}

/// La sélection a changé (timeline).
pub(crate) fn selection_change() {
    unsafe {
        maj_transport(true);
        chrono::invalider();
    }
}

/// Le temps de lecture a changé.
pub(crate) fn temps_change() {
    unsafe {
        apercu::invalider();
        chrono::invalider();
        maj_transport(false);
    }
}

/// Lecture <-> pause (minuteur créé seulement pendant la lecture).
pub(crate) fn basculer_lecture() {
    let t = maintenant();
    let en_lecture = avec(|a| {
        a.lecture.basculer(t);
        a.lecture.en_lecture()
    })
    .unwrap_or(false);
    unsafe {
        if en_lecture {
            let _ = SetTimer(Some(fenetre()), MINUTEUR_LECTURE, PERIODE_LECTURE_MS, None);
        } else {
            let _ = KillTimer(Some(fenetre()), MINUTEUR_LECTURE);
        }
        temps_change();
    }
}

unsafe fn tic_lecture() {
    let t = maintenant();
    let Some((redessiner, en_lecture, chrono_du)) = avec(|a| {
        let r = a.lecture.avancer(t);
        let du = r && t - a.derniere_chrono_ms >= PERIODE_CHRONO_MS;
        if du {
            a.derniere_chrono_ms = t;
        }
        (r, a.lecture.en_lecture(), du)
    }) else {
        return;
    };
    if redessiner {
        apercu::invalider();
    }
    if chrono_du {
        chrono::invalider();
    }
    if !en_lecture {
        let _ = KillTimer(Some(fenetre()), MINUTEUR_LECTURE);
        temps_change();
    }
}

// ---------------------------------------------------------------------------
// Thème et DPI
// ---------------------------------------------------------------------------

unsafe fn appliquer_theme() {
    let nouveau = theme::theme_systeme();
    let Some((ancien, accent)) = avec(|a| (a.theme, a.accent)) else { return };
    if nouveau == ancien {
        return;
    }
    if !gdi::installer_pinceaux(nouveau, accent) {
        return;
    }
    avec(|a| a.theme = nouveau);
    let hwnd = fenetre();
    theme::barre_de_titre(hwnd, nouveau);
    panneau::appliquer_theme(nouveau);
    theme::habiller(poignee(Fenetre::Chrono), theme::Habit::Defilement, nouveau);
    let _ = RedrawWindow(Some(hwnd), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN);
}

/// Nouveau DPI : polices recréées (anciennes détruites après), fenêtre
/// placée au rectangle proposé par Windows, tout redisposé.
unsafe fn changer_dpi(hwnd: HWND, nouveau: u32, propose: Option<RECT>) {
    let nouveau = nouveau.max(48);
    avec(|a| a.dpi = nouveau);
    let anciennes = gdi::installer_polices(nouveau);
    appliquer_polices();
    if let Some(p) = anciennes {
        gdi::detruire_polices(p);
    }
    if let Some(r) = propose {
        let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
    }
    disposer_fenetre();
    chrono::adapter_vue();
    tout_rafraichir_vues();
}

unsafe fn tout_rafraichir_vues() {
    let _ = RedrawWindow(Some(fenetre()), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN);
}

// ---------------------------------------------------------------------------
// Fichiers
// ---------------------------------------------------------------------------

/// Confirme l'abandon des modifications (Oui = enregistrer d'abord).
unsafe fn confirmer_abandon() -> bool {
    let Some((modifie, titre)) = avec(|a| (a.doc.est_modifie(), a.doc.titre())) else { return true };
    if !modifie {
        return true;
    }
    let nom = titre.trim_end_matches(" *").to_string();
    let r = boite(
        fenetre(),
        &format!("« {nom} » a été modifié.\n\nEnregistrer les modifications avant de continuer ?"),
        MB_YESNOCANCEL | MB_ICONWARNING,
    );
    if r == IDYES {
        enregistrer(false)
    } else {
        r == IDNO
    }
}

/// Enregistre (sous un autre nom si `sous` ou si le document n'a pas de
/// chemin). Faux : annulé ou échec (message affiché).
unsafe fn enregistrer(sous: bool) -> bool {
    let Some(_garde) = GardeModale::prendre() else { return false };
    let Some((octets, chemin, propose)) = avec(|a| (a.doc.octets_rpfx(), a.doc.chemin().map(Path::to_path_buf), a.doc.nom_fichier_propose())) else {
        return false;
    };
    let octets = match octets {
        Ok(o) => o,
        Err(m) => {
            boite(
                fenetre(),
                &format!("{m}\n\nLa liste « Problèmes à corriger » (onglet Métadonnées) détaille ce qui reste à corriger."),
                MB_OK | MB_ICONWARNING,
            );
            return false;
        }
    };
    let cible = match (sous, chemin) {
        (false, Some(c)) => c,
        (_, ancien) => {
            let propose = ancien.as_deref().map(nom_affiche).unwrap_or(propose);
            let Some((c, ajoutee)) = fichiers::choisir_enregistrement(fenetre(), &propose) else { return false };
            if ajoutee && std::fs::symlink_metadata(&c).is_ok() {
                let r = boite(fenetre(), &format!("« {} » existe déjà.\n\nLe remplacer ?", nom_affiche(&c)), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2);
                if r != IDYES {
                    return false;
                }
            }
            c
        }
    };
    if let Err(e) = fichiers::ecrire_atomique(&cible, &octets, false) {
        boite(fenetre(), &format!("Enregistrement de « {} » impossible : {e}.", nom_affiche(&cible)), MB_OK | MB_ICONERROR);
        return false;
    }
    let nom = nom_affiche(&cible);
    avec(|a| {
        a.doc.noter_enregistre(cible);
        a.noter(format!("Enregistré : {nom} ({} octets).", octets.len()), Gravite::Info);
    });
    maj_titre();
    invalider_etat();
    true
}

/// Ouvre un fichier `.rpfx` (refus affiché, jamais de panique).
pub(crate) unsafe fn ouvrir_chemin(chemin: &Path) {
    let nom = nom_affiche(chemin);
    if !est_rpfx(chemin) {
        boite(fenetre(), &format!("« {nom} » n'est pas un effet RustPiz : seuls les fichiers .rpfx sont acceptés."), MB_OK | MB_ICONWARNING);
        return;
    }
    let octets = match fichiers::lire_fichier(chemin) {
        Ok(o) => o,
        Err(e) => {
            boite(fenetre(), &format!("Ouverture de « {nom} » impossible : {e}."), MB_OK | MB_ICONERROR);
            return;
        }
    };
    let doc = match rustpiz_studio::edition::Document::ouvrir(&octets, Some(chemin.to_path_buf())) {
        Ok(d) => d,
        Err(e) => {
            boite(fenetre(), &format!("« {nom} » : {e}"), MB_OK | MB_ICONERROR);
            return;
        }
    };
    let _ = KillTimer(Some(fenetre()), MINUTEUR_LECTURE);
    let n = avec(|a| {
        a.remplacer_document(doc);
        a.doc.problemes().len()
    })
    .unwrap_or(0);
    panneau::reinitialiser();
    tout_rafraichir();
    noter_message(
        &if n == 0 { format!("Ouvert : {nom}.") } else { format!("Ouvert : {nom} — {n} problème(s) à corriger (onglet Métadonnées).") },
        Gravite::Info,
    );
}

unsafe fn nouveau(k: usize) {
    let Some(g) = Gabarit::TOUS.get(k).copied() else { return };
    if shader::en_cours() {
        noter_message("Compilation du shader en cours : patientez.", Gravite::Erreur);
        return;
    }
    if !confirmer_abandon() {
        return;
    }
    let _ = KillTimer(Some(fenetre()), MINUTEUR_LECTURE);
    avec(|a| a.remplacer_document(g.document()));
    panneau::reinitialiser();
    tout_rafraichir();
    noter_message(&format!("Nouveau : {} — {}", g.libelle(), g.description()), Gravite::Info);
}

unsafe fn ouvrir() {
    if shader::en_cours() {
        noter_message("Compilation du shader en cours : patientez.", Gravite::Erreur);
        return;
    }
    if !confirmer_abandon() {
        return;
    }
    let choisi = {
        let Some(_garde) = GardeModale::prendre() else { return };
        fichiers::choisir_ouverture(fenetre())
    };
    if let Some(c) = choisi {
        ouvrir_chemin(&c);
    }
}

unsafe fn deposer(hdrop: HDROP) {
    let n = DragQueryFileW(hdrop, u32::MAX, None);
    let chemin = if n == 1 {
        let longueur = DragQueryFileW(hdrop, 0, None) as usize;
        let mut tampon = vec![0u16; longueur + 1];
        let lu = DragQueryFileW(hdrop, 0, Some(&mut tampon)) as usize;
        (lu > 0).then(|| PathBuf::from(String::from_utf16_lossy(&tampon[..lu.min(longueur)])))
    } else {
        None
    };
    DragFinish(hdrop);
    if shader::en_cours() {
        noter_message("Compilation du shader en cours : patientez.", Gravite::Erreur);
        return;
    }
    match chemin {
        Some(c) if est_rpfx(&c) => {
            if confirmer_abandon() {
                ouvrir_chemin(&c);
            }
        }
        Some(c) => noter_message(&format!("« {} » refusé : seuls les fichiers .rpfx peuvent être déposés.", nom_affiche(&c)), Gravite::Erreur),
        None => noter_message("Déposez un seul fichier .rpfx à la fois.", Gravite::Erreur),
    }
}

// ---------------------------------------------------------------------------
// Installation dans RustPiz
// ---------------------------------------------------------------------------

/// « Installer dans RustPiz » : validation complète, compilation de
/// contrôle du shader (fil, 3 s), puis écriture atomique.
unsafe fn installer_dans_rustpiz() {
    if shader::en_cours() {
        noter_message("Une compilation est en cours : attendez son résultat.", Gravite::Erreur);
        return;
    }
    let Some((octets, id, nom, source)) = avec(|a| (a.doc.octets_rpfx(), a.doc.modele().id.clone(), a.doc.modele().nom.clone(), a.doc.shader().map(str::to_string)))
    else {
        return;
    };
    let octets = match octets {
        Ok(o) => o,
        Err(m) => {
            boite(fenetre(), &format!("{m}\n\nCorrigez d'abord les problèmes listés dans l'onglet Métadonnées."), MB_OK | MB_ICONWARNING);
            return;
        }
    };
    match source {
        None => installer_octets(&octets, &id, &nom),
        Some(s) => {
            let valide = match hlsl::verifier(&s) {
                Ok(v) => v,
                Err(e) => {
                    boite(fenetre(), &format!("Shader refusé : {e}"), MB_OK | MB_ICONWARNING);
                    return;
                }
            };
            match shader::lancer(fenetre(), hlsl::composer(&valide), But::Installer { octets, id, nom }) {
                Ok(()) => {
                    noter_message("Compilation de contrôle du shader avant l'installation…", Gravite::Info);
                    panneau::synchroniser(false, None);
                }
                Err(m) => {
                    boite(fenetre(), &m, MB_OK | MB_ICONWARNING);
                }
            }
        }
    }
}

/// Nombre de fichiers `.rpfx` du dossier des effets.
fn compter_effets(dossier: &Path) -> usize {
    std::fs::read_dir(dossier).map(|it| it.filter_map(Result::ok).filter(|e| est_rpfx(&e.path())).count()).unwrap_or(0)
}

unsafe fn installer_octets(octets: &[u8], id: &str, nom: &str) {
    let Some(_garde) = GardeModale::prendre() else {
        noter_message("Installation annulée : une autre boîte est ouverte.", Gravite::Erreur);
        return;
    };
    let echec = |m: String| {
        boite(fenetre(), &format!("Installation dans RustPiz impossible : {m}."), MB_OK | MB_ICONERROR);
    };
    let appdata = match fichiers::dossier_appdata() {
        Ok(a) => a,
        Err(e) => return echec(e),
    };
    if let Err(e) = fichiers::assurer_dossier(&appdata.join(DOSSIER_RUSTPIZ)) {
        return echec(e);
    }
    let dossier = dossier_effets(&appdata);
    if let Err(e) = fichiers::assurer_dossier(&dossier) {
        return echec(e);
    }
    let cible = match chemin_installation(&dossier, id) {
        Ok(c) => c,
        Err(e) => return echec(e),
    };
    let existe = std::fs::symlink_metadata(&cible).is_ok();
    if existe {
        let version = fichiers::lire_fichier(&cible).ok().and_then(|o| EffetEdition::depuis_rpfx(&o).ok()).map(|e| e.modele.version);
        let texte = format!(
            "Un effet d'identifiant « {id} » est déjà installé dans RustPiz{}.\n\nLe remplacer par « {nom} » ?",
            version.map(|v| format!(" (version {v})")).unwrap_or_default()
        );
        if boite(fenetre(), &texte, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) != IDYES {
            noter_message("Installation annulée.", Gravite::Info);
            return;
        }
    } else if compter_effets(&dossier) >= EFFETS_MAX {
        return echec(format!("{EFFETS_MAX} effets sont déjà installés (maximum de RustPiz) : supprimez-en un depuis RustPiz d'abord"));
    }
    if let Err(e) = fichiers::ecrire_atomique(&cible, octets, true) {
        return echec(e);
    }
    noter_message(&format!("Installé dans RustPiz : {id}.rpfx."), Gravite::Info);
    boite(fenetre(), &diagnostics::message_installation(nom, id, existe), MB_OK | MB_ICONINFORMATION);
}

// ---------------------------------------------------------------------------
// Shader : vérification
// ---------------------------------------------------------------------------

/// « Vérifier » : vérificateur lexical puis compilation de contrôle.
pub(crate) fn verifier_shader() {
    unsafe {
        let Some(source) = avec(|a| a.doc.shader().map(str::to_string)) else { return };
        let Some(source) = source else {
            noter_message("Cet effet n'a pas de shader : rien à vérifier.", Gravite::Info);
            return;
        };
        let lignes = diagnostics::nombre_lignes(&source);
        let valide = match hlsl::verifier(&source) {
            Ok(v) => v,
            Err(e) => {
                panneau::definir_diagnostics(vec![diagnostics::diagnostic_verificateur(&e)], false);
                noter_message("Shader refusé par le vérificateur de RustPiz (voir les diagnostics).", Gravite::Erreur);
                return;
            }
        };
        match shader::lancer(fenetre(), hlsl::composer(&valide), But::Verifier { lignes }) {
            Ok(()) => {
                panneau::definir_diagnostics(vec![Diagnostic::info("Vérificateur : aucun refus. Compilation de contrôle en cours…")], false);
                panneau::synchroniser(false, None);
            }
            Err(m) => {
                panneau::definir_diagnostics(vec![Diagnostic { gravite: GraviteDiag::Erreur, ligne: None, colonne: None, texte: m.clone() }], false);
                noter_message(&m, Gravite::Erreur);
            }
        }
    }
}

/// Fin d'une compilation (résultat, délai dépassé).
unsafe fn traiter_issue(but: But, issue: Issue) {
    panneau::synchroniser(false, None);
    let erreur_texte = |issue: &Issue, lignes: u32| -> Vec<Diagnostic> {
        match issue {
            Issue::Echec { hresult, messages } => {
                let mut d = diagnostics::diagnostics_compilateur(messages, lignes);
                if d.is_empty() {
                    d.push(Diagnostic { gravite: GraviteDiag::Erreur, ligne: None, colonne: None, texte: format!("compilation refusée (HRESULT {hresult:#010x})") });
                }
                d
            }
            Issue::TropGros(n) => vec![Diagnostic {
                gravite: GraviteDiag::Erreur,
                ligne: None,
                colonne: None,
                texte: format!("shader compilé trop gros ({n} octets, maximum {} octets)", hlsl::BYTECODE_MAX),
            }],
            Issue::TropLongue(ms) => vec![Diagnostic {
                gravite: GraviteDiag::Erreur,
                ligne: None,
                colonne: None,
                texte: format!(
                    "compilation trop longue ({ms} ms, maximum {} ms) : abandonnée ; RustPiz refuserait aussi l'import",
                    hlsl::COMPILATION_MAX_MS
                ),
            }],
            Issue::Interrompue => vec![Diagnostic { gravite: GraviteDiag::Erreur, ligne: None, colonne: None, texte: "le fil de compilation s'est arrêté sans résultat".into() }],
            Issue::Reussie { .. } => Vec::new(),
        }
    };
    match but {
        But::Verifier { lignes } => {
            if let Issue::Reussie { octets, avertissements, ms } = &issue {
                let mut d = vec![Diagnostic::info(format!("Compilation de contrôle réussie en {ms} ms ({octets} octets de code) : RustPiz l'acceptera."))];
                d.extend(diagnostics::diagnostics_compilateur(avertissements, lignes));
                panneau::definir_diagnostics(d, false);
                noter_message("Shader vérifié : il compile.", Gravite::Info);
            } else {
                panneau::definir_diagnostics(erreur_texte(&issue, lignes), false);
                noter_message("Le shader ne compile pas (voir les diagnostics de l'onglet Shader).", Gravite::Erreur);
            }
        }
        But::Installer { octets, id, nom } => {
            if let Issue::Reussie { .. } = issue {
                installer_octets(&octets, &id, &nom);
            } else {
                let lignes = avec(|a| a.doc.shader().map(diagnostics::nombre_lignes).unwrap_or(1)).unwrap_or(1);
                let d = erreur_texte(&issue, lignes);
                let premier = d.first().map(Diagnostic::libelle).unwrap_or_default();
                panneau::definir_diagnostics(d, false);
                boite(
                    fenetre(),
                    &format!("Installation refusée : le shader ne passe pas la compilation de contrôle de RustPiz.\n\n{premier}\n\nDétails : onglet Shader."),
                    MB_OK | MB_ICONWARNING,
                );
            }
        }
    }
    panneau::synchroniser(false, None);
}

// ---------------------------------------------------------------------------
// Commandes
// ---------------------------------------------------------------------------

unsafe fn changer_onglet(o: Onglet) {
    avec(|a| a.onglet = o);
    disposer_fenetre();
    panneau::disposer();
    for id in [ID_ONGLET_META, ID_ONGLET_SHADER] {
        let _ = InvalidateRect(Some(ctrl(id)), None, false);
    }
}

/// Champs « Temps » / « Valeur » : Entrée ou « Appliquer ».
unsafe fn appliquer_temps_valeur() {
    let (t, v) = (texte_fenetre(ctrl(ID_CHAMP_TEMPS)), texte_fenetre(ctrl(ID_CHAMP_VALEUR)));
    avec(|a| {
        let Some(sel) = a.selection else {
            a.noter("Choisissez d'abord une image clé dans la timeline.", Gravite::Info);
            return;
        };
        let Some(image) = a.doc.image(sel) else { return };
        let t = match saisie::parser_temps_ou_valeur(&t, "Temps") {
            Ok(x) => x,
            Err(m) => return a.noter(m, Gravite::Erreur),
        };
        let v = match saisie::parser_temps_ou_valeur(&v, "Valeur") {
            Ok(x) => x,
            Err(m) => return a.noter(m, Gravite::Erreur),
        };
        if (t - image.t_ms).abs() > 1e-9 {
            if let Err(r) = a.doc.definir_temps(sel, t) {
                return a.noter(r.message, Gravite::Erreur);
            }
        }
        if (v - image.v).abs() > 1e-12 {
            if let Err(r) = a.doc.definir_valeur(sel, v) {
                return a.noter(r.message, Gravite::Erreur);
            }
        }
        a.noter("Image clé modifiée.", Gravite::Info);
    });
    document_change(None);
    maj_transport(true);
}

unsafe fn menu_vitesse() {
    let Ok(menu) = CreatePopupMenu() else { return };
    let vitesse = avec(|a| a.lecture.vitesse()).unwrap_or(1.0);
    for (k, v) in VITESSES.iter().enumerate() {
        let c = Commande::Vitesse(k);
        let t = large(&c.libelle());
        let coche = if (v - vitesse).abs() < 1e-9 { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | coche, c.id() as usize, PCWSTR(t.as_ptr()));
    }
    let mut r = RECT::default();
    let _ = GetWindowRect(ctrl(ID_VITESSE), &mut r);
    let choix = TrackPopupMenu(menu, TPM_RETURNCMD, r.left, r.bottom, None, fenetre(), None).0;
    let _ = DestroyMenu(menu);
    if let Some(c) = u16::try_from(choix).ok().and_then(Commande::depuis_id) {
        executer(c);
    }
}

fn a_propos() {
    let texte = format!(
        "RustPiz Studio {}\n\nÉditeur des effets d'ouverture et de fermeture de RustPiz (fichiers .rpfx, format 1).\n\n\
         Licence : GPL-3.0-only.\n© 2026 Amethystedev.\n\n\
         L'aperçu est APPROXIMATIF : une fenêtre factice animée par les pistes (décalage, échelle, rotation, \
         opacité, flou approché). Le rendu réel de RustPiz (DirectComposition, shader HLSL) peut différer ; \
         le shader n'est jamais exécuté par Studio (il est seulement vérifié et compilé).\n\n\
         Studio n'écrit que les fichiers que vous enregistrez ou installez ; il ne tient aucun journal.",
        rustpiz_studio::VERSION
    );
    boite(fenetre(), &texte, MB_OK | MB_ICONINFORMATION);
}

/// Exécute une commande (menu, accélérateur, bouton, menu contextuel).
pub(crate) fn executer(c: Commande) {
    unsafe {
        match c {
            Commande::Nouveau(k) => nouveau(k),
            Commande::Ouvrir => ouvrir(),
            Commande::Enregistrer => {
                enregistrer(false);
            }
            Commande::EnregistrerSous => {
                enregistrer(true);
            }
            Commande::Installer => installer_dans_rustpiz(),
            Commande::Quitter => {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(fenetre()), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            Commande::Annuler | Commande::Retablir => {
                let fait = avec(|a| {
                    let libelle = if c == Commande::Annuler { a.doc.libelle_annuler() } else { a.doc.libelle_retablir() }.map(str::to_string);
                    let ok = if c == Commande::Annuler { a.doc.annuler() } else { a.doc.retablir() };
                    match (ok, libelle) {
                        (true, Some(l)) => a.noter(format!("{} : {l}", if c == Commande::Annuler { "Annulé" } else { "Rétabli" }), Gravite::Info),
                        _ => a.noter(if c == Commande::Annuler { "Rien à annuler." } else { "Rien à rétablir." }, Gravite::Info),
                    }
                    ok
                })
                .unwrap_or(false);
                if fait {
                    tout_rafraichir();
                } else {
                    invalider_etat();
                }
            }
            Commande::SupprimerImage => {
                avec(|a| match a.selection {
                    Some(s) => match a.doc.supprimer_image(s) {
                        Ok(()) => {
                            a.selection = None;
                            a.noter("Image clé supprimée.", Gravite::Info);
                        }
                        Err(r) => a.noter(r.message, Gravite::Erreur),
                    },
                    None => a.noter("Choisissez d'abord une image clé.", Gravite::Info),
                });
                document_change(None);
                selection_change();
            }
            Commande::AjouterImageTete => {
                avec(|a| match a.piste_choisie {
                    Some(cible) => {
                        let t = a.lecture.temps_chronologie_ms();
                        chrono::ajouter_image(a, cible, t);
                    }
                    None => a.noter("Choisissez d'abord une piste.", Gravite::Info),
                });
                document_change(None);
                selection_change();
            }
            Commande::AjouterPiste(k) => {
                let Some(cible) = Cible::TOUTES.get(k).copied() else { return };
                avec(|a| match a.doc.ajouter_piste(cible) {
                    Ok(()) => {
                        a.piste_choisie = Some(cible);
                        a.selection = None;
                        a.noter(format!("Piste {} ajoutée (neutre : modifiez ses images clés).", nom_piste(cible)), Gravite::Info);
                    }
                    Err(r) => a.noter(r.message, Gravite::Erreur),
                });
                document_change(None);
                selection_change();
            }
            Commande::SupprimerPiste => {
                avec(|a| match a.piste_choisie {
                    Some(cible) => match a.doc.supprimer_piste(cible) {
                        Ok(()) => {
                            a.selection = None;
                            a.piste_choisie = None;
                            a.noter(format!("Piste {} supprimée (Ctrl+Z pour annuler).", nom_piste(cible)), Gravite::Info);
                        }
                        Err(r) => a.noter(r.message, Gravite::Erreur),
                    },
                    None => a.noter("Choisissez d'abord une piste.", Gravite::Info),
                });
                document_change(None);
                selection_change();
            }
            Commande::Interpolation(k) => {
                let Some(i) = Interp::TOUTES.get(k).copied() else { return };
                avec(|a| match a.selection {
                    Some(s) => match a.doc.definir_interp(s, i) {
                        Ok(()) => a.noter(format!("Interpolation : {}.", nom_interp(i)), Gravite::Info),
                        Err(r) => a.noter(r.message, Gravite::Erreur),
                    },
                    None => a.noter("Choisissez d'abord une image clé.", Gravite::Info),
                });
                document_change(None);
            }
            Commande::AjouterShader => {
                let ok = avec(|a| match a.doc.activer_shader() {
                    Ok(()) => {
                        a.noter("Shader ajouté (gabarit) : modifiez-le dans l'onglet Shader, puis « Vérifier ».", Gravite::Info);
                        true
                    }
                    Err(r) => {
                        a.noter(r.message, Gravite::Erreur);
                        false
                    }
                })
                .unwrap_or(false);
                document_change(None);
                if ok {
                    changer_onglet(Onglet::Shader);
                    panneau::definir_diagnostics(Vec::new(), false);
                    panneau::focus_code();
                }
            }
            Commande::RetirerShader => {
                avec(|a| match a.doc.desactiver_shader() {
                    Ok(()) => a.noter("Shader retiré (texte conservé : « Ajouter un shader » le rétablit ; Ctrl+Z annule).", Gravite::Info),
                    Err(r) => a.noter(r.message, Gravite::Erreur),
                });
                panneau::definir_diagnostics(Vec::new(), false);
                document_change(None);
            }
            Commande::LectureBasculer => basculer_lecture(),
            Commande::Boucle => {
                avec(|a| a.lecture.boucle = !a.lecture.boucle);
                maj_transport(false);
            }
            Commande::SensFermeture | Commande::SensOuverture => {
                let s = if c == Commande::SensFermeture { Sens::Fermeture } else { Sens::Ouverture };
                avec(|a| a.lecture.definir_sens(s));
                temps_change();
            }
            Commande::Vitesse(k) => {
                if let Some(v) = VITESSES.get(k).copied() {
                    avec(|a| a.lecture.definir_vitesse(v));
                    maj_transport(false);
                }
            }
            Commande::ToutVoir | Commande::ZoomPlus | Commande::ZoomMoins => {
                avec(|a| {
                    let centre = (a.vue.disp.temps_x0 + a.vue.disp.temps_x1) as f64 / 2.0;
                    match c {
                        Commande::ToutVoir => a.vue.temps.tout_voir(),
                        Commande::ZoomPlus => a.vue.temps.zoomer(1.5, centre),
                        _ => a.vue.temps.zoomer(1.0 / 1.5, centre),
                    }
                });
                chrono::maj_barres();
                chrono::invalider();
            }
            Commande::APropos => a_propos(),
        }
    }
}

/// Boutons dessinés (Entrée les actionne : le gestionnaire de dialogue ne
/// les traite pas comme des boutons poussoirs).
const IDS_BOUTONS: [i32; 9] =
    [ID_LECTURE, ID_BOUCLE, ID_SENS, ID_VITESSE, ID_APPLIQUER, ID_ONGLET_META, ID_ONGLET_SHADER, panneau::ID_B_SHADER, panneau::ID_B_VERIFIER];

/// Commande `IDOK` (Entrée) de la boucle de dialogue.
unsafe fn entree() {
    let focus = GetFocus();
    if focus.0.is_null() {
        return;
    }
    if focus == ctrl(ID_CHAMP_TEMPS) || focus == ctrl(ID_CHAMP_VALEUR) {
        appliquer_temps_valeur();
    } else if IDS_BOUTONS.contains(&windows::Win32::UI::WindowsAndMessaging::GetDlgCtrlID(focus)) {
        let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(focus, windows::Win32::UI::WindowsAndMessaging::BM_CLICK, None, None);
    } else {
        panneau::valider_focus();
    }
}

/// Commande `IDCANCEL` (Échap) : champs de l'image clé rétablis.
unsafe fn echap() {
    let focus = GetFocus();
    if focus == ctrl(ID_CHAMP_TEMPS) || focus == ctrl(ID_CHAMP_VALEUR) {
        maj_transport(true);
    }
}

// ---------------------------------------------------------------------------
// Procédure
// ---------------------------------------------------------------------------

unsafe fn couleurs(hdc: HDC, ctrl_hwnd: HWND, champ: bool) -> LRESULT {
    let p = gdi::palette();
    let _ = SetBkMode(hdc, TRANSPARENT);
    if champ {
        let actif = windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(ctrl_hwnd).as_bool();
        let _ = SetTextColor(hdc, gdi::cref(if actif { p.texte } else { p.texte_desactive }));
        let _ = SetBkColor(hdc, gdi::cref(p.fond_champ));
        return LRESULT(gdi::pinceau(Fond::Champ).0 as isize);
    }
    let _ = SetTextColor(hdc, gdi::cref(p.texte));
    let _ = SetBkColor(hdc, gdi::cref(p.fond_barre));
    LRESULT(gdi::pinceau(Fond::Barre).0 as isize)
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_CREATE => {
            creer_enfants(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            peindre(hwnd);
            LRESULT(0)
        }
        WM_SIZE => {
            disposer_fenetre();
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mmi = lparam.0 as *mut MINMAXINFO;
            if !mmi.is_null() {
                let d = GetDpiForWindow(hwnd).max(96);
                let (lmin, hmin) = taille_min(facteur_dpi(d));
                let (l, ht) = taille_fenetre((lmin, hmin), d);
                (*mmi).ptMinTrackSize = POINT { x: l, y: ht };
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let nouveau = (wparam.0 & 0xFFFF) as u32;
            let propose = (lparam.0 as *const RECT).as_ref().copied();
            changer_dpi(hwnd, nouveau, propose);
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            let zone = (lparam.0 as *const u16).as_ref().map(|_| PCWSTR(lparam.0 as *const u16).to_string().unwrap_or_default()).unwrap_or_default();
            if est_changement_theme(&zone) {
                appliquer_theme();
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_DRAWITEM => {
            let d = lparam.0 as *const DRAWITEMSTRUCT;
            if let Some(d) = d.as_ref() {
                let id = d.CtlID as i32;
                let (lecture, boucle, onglet) = avec(|a| (a.lecture.en_lecture(), a.lecture.boucle, a.onglet)).unwrap_or((false, false, Onglet::Metadonnees));
                let genre = match id {
                    ID_ONGLET_META => boutons::Genre::Onglet { choisi: onglet == Onglet::Metadonnees },
                    ID_ONGLET_SHADER => boutons::Genre::Onglet { choisi: onglet == Onglet::Shader },
                    ID_LECTURE => boutons::Genre::Bouton { actif: lecture },
                    ID_BOUCLE => boutons::Genre::Bouton { actif: boucle },
                    _ => boutons::Genre::Bouton { actif: false },
                };
                boutons::dessiner(d, genre);
            }
            LRESULT(1)
        }
        WM_CTLCOLORSTATIC => {
            // Un champ désactivé (aucune image clé choisie) envoie aussi
            // WM_CTLCOLORSTATIC : il garde l'apparence d'un champ.
            let c = HWND(lparam.0 as *mut core::ffi::c_void);
            let champ = c == ctrl(ID_CHAMP_TEMPS) || c == ctrl(ID_CHAMP_VALEUR);
            couleurs(HDC(wparam.0 as *mut core::ffi::c_void), c, champ)
        }
        WM_CTLCOLOREDIT => couleurs(HDC(wparam.0 as *mut core::ffi::c_void), HWND(lparam.0 as *mut core::ffi::c_void), true),
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if lparam.0 == 0 && id == IDOK.0 {
                entree();
            } else if lparam.0 == 0 && id == IDCANCEL.0 {
                echap();
            } else if lparam.0 == 0 {
                if let Some(c) = u16::try_from(id).ok().and_then(Commande::depuis_id) {
                    executer(c);
                }
            } else if code == 0 {
                match id {
                    ID_LECTURE => basculer_lecture(),
                    ID_BOUCLE => executer(Commande::Boucle),
                    ID_SENS => {
                        let ouverture = avec(|a| a.lecture.sens == Sens::Ouverture).unwrap_or(false);
                        executer(if ouverture { Commande::SensFermeture } else { Commande::SensOuverture });
                    }
                    ID_VITESSE => menu_vitesse(),
                    ID_APPLIQUER => appliquer_temps_valeur(),
                    ID_ONGLET_META => changer_onglet(Onglet::Metadonnees),
                    ID_ONGLET_SHADER => changer_onglet(Onglet::Shader),
                    _ => {}
                }
            } else if (id == ID_CHAMP_TEMPS || id == ID_CHAMP_VALEUR)
                && (code == windows::Win32::UI::WindowsAndMessaging::EN_SETFOCUS || code == windows::Win32::UI::WindowsAndMessaging::EN_KILLFOCUS)
            {
                if let Some(d) = DISP.with(|x| x.get()) {
                    let _ = InvalidateRect(Some(hwnd), Some(&gdi::rect_win(d.transport)), false);
                }
            }
            LRESULT(0)
        }
        WM_INITMENUPOPUP => {
            maj_menus();
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                MINUTEUR_LECTURE => tic_lecture(),
                MINUTEUR_PANNEAU => {
                    let _ = KillTimer(Some(hwnd), MINUTEUR_PANNEAU);
                    panneau::synchroniser(false, None);
                }
                MINUTEUR_COMPILATION => {
                    if let Some((but, issue)) = shader::delai_expire(hwnd) {
                        traiter_issue(but, issue);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_COMPILATION => {
            if let Some((but, issue)) = shader::recevoir(hwnd, wparam.0 as u64) {
                traiter_issue(but, issue);
            }
            LRESULT(0)
        }
        WM_DROPFILES => {
            deposer(HDROP(wparam.0 as *mut core::ffi::c_void));
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if wparam.0 & 0xFFFF == 0 {
                FOCUS_SAUVE.with(|f| f.set(GetFocus().0 as isize));
            } else {
                let sauve = h(FOCUS_SAUVE.with(|f| f.get()));
                let cible = if !sauve.0.is_null() && windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(sauve)).as_bool() {
                    sauve
                } else {
                    poignee(Fenetre::Chrono)
                };
                if !cible.0.is_null() {
                    let _ = SetFocus(Some(cible));
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            // Pas pendant une boîte modale de Studio (ex. « Enregistrer sous »).
            if !etat::modal_en_cours() && confirmer_abandon() {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_QUERYENDSESSION => {
            // Fermeture de session : on propose d'enregistrer ; « Annuler »
            // demande à Windows de ne pas fermer la session.
            LRESULT(isize::from(confirmer_abandon()))
        }
        WM_ENDSESSION => LRESULT(0),
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), MINUTEUR_LECTURE);
            let _ = KillTimer(Some(hwnd), MINUTEUR_COMPILATION);
            let _ = KillTimer(Some(hwnd), MINUTEUR_PANNEAU);
            DragAcceptFiles(hwnd, false);
            TAMPON.with(|t| {
                if let Ok(mut t) = t.try_borrow_mut() {
                    *t = None;
                }
            });
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
