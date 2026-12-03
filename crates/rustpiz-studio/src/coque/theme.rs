//! Thème clair / sombre (mode de Windows) et couleur d'accentuation.
//!
//! - Thème : Studio suit TOUJOURS le mode des applications de Windows
//!   (`AppsUseLightTheme`, relu à chaque `WM_SETTINGCHANGE`
//!   « ImmersiveColorSet ») ; pas de réglage propre en B1.
//! - Barre de titre : `DWMWA_USE_IMMERSIVE_DARK_MODE` (documenté).
//! - Contrôles natifs : couleurs par `WM_CTLCOLOR*` ; barres de défilement
//!   et listes par `SetWindowTheme` (« DarkMode_Explorer », « DarkMode_CFD »
//!   pour les listes déroulantes : noms de thèmes visuels de Windows 10/11,
//!   aucune API non documentée par ordinal ; rendu NON vérifié ici).
//! - La barre de menus native reste claire en thème sombre (Windows ne
//!   propose pas d'API documentée pour l'assombrir) : limite assumée.
//! - Accent : `couleur_accent` du config.toml de RustPiz, lu UNE fois au
//!   démarrage, de façon tolérante (tout échec : accent du thème) ; Studio
//!   n'écrit JAMAIS dans config.toml.

use std::io::Read;

use rustpiz_studio::apparence::{theme_effectif, Couleur, ModeCouleur, Theme};
use rustpiz_studio::fichiers::{accent_depuis_config, fichier_config, CONFIG_MAX};
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Controls::SetWindowTheme;

/// Valeur `AppsUseLightTheme` de Windows (`None` si illisible).
pub(crate) fn lire_systeme_clair() -> Option<bool> {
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

/// Thème voulu (mode du système).
pub(crate) fn theme_systeme() -> Theme {
    theme_effectif(ModeCouleur::Systeme, lire_systeme_clair())
}

/// Couleur d'accentuation de RustPiz (`None` : celle du thème). Lecture
/// bornée et tolérante ; aucun message, aucune écriture.
pub(crate) fn accent_rustpiz() -> Option<Couleur> {
    let appdata = super::fichiers::dossier_appdata().ok()?;
    let chemin = fichier_config(&appdata);
    let meta = std::fs::symlink_metadata(&chemin).ok()?;
    if !meta.is_file() || meta.len() > CONFIG_MAX {
        return None;
    }
    let mut texte = String::new();
    std::fs::File::open(&chemin).ok()?.take(CONFIG_MAX).read_to_string(&mut texte).ok()?;
    accent_depuis_config(texte.strip_prefix('\u{feff}').unwrap_or(&texte))
}

/// Barre de titre claire ou sombre.
pub(crate) unsafe fn barre_de_titre(hwnd: HWND, theme: Theme) {
    let valeur = BOOL::from(theme == Theme::Sombre);
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        &valeur as *const BOOL as *const core::ffi::c_void,
        std::mem::size_of::<BOOL>() as u32,
    );
}

/// Genre de contrôle à habiller.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Habit {
    /// Fenêtre avec barres de défilement, EDIT multiligne.
    Defilement,
    /// Liste déroulante (COMBOBOX).
    Liste,
}

/// Thème visuel d'un contrôle natif.
pub(crate) unsafe fn habiller(h: HWND, habit: Habit, theme: Theme) {
    if h.0.is_null() {
        return;
    }
    let sombre = theme == Theme::Sombre;
    let classe = match (habit, sombre) {
        (Habit::Defilement, true) => w!("DarkMode_Explorer"),
        (Habit::Liste, true) => w!("DarkMode_CFD"),
        (_, false) => w!("Explorer"),
    };
    let _ = SetWindowTheme(h, classe, PCWSTR::null());
}
