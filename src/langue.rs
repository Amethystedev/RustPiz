//! Choix de la langue de l'interface : réglage `langue` de config.toml,
//! langue de Windows et dossier `%APPDATA%\RustPiz\langues`. Textes et
//! règles : module pur `traduction`.

use std::path::PathBuf;

use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};

use crate::{config, logging, traduction};

/// Dossier des fichiers de langue externes.
pub fn dossier() -> PathBuf {
    config::chemin_dossier().join("langues")
}

/// Langue d'affichage de Windows (`fr-FR`…), vide si illisible.
fn systeme() -> String {
    let mut tampon = [0u16; 85];
    let langue = u32::from(unsafe { GetUserDefaultUILanguage() });
    // La longueur renvoyée compte le NUL final.
    let n = unsafe { LCIDToLocaleName(langue, Some(&mut tampon), 0) };
    String::from_utf16_lossy(&tampon[..usize::try_from(n - 1).unwrap_or(0).min(tampon.len())])
}

/// Langues proposées dans les paramètres : (code, nom).
pub fn disponibles() -> Vec<(String, String)> {
    traduction::disponibles(Some(&dossier()))
}

/// Charge et active la langue du réglage `preference` (code ou `"auto"`).
pub fn appliquer(preference: &str) {
    let dossier = dossier();
    let code = traduction::resoudre(preference, &systeme(), &disponibles());
    if traduction::activer(traduction::charger(&code, Some(&dossier))) {
        logging::info(&format!("Langue de l'interface : {code} (langue = \"{preference}\")."));
    }
}

/// Texte traduit de `cle` en UTF-16 terminé par NUL (titres et boîtes Win32).
pub fn large(cle: &str) -> Vec<u16> {
    traduction::t(cle).encode_utf16().chain(std::iter::once(0)).collect()
}
