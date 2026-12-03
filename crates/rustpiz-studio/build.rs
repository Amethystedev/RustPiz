//! Script de build de RustPiz Studio : embarque l'icône, le manifeste et la
//! ressource VERSIONINFO dans `rustpiz-studio.exe` (même procédé que le
//! `build.rs` de RustPiz, indépendant de lui : RustPiz n'embarque pas Studio
//! et son build n'est pas touché).
//!
//! - `assets/ressources.rc` (de cette crate) est compilé par `windres`
//!   (MinGW) en un objet COFF passé à l'éditeur de liens du SEUL binaire
//!   (`cargo:rustc-link-arg-bin`), pas à la bibliothèque ni à ses tests ;
//! - VERSIONINFO généré dans `OUT_DIR/version.rc` depuis la version de
//!   Cargo.toml (ProductName « RustPiz Studio ») ;
//! - le build ÉCHOUE si `assets/app.manifest` ne porte pas la même version
//!   (`M.m.p.0`) que Cargo.toml ;
//! - cible non Windows (tests de la bibliothèque sur hôte Linux) : rien.

use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/ressources.rc");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    let cible = std::env::var("TARGET").unwrap_or_default();
    if !cible.contains("windows") {
        // Hôte de test : aucune ressource (et aucun avertissement : les
        // tests de la bibliothèque sont lancés souvent).
        return;
    }
    let dossier_sortie = std::env::var("OUT_DIR").expect("OUT_DIR indéfini");
    let objet = Path::new(&dossier_sortie).join("ressources_studio.o");

    let version = version_paquet();
    verifier_manifeste(version);
    let rc_version = Path::new(&dossier_sortie).join("version.rc");
    std::fs::write(&rc_version, contenu_versioninfo(version))
        .unwrap_or_else(|e| panic!("écriture de {} impossible : {e}", rc_version.display()));

    let statut = Command::new("x86_64-w64-mingw32-windres")
        .arg("--include-dir")
        .arg(&dossier_sortie)
        .args(["-i", "assets/ressources.rc", "-o"])
        .arg(&objet)
        .status()
        .expect("x86_64-w64-mingw32-windres introuvable (paquet mingw-w64 requis)");
    assert!(statut.success(), "échec de windres sur crates/rustpiz-studio/assets/ressources.rc");
    println!("cargo:rustc-link-arg-bin=rustpiz-studio={}", objet.display());
}

/// Version du paquet (`CARGO_PKG_VERSION_*`), chaque champ sur 16 bits.
fn version_paquet() -> (u16, u16, u16) {
    let champ = |nom: &str| -> u16 {
        let texte = std::env::var(nom).unwrap_or_else(|_| panic!("{nom} indéfini"));
        texte.parse().unwrap_or_else(|_| panic!("{nom}={texte:?} : entier de 0 à 65535 attendu (VERSIONINFO)"))
    };
    (champ("CARGO_PKG_VERSION_MAJOR"), champ("CARGO_PKG_VERSION_MINOR"), champ("CARGO_PKG_VERSION_PATCH"))
}

/// Échoue si le premier `<assemblyIdentity …/>` de `assets/app.manifest` ne
/// déclare pas `version="M.m.p.0"`.
fn verifier_manifeste((majeur, mineur, correctif): (u16, u16, u16)) {
    let attendu = format!("version=\"{majeur}.{mineur}.{correctif}.0\"");
    let texte = std::fs::read_to_string("assets/app.manifest")
        .unwrap_or_else(|e| panic!("lecture de crates/rustpiz-studio/assets/app.manifest impossible : {e}"));
    let identite = texte.find("<assemblyIdentity").and_then(|debut| texte[debut..].find("/>").map(|fin| &texte[debut..debut + fin]));
    let Some(identite) = identite else {
        panic!("crates/rustpiz-studio/assets/app.manifest : élément <assemblyIdentity .../> introuvable");
    };
    assert!(
        identite.split_whitespace().any(|attribut| attribut == attendu),
        "crates/rustpiz-studio/assets/app.manifest : l'identité doit porter {attendu} (version de Cargo.toml) ; \
         corrigez le manifeste"
    );
}

/// VERSIONINFO (texte .rc, ASCII) : FileVersion == ProductVersion ==
/// M,m,p,0, ProductName « RustPiz Studio », bloc 040C04B0 (français, Unicode).
fn contenu_versioninfo((majeur, mineur, correctif): (u16, u16, u16)) -> String {
    format!(
        "// Genere par build.rs depuis Cargo.toml (ASCII seulement) : ne pas modifier.\n\
         1 VERSIONINFO\n\
         FILEVERSION {majeur},{mineur},{correctif},0\n\
         PRODUCTVERSION {majeur},{mineur},{correctif},0\n\
         FILEFLAGSMASK 0x3F\n\
         FILEFLAGS 0x0\n\
         FILEOS 0x40004\n\
         FILETYPE 0x1\n\
         FILESUBTYPE 0x0\n\
         BEGIN\n\
         \x20 BLOCK \"StringFileInfo\"\n\
         \x20 BEGIN\n\
         \x20   BLOCK \"040C04B0\"\n\
         \x20   BEGIN\n\
         \x20     VALUE \"FileDescription\", \"RustPiz Studio - editeur d'effets RustPiz (.rpfx)\"\n\
         \x20     VALUE \"FileVersion\", \"{majeur}.{mineur}.{correctif}.0\"\n\
         \x20     VALUE \"LegalCopyright\", \"GPL-3.0-only\"\n\
         \x20     VALUE \"OriginalFilename\", \"rustpiz-studio.exe\"\n\
         \x20     VALUE \"ProductName\", \"RustPiz Studio\"\n\
         \x20     VALUE \"ProductVersion\", \"{majeur}.{mineur}.{correctif}\"\n\
         \x20   END\n\
         \x20 END\n\
         \x20 BLOCK \"VarFileInfo\"\n\
         \x20 BEGIN\n\
         \x20   VALUE \"Translation\", 0x40C, 1200\n\
         \x20 END\n\
         END\n"
    )
}
