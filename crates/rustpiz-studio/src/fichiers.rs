//! Chemins et noms de fichiers (logique pure) : extension `.rpfx` imposée,
//! noms Windows valides et réservés, fichier temporaire d'une écriture
//! atomique, dossier d'installation des effets de RustPiz, lecture
//! TOLÉRANTE de la couleur d'accentuation de RustPiz.
//!
//! Les entrées-sorties (lecture bornée, écriture atomique, boîtes de
//! dialogue) sont faites par la coque Win32 ; tout ce qui peut être décidé
//! sans le système de fichiers est ici et testé.

use std::path::{Path, PathBuf};

use rustpiz_rpfx::IdPerso;

use crate::apparence::{parser_hex, Couleur};

/// Extension des effets.
pub const EXTENSION: &str = "rpfx";
/// Dossier de RustPiz dans `%APPDATA%` (Roaming) et sous-dossier des effets
/// (mêmes noms que RustPiz : `config::DOSSIER`, `registre::dossier`).
pub const DOSSIER_RUSTPIZ: &str = "RustPiz";
pub const DOSSIER_EFFETS: &str = "effets";
/// Fichier de configuration de RustPiz (lu seulement, jamais écrit).
pub const FICHIER_CONFIG: &str = "config.toml";
/// Taille maximale lue de `config.toml` (au-delà : accent par défaut).
pub const CONFIG_MAX: u64 = 1024 * 1024;
/// Longueur maximale d'un nom de fichier (caractères UTF-16, NTFS).
pub const NOM_MAX: usize = 255;

/// Vrai si le chemin a l'extension `.rpfx` (casse ignorée).
pub fn est_rpfx(chemin: &Path) -> bool {
    chemin.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

/// Chemin avec l'extension `.rpfx` : conservé s'il l'a déjà (toute casse),
/// sinon `.rpfx` est AJOUTÉ (« effet.v2 » devient « effet.v2.rpfx » : rien
/// n'est remplacé).
pub fn avec_extension_rpfx(chemin: &Path) -> PathBuf {
    if est_rpfx(chemin) {
        return chemin.to_path_buf();
    }
    let mut s = chemin.as_os_str().to_owned();
    s.push(".");
    s.push(EXTENSION);
    PathBuf::from(s)
}

/// Vrai si `nom` est un nom réservé de Windows (CON, PRN, AUX, NUL, COM1 à
/// COM9, LPT1 à LPT9, y compris avec une extension : « nul.rpfx »), casse
/// et espaces finaux ignorés.
pub fn nom_reserve(nom: &str) -> bool {
    let base = nom.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    match base.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" => true,
        b if b.len() == 4 && (b.starts_with("COM") || b.starts_with("LPT")) => {
            matches!(b.as_bytes()[3], b'1'..=b'9')
        }
        _ => false,
    }
}

/// Vérifie un nom de fichier (dernier composant) pour Windows : non vide,
/// pas de caractère interdit (`< > : " / \ | ? *`, caractères de contrôle),
/// ne finit ni par une espace ni par un point, pas un nom réservé, 255
/// caractères au plus.
pub fn verifier_nom_fichier(nom: &str) -> Result<(), String> {
    if nom.is_empty() || nom == "." || nom == ".." {
        return Err("Nom de fichier vide.".into());
    }
    if nom.encode_utf16().count() > NOM_MAX {
        return Err(format!("Nom de fichier trop long ({NOM_MAX} caractères au plus)."));
    }
    if let Some(c) = nom.chars().find(|c| matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control()) {
        let montre = if c.is_control() { "caractère de contrôle".to_string() } else { format!("« {c} »") };
        return Err(format!("Nom de fichier invalide : {montre} interdit."));
    }
    if nom.ends_with(' ') || nom.ends_with('.') {
        return Err("Nom de fichier invalide : il ne doit finir ni par une espace ni par un point.".into());
    }
    if nom_reserve(nom) {
        return Err(format!("« {nom} » est un nom réservé de Windows."));
    }
    Ok(())
}

/// Fichier temporaire d'une écriture atomique : MÊME dossier que la cible
/// (le remplacement est alors un simple renommage sur le même volume),
/// nom `~<nom>.<jeton en hexadécimal>.tmp`, raccourci si nécessaire pour
/// rester sous [`NOM_MAX`]. `None` si la cible n'a pas de nom.
pub fn chemin_temporaire(cible: &Path, jeton: u64) -> Option<PathBuf> {
    let nom = cible.file_name()?.to_string_lossy().into_owned();
    if nom.is_empty() {
        return None;
    }
    let suffixe = format!(".{jeton:016x}.tmp");
    let place = NOM_MAX.saturating_sub(1 + suffixe.len());
    let court: String = nom.chars().take(place.min(120)).collect();
    let temporaire = format!("~{court}{suffixe}");
    Some(match cible.parent() {
        Some(p) => p.join(temporaire),
        None => PathBuf::from(temporaire),
    })
}

/// Dossier des effets de RustPiz depuis `%APPDATA%` (Roaming).
pub fn dossier_effets(appdata: &Path) -> PathBuf {
    appdata.join(DOSSIER_RUSTPIZ).join(DOSSIER_EFFETS)
}

/// Fichier de configuration de RustPiz depuis `%APPDATA%` (Roaming).
pub fn fichier_config(appdata: &Path) -> PathBuf {
    appdata.join(DOSSIER_RUSTPIZ).join(FICHIER_CONFIG)
}

/// Fichier installé d'un effet : `<dossier des effets>\<id>.rpfx` (nom
/// exigé par RustPiz, qui ignore un fichier mal nommé). Refusé si
/// l'identifiant est invalide.
pub fn chemin_installation(dossier_effets: &Path, id: &str) -> Result<PathBuf, String> {
    let id = IdPerso::nouveau(id).map_err(|e| format!("Identifiant invalide : {e}"))?;
    Ok(dossier_effets.join(id.nom_fichier()))
}

/// Couleur d'accentuation choisie dans RustPiz (`couleur_accent` à la
/// racine de `config.toml`). Lecture TOLÉRANTE : fichier invalide, clé
/// absente, mal typée, vide ou code invalide -> `None` (accent du thème),
/// jamais d'erreur. Rien n'est jamais écrit.
pub fn accent_depuis_config(texte: &str) -> Option<Couleur> {
    let table: toml::Table = texte.parse().ok()?;
    let valeur = table.get("couleur_accent")?.as_str()?;
    if valeur.trim().is_empty() {
        return None;
    }
    parser_hex(valeur)
}

/// Nom affiché d'un chemin (nom du fichier, sinon le chemin entier).
pub fn nom_affiche(chemin: &Path) -> String {
    chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| chemin.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_imposee() {
        assert!(est_rpfx(Path::new("a/b.rpfx")));
        assert!(est_rpfx(Path::new("B.RPFX")));
        assert!(!est_rpfx(Path::new("b.rpfx.txt")));
        assert!(!est_rpfx(Path::new("rpfx")));
        assert_eq!(avec_extension_rpfx(Path::new("x/effet")), PathBuf::from("x/effet.rpfx"));
        assert_eq!(avec_extension_rpfx(Path::new("x/effet.RPFX")), PathBuf::from("x/effet.RPFX"));
        assert_eq!(avec_extension_rpfx(Path::new("effet.v2")), PathBuf::from("effet.v2.rpfx"));
    }

    #[test]
    fn noms_windows() {
        for r in ["CON", "con.rpfx", "Nul", "aux.tar.gz", "COM1", "lpt9.rpfx", "PRN ", "conin$"] {
            assert!(nom_reserve(r), "{r}");
            assert!(verifier_nom_fichier(r).is_err(), "{r}");
        }
        for ok in ["console.rpfx", "COM0", "COM10", "lpt", "effet.rpfx", "nul_effet.rpfx", "Écran.rpfx"] {
            assert!(!nom_reserve(ok), "{ok}");
        }
        assert!(verifier_nom_fichier("effet.rpfx").is_ok());
        assert!(verifier_nom_fichier("mon effet (2).rpfx").is_ok());
        for faux in ["", ".", "..", "a:b", "a?b", "a*b", "a|b", "a<b", "a\"b", "a/b", "a\\b", "a\u{1}b", "fin.", "fin "] {
            assert!(verifier_nom_fichier(faux).is_err(), "{faux:?}");
        }
        assert!(verifier_nom_fichier(&"a".repeat(255)).is_ok());
        assert!(verifier_nom_fichier(&"a".repeat(256)).is_err());
    }

    #[test]
    fn temporaire_dans_le_meme_dossier() {
        let t = chemin_temporaire(Path::new("/d/effet.rpfx"), 0xAB).expect("nom");
        assert_eq!(t, PathBuf::from("/d/~effet.rpfx.00000000000000ab.tmp"));
        assert_eq!(t.parent(), Some(Path::new("/d")));
        let long = format!("/d/{}.rpfx", "é".repeat(300));
        let t = chemin_temporaire(Path::new(&long), u64::MAX).expect("nom");
        let nom = t.file_name().expect("nom").to_string_lossy().into_owned();
        assert!(nom.encode_utf16().count() <= NOM_MAX);
        assert!(nom.ends_with(".ffffffffffffffff.tmp"));
        assert!(verifier_nom_fichier(&nom).is_ok());
        assert_eq!(chemin_temporaire(Path::new("/"), 1), None);
        assert_ne!(chemin_temporaire(Path::new("a.rpfx"), 1), chemin_temporaire(Path::new("a.rpfx"), 2));
    }

    #[test]
    fn installation() {
        let d = dossier_effets(Path::new("C:/Users/x/AppData/Roaming"));
        assert!(d.ends_with("RustPiz/effets"));
        assert!(fichier_config(Path::new("/a")).ends_with("RustPiz/config.toml"));
        assert_eq!(chemin_installation(&d, "rebond").expect("ok"), d.join("rebond.rpfx"));
        assert!(chemin_installation(&d, "").is_err());
        assert!(chemin_installation(&d, "../x").is_err());
        assert!(chemin_installation(&d, "Majuscules").is_err());
        assert_eq!(nom_affiche(Path::new("/d/effet.rpfx")), "effet.rpfx");
    }

    #[test]
    fn accent_tolerant() {
        assert_eq!(accent_depuis_config("couleur_accent = \"#FF8800\"\n"), Some(Couleur::hex(0xFF8800)));
        assert_eq!(accent_depuis_config("opacite = 80\ncouleur_accent = 'f80'\n[raccourcis]\nbascule = \"x\""), Some(Couleur::hex(0xFF8800)));
        for faux in [
            "",
            "couleur_accent = \"\"",
            "couleur_accent = \"bleu\"",
            "couleur_accent = 12",
            "couleur_accent = [\"#FFFFFF\"]",
            "pas du toml = = =",
            "[raccourcis]\ncouleur_accent = \"#FF0000\"",
            "\u{feff}garbage\0",
        ] {
            assert_eq!(accent_depuis_config(faux), None, "{faux:?}");
        }
    }
}
