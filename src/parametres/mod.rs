//! Fenêtre de paramètres native Win32 (aucun framework graphique), v0.7.0.
//!
//! Disposition (calculée par le module pur `disposition`, en pixels
//! physiques au DPI système) : à GAUCHE une colonne (logo, « RustPiz », menu
//! latéral à icônes ; « Options » et « À propos » regroupés en bas) ; à
//! DROITE le titre de la section, un filet, la page de la section, la ligne
//! de message, puis un PIED FIXE (sous un filet de 1 px) avec les boutons
//! Tester, Valider, Fermer, visibles quelle que soit la section.
//!
//! Sections (menu latéral, ordre conservé des anciens onglets) :
//! - « Transparence » : interrupteur général (non persisté, appliqué
//!   seulement s'il a été touché), transparence au démarrage, tableau
//!   « Activer transparence dans » (module
//!   `logiciels_ui` : ajout par clic sur la fenêtre, enregistré
//!   immédiatement), opacité par défaut (10-100 %), effet DWM à
//!   appliquer à la fenêtre sous le curseur 3 s après « Valider » (action
//!   ponctuelle, aucune clé de configuration), trois raccourcis globaux saisis
//!   par capture clavier ;
//! - « Jelly » : activation et puissance (0-100 %, pas de 1) ;
//! - « Effets Ouverture/Fermeture » : animation de l'ouverture, de la
//!   fermeture, choix de l'effet (tous les effets, shaders compris ; effet
//!   en échec marqué « (indisponible : voir journal) ») ; effets perso
//!   `.rpfx` (v0.9.0) : liste `liste_effets` (intégrés puis perso, effet
//!   perso introuvable conservé), import par la boîte « Ouvrir » ou par
//!   glisser-déposer d'un fichier sur la fenêtre (`WM_DROPFILES`) et
//!   suppression (`effets_perso`) ; rien n'est écrit dans `config.toml` avant
//!   « Valider » ;
//! - « Barre des tâches » (v0.6.0) : activation et thème (54 thèmes de
//!   `themes_barre`, triés par nom) ; « Miniatures » (v0.6.0) : activation et
//!   taille (100-300 %) ; ces deux sections sont transmises à l'intégration
//!   de la barre (`barre::appliquer`, fil dédié) par
//!   `tray::appliquer_configuration` ;
//! - « Options » (v0.7.0) : mode de couleur de CETTE fenêtre (sombre, clair,
//!   système : `AppsUseLightTheme`, suivi à chaud par `WM_SETTINGCHANGE`
//!   « ImmersiveColorSet »), couleur d'accentuation (v0.8.3 : sélecteur
//!   inline, roue + luminosité + code hexadécimal + favoris, module
//!   `selecteur`, appliquée par Tester / Valider comme le mode) et « Lancer
//!   au démarrage » (v0.7.1 : appliqué
//!   à Windows par « Valider », et non « Tester », module `installation`,
//!   puis vérifié à chaque lancement depuis la v0.7.2 ; la case affiche
//!   l'état réel du registre) ;
//! - « À propos » (v0.7.0) : logo, nom, version, licence, copyright, chemin
//!   complet de l'exécutable en cours et « Copier le chemin » (v0.7.1),
//!   liens GitHub et licence GPL-3 (URL constantes, navigateur par défaut).
//!
//! Modules : purs (testés hors Windows) `ids`, `sections`, `disposition`,
//! `mise_en_page`, `vectoriel` (rastériseur antialiasé maison), `icones`,
//! `roue` (sélecteur de couleur, v0.8.3), `liste_effets` (v0.9.0) ;
//! Win32 `dessin` (polices, ressources du thème, double tampon, owner-draw),
//! `habillage` (thème clair/sombre, accent), `controles` (sous-classes :
//! survol, curseurs, listes), `menu_lateral`, `a_propos`, `selecteur`
//! (couleur d'accentuation), `effets_perso` (import / suppression
//! d'effets perso, v0.9.0), `pages` (création des
//! contrôles), `capture` (raccourcis), `saisie` (Valider / Tester /
//! annulation).
//!
//! Les contrôles des pages sont des enfants DIRECTS de la fenêtre, affichés
//! ou masqués selon la section (un contrôle masqué n'est pas atteignable au
//! clavier). Les bascules sont des boutons `BS_OWNERDRAW` (état dans
//! `GWLP_USERDATA` : bit 0 = activé, bit 1 = touché pendant cette ouverture,
//! bit 2 = survolé). Navigation clavier : la boucle de messages de `main.rs`
//! passe les messages par `IsDialogMessageW` pour CETTE fenêtre seulement
//! ([`traiter_message_dialogue`]) : Tab / Maj+Tab (menu -> contenu ->
//! Tester, Valider, Fermer), flèches dans le menu (et entre les trois
//! boutons, entre les deux liens ; jamais vers un texte : `WS_GROUP` posé par
//! `ids::debut_de_groupe`), Entrée (= Valider, ou le bouton Tester/Fermer
//! qui a le focus ; sans effet sur une bascule, un curseur, une liste ou le
//! menu ; ouvre un lien), Échap (= Fermer, sauf pendant une capture de
//! raccourci ou liste dépliée).
//!
//! Taille : la fenêtre (cadre compris) est dimensionnée et placée dans la
//! zone de travail du moniteur de la souris (`mise_en_page::disposer`,
//! `disposition::placer`) : disposition normale, sinon compacte, sinon page
//! défilante (`vue_page`) ; le pied reste toujours visible.
//!
//! Capture d'un raccourci : les champs sont des EDIT en lecture seule
//! sous-classés (`SetWindowSubclass`). Au focus (ou au clic), le champ passe
//! en capture : les raccourcis globaux sont SUSPENDUS
//! (`tray::suspendre_raccourcis`, sinon `RegisterHotKey` intercepterait la
//! combinaison courante avant le champ), les touches sont interceptées
//! (`WM_KEYDOWN`/`WM_SYSKEYDOWN`, caractères avalés, `DLGC_WANTALLKEYS`), et
//! la combinaison est décidée par `touches::evaluer_appui` puis vérifiée par
//! `hotkey::analyser`. Echap seul annule, Tab (ou Shift+Tab) seul quitte le
//! champ, une perte de focus sans combinaison valide restaure l'ancien texte.
//! Les raccourcis globaux sont réenregistrés par « Valider » (rechargement
//! de la configuration) ou à la destruction de la fenêtre
//! (`tray::reprendre_raccourcis`, sans effet s'ils n'étaient pas suspendus).
//!
//! « Valider » écrit `config.toml` en une seule écriture atomique
//! (`config::enregistrer_parametres`), demande les réarmements de l'ancien
//! menu (`animations::rearmer`), recharge la configuration à chaud
//! (`tray::recharger_configuration`), applique l'interrupteur général et
//! programme l'effet DWM éventuel. « Lancer au démarrage » (v0.7.1) est
//! appliqué à Windows juste après l'écriture (`installation::appliquer_choix`) :
//! en cas d'échec, la case et `config.toml` reprennent l'état réel, une
//! boîte détaille l'erreur et la fenêtre reste ouverte ; si RustPiz doit
//! être relancé depuis `C:\scripts`, la fenêtre se ferme et la relance est
//! postée à la fenêtre principale. « Fermer », la croix et Echap ferment
//! sans rien enregistrer.
//!
//! « Tester » applique la saisie TEMPORAIREMENT (même validation et mêmes
//! réarmements que « Valider », configuration en mémoire via
//! `Parametres::appliquer_a` + `tray::appliquer_configuration`, mode de
//! couleur appliqué à la fenêtre, rien d'écrit, fenêtre ouverte ; le dernier
//! test prime). Si un test a eu lieu, « Fermer »/croix/Echap rechargent
//! `config.toml` (+ réarmements) et rétablissent l'interrupteur général
//! (`annuler_test`). Limite : un effet DWM programmé par un test sur une
//! fenêtre n'est pas annulé ; barre et miniatures testées sont réappliquées
//! (injection) puis retirées/rétablies à la fermeture ; si config.toml est
//! invalide, le test s'appuie sur la configuration par défaut ; « Recharger
//! la configuration » pendant un test revient au fichier sans modifier les
//! contrôles.
//!
//! Réentrance : tout l'état est dans des `Cell` de valeurs `Copy` (ou des
//! `RefCell` empruntés par `try_borrow*` et relâchés avant tout appel Win32) ;
//! les messages reçus pendant `CreateWindowExW` (`WM_MEASUREITEM`,
//! `WM_CTLCOLOR*`, `WM_DRAWITEM`) ne lisent que des `Cell`. Aucun
//! `unwrap`/`expect` hors des tests.

mod a_propos;
mod capture;
mod carte;
mod controles;
mod defilement;
mod dessin;
mod disposition;
mod drapeaux;
mod effets_perso;
mod habillage;
mod icones;
mod ids;
mod liste_effets;
mod logiciels_ui;
mod menu_lateral;
mod mise_en_page;
mod pages;
mod roue;
mod saisie;
mod sections;
mod selecteur;
mod vectoriel;
mod vue_page;

use std::cell::{Cell, RefCell};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, IntersectClipRect, InvalidateRect, MonitorFromPoint,
    RedrawWindow, ScreenToClient, SelectClipRgn, SetBkColor, SetTextColor, SetViewportOrgEx, HDC,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE,
    RDW_UPDATENOW,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcess, GetGuiResources, GR_GDIOBJECTS};
use windows::Win32::UI::Controls::{
    InitCommonControlsEx, DRAWITEMSTRUCT, ICC_BAR_CLASSES, ICC_STANDARD_CLASSES,
    INITCOMMONCONTROLSEX, MEASUREITEMSTRUCT, NMCUSTOMDRAW, NMHDR, NM_CUSTOMDRAW, ODT_BUTTON,
};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Shell::{DragAcceptFiles, HDROP};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetFocus, GetKeyState, SetFocus, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
    VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect,
    GetCursorPos, GetDlgCtrlID, GetDlgItem, GetParent, GetSystemMetrics, IsChild,
    IsDialogMessageW, IsIconic, IsWindow, IsWindowVisible, LoadCursorW, LoadIconW, RegisterClassW,
    SendMessageW, SetForegroundWindow, ShowWindow, BN_CLICKED, BN_DOUBLECLICKED, CBN_CLOSEUP,
    CBN_DROPDOWN, CBN_SELCHANGE, DC_HASDEFID, DM_GETDEFID, IDC_ARROW, MSG, SM_CXSCREEN,
    SM_CYSCREEN, SW_HIDE, SW_RESTORE, SW_SHOW, WA_INACTIVE, WINDOW_EX_STYLE, WM_ACTIVATE, WM_CLOSE,
    WM_COMMAND, WM_CREATE, WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX,
    WM_CTLCOLORSTATIC, WM_DESTROY, WM_DRAWITEM, WM_DROPFILES, WM_ERASEBKGND, WM_HSCROLL, WM_MEASUREITEM,
    EN_CHANGE, EN_KILLFOCUS, LBN_KILLFOCUS, LBN_SETFOCUS,
    WM_KEYDOWN, WM_MOUSEWHEEL, WM_NCDESTROY, WM_NOTIFY, WM_PAINT, WM_SETFOCUS, WM_SETREDRAW,
    WM_SETTINGCHANGE, WM_SYSKEYDOWN, WM_TIMER, WM_VSCROLL, WNDCLASSW, WS_CAPTION, WS_CLIPCHILDREN,
    WS_OVERLAPPED, WS_SYSMENU,
};

use capture::{capture_active, index_champ};
use dessin::{cref, ecrire, palette, pinceau, polices, px, rect_de, remplir, Dib, Fond, DPI, UNE_LIGNE};
use disposition::{placer, Densite, Disposition, Mesures, Rect};
use ids::*;
use mise_en_page::{Contexte, Element, Mesureur};
use pages::{basculer_interrupteur, construire, definir_texte, maj_etat_jelly, position_curseur};
use saisie::{annuler_test, tester, valider};
use sections::Section;
use crate::apparence::{est_changement_theme, ModeCouleur};
use crate::config;
use crate::logging;
use crate::tray;

/// Classe de la fenêtre (nom interne conservé depuis la v0.2).
const CLASSE: PCWSTR = w!("TransparentWindowsParametres");

thread_local! {
    /// Handle de la fenêtre de paramètres (0 = fermée).
    static FENETRE: Cell<isize> = const { Cell::new(0) };
    /// Raccourcis affichés (bascule, opacité -, opacité +), mis à jour par
    /// la capture ; lus par « Valider ».
    static RACCOURCIS: RefCell<[String; 3]> =
        const { RefCell::new([String::new(), String::new(), String::new()]) };
    /// L'utilisateur a choisi un effet dans la liste (CBN_SELCHANGE), ou un
    /// effet perso a été importé / supprimé (v0.9.0).
    static EFFET_CHOISI: Cell<bool> = const { Cell::new(false) };
    /// Noms de configuration des entrées de la liste des effets (même index
    /// que la liste déroulante ; `liste_effets`), lus par « Valider » /
    /// « Tester » (v0.9.0).
    static ENTREES_EFFETS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// Codes de la liste des langues (même index que la liste déroulante).
    static ENTREES_LANGUES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// Import ou suppression d'effet perso en cours (boîtes modales :
    /// anti-réentrance, v0.9.0).
    static IMPORT_EN_COURS: Cell<bool> = const { Cell::new(false) };
    /// Contrôle qui avait le focus quand la fenêtre a été désactivée.
    static FOCUS_MEMO: Cell<isize> = const { Cell::new(0) };
    /// Section affichée (indice de `Section::TOUTES`).
    static SECTION: Cell<usize> = const { Cell::new(0) };
    /// Disposition de la fenêtre ouverte.
    static DISPOSITION: Cell<Option<Disposition>> = const { Cell::new(None) };
    /// Cadres des champs de `ids::CADRES_PEINTS` (raccourcis, code
    /// hexadécimal ; coordonnées clientes), peints par la fenêtre.
    static CADRES: Cell<[Rect; 5]> = const { Cell::new([Rect::new(0, 0, 0, 0); 5]) };
    /// Éléments des pages, calculés avant `CreateWindowExW` et consommés par
    /// `WM_CREATE`.
    static PLAN: RefCell<Vec<Element>> = const { RefCell::new(Vec::new()) };
    /// Zone de travail du moniteur de la fenêtre (pixels, DPI système) :
    /// hauteur des listes dépliées.
    static ZONE_TRAVAIL: Cell<Rect> = const { Cell::new(Rect::new(0, 0, 0, 0)) };
}

/// Convertit une chaîne Rust en chaîne large terminée par NUL (Win32).
fn large(texte: &str) -> Vec<u16> {
    texte.encode_utf16().chain(std::iter::once(0)).collect()
}

fn hwnd_de(brut: isize) -> HWND {
    HWND(brut as *mut core::ffi::c_void)
}

/// Disposition de la fenêtre ouverte.
pub(super) fn disposition_courante() -> Option<Disposition> {
    DISPOSITION.with(|d| d.get())
}

/// Section affichée.
fn section_courante() -> Section {
    Section::depuis_index(SECTION.with(|s| s.get())).unwrap_or(Section::Transparence)
}

/// Nombre d'objets GDI du processus (journal : détection de fuites).
fn objets_gdi() -> u32 {
    unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) }
}

/// Vrai si la fenêtre de paramètres est ouverte (la proposition de mise à
/// jour attend sa fermeture, v0.8.0).
pub fn est_ouverte() -> bool {
    FENETRE.with(|c| c.get()) != 0
}

/// Ouvre la fenêtre de paramètres (ou la met au premier plan si déjà ouverte).
pub fn ouvrir() {
    // Installation dans C:\scripts en cours (boîte d'échec, relance) : la
    // fenêtre ne doit pas être rouverte (v0.7.1).
    if crate::installation::operation_en_cours() {
        logging::info("Paramètres : ouverture ignorée, installation dans C:\\scripts en cours.");
        return;
    }
    let existant = FENETRE.with(|c| c.get());
    if existant != 0 {
        unsafe {
            // Réduite pendant l'ajout d'un logiciel : la rétablir.
            if IsIconic(hwnd_de(existant)).as_bool() {
                let _ = ShowWindow(hwnd_de(existant), SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd_de(existant));
        }
        return;
    }
    unsafe {
        match creer_fenetre() {
            Ok(hwnd) => {
                FENETRE.with(|c| c.set(hwnd.0 as isize));
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
                if let Ok(menu) = GetDlgItem(Some(hwnd), ID_MENU) {
                    let _ = SetFocus(Some(menu));
                }
            }
            Err(e) => {
                // WM_NCDESTROY n'a peut-être pas eu lieu : ressources libérées ici.
                liberer_etat();
                logging::erreur(&format!("Impossible de créer la fenêtre de paramètres : {e}"));
            }
        }
    }
}

/// Navigation clavier de la fenêtre de paramètres, appelée par la boucle de
/// messages de `main.rs` pour CHAQUE message : vrai si `IsDialogMessageW` a
/// traité le message (il est alors déjà distribué : ne pas le redistribuer).
/// Sans effet (faux) si la fenêtre est fermée ou si le message ne la
/// concerne pas.
pub fn traiter_message_dialogue(message: &MSG) -> bool {
    let brut = FENETRE.with(|c| c.get());
    if brut == 0 {
        return false;
    }
    let traite = unsafe { IsDialogMessageW(hwnd_de(brut), message).as_bool() };
    // Page défilante : le focus clavier (Tab, Maj+Tab, y compris depuis une
    // capture) reste visible. Seuls les appuis comptent, hors modificatrices
    // et Impr. écran : relâchements et caractères ne font pas sauter la page.
    let appui = matches!(message.message, WM_KEYDOWN | WM_SYSKEYDOWN)
        && defilement::touche_suit_focus(message.wParam.0);
    if traite && appui && FENETRE.with(|c| c.get()) != 0 {
        unsafe { vue_page::suivre_focus(hwnd_de(brut)) };
    }
    traite
}

/// Mesures de texte et disposition adaptée à la hauteur cliente disponible
/// `hauteur_client_max` (0 = illimitée ; avec la hauteur exigée par les
/// pages), puis éléments de toutes les pages (page virtuelle si elle
/// défile).
unsafe fn calculer_disposition(dpi: u32, hauteur_client_max: i32) -> (Disposition, Vec<Element>) {
    let gdi = dessin::MesureurGdi::new();
    let secours = dessin::MesureurSecours;
    let m: &dyn Mesureur = match &gdi {
        Some(g) => g,
        None => &secours,
    };
    let largeur_max_libelle = Section::TOUTES.iter().map(|s| m.largeur(&s.libelle())).max().unwrap_or(0);
    let mesures = Mesures {
        dpi,
        largeur_max_libelle,
        hauteur_texte: m.ligne(),
        hauteur_titre: polices().ligne_titre,
        hauteur_page_min: 0,
        densite: Densite::Normale,
        hauteur_client_max,
    };
    let etat_effets = pages::texte_etat_effets();
    // Même chemin pour les deux densités essayées (lu une seule fois).
    let chemin_exe = crate::installation::chemin_exe_affichable();
    let ctx = Contexte { etat_effets: &etat_effets, chemin_exe: &chemin_exe };
    let d = mise_en_page::disposer(mesures, m, &ctx);
    let page = d.page_virtuelle();
    let plan = Section::TOUTES
        .iter()
        .flat_map(|s| mise_en_page::elements(*s, page, dpi, m, &ctx, d.densite))
        .collect();
    (d, plan)
}

/// Crée la fenêtre (les contrôles sont créés dans `WM_CREATE`).
unsafe fn creer_fenetre() -> windows::core::Result<HWND> {
    let module = GetModuleHandleW(None)?;
    let instance = HINSTANCE::from(module);
    logging::info(&format!("Paramètres : ouverture (objets GDI du processus : {}).", objets_gdi()));

    // Curseurs (trackbar) et contrôles standard v6.
    let controles = INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_BAR_CLASSES | ICC_STANDARD_CLASSES,
    };
    if !InitCommonControlsEx(&controles).as_bool() {
        logging::avertir("Paramètres : InitCommonControlsEx a échoué.");
    }

    let dpi = GetDpiForSystem();
    let dpi = if dpi == 0 { 96 } else { dpi };
    DPI.with(|d| d.set(dpi));
    dessin::initialiser_polices();
    let cfg = config::charger();
    habillage::MODE.with(|m| m.set(cfg.mode_couleur));
    habillage::ACCENT.with(|a| a.set(cfg.couleur_accent.couleur()));
    let _ = habillage::preparer_theme();

    let classe = WNDCLASSW {
        lpfnWndProc: Some(procedure_parametres),
        hInstance: instance,
        lpszClassName: CLASSE,
        // Aucun fond de classe : tout est peint (double tampon) par WM_PAINT.
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        // Icône de l'application (ressource PE n° 1, voir tray.rs).
        hIcon: LoadIconW(Some(instance), PCWSTR(std::ptr::without_provenance(1)))
            .unwrap_or_default(),
        ..Default::default()
    };
    // Échec attendu si la classe est déjà enregistrée (2e ouverture).
    let _ = RegisterClassW(&classe);
    menu_lateral::enregistrer(instance);
    a_propos::enregistrer(instance);
    selecteur::enregistrer(instance);

    // Zone de travail de l'écran qui contient la souris (barre des tâches
    // exclue ; coordonnées au DPI système, comme la fenêtre).
    let mut zone = RECT {
        left: 0,
        top: 0,
        right: GetSystemMetrics(SM_CXSCREEN),
        bottom: GetSystemMetrics(SM_CYSCREEN),
    };
    let mut souris = POINT::default();
    if GetCursorPos(&mut souris).is_ok() {
        let moniteur = MonitorFromPoint(souris, MONITOR_DEFAULTTONEAREST);
        let mut infos = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(moniteur, &mut infos).as_bool() {
            zone = infos.rcWork;
        }
    }
    let zone = rect_de(zone);
    ZONE_TRAVAIL.with(|z| z.set(zone));

    // Cadre (bordures + barre de titre) au DPI système : la fenêtre ENTIÈRE
    // doit tenir dans la zone de travail. Styles d'origine (v0.2+) +
    // WS_CLIPCHILDREN (peinture sans scintillement).
    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
    let mut cadre = RECT::default();
    let _ = AdjustWindowRectEx(&mut cadre, style, false, WINDOW_EX_STYLE(0));
    let (cadre_l, cadre_h) = (cadre.right - cadre.left, cadre.bottom - cadre.top);
    let hauteur_client_max = (zone.hauteur() - cadre_h).max(1);

    let (d, plan) = calculer_disposition(dpi, hauteur_client_max);
    DISPOSITION.with(|c| c.set(Some(d)));
    PLAN.with(|p| {
        if let Ok(mut p) = p.try_borrow_mut() {
            *p = plan;
        }
    });
    SECTION.with(|s| s.set(0));

    let largeur = d.client.largeur() + cadre_l;
    let hauteur = d.client.hauteur() + cadre_h;
    // Centrée dans la zone de travail, et entièrement dedans.
    let (x, y) = placer(zone, largeur, hauteur);
    logging::info(&format!(
        "Paramètres : zone de travail {}x{}, fenêtre {largeur}x{hauteur} (DPI {dpi}), disposition {}{}.",
        zone.largeur(),
        zone.hauteur(),
        if d.densite == Densite::Compacte { "compacte" } else { "normale" },
        if d.defilement.is_some() { ", page défilante" } else { "" }
    ));
    if hauteur > zone.hauteur() || largeur > zone.largeur() {
        logging::avertir("Paramètres : écran trop petit, la fenêtre dépasse la zone de travail.");
    }

    let titre = large(&crate::traduction::t("params.titre"));
    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        CLASSE,
        PCWSTR(titre.as_ptr()),
        style,
        x,
        y,
        largeur,
        hauteur,
        None,
        None,
        Some(instance),
        None,
    )?;
    // Barre de titre et listes dépliées au thème, AVANT l'affichage.
    if let Some(theme) = dessin::theme_courant() {
        habillage::barre_de_titre(hwnd, theme);
        habillage::habiller_listes(hwnd, theme);
    }
    Ok(hwnd)
}

/// Libère l'état de la fenêtre (polices, pinceaux, disposition…).
/// Idempotent (fermeture normale ou échec de création).
unsafe fn liberer_etat() {
    dessin::liberer_polices();
    dessin::liberer_ressources();
    DISPOSITION.with(|d| d.set(None));
    PLAN.with(|p| {
        if let Ok(mut p) = p.try_borrow_mut() {
            p.clear();
        }
    });
    CADRES.with(|c| c.set([Rect::default(); 5]));
    ZONE_TRAVAIL.with(|z| z.set(Rect::default()));
    menu_lateral::reinitialiser();
    vue_page::reinitialiser();
    selecteur::reinitialiser();
}

/// Change de section (clic ou flèches dans le menu).
pub(super) unsafe fn choisir_section(hwnd: HWND, section: Section) {
    if section_courante() != section {
        afficher_section(hwnd, section);
    }
}

/// Section à laquelle appartient le contrôle `id` (None : hors des pages).
fn section_du_controle(id: i32) -> Option<usize> {
    PAGES.iter().position(|p| p.contains(&id))
}

/// Affiche la page de `section` et masque les autres (les contrôles masqués
/// ne sont plus atteignables au clavier). Fenêtre visible : sans
/// scintillement (WM_SETREDRAW) puis une seule peinture complète.
unsafe fn afficher_section(hwnd: HWND, section: Section) {
    let index = section.index();
    let ancienne = section_courante();
    SECTION.with(|s| s.set(index));

    // Le focus ne doit pas rester sur un contrôle bientôt masqué : il passe
    // au menu (AVANT de couper la peinture).
    let focus = GetFocus();
    if !focus.0.is_null() && IsChild(hwnd, focus).as_bool() {
        let mut id = GetDlgCtrlID(focus);
        if let Ok(p) = GetParent(focus) {
            if p != hwnd {
                id = GetDlgCtrlID(p);
            }
        }
        if section_du_controle(id).is_some_and(|s| s != index) {
            if let Ok(menu) = GetDlgItem(Some(hwnd), ID_MENU) {
                let _ = SetFocus(Some(menu));
            }
        }
    }

    controles::oublier_survol();
    // WM_SETREDRAW(TRUE) rend une fenêtre visible : seulement si elle l'est.
    let visible = IsWindowVisible(hwnd).as_bool();
    if visible {
        let _ = SendMessageW(hwnd, WM_SETREDRAW, Some(WPARAM(0)), None);
    }
    // Page défilante : ancienne section remise en haut, nouvelle découpée.
    vue_page::changer_section(hwnd, ancienne, section);
    for (page, ids) in PAGES.iter().enumerate() {
        for id in ids.iter() {
            if let Ok(h) = GetDlgItem(Some(hwnd), *id) {
                let _ = ShowWindow(h, if page == index { SW_SHOW } else { SW_HIDE });
            }
        }
    }
    if visible {
        let _ = SendMessageW(hwnd, WM_SETREDRAW, Some(WPARAM(1)), None);
        let _ = RedrawWindow(
            Some(hwnd),
            None,
            None,
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
        );
        habillage::redessiner_curseurs(hwnd);
    } else {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

/// Invalide le cadre d'un champ de raccourci ou du code hexadécimal
/// (changement de focus).
pub(super) unsafe fn invalider_cadre(champ: HWND) {
    let id = GetDlgCtrlID(champ);
    let Some(i) = CADRES_PEINTS.iter().position(|c| *c == id) else { return };
    let Ok(parent) = GetParent(champ) else { return };
    let cadre = CADRES.with(|c| c.get())[i].gonfle(px(1), px(1));
    let _ = InvalidateRect(Some(parent), Some(&dessin::rect_win(cadre)), false);
}

/// Peint la fenêtre (double tampon limité à la zone à repeindre `zone`) :
/// fonds, titre de la section, filets, cadres des champs de raccourci
/// visibles. Les contrôles se peignent eux-mêmes (WS_CLIPCHILDREN).
unsafe fn peindre_fenetre(hwnd: HWND, hdc: HDC, zone: RECT) {
    let mut rc = RECT::default();
    if GetClientRect(hwnd, &mut rc).is_err() {
        return;
    }
    let client = rect_de(rc);
    let zone = rect_de(zone);
    let Some(tampon) = Dib::new(zone.largeur(), zone.hauteur()) else { return };
    // Dessin en coordonnées clientes : l'origine du tampon est la zone.
    let _ = SetViewportOrgEx(tampon.hdc, -zone.gauche, -zone.haut, None);
    let p = palette();
    remplir(tampon.hdc, client, p.fond_contenu);
    if let Some(d) = disposition_courante() {
        remplir(tampon.hdc, d.barre, p.fond_barre);
        ecrire(tampon.hdc, &section_courante().libelle(), d.titre, p.texte, polices().titre.h, UNE_LIGNE);
        remplir(tampon.hdc, d.filet_titre, p.separateur);
        remplir(tampon.hdc, d.filet_pied, p.separateur);
        let cadres = CADRES.with(|c| c.get());
        let focus = GetFocus();
        // Page défilante : cadres découpés à la vue.
        let vue = vue_page::vue_decoupee();
        if let Some(v) = vue {
            let _ = IntersectClipRect(tampon.hdc, v.gauche, v.haut, v.droite, v.bas);
        }
        for (i, id) in CADRES_PEINTS.iter().enumerate() {
            let Ok(champ) = GetDlgItem(Some(hwnd), *id) else { continue };
            if IsWindowVisible(champ).as_bool() {
                controles::peindre_cadre_champ(tampon.hdc, cadres[i], focus == champ);
            }
        }
        if vue.is_some() {
            let _ = SelectClipRgn(tampon.hdc, None);
        }
    }
    let _ = SetViewportOrgEx(tampon.hdc, 0, 0, None);
    tampon.copier(hdc, zone.gauche, zone.haut);
}

/// Vrai si une commande Valider vient d'Entrée pressée sur un contrôle
/// « sans défaut » (ou un enfant d'un tel contrôle) : voir
/// `ids::ignorer_valider`.
unsafe fn entree_sur_controle_sans_defaut(hwnd: HWND) -> bool {
    let focus = GetFocus();
    if focus.0.is_null() {
        return false;
    }
    let id_parent = match GetParent(focus) {
        Ok(p) if p != hwnd => GetDlgCtrlID(p),
        _ => 0,
    };
    let entree = GetKeyState(VK_RETURN.0 as i32) < 0;
    ignorer_valider(GetDlgCtrlID(focus), id_parent, entree)
}

/// Vrai si un bouton de la souris est enfoncé : état de la file de messages
/// ou état physique (lors d'une activation par clic, l'appui n'a pas encore
/// été retiré de la file). Gauche et droit couvrent les boutons inversés.
unsafe fn bouton_souris_enfonce() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
        .iter()
        .any(|vk| GetKeyState(vk.0 as i32) < 0 || GetAsyncKeyState(vk.0 as i32) < 0)
}

/// Lit la chaîne (bornée) d'un `WM_SETTINGCHANGE`.
unsafe fn chaine_parametre(lparam: LPARAM) -> String {
    let p = lparam.0 as *const u16;
    if p.is_null() {
        return String::new();
    }
    let mut n = 0usize;
    while n < 64 && *p.add(n) != 0 {
        n += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
}

// ---------------------------------------------------------------------------
// Procédure de la fenêtre
// ---------------------------------------------------------------------------
/// Procédure de fenêtre des paramètres.
unsafe extern "system" fn procedure_parametres(
    hwnd: HWND,
    message_win: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message_win {
        WM_CREATE => {
            EFFET_CHOISI.with(|c| c.set(false));
            FOCUS_MEMO.with(|c| c.set(0));
            // Plan pris (emprunt relâché) AVANT la création des contrôles,
            // qui envoie des messages à cette procédure.
            let plan = PLAN.with(|p| p.try_borrow_mut().map(|mut p| std::mem::take(&mut *p)).unwrap_or_default());
            vue_page::memoriser(&plan);
            if let Some(d) = disposition_courante() {
                construire(hwnd, &d, &plan);
                afficher_section(hwnd, Section::Transparence);
            }
            // Glisser-déposer d'un fichier .rpfx sur la fenêtre (v0.9.0).
            DragAcceptFiles(hwnd, true);
            LRESULT(0)
        }
        WM_DROPFILES => {
            effets_perso::sur_depot(hwnd, HDROP(wparam.0 as *mut core::ffi::c_void));
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.0.is_null() {
                peindre_fenetre(hwnd, hdc, ps.rcPaint);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_NOTIFY => {
            let entete = lparam.0 as *const NMHDR;
            if !entete.is_null()
                && (*entete).code == NM_CUSTOMDRAW
                && CURSEURS.contains(&((*entete).idFrom as i32))
            {
                return controles::dessin_curseur(&*(lparam.0 as *const NMCUSTOMDRAW));
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == logiciels_ui::MINUTEUR_CAPTURE => {
            logiciels_ui::sur_minuteur(hwnd);
            LRESULT(0)
        }
        WM_VSCROLL => {
            // Barre de défilement de la page (écran trop bas).
            let barre = HWND(lparam.0 as *mut core::ffi::c_void);
            if !barre.0.is_null() && GetDlgCtrlID(barre) == ID_DEFILEMENT {
                vue_page::commande_barre(hwnd, barre, (wparam.0 & 0xFFFF) as i32);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            // Molette au-dessus du panneau de droite : défilement de la page
            // (si elle défile ; sinon comportement par défaut).
            let mut p = controles::point_souris(lparam);
            let delta = defilement::delta_molette(wparam.0);
            if ScreenToClient(hwnd, &mut p).as_bool()
                && vue_page::dans_panneau(p.x, p.y)
                && vue_page::molette(hwnd, delta)
            {
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, message_win, wparam, lparam)
        }
        WM_HSCROLL => {
            // lParam = HWND du curseur qui a bougé.
            let source = HWND(lparam.0 as *mut core::ffi::c_void);
            if !source.0.is_null() {
                // Rail redessiné en entier (partie en accent jusqu'au pouce).
                let _ = InvalidateRect(Some(source), None, false);
                match GetDlgCtrlID(source) {
                    ID_TB_OPACITE => {
                        let v = position_curseur(hwnd, ID_TB_OPACITE).unwrap_or(80);
                        definir_texte(hwnd, ID_VAL_OPACITE, &format!("{v} %"));
                    }
                    ID_TB_JELLY => {
                        let v = position_curseur(hwnd, ID_TB_JELLY).unwrap_or(50);
                        definir_texte(hwnd, ID_VAL_JELLY, &format!("{v} %"));
                        maj_etat_jelly(hwnd);
                    }
                    ID_TB_MINIATURES => {
                        let v = position_curseur(hwnd, ID_TB_MINIATURES)
                            .unwrap_or(config::MINIATURES_TAILLE_DEFAUT as i32);
                        definir_texte(hwnd, ID_VAL_MINIATURES, &format!("{v} %"));
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            let source = HWND(lparam.0 as *mut core::ffi::c_void);
            // Un double-clic rapide sur un bouton owner-draw produit
            // BN_DOUBLECLICKED à la place du 2e BN_CLICKED : traité comme un clic.
            let clic = code == BN_CLICKED || code == BN_DOUBLECLICKED;
            match id {
                ID_VALIDER if clic && entree_sur_controle_sans_defaut(hwnd) => {
                    // IDOK produit par Entrée sur une bascule, un curseur, une
                    // liste, le menu ou un lien (IsDialogMessageW l'envoie même
                    // sans bouton par défaut) : ignoré. Un clic sur Valider ou
                    // Entrée/Espace sur Valider focalisé ne passe jamais ici.
                }
                ID_VALIDER if clic => {
                    valider(hwnd);
                    // Valider refusé : la fenêtre reste ouverte, les raccourcis
                    // ne doivent pas rester suspendus (sauf capture en cours).
                    if IsWindow(Some(hwnd)).as_bool() && !capture_active() {
                        tray::reprendre_raccourcis();
                    }
                }
                ID_TESTER if clic => {
                    tester(hwnd);
                    if !capture_active() {
                        tray::reprendre_raccourcis();
                    }
                }
                ID_FERMER if clic => {
                    let _ = DestroyWindow(hwnd);
                }
                // Sélecteur de couleur (v0.8.3).
                _ if BOUTONS_ACCENT.contains(&id) && clic => selecteur::commande(hwnd, id),
                // Tableau des logiciels transparents.
                ID_BT_AJOUTER_LOGICIEL if clic => logiciels_ui::ajouter(hwnd),
                ID_BT_RETIRER_LOGICIEL if clic => logiciels_ui::retirer(hwnd),
                // Effets perso (v0.9.0).
                ID_BT_IMPORTER_EFFET if clic => effets_perso::importer_par_dialogue(hwnd),
                ID_BT_SUPPRIMER_EFFET if clic => effets_perso::supprimer_selection(hwnd),
                // Cadre du tableau en accent tant qu'il a le focus.
                ID_LISTE_LOGICIELS if matches!(code, LBN_SETFOCUS | LBN_KILLFOCUS) => {
                    invalider_cadre(source)
                }
                ID_ED_HEX if code == EN_CHANGE => selecteur::hex_modifie(hwnd),
                ID_ED_HEX if code == EN_KILLFOCUS => selecteur::hex_quitte(hwnd),
                _ if LISTES.contains(&id)
                    && matches!(code, CBN_SELCHANGE | CBN_DROPDOWN | CBN_CLOSEUP) =>
                {
                    if id == ID_CB_EFFET && code == CBN_SELCHANGE {
                        EFFET_CHOISI.with(|c| c.set(true));
                    }
                    if !source.0.is_null() {
                        let _ = InvalidateRect(Some(source), None, false);
                    }
                }
                _ if BASCULES.contains(&id) && clic => {
                    if !source.0.is_null() {
                        basculer_interrupteur(source);
                    }
                    if id == ID_SW_JELLY {
                        maj_etat_jelly(hwnd);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_MEASUREITEM => {
            // Reçu PENDANT la création des listes : seules des Cell sont lues.
            let mesure = lparam.0 as *mut MEASUREITEMSTRUCT;
            if !mesure.is_null() && controles::mesurer_element(&mut *mesure, pages::hauteur_champ_liste()) {
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, message_win, wparam, lparam)
        }
        WM_DRAWITEM => {
            let dessin = lparam.0 as *const DRAWITEMSTRUCT;
            if dessin.is_null() {
                return DefWindowProcW(hwnd, message_win, wparam, lparam);
            }
            let d = &*dessin;
            if d.CtlType == ODT_BUTTON {
                let id = d.CtlID as i32;
                if BASCULES.contains(&id) {
                    dessin::dessiner_bascule(d);
                } else {
                    dessin::dessiner_bouton(d, id == ID_VALIDER);
                }
                return LRESULT(1);
            }
            if controles::dessiner_element_liste(d) {
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, message_win, wparam, lparam)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN => {
            // Libellés, curseurs, champs en lecture seule (WM_CTLCOLORSTATIC),
            // liste dépliée : couleurs du thème. Pinceaux possédés par les
            // ressources du thème (valides jusqu'au prochain changement de
            // thème, qui repeint tout).
            let hdc = HDC(wparam.0 as *mut core::ffi::c_void);
            let controle = HWND(lparam.0 as *mut core::ffi::c_void);
            let p = palette();
            let id = GetDlgCtrlID(controle);
            let champ = message_win == WM_CTLCOLORLISTBOX
                || message_win == WM_CTLCOLOREDIT
                || CHAMPS.contains(&id);
            let couleur_texte = match id {
                _ if champ => p.texte,
                ID_MESSAGE => p.erreur,
                ID_ETAT_JELLY | ID_ETAT_EFFETS => p.etat,
                ID_AIDE_DWM | ID_AIDE_RACCOURCIS | ID_NOTE_BARRE | ID_NOTE_MINIATURES
                | ID_NOTE_MODE | ID_NOTE_LANCER | ID_LBL_FAVORIS | ID_NOTE_EFFETS_PERSO => {
                    p.texte_secondaire
                }
                _ => p.texte,
            };
            let (fond, pinceau_fond) = if champ {
                (p.fond_champ, pinceau(Fond::Champ))
            } else {
                (p.fond_contenu, pinceau(Fond::Contenu))
            };
            let _ = SetTextColor(hdc, cref(couleur_texte));
            let _ = SetBkColor(hdc, cref(fond));
            LRESULT(pinceau_fond.0 as isize)
        }
        DM_GETDEFID => {
            // Bouton par défaut pour Entrée (IsDialogMessageW) : Fermer ou
            // Tester s'il a le focus, Valider sinon. Sur une bascule, un
            // curseur, une liste, le menu ou un lien : « aucun » (0) — ce qui
            // ne suffit PAS : sans bouton par défaut, IsDialogMessageW envoie
            // quand même IDOK (= Valider). La protection réelle est double :
            // ces contrôles réclament Entrée (WM_GETDLGCODE, `est_entree`), et
            // WM_COMMAND ignore IDOK produit par Entrée sur eux
            // (`entree_sur_controle_sans_defaut`).
            let fermer = GetDlgItem(Some(hwnd), ID_FERMER).unwrap_or_default();
            let tester = GetDlgItem(Some(hwnd), ID_TESTER).unwrap_or_default();
            let focus = GetFocus();
            let id_focus = if focus.0.is_null() { 0 } else { GetDlgCtrlID(focus) };
            let id_parent_focus = match GetParent(focus) {
                Ok(p) if p != hwnd => GetDlgCtrlID(p),
                _ => 0,
            };
            if sans_defaut(id_focus) || sans_defaut(id_parent_focus) {
                return LRESULT(0);
            }
            let defaut = if !fermer.0.is_null() && focus == fermer {
                ID_FERMER
            } else if !tester.0.is_null() && focus == tester {
                ID_TESTER
            } else if bouton_de_page(id_focus) {
                // Boutons du sélecteur de couleur et des effets perso :
                // Entrée les déclenche.
                id_focus
            } else {
                ID_VALIDER
            };
            LRESULT(((DC_HASDEFID << 16) | defaut as u32) as isize)
        }
        WM_SETTINGCHANGE => {
            // Mode « système » : suit le thème de Windows pendant que la
            // fenêtre est ouverte (lParam peut être nul).
            if habillage::MODE.with(|m| m.get()) == ModeCouleur::Systeme
                && est_changement_theme(&chaine_parametre(lparam))
            {
                habillage::appliquer_theme(hwnd);
            }
            DefWindowProcW(hwnd, message_win, wparam, lparam)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                let focus = GetFocus();
                if !focus.0.is_null() && IsChild(hwnd, focus).as_bool() {
                    FOCUS_MEMO.with(|c| c.set(focus.0 as isize));
                }
            }
            DefWindowProcW(hwnd, message_win, wparam, lparam)
        }
        WM_SETFOCUS => {
            // Réactivation : focus rendu au dernier contrôle (sauf champ de
            // raccourci, qui relancerait une capture), sinon au menu.
            let memo = hwnd_de(FOCUS_MEMO.with(|c| c.get()));
            let valide = !memo.0.is_null()
                && IsWindow(Some(memo)).as_bool()
                && IsChild(hwnd, memo).as_bool()
                && IsWindowVisible(memo).as_bool()
                && index_champ(GetDlgCtrlID(memo)).is_none();
            if valide {
                let _ = SetFocus(Some(memo));
                // Réactivation par un clic : la page ne bouge pas, sinon le
                // contrôle visé quitterait la souris (clic perdu).
                if !bouton_souris_enfonce() {
                    vue_page::suivre_focus(hwnd);
                }
            } else if let Ok(menu) = GetDlgItem(Some(hwnd), ID_MENU) {
                let _ = SetFocus(Some(menu));
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            FENETRE.with(|c| c.set(0));
            // Test non enregistré : retour aux réglages du fichier (avant la
            // reprise des raccourcis, qui utilise la configuration en mémoire).
            logiciels_ui::reinitialiser();
            annuler_test();
            // Fermeture sans enregistrer (ou après une capture abandonnée) :
            // les raccourcis globaux suspendus sont rétablis. Sans effet
            // après « Valider » (déjà réenregistrés par le rechargement).
            tray::reprendre_raccourcis();
            LRESULT(0)
        }
        WM_NCDESTROY => {
            // Les contrôles enfants sont détruits : polices et pinceaux
            // peuvent l'être.
            liberer_etat();
            capture::CAPTURE.with(|c| {
                if let Ok(mut c) = c.try_borrow_mut() {
                    *c = None;
                }
            });
            RACCOURCIS.with(|r| {
                if let Ok(mut r) = r.try_borrow_mut() {
                    *r = [String::new(), String::new(), String::new()];
                }
            });
            EFFET_CHOISI.with(|c| c.set(false));
            ENTREES_EFFETS.with(|e| {
                if let Ok(mut e) = e.try_borrow_mut() {
                    e.clear();
                }
            });
            saisie::TEST_FAIT.with(|c| c.set(false));
            saisie::ACTIF_AVANT_TEST.with(|c| c.set(None));
            FOCUS_MEMO.with(|c| c.set(0));
            SECTION.with(|s| s.set(0));
            logging::info(&format!("Paramètres : fermeture (objets GDI du processus : {}).", objets_gdi()));
            DefWindowProcW(hwnd, message_win, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, message_win, wparam, lparam),
    }
}
