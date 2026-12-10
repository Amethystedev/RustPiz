//! Journal des modifications embarqué (v0.11.0) : `CHANGELOG.md` est inclus
//! dans l'exécutable puis écrit dans le dossier de données avant d'être ouvert
//! par l'éditeur de texte (voir `parametres/a_propos.rs`). Logique pure (aucun
//! type Win32) : conversion en CRLF, écriture sûre, argument de repli.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Contenu de `CHANGELOG.md` au moment de la compilation.
pub const CONTENU: &str = include_str!("../CHANGELOG.md");
/// Nom du fichier écrit dans le dossier de données.
pub const NOM_FICHIER: &str = "CHANGELOG.md";
/// Nom du fichier temporaire (distinct de celui de `config.toml`).
const NOM_TEMPORAIRE: &str = "CHANGELOG.md.tmp";

/// Fins de ligne CRLF, UTF-8 sans BOM. Idempotent : un texte déjà en CRLF
/// (clone git avec `autocrlf`) n'est pas doublé.
pub fn vers_crlf(texte: &str) -> String {
    texte.strip_prefix('\u{feff}').unwrap_or(texte).replace("\r\n", "\n").replace('\n', "\r\n")
}

/// Argument de ligne de commande entre guillemets (un chemin Windows ne peut
/// pas contenir de guillemet).
pub fn entre_guillemets(chemin: &[u16]) -> Vec<u16> {
    let guillemet = u16::from(b'"');
    let mut sortie = Vec::with_capacity(chemin.len() + 2);
    sortie.push(guillemet);
    sortie.extend_from_slice(chemin);
    sortie.push(guillemet);
    sortie
}

#[cfg(windows)]
fn point_d_analyse(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // FILE_ATTRIBUTE_REPARSE_POINT
    meta.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn point_d_analyse(_: &fs::Metadata) -> bool {
    false
}

/// Écrit `contenu` dans `dossier` (créé au besoin) sous [`NOM_FICHIER`] et
/// renvoie le chemin. Écriture par un temporaire créé avec `create_new` (un
/// lien préexistant n'est jamais suivi) puis renommage. Une destination qui
/// est un lien, un point d'analyse ou un dossier est refusée.
pub fn ecrire(dossier: &Path, contenu: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(dossier)
        .map_err(|e| format!("Impossible de créer {} : {e}", dossier.display()))?;
    let destination = dossier.join(NOM_FICHIER);
    match fs::symlink_metadata(&destination) {
        Ok(m) if m.file_type().is_symlink() || point_d_analyse(&m) || !m.is_file() => {
            return Err(format!(
                "{} n'est pas un fichier ordinaire (lien ou dossier) : rien n'est écrit.",
                destination.display()
            ));
        }
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("Impossible d'examiner {} : {e}", destination.display())),
    }
    let temporaire = dossier.join(NOM_TEMPORAIRE);
    match fs::remove_file(&temporaire) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("Impossible de supprimer {} : {e}", temporaire.display())),
    }
    let mut fichier = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporaire)
        .map_err(|e| format!("Impossible de créer {} : {e}", temporaire.display()))?;
    let ecrit = fichier.write_all(contenu.as_bytes()).and_then(|()| fichier.sync_all());
    drop(fichier);
    ecrit.and_then(|()| fs::rename(&temporaire, &destination)).map_err(|e| {
        let _ = fs::remove_file(&temporaire);
        format!("Impossible d'écrire {} : {e}", destination.display())
    })?;
    Ok(destination)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crlf_idempotent() {
        for entree in ["a\nb\n", "a\r\nb\r\n", "\u{feff}a\nb\r\n"] {
            assert_eq!(vers_crlf(entree), "a\r\nb\r\n", "{entree:?}");
        }
        let converti = vers_crlf(CONTENU);
        assert_eq!(vers_crlf(&converti), converti);
        assert!(!converti.contains("\r\r"));
        assert_eq!(converti.matches('\n').count(), converti.matches("\r\n").count());
    }

    #[test]
    fn version_courante_presente() {
        let titre = format!("## {}", env!("CARGO_PKG_VERSION"));
        assert!(
            CONTENU
                .lines()
                .any(|l| l.strip_prefix(&titre).is_some_and(|r| r.is_empty() || r.starts_with(' '))),
            "CHANGELOG.md n'a pas de section « {titre} »"
        );
    }

    #[test]
    fn guillemets() {
        let chemin: Vec<u16> = r"C:\a b\CHANGELOG.md".encode_utf16().collect();
        assert_eq!(String::from_utf16_lossy(&entre_guillemets(&chemin)), "\"C:\\a b\\CHANGELOG.md\"");
    }

    #[test]
    fn ecriture() {
        let base = std::env::temp_dir().join(format!("rustpiz-changelog-{}", std::process::id()));
        let dossier = base.join("données avec espaces");
        // Création du dossier, puis remplacement malgré un temporaire résiduel.
        let chemin = ecrire(&dossier, "un").expect("écriture");
        assert_eq!(chemin, dossier.join(NOM_FICHIER));
        fs::write(dossier.join(NOM_TEMPORAIRE), "reste").expect("résidu");
        ecrire(&dossier, "deux").expect("remplacement");
        assert_eq!(fs::read_to_string(&chemin).expect("lecture"), "deux");
        assert!(!dossier.join(NOM_TEMPORAIRE).exists());
        // Destination dossier : refus.
        fs::remove_file(&chemin).expect("suppression");
        fs::create_dir(&chemin).expect("dossier");
        assert!(ecrire(&dossier, "trois").is_err());
        fs::remove_dir(&chemin).expect("nettoyage");
        // Destination lien : refus, la cible n'est pas touchée.
        #[cfg(unix)]
        {
            let cible = base.join("cible");
            fs::write(&cible, "intacte").expect("cible");
            std::os::unix::fs::symlink(&cible, &chemin).expect("lien");
            assert!(ecrire(&dossier, "quatre").is_err());
            assert_eq!(fs::read_to_string(&cible).expect("lecture"), "intacte");
            fs::remove_file(&chemin).expect("nettoyage");
            fs::remove_file(&cible).expect("nettoyage");
        }
        let _ = fs::remove_dir(&dossier);
        let _ = fs::remove_dir(&base);
    }
}
