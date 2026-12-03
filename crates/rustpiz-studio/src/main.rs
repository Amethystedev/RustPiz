// Application graphique Windows : pas de console.
#![cfg_attr(windows, windows_subsystem = "windows")]

//! RustPiz Studio : point d'entrée de l'exécutable `rustpiz-studio.exe`.
//!
//! La logique pure est dans la bibliothèque `rustpiz_studio` (testée sur
//! hôte Linux) ; la coque Win32 (`coque`) n'existe que pour Windows. Sur un
//! autre système, l'exécutable se termine immédiatement.

#[cfg(windows)]
mod coque;

fn main() {
    #[cfg(windows)]
    std::process::exit(coque::lancer());
    #[cfg(not(windows))]
    let _ = rustpiz_studio::VERSION;
}
