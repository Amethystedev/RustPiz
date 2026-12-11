//! Icône de la zone de notification (system tray) et menu contextuel.
//!
//! Menu (v0.5.0) : « Paramètres », « Recharger la configuration »,
//! « Quitter » ; double-clic sur l'icône = interrupteur général de la
//! transparence. Tous les réglages sont dans la fenêtre de paramètres
//! (`parametres.rs`), qui s'appuie ici sur `recharger_configuration`,
//! `programmer_effet_dwm` et la suspension des raccourcis globaux.
//!
//! L'application n'a pas de fenêtre visible : on crée une fenêtre de
//! message cachée qui reçoit :
//! - les clics sur l'icône du tray (`Shell_NotifyIconW` + message de rappel) ;
//! - les raccourcis globaux (`WM_HOTKEY`) ;
//! - les minuteurs (`WM_TIMER` : scan des profils, actions différées) ;
//! - les fenêtres affichées (`reactivite::WM_FENETRE_AFFICHEE`) ;
//! - la recréation de la barre des tâches (message « TaskbarCreated »,
//!   diffusé aux fenêtres de premier niveau, ce qu'est la fenêtre cachée) :
//!   l'icône est alors rajoutée ;
//! - la fermeture de session (`WM_QUERYENDSESSION` / `WM_ENDSESSION`).

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO,
    NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, ChangeWindowMessageFilterEx, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, GetCursorPos, KillTimer, LoadIconW,
    LookupIconIdFromDirectoryEx, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, MSGFLT_ALLOW, SetForegroundWindow, SetTimer, TrackPopupMenu, CW_USEDEFAULT, HICON, HMENU,
    IDI_APPLICATION, LR_DEFAULTCOLOR, MB_ICONERROR, MB_OK, MF_SEPARATOR, MF_STRING,
    SM_CXSMICON, SM_CYSMICON, TPM_BOTTOMALIGN, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY,
    WM_ENDSESSION, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_NULL, WM_QUERYENDSESSION, WM_RBUTTONUP,
    WM_TIMER, WNDCLASSW,
};

use crate::animations;
use crate::config;
use crate::dwm::EffetDwm;
use crate::hotkey;
use crate::installation;
use crate::logging;
use crate::maj;
use crate::parametres;
use crate::profils;
use crate::reactivite;
use crate::reessai_icone::{self, Origine, Serie, Suite};
use crate::traduction::{t, tv};
use crate::window;

/// Message privé envoyé par l'icône du tray à notre fenêtre cachée.
const RAPPEL_TRAY: u32 = WM_APP + 1;
/// Relance préparée par l'installation dans C:\scripts (v0.7.1), postée
/// par « Valider » (pour être exécutée hors de la fenêtre de paramètres) ou
/// par la vérification au lancement (boîte affichée depuis la boucle de
/// messages) (`WM_APP + 2` : `reactivite::WM_FENETRE_AFFICHEE`).
pub const WM_RELANCE_INSTALLATION: u32 = WM_APP + 3;
/// Échec de la vérification au lancement (v0.7.2), à afficher depuis la
/// boucle de messages.
pub const WM_ECHEC_LANCEMENT: u32 = WM_APP + 4;
// `WM_APP + 5` et `+ 6` : mise à jour (`maj::WM_MAJ_VERIFIEE`,
// `maj::WM_MAJ_TELECHARGEE`) ; minuteurs 4 et 5 : `maj::IDT_PROPOSITION`,
// `maj::IDT_GARDE_FOU` ; minuteur 6 : `installation::maj::IDT_POIGNEE_MAIN`.
/// Identifiant de notre icône de notification.
const ID_ICONE: u32 = 1;

// Minuteurs.
/// Minuteur du scan périodique des profils (secours du chemin
/// événementiel de `reactivite.rs`, toutes les [`PERIODE_SCAN_MS`] ms).
const IDT_SCAN: usize = 1;
/// Période du scan de secours des profils (ms). Le scan reste léger :
/// `EnumWindows` + test d'appartenance à l'ensemble `traitees` ; seules les
/// fenêtres nouvelles sont examinées, et rien n'est journalisé si aucune
/// règle n'est appliquée.
const PERIODE_SCAN_MS: u32 = 500;
/// Période du scan quand « Animer l'ouverture » est cochée (le chemin
/// événementiel est alors suspendu : le scan est le seul mécanisme).
const PERIODE_SCAN_OUVERTURE_MS: u32 = 2000;

/// Période du scan selon l'état de « Animer l'ouverture ».
fn periode_scan() -> u32 {
    if animations::ouverture_active() {
        PERIODE_SCAN_OUVERTURE_MS
    } else {
        PERIODE_SCAN_MS
    }
}
/// Minuteur unique des actions différées (3 secondes), le temps de
/// placer le curseur sur la fenêtre visée après « Valider » (effet DWM).
const IDT_DIFFERE: usize = 2;
const DELAI_DIFFERE_MS: u32 = 3000;
/// Minuteur des réessais d'ajout de l'icône (actif seulement pendant une
/// série, voir `reessai_icone.rs`).
const IDT_ICONE: usize = 3;

// Identifiants des commandes du menu contextuel (v0.5.0 : trois entrées,
// tous les réglages sont dans la fenêtre de paramètres).
const CMD_PARAMETRES: usize = 1003;
const CMD_RECHARGER: usize = 1004;
const CMD_QUITTER: usize = 1005;

/// Icône embarquée dans l'exécutable (format ICO standard, 16+32 px).
const ICONE_OCTETS: &[u8] = include_bytes!("../assets/icon.ico");

/// Action à exécuter après le délai de 3 secondes.
enum ActionDifferee {
    /// Appliquer un effet DWM à la fenêtre sous le curseur (choisi dans la
    /// fenêtre de paramètres).
    Effet(EffetDwm),
}

/// Handle de la fenêtre de message, accessible depuis d'autres fils (par
/// exemple le fil dédié de l'intégration de la barre des tâches) pour
/// afficher une notification. `Shell_NotifyIconW(NIM_MODIFY)` peut être
/// appelé depuis un autre fil que celui de la boucle de messages.
static FENETRE_GLOBALE: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    /// Handle de la fenêtre de message (pour y revenir depuis les modules).
    static FENETRE_MSG: Cell<isize> = const { Cell::new(0) };
    /// Action différée en attente.
    static ACTION_DIFFEREE: RefCell<Option<ActionDifferee>> = const { RefCell::new(None) };
    /// Vrai si les raccourcis globaux ont été libérés pendant la capture
    /// d'un raccourci dans la fenêtre de paramètres (à réenregistrer).
    static RACCOURCIS_SUSPENDUS: Cell<bool> = const { Cell::new(false) };
    /// Identifiant du message « TaskbarCreated » (0 : non enregistré).
    static MSG_BARRE_RECREEE: Cell<u32> = const { Cell::new(0) };
    /// Icône chargée (une seule fois, réutilisée à chaque ajout).
    static ICONE: Cell<Option<HICON>> = const { Cell::new(None) };
    /// Vrai si l'icône est connue comme présente dans la zone de notification.
    static ICONE_PRESENTE: Cell<bool> = const { Cell::new(false) };
    /// Arrêt commencé (icône retirée) : elle ne doit plus être rajoutée.
    static ARRET_ICONE: Cell<bool> = const { Cell::new(false) };
    /// Série de réessais d'ajout en cours.
    static SERIE_ICONE: Cell<Option<Serie>> = const { Cell::new(None) };
    /// Notification de démarrage en attente de l'icône.
    static NOTIFICATION_EN_ATTENTE: RefCell<Option<String>> = const { RefCell::new(None) };
    /// Boîte d'erreur « icône absente » affichée (la proposition de mise à
    /// jour attend sa fermeture).
    static BOITE_ICONE: Cell<bool> = const { Cell::new(false) };
}

/// Vrai pendant l'affichage de la boîte d'erreur « icône absente ».
pub fn boite_icone_affichee() -> bool {
    BOITE_ICONE.with(|c| c.get())
}

/// Convertit une chaîne Rust en chaîne large terminée par NUL (Win32).
fn large(texte: &str) -> Vec<u16> {
    texte.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Charge l'icône de l'application.
///
/// Priorité 1 : la ressource PE embarquée (ID 1) via `LoadIconW`, le
/// chemin standard de Windows — robuste et utilisé aussi pour l'icône
/// du fichier .exe.
/// Priorité 2 : les octets du `.ico` embarqués via
/// `CreateIconFromResourceEx` (secours si la ressource est absente).
unsafe fn charger_icone() -> Option<HICON> {
    // MAKEINTRESOURCEW(1) : l'identifiant déclaré dans assets/ressources.rc.
    if let Ok(module) = GetModuleHandleW(None) {
        let ressource = PCWSTR(1usize as *const u16);
        if let Ok(icone) = LoadIconW(Some(HINSTANCE::from(module)), ressource) {
            if !icone.0.is_null() {
                logging::info("Icône chargée depuis la ressource PE (LoadIconW).");
                return Some(icone);
            }
        }
    }
    logging::avertir("Ressource d'icône introuvable, tentative depuis les octets embarqués.");
    charger_icone_depuis_octets()
}

/// Secours : charge l'icône depuis les octets du `.ico` embarqués.
///
/// `LookupIconIdFromDirectoryEx` choisit la meilleure image du fichier
/// `.ico`, puis `CreateIconFromResourceEx` la convertit en HICON.
unsafe fn charger_icone_depuis_octets() -> Option<HICON> {
    let cx = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(SM_CXSMICON);
    let cy = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(SM_CYSMICON);
    if ICONE_OCTETS.len() < 6 {
        return None;
    }
    let index = LookupIconIdFromDirectoryEx(ICONE_OCTETS.as_ptr(), true, cx, cy, LR_DEFAULTCOLOR);
    let index = if index < 0 { 0 } else { index as usize };
    // ICONDIRENTRY choisie : base = 6 (ICONDIR) + index * 16.
    let base = 6 + index * 16;
    if base + 16 > ICONE_OCTETS.len() {
        return None;
    }
    let taille = u32::from_le_bytes(ICONE_OCTETS[base + 8..base + 12].try_into().ok()?) as usize;
    let decalage = u32::from_le_bytes(ICONE_OCTETS[base + 12..base + 16].try_into().ok()?) as usize;
    if decalage + taille > ICONE_OCTETS.len() {
        return None;
    }
    let donnees = &ICONE_OCTETS[decalage..decalage + taille];
    CreateIconFromResourceEx(donnees, true, 0x0003_0000, cx, cy, LR_DEFAULTCOLOR)
        .ok()
        .filter(|h| !h.0.is_null())
}

/// Crée la fenêtre de message cachée qui pilote toute l'application.
pub unsafe fn creer_fenetre_message() -> windows::core::Result<HWND> {
    let module = GetModuleHandleW(None)?;
    let instance = HINSTANCE::from(module);

    let classe = WNDCLASSW {
        lpfnWndProc: Some(procedure_fenetre),
        hInstance: instance,
        lpszClassName: w!("TransparentWindowsFenetreMessage"),
        ..Default::default()
    };
    if RegisterClassW(&classe) == 0 {
        logging::avertir("RegisterClassW : classe peut-être déjà enregistrée.");
    }

    // Enregistré avant la création de la fenêtre.
    let barre_recreee = RegisterWindowMessageW(w!("TaskbarCreated"));
    if barre_recreee == 0 {
        logging::avertir(
            "RegisterWindowMessageW(TaskbarCreated) a échoué : l'icône ne sera pas rajoutée \
             après un redémarrage de l'Explorateur.",
        );
    }
    MSG_BARRE_RECREEE.with(|c| c.set(barre_recreee));

    let hwnd = CreateWindowExW(
        Default::default(),
        w!("TransparentWindowsFenetreMessage"),
        w!("RustPiz"),
        Default::default(), // aucun style : fenêtre jamais affichée
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        None,
        None,
        Some(instance),
        None,
    )?;
    FENETRE_MSG.with(|c| c.set(hwnd.0 as isize));
    FENETRE_GLOBALE.store(hwnd.0 as isize, Ordering::Relaxed);
    // RustPiz lancé « en tant qu'administrateur » : sans cette autorisation,
    // UIPI bloquerait le message de l'Explorateur (non élevé). Sans effet
    // sinon.
    if barre_recreee != 0 {
        if let Err(e) = ChangeWindowMessageFilterEx(hwnd, barre_recreee, MSGFLT_ALLOW, None) {
            logging::avertir(&format!("ChangeWindowMessageFilterEx(TaskbarCreated) a échoué : {e}."));
        }
    }
    Ok(hwnd)
}

/// Remplit une structure NOTIFYICONDATAW avec les champs communs.
unsafe fn donnees_icone(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut donnees: NOTIFYICONDATAW = std::mem::zeroed();
    donnees.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    donnees.hWnd = hwnd;
    donnees.uID = ID_ICONE;
    donnees
}

/// Un essai d'ajout de l'icône (faux : icône absente). Une icône déjà
/// présente (« TaskbarCreated » aussi diffusé au changement de DPI, ou
/// NIM_ADD en dépassement de délai mais finalement pris en compte) est mise
/// à jour par NIM_MODIFY, sans doublon. Ne fait rien pendant l'arrêt.
unsafe fn tenter_ajout_icone(hwnd: HWND) -> bool {
    if ARRET_ICONE.with(|c| c.get()) {
        return false;
    }
    let mut donnees = donnees_icone(hwnd);
    donnees.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    donnees.uCallbackMessage = RAPPEL_TRAY;

    // Icône personnalisée, avec repli sur l'icône système si elle est
    // illisible : l'icône du tray ne doit JAMAIS être invisible.
    donnees.hIcon = ICONE.with(|c| c.get()).unwrap_or_else(|| {
        let icone = charger_icone().unwrap_or_else(|| {
            logging::avertir("Icône embarquée illisible, icône système utilisée.");
            LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
        });
        if !icone.0.is_null() {
            ICONE.with(|c| c.set(Some(icone)));
        }
        icone
    });

    let info = large("RustPiz");
    let fin = info.len().min(donnees.szTip.len() - 1);
    donnees.szTip[..fin].copy_from_slice(&info[..fin]);

    if !Shell_NotifyIconW(NIM_ADD, &donnees).as_bool()
        && !Shell_NotifyIconW(NIM_MODIFY, &donnees).as_bool()
    {
        return false;
    }

    // Comportement moderne (Windows Vista+) : rappels avec coordonnées,
    // info-bulles enrichies.
    donnees.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    if !Shell_NotifyIconW(NIM_SETVERSION, &donnees).as_bool() {
        logging::avertir("Shell_NotifyIconW(NIM_SETVERSION) a échoué (non bloquant).");
    }
    // `Shell_NotifyIconW` peut laisser traiter des messages envoyés : un
    // arrêt survenu entre-temps ne doit pas laisser d'icône.
    if ARRET_ICONE.with(|c| c.get()) {
        let _ = Shell_NotifyIconW(NIM_DELETE, &donnees);
        return false;
    }
    true
}

/// Icône ajoutée : fin de la série de réessais et émission de la
/// notification de démarrage en attente.
unsafe fn icone_ajoutee(hwnd: HWND) {
    ICONE_PRESENTE.with(|c| c.set(true));
    if SERIE_ICONE.with(|c| c.take()).is_some() {
        let _ = KillTimer(Some(hwnd), IDT_ICONE);
    }
    logging::info("Icône ajoutée à la zone de notification.");
    if let Some(texte) = NOTIFICATION_EN_ATTENTE.with(|n| n.borrow_mut().take()) {
        afficher_notification(hwnd, "RustPiz", &texte);
    }
}

/// Ouvre (ou relance) une série de réessais, sans bloquer.
unsafe fn ouvrir_serie_icone(hwnd: HWND, origine: Origine) {
    let serie = reessai_icone::ouvrir(SERIE_ICONE.with(|c| c.get()), origine);
    SERIE_ICONE.with(|c| c.set(Some(serie)));
    if SetTimer(Some(hwnd), IDT_ICONE, reessai_icone::PERIODE_MS, None) == 0 {
        logging::avertir("SetTimer (réessais de l'icône) a échoué : aucun réessai.");
        abandonner_icone(hwnd, serie.origine == Origine::Demarrage);
    }
}

/// Abandon de la série : la notification de démarrage est perdue (elle
/// serait périmée si l'icône revenait bien plus tard) ; `boite` : erreur
/// affichée (démarrage seulement).
unsafe fn abandonner_icone(hwnd: HWND, boite: bool) {
    let _ = KillTimer(Some(hwnd), IDT_ICONE);
    SERIE_ICONE.with(|c| c.set(None));
    if let Some(texte) = NOTIFICATION_EN_ATTENTE.with(|n| n.borrow_mut().take()) {
        logging::avertir(&format!("Notification de démarrage non affichée (icône absente) : {texte}"));
    }
    logging::erreur("Shell_NotifyIconW(NIM_ADD) a échoué : icône absente du tray !");
    if boite {
        BOITE_ICONE.with(|c| c.set(true));
        MessageBoxW(
            Some(hwnd),
            PCWSTR(crate::langue::large("erreur.icone").as_ptr()),
            PCWSTR(crate::langue::large("titre.erreur").as_ptr()),
            MB_OK | MB_ICONERROR,
        );
        BOITE_ICONE.with(|c| c.set(false));
    }
}

/// Ajout initial de l'icône au démarrage. Faux : absente au premier essai ;
/// des réessais sont alors programmés sans bloquer l'initialisation.
pub unsafe fn ajouter_icone(hwnd: HWND) -> bool {
    if tenter_ajout_icone(hwnd) {
        icone_ajoutee(hwnd);
        return true;
    }
    logging::avertir(&format!(
        "Ajout de l'icône impossible au premier essai : réessais toutes les {} s ({} au plus).",
        reessai_icone::PERIODE_MS / 1000,
        reessai_icone::REESSAIS_MAX
    ));
    ouvrir_serie_icone(hwnd, Origine::Demarrage);
    false
}

/// « TaskbarCreated » : l'icône est rajoutée (jamais de boîte ici).
unsafe fn rajouter_icone(hwnd: HWND) {
    if ARRET_ICONE.with(|c| c.get()) {
        return;
    }
    logging::info("Barre des tâches recréée (TaskbarCreated) : ajout de l'icône.");
    ICONE_PRESENTE.with(|c| c.set(false));
    if tenter_ajout_icone(hwnd) {
        icone_ajoutee(hwnd);
    } else if !ARRET_ICONE.with(|c| c.get()) {
        logging::avertir("Ajout de l'icône impossible : réessais programmés.");
        ouvrir_serie_icone(hwnd, Origine::BarreRecreee);
    }
}

/// Échéance du minuteur des réessais.
unsafe fn reessayer_icone(hwnd: HWND) {
    if SERIE_ICONE.with(|c| c.get()).is_none() {
        let _ = KillTimer(Some(hwnd), IDT_ICONE);
        return;
    }
    if tenter_ajout_icone(hwnd) {
        icone_ajoutee(hwnd);
        return;
    }
    // Relue après l'essai : elle a pu changer pendant celui-ci.
    let Some(serie) = SERIE_ICONE.with(|c| c.get()) else {
        return;
    };
    match reessai_icone::apres_echec(serie) {
        Suite::Continuer(suivante) => SERIE_ICONE.with(|c| c.set(Some(suivante))),
        Suite::Abandonner { boite } => abandonner_icone(hwnd, boite),
    }
}

/// Notification de démarrage : affichée tout de suite si l'icône est là,
/// sinon à son ajout par la série de réessais en cours.
pub unsafe fn notifier_demarrage(hwnd: HWND, texte: &str) {
    if ICONE_PRESENTE.with(|c| c.get()) {
        afficher_notification(hwnd, "RustPiz", texte);
    } else if SERIE_ICONE.with(|c| c.get()).is_some() {
        NOTIFICATION_EN_ATTENTE.with(|n| *n.borrow_mut() = Some(texte.to_string()));
    } else {
        logging::avertir(&format!("Notification de démarrage non affichée (icône absente) : {texte}"));
    }
}

/// Affiche une notification (bulle/toast) attachée à l'icône du tray.
pub unsafe fn afficher_notification(hwnd: HWND, titre: &str, texte: &str) {
    let mut donnees = donnees_icone(hwnd);
    donnees.uFlags = NIF_INFO;
    donnees.dwInfoFlags = NIIF_INFO;
    let titre = large(titre);
    let fin = titre.len().min(donnees.szInfoTitle.len() - 1);
    donnees.szInfoTitle[..fin].copy_from_slice(&titre[..fin]);
    let texte = large(texte);
    let fin = texte.len().min(donnees.szInfo.len() - 1);
    donnees.szInfo[..fin].copy_from_slice(&texte[..fin]);
    if !Shell_NotifyIconW(NIM_MODIFY, &donnees).as_bool() {
        logging::avertir("Affichage de la notification impossible (NIM_MODIFY).");
    }
}

/// Affiche une notification depuis un autre module (utilise la fenêtre
/// de message mémorisée ; sans effet si elle n'existe pas encore).
pub fn notifier(texte: &str) {
    let brut = FENETRE_MSG.with(|c| c.get());
    if brut != 0 {
        unsafe {
            afficher_notification(
                HWND(brut as *mut core::ffi::c_void),
                "RustPiz",
                texte,
            )
        };
    }
}

/// Affiche une notification depuis un fil autre que la boucle de messages
/// (le handle de fenêtre est lu dans un atomique partagé). Sans effet si la
/// fenêtre n'existe pas encore.
pub fn notifier_arriere_plan(texte: &str) {
    let brut = FENETRE_GLOBALE.load(Ordering::Relaxed);
    if brut != 0 {
        unsafe {
            afficher_notification(HWND(brut as *mut core::ffi::c_void), "RustPiz", texte);
        }
    }
}

/// Retire l'icône de la zone de notification.
pub unsafe fn retirer_icone(hwnd: HWND) {
    // Plus aucune notification depuis le fil de la barre après ce point.
    FENETRE_GLOBALE.store(0, Ordering::Relaxed);
    // Tous les appelants sont des chemins d'arrêt : plus aucun rajout.
    ARRET_ICONE.with(|c| c.set(true));
    ICONE_PRESENTE.with(|c| c.set(false));
    if SERIE_ICONE.with(|c| c.take()).is_some() {
        let _ = KillTimer(Some(hwnd), IDT_ICONE);
    }
    NOTIFICATION_EN_ATTENTE.with(|n| n.borrow_mut().take());
    let donnees = donnees_icone(hwnd);
    let _ = Shell_NotifyIconW(NIM_DELETE, &donnees);
    if !donnees.hIcon.0.is_null() {
        let _ = DestroyIcon(donnees.hIcon);
    }
}

/// Démarre le minuteur du scan périodique des profils.
pub unsafe fn demarrer_minuteurs(hwnd: HWND) {
    if SetTimer(Some(hwnd), IDT_SCAN, periode_scan(), None) == 0 {
        logging::avertir("SetTimer (scan des profils) a échoué.");
    }
}

/// Fenêtre de message principale (`None` si elle n'existe pas encore).
pub fn fenetre_principale() -> Option<HWND> {
    let brut = FENETRE_MSG.with(|c| c.get());
    (brut != 0).then_some(HWND(brut as *mut core::ffi::c_void))
}

/// Demande « Quitter » par message posté (exécuté par la boucle de
/// messages, hors de toute boîte modale).
pub fn demander_quitter() {
    if let Some(hwnd) = fenetre_principale() {
        if unsafe { PostMessageW(Some(hwnd), WM_COMMAND, WPARAM(CMD_QUITTER), LPARAM(0)) }.is_err() {
            logging::erreur("« Quitter » différé : PostMessageW a échoué.");
        }
    }
}

/// Arrêt de secours si la fenêtre principale ne peut pas être détruite :
/// mêmes retraits que `WM_DESTROY`, puis fin de la boucle de messages
/// (nettoyage de `main`).
pub unsafe fn quitter_secours(hwnd: HWND) {
    hotkey::liberer(hwnd);
    retirer_icone(hwnd);
    PostQuitMessage(0);
}

/// Applique l'intégration de la barre des tâches de `config.toml` (différée
/// pendant une relance après installation qui n'a finalement pas eu lieu).
pub fn appliquer_barre_differee() {
    crate::barre::appliquer(&config::charger());
}

/// Recharge la configuration et réenregistre les raccourcis
/// (utilisé par le menu et par la fenêtre de paramètres).
pub fn recharger_configuration() {
    appliquer_configuration(None);
}

/// Applique `temporaire` (test des paramètres : en mémoire seulement, rien
/// n'est écrit ni relu depuis le fichier) ou, si `None`, la configuration
/// lue dans `config.toml`.
pub fn appliquer_configuration(temporaire: Option<config::Config>) {
    appliquer_configuration_avec(temporaire, true);
}

/// Comme [`appliquer_configuration`] ; `barre` faux : l'intégration de la
/// barre des tâches n'est pas touchée (relance imminente après
/// installation : une injection lancée juste avant l'arrêt serait aussitôt
/// annulée par `barre::arreter`, puis refaite par la nouvelle instance).
pub fn appliquer_configuration_avec(temporaire: Option<config::Config>, barre: bool) {
    let brut = FENETRE_MSG.with(|c| c.get());
    if brut == 0 {
        return;
    }
    let hwnd = HWND(brut as *mut core::ffi::c_void);
    unsafe {
        // La langue ne change qu'avec la configuration lue dans le fichier :
        // un test laisse la fenêtre de paramètres dans la sienne.
        let du_fichier = temporaire.is_none();
        let nouvelle = temporaire.unwrap_or_else(config::charger);
        if du_fichier {
            crate::langue::appliquer(&nouvelle.langue);
        }
        // Pendant une capture (raccourcis suspendus), on ne réenregistre
        // rien : la reprise (avec la nouvelle configuration) se fera à la
        // fin de la capture.
        if !RACCOURCIS_SUSPENDUS.with(|c| c.get()) {
            hotkey::liberer(hwnd);
            hotkey::enregistrer(hwnd, &nouvelle.raccourcis);
        }
        animations::appliquer_config(&nouvelle);
        // Intégration de la barre des tâches (v0.6.0) : n'agit que sur
        // changement, dans son propre fil (jamais bloquant).
        if barre {
            crate::barre::appliquer(&nouvelle);
        } else {
            logging::info("Barre des tâches : application différée (relance après installation).");
        }
        window::remplacer_config(nouvelle);
        // Période du scan adaptée à « Animer l'ouverture » (SetTimer sur un
        // minuteur existant en remplace la période).
        if SetTimer(Some(hwnd), IDT_SCAN, periode_scan(), None) == 0 {
            logging::avertir("SetTimer (scan des profils) a échoué au rechargement.");
        }
    }
}

/// Libère temporairement les raccourcis globaux (début de la capture d'un
/// raccourci dans la fenêtre de paramètres) : sans cela, `RegisterHotKey`
/// intercepterait la combinaison courante avant le champ de saisie, qui ne
/// pourrait jamais la recevoir. Idempotent.
pub fn suspendre_raccourcis() {
    let brut = FENETRE_MSG.with(|c| c.get());
    if brut == 0 || RACCOURCIS_SUSPENDUS.with(|c| c.get()) {
        return;
    }
    unsafe { hotkey::liberer(HWND(brut as *mut core::ffi::c_void)) };
    RACCOURCIS_SUSPENDUS.with(|c| c.set(true));
    logging::info("Raccourcis globaux suspendus (capture dans les paramètres).");
}

/// Réenregistre les raccourcis globaux s'ils avaient été suspendus, avec
/// ceux de la configuration EN MÉMOIRE (ceux qui étaient actifs avant la
/// suspension ; fermeture des paramètres sans enregistrer). Sans effet
/// sinon (après « Valider », `recharger_configuration` l'a déjà fait).
pub fn reprendre_raccourcis() {
    let brut = FENETRE_MSG.with(|c| c.get());
    if brut == 0 || !RACCOURCIS_SUSPENDUS.with(|c| c.get()) {
        return;
    }
    RACCOURCIS_SUSPENDUS.with(|c| c.set(false));
    let hwnd = HWND(brut as *mut core::ffi::c_void);
    unsafe {
        hotkey::liberer(hwnd);
        hotkey::enregistrer(hwnd, &window::raccourcis_actifs());
    }
    logging::info("Raccourcis globaux rétablis (fermeture des paramètres).");
}

/// Programme l'application de l'effet DWM `effet` à la fenêtre qui sera
/// sous le curseur dans 3 secondes (choix validé dans les paramètres).
pub fn programmer_effet_dwm(effet: EffetDwm) {
    let brut = FENETRE_MSG.with(|c| c.get());
    if brut == 0 {
        return;
    }
    unsafe {
        programmer_action_differee(
            HWND(brut as *mut core::ffi::c_void),
            ActionDifferee::Effet(effet),
            &tv("notif.placez_curseur", &[("effet", &t(effet.cle()))]),
        );
    }
}

/// Construit le menu contextuel : trois entrées (tous les réglages sont
/// dans la fenêtre de paramètres ; double-clic sur l'icône = bascule de la
/// transparence).
unsafe fn construire_menu() -> Option<HMENU> {
    let menu = CreatePopupMenu().ok()?;
    let ajouter = |commande: usize, cle: &str| {
        let texte = large(&t(cle));
        let _ = AppendMenuW(menu, MF_STRING, commande, PCWSTR(texte.as_ptr()));
    };
    ajouter(CMD_PARAMETRES, "tray.parametres");
    ajouter(CMD_RECHARGER, "tray.recharger");
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    ajouter(CMD_QUITTER, "tray.quitter");
    Some(menu)
}

/// Affiche le menu contextuel à la position du curseur et traite le choix.
unsafe fn afficher_menu(hwnd: HWND) {
    let Some(menu) = construire_menu() else {
        return;
    };
    let mut point = POINT::default();
    let _ = GetCursorPos(&mut point);

    // Nécessaire pour que le menu se referme correctement quand on clique
    // ailleurs (comportement documenté de TrackPopupMenu).
    let _ = SetForegroundWindow(hwnd);

    let commande = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
        point.x,
        point.y,
        Some(0),
        hwnd,
        None,
    );

    // Force le traitement du menu avant destruction.
    let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(menu);

    let id = commande.0 as usize;
    if id != 0 {
        traiter_commande(hwnd, id);
    }
}

/// Programme une action différée de 3 secondes et prévient l'utilisateur.
unsafe fn programmer_action_differee(hwnd: HWND, action: ActionDifferee, message: &str) {
    ACTION_DIFFEREE.with(|a| *a.borrow_mut() = Some(action));
    let _ = KillTimer(Some(hwnd), IDT_DIFFERE);
    if SetTimer(Some(hwnd), IDT_DIFFERE, DELAI_DIFFERE_MS, None) != 0 {
        afficher_notification(hwnd, "RustPiz", message);
    }
}

/// Exécute l'action associée à une commande du menu.
///
/// Pendant une opération d'installation (v0.7.1 : boîte d'erreur, relance
/// en attente), « Quitter » est mémorisé puis exécuté à la fin de
/// l'opération ; « Paramètres » et « Recharger » sont ignorés (journalisés).
/// Pendant le téléchargement d'une mise à jour (v0.8.0), « Quitter » quitte
/// immédiatement (mise à jour abandonnée) et « Paramètres » l'explique par
/// une notification.
unsafe fn traiter_commande(hwnd: HWND, id: usize) {
    if maj::telechargement_en_cours() {
        match id {
            CMD_QUITTER => {
                maj::abandonner_pour_quitter();
                let _ = DestroyWindow(hwnd);
            }
            CMD_PARAMETRES => maj::signaler_parametres_indisponibles(),
            CMD_RECHARGER => logging::info("Commande du menu ignorée : téléchargement de la mise à jour en cours."),
            _ => {}
        }
        return;
    }
    if installation::operation_en_cours() {
        match id {
            CMD_QUITTER => installation::noter_quitter(),
            CMD_PARAMETRES | CMD_RECHARGER => logging::info(
                "Commande du menu ignorée : installation dans C:\\scripts en cours.",
            ),
            _ => {}
        }
        return;
    }
    match id {
        CMD_PARAMETRES => parametres::ouvrir(),
        CMD_RECHARGER => {
            // Effets perso relus d'abord : `effet_fenetre` peut en désigner un.
            animations::perso::recharger_registre();
            recharger_configuration();
        }
        CMD_QUITTER => {
            let _ = DestroyWindow(hwnd);
        }
        _ => {}
    }
}

/// Procédure de fenêtre Win32 : cœur de l'application.
unsafe extern "system" fn procedure_fenetre(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        // Rappel de l'icône de notification. Avec NOTIFYICON_VERSION_4,
        // le mot de poids faible de lParam contient l'événement souris.
        m if m == RAPPEL_TRAY => {
            let evenement = (lparam.0 & 0xFFFF) as u32;
            if evenement == WM_RBUTTONUP || evenement == WM_CONTEXTMENU {
                afficher_menu(hwnd);
            } else if evenement == WM_LBUTTONDBLCLK {
                window::basculer_activation();
            }
            LRESULT(0)
        }
        // Fenêtre affichée (crochet de `reactivite.rs`) : règles
        // automatiques appliquées sans attendre le scan.
        m if m == reactivite::WM_FENETRE_AFFICHEE => {
            reactivite::traiter(wparam, lparam);
            LRESULT(0)
        }
        // Explorateur redémarré (ou barre des tâches recréée).
        m if m != 0 && m == MSG_BARRE_RECREEE.with(|c| c.get()) => {
            rajouter_icone(hwnd);
            LRESULT(0)
        }
        // Relance après installation dans C:\scripts (v0.7.1).
        m if m == WM_RELANCE_INSTALLATION => {
            installation::executer_relance(hwnd);
            LRESULT(0)
        }
        // Échec de la vérification au lancement (v0.7.2).
        m if m == WM_ECHEC_LANCEMENT => {
            installation::executer_echec_lancement(hwnd);
            LRESULT(0)
        }
        // Mise à jour (v0.8.0) : version plus récente trouvée, puis
        // téléchargement terminé.
        m if m == maj::WM_MAJ_VERIFIEE => {
            maj::traiter_verification(hwnd);
            LRESULT(0)
        }
        m if m == maj::WM_MAJ_TELECHARGEE => {
            maj::traiter_telechargement(hwnd);
            LRESULT(0)
        }
        // Raccourci global enregistré avec RegisterHotKey.
        WM_HOTKEY => {
            match wparam.0 as i32 {
                hotkey::ID_BASCULE => window::basculer_fenetre_sous_curseur(),
                hotkey::ID_AUGMENTER => window::ajuster_opacite_sous_curseur(10),
                hotkey::ID_DIMINUER => window::ajuster_opacite_sous_curseur(-10),
                _ => {}
            }
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                IDT_SCAN => profils::scanner(),
                IDT_ICONE => reessayer_icone(hwnd),
                maj::IDT_PROPOSITION | maj::IDT_GARDE_FOU => maj::traiter_minuteur(hwnd, wparam.0),
                installation::maj::IDT_POIGNEE_MAIN => installation::maj::traiter_minuteur(hwnd),
                IDT_DIFFERE => {
                    let _ = KillTimer(Some(hwnd), IDT_DIFFERE);
                    let action = ACTION_DIFFEREE.with(|a| a.borrow_mut().take());
                    if let Some(ActionDifferee::Effet(effet)) = action {
                        window::appliquer_effet_sous_curseur(effet);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            traiter_commande(hwnd, (wparam.0 & 0xFFFF) as usize);
            LRESULT(0)
        }
        // Fermeture de session Windows : on restaure tout avant de partir.
        // La barre des tâches n'est arrêtée qu'à la fin de session CONFIRMÉE
        // (`WM_ENDSESSION`, wParam non nul) : la fermeture peut encore être
        // annulée ici, et l'arrêt de la barre est définitif pour le processus.
        WM_QUERYENDSESSION => {
            installation::noter_fin_session_annoncee();
            animations::arreter();
            window::restaurer_toutes();
            LRESULT(1) // TRUE : la fermeture de session peut continuer
        }
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                // Plus aucune relance après installation ne doit démarrer.
                installation::noter_fin_session();
                maj::arreter();
                animations::arreter();
                window::restaurer_toutes();
                crate::barre::arreter(crate::barre::ModeArret::FinSession);
                retirer_icone(hwnd);
            } else {
                // Fermeture de session annulée : on réactive les animations.
                installation::noter_fin_session_annulee();
                animations::reprendre();
            }
            LRESULT(0)
        }
        // Chemin de « Quitter » : raccourcis et icône retirés tant que la
        // fenêtre existe encore (un second retrait après une fin de session
        // est sans effet), puis fin de la boucle (nettoyage dans `main`).
        WM_DESTROY => {
            // Aucune relance après installation ne doit plus être lancée.
            installation::noter_destruction();
            maj::arreter();
            hotkey::liberer(hwnd);
            retirer_icone(hwnd);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
