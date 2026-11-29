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

use super::dessin::{creer_ressources, installer_ressources, theme_courant};
use super::ids::{ID_DEFILEMENT, LISTES};
use crate::apparence::{theme_effectif, ModeCouleur, Theme};
use crate::logging;

thread_local! {
    /// Mode de couleur de la fenêtre : celui de config.toml à l'ouverture,
    /// puis le dernier testé (« Tester »).
    pub(super) static MODE: Cell<ModeCouleur> = const { Cell::new(ModeCouleur::Systeme) };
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

/// Installe les ressources du thème voulu (sans toucher aux fenêtres).
/// Faux si elles n'ont pas pu être créées (les précédentes sont gardées).
pub(super) unsafe fn preparer_theme() -> bool {
    let voulu = theme_voulu();
    if theme_courant() == Some(voulu) {
        return true;
    }
    match creer_ressources(voulu) {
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

/// Applique le thème voulu à la fenêtre ouverte, s'il diffère du thème
/// courant : nouvelles ressources (les anciennes ne sont détruites qu'après
/// l'installation), barre de titre, listes dépliées, puis peinture complète
/// (fond, cadre et tous les contrôles).
pub(super) unsafe fn appliquer_theme(hwnd: HWND) {
    let avant = theme_courant();
    if !preparer_theme() {
        return;
    }
    let Some(apres) = theme_courant() else { return };
    if avant == Some(apres) {
        return;
    }
    barre_de_titre(hwnd, apres);
    habiller_listes(hwnd, apres);
    let _ = RedrawWindow(
        Some(hwnd),
        None,
        None,
        RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW,
    );
    logging::info(&format!(
        "Paramètres : thème {} appliqué.",
        if apres == Theme::Sombre { "sombre" } else { "clair" }
    ));
}
