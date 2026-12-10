//! Thème clair / sombre de la fenêtre de paramètres (v0.7.0) : lecture du
//! mode de Windows, barre de titre, listes dépliées, application à chaud.
//!
//! Aucune API non documentée par ordinal d'uxtheme, aucune injection : la
//! barre de titre passe par `DWMWA_USE_IMMERSIVE_DARK_MODE` (documenté), les
//! listes dépliées par `SetWindowTheme` (classe « DarkMode_Explorer », qui
//! donne des barres de défilement sombres sous Windows 11 ; NON vérifiable
//! ici), tout le reste est dessiné par RustPiz (owner-draw, custom draw,
//! `WM_CTLCOLOR*`). La portée du thème est la fenêtre de paramètres seule.

use std::cell::Cell;

use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    RedrawWindow, RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RDW_UPDATENOW,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Controls::{GetComboBoxInfo, SetWindowTheme, COMBOBOXINFO};
use windows::Win32::UI::WindowsAndMessaging::GetDlgItem;

use super::dessin::{apparence_courante, creer_ressources, installer_ressources};
use super::ids::{CURSEURS, ID_DEFILEMENT, LISTES, ID_LISTE_LOGICIELS};
use crate::accent::formater_hex;
use crate::apparence::{theme_effectif, Couleur, ModeCouleur, Theme};
use crate::logging;

thread_local! {
    /// Mode de couleur de la fenêtre : celui de config.toml à l'ouverture,
    /// puis le dernier testé (« Tester »).
    pub(super) static MODE: Cell<ModeCouleur> = const { Cell::new(ModeCouleur::Systeme) };
    /// Couleur d'accentuation de la fenêtre (v0.8.3) : celle de config.toml
    /// à l'ouverture, puis la dernière testée (« Tester ») ; `None` : celle
    /// du thème.
    pub(super) static ACCENT: Cell<Option<Couleur>> = const { Cell::new(None) };
    /// Échecs déjà journalisés (bit 0 : barre de titre, bit 1 : listes,
    /// bit 2 : ressources), pour ne pas répéter le même avertissement.
    static SIGNALES: Cell<u8> = const { Cell::new(0) };
}

/// Journalise un avertissement une seule fois par session de l'application.
fn signaler_une_fois(bit: u8, texte: &str) {
    let deja = SIGNALES.with(|s| s.get());
    if deja & bit == 0 {
        SIGNALES.with(|s| s.set(deja | bit));
        logging::avertir(texte);
    }
}

/// Valeur `AppsUseLightTheme` de Windows (`None` si illisible).
pub(super) fn lire_systeme_clair() -> Option<bool> {
    let mut valeur: u32 = 0;
    let mut taille = std::mem::size_of::<u32>() as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut valeur as *mut u32 as *mut core::ffi::c_void),
            Some(&mut taille),
        )
    };
    (r == ERROR_SUCCESS).then_some(valeur != 0)
}

/// Thème à appliquer selon [`MODE`] (et le mode de Windows si « système »).
pub(super) fn theme_voulu() -> Theme {
    let mode = MODE.with(|m| m.get());
    let systeme = if mode == ModeCouleur::Systeme { lire_systeme_clair() } else { None };
    theme_effectif(mode, systeme)
}

/// Barre de titre claire ou sombre (DWM ; à appeler avant `ShowWindow`, et
/// de nouveau à chaque changement de thème).
pub(super) unsafe fn barre_de_titre(hwnd: HWND, theme: Theme) {
    let valeur = BOOL::from(theme == Theme::Sombre);
    if let Err(e) = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        &valeur as *const BOOL as *const core::ffi::c_void,
        std::mem::size_of::<BOOL>() as u32,
    ) {
        signaler_une_fois(1, &format!("Paramètres : barre de titre sombre impossible ({e})."));
    }
}

/// Thème visuel des listes dépliées (barres de défilement claires/sombres)
/// et de la barre de défilement de la page (écrans trop bas).
pub(super) unsafe fn habiller_listes(hwnd: HWND, theme: Theme) {
    let classe = if theme == Theme::Sombre { w!("DarkMode_Explorer") } else { w!("Explorer") };
    if let Ok(barre) = GetDlgItem(Some(hwnd), ID_DEFILEMENT) {
        if let Err(e) = SetWindowTheme(barre, classe, PCWSTR::null()) {
            signaler_une_fois(2, &format!("Paramètres : thème de la barre de défilement impossible ({e})."));
        }
    }
    if let Ok(tableau) = GetDlgItem(Some(hwnd), ID_LISTE_LOGICIELS) {
        if let Err(e) = SetWindowTheme(tableau, classe, PCWSTR::null()) {
            signaler_une_fois(2, &format!("Paramètres : thème du tableau impossible ({e})."));
        }
    }
    for id in LISTES {
        let Ok(liste) = GetDlgItem(Some(hwnd), id) else { continue };
        let mut infos = COMBOBOXINFO {
            cbSize: std::mem::size_of::<COMBOBOXINFO>() as u32,
            ..Default::default()
        };
        if GetComboBoxInfo(liste, &mut infos).is_err() || infos.hwndList.0.is_null() {
            continue;
        }
        if let Err(e) = SetWindowTheme(infos.hwndList, classe, PCWSTR::null()) {
            signaler_une_fois(2, &format!("Paramètres : thème des listes dépliées impossible ({e})."));
        }
    }
}

/// Installe les ressources du thème voulu et de la couleur d'accentuation
/// ([`ACCENT`]) (sans toucher aux fenêtres). Faux si elles n'ont pas pu être
/// créées (les précédentes sont gardées).
pub(super) unsafe fn preparer_theme() -> bool {
    let voulu = theme_voulu();
    let accent = ACCENT.with(|a| a.get());
    if apparence_courante() == Some((voulu, accent)) {
        return true;
    }
    match creer_ressources(voulu, accent) {
        Some(r) => {
            installer_ressources(r);
            true
        }
        None => {
            signaler_une_fois(4, "Paramètres : pinceaux du thème impossibles à créer (thème inchangé).");
            false
        }
    }
}

/// Applique le thème voulu et la couleur d'accentuation à la fenêtre
/// ouverte, s'ils diffèrent des courants : nouvelles ressources (les
/// anciennes ne sont détruites qu'après l'installation), barre de titre,
/// listes dépliées, sélecteur de couleur (une « couleur du thème » suit le
/// nouveau thème), puis peinture complète (fond, cadre et tous les
/// contrôles).
pub(super) unsafe fn appliquer_theme(hwnd: HWND) {
    let avant = apparence_courante();
    if !preparer_theme() {
        return;
    }
    let Some((apres, accent)) = apparence_courante() else { return };
    if avant == Some((apres, accent)) {
        return;
    }
    if avant.map(|(t, _)| t) != Some(apres) {
        barre_de_titre(hwnd, apres);
        habiller_listes(hwnd, apres);
        super::selecteur::theme_change(hwnd, apres);
    }
    let _ = RedrawWindow(
        Some(hwnd),
        None,
        None,
        RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW,
    );
    redessiner_curseurs(hwnd);
    logging::info(&format!(
        "Paramètres : thème {} appliqué, couleur d'accentuation {}.",
        if apres == Theme::Sombre { "sombre" } else { "clair" },
        accent.map_or_else(|| "du thème".to_string(), formater_hex)
    ));
}

/// Force le repeint de tous les curseurs (visibles ou non, y compris celui
/// de la page « Transparence », sinon laissé à l'ancienne couleur d'accent) :
/// `TBM_SETPOS` à la position courante fait recalculer et redessiner le
/// rail et le pouce par le contrôle, puis invalidation complète.
pub(super) unsafe fn redessiner_curseurs(hwnd: HWND) {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::Graphics::Gdi::UpdateWindow;
    use windows::Win32::UI::Controls::{TBM_SETPOS, TBM_SETRANGE};
    use windows::Win32::UI::WindowsAndMessaging::{
        SendMessageW, SetWindowPos, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER, WM_THEMECHANGED,
    };
    for id in CURSEURS {
        let Ok(h) = GetDlgItem(Some(hwnd), id) else { continue };
        // Le contrôle recalcule son état interne (thème, plage, position) :
        // un simple repeint pouvait laisser l'ancienne couleur en test.
        let _ = SendMessageW(h, WM_THEMECHANGED, None, None);
        // TBM_GETPOS = WM_USER (1024), TBM_GETRANGEMIN/MAX = 1025/1026.
        let pos = SendMessageW(h, 1024, None, None).0;
        let min = SendMessageW(h, 1025, None, None).0;
        let max = SendMessageW(h, 1026, None, None).0;
        let _ = SendMessageW(h, TBM_SETRANGE, Some(WPARAM(0)), Some(LPARAM((max << 16) | (min & 0xFFFF))));
        let _ = SendMessageW(h, TBM_SETPOS, Some(WPARAM(1)), Some(LPARAM(pos)));
        let _ = SetWindowPos(
            h,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let _ = RedrawWindow(Some(h), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME);
        let _ = UpdateWindow(h);
    }
}
