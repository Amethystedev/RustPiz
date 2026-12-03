//! Registre des effets perso installés (fil de la boucle de messages).
//!
//! Dossier : `%APPDATA%\RustPiz\effets`. Chaque effet est un fichier
//! `<id>.rpfx` conservé tel quel, relu et ENTIÈREMENT revalidé à chaque
//! chargement (archive, manifeste, shader) ; son SHA-256 est son identité
//! (clé du cache des shaders). Aucune compilation ici : elle a lieu à
//! l'import (contrôle) puis paresseusement au préchauffage.
//!
//! Un fichier refusé est ignoré (une ligne d'avertissement dans le journal,
//! avec le seul nom du fichier) ; le bilan « N chargé(s), M ignoré(s) » est
//! journalisé à chaque chargement. Jamais de panique : accès au registre par
//! `try_borrow*`.

use std::cell::RefCell;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use rustpiz_rpfx::hlsl::texte_journal;
use rustpiz_rpfx::paquet::TAILLE_MAX_PAQUET;
use rustpiz_rpfx::{validation, IdPerso};

use super::modele::EffetPerso;
use crate::config;
use crate::logging;

/// Nombre maximal d'effets perso installés (et de fichiers examinés).
pub const EFFETS_MAX: usize = 64;
/// Extension des paquets d'effets.
pub const EXTENSION: &str = "rpfx";

#[derive(Default)]
struct Registre {
    effets: Vec<Rc<EffetPerso>>,
    /// Fichiers `.rpfx` ignorés au dernier chargement.
    ignores: usize,
}

thread_local! {
    static REGISTRE: RefCell<Registre> = RefCell::new(Registre::default());
}

/// Dossier des effets perso.
pub fn dossier() -> PathBuf {
    config::chemin_dossier().join("effets")
}

/// Effet installé portant cet identifiant.
pub fn trouver(id: &IdPerso) -> Option<Rc<EffetPerso>> {
    REGISTRE.with(|r| {
        r.try_borrow()
            .ok()
            .and_then(|r| r.effets.iter().find(|e| e.id() == id).cloned())
    })
}

/// Effets installés (ordre du dossier).
pub fn effets() -> Vec<Rc<EffetPerso>> {
    REGISTRE.with(|r| r.try_borrow().map(|r| r.effets.clone()).unwrap_or_default())
}

/// Nombre d'effets installés.
pub fn nombre() -> usize {
    REGISTRE.with(|r| r.try_borrow().map(|r| r.effets.len()).unwrap_or(0))
}

/// Fichiers ignorés au dernier chargement.
pub fn ignores() -> usize {
    REGISTRE.with(|r| r.try_borrow().map(|r| r.ignores).unwrap_or(0))
}

/// Vrai si `nom` a l'extension `.rpfx` (casse ignorée).
pub fn extension_rpfx(chemin: &Path) -> bool {
    chemin
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

/// `FILE_ATTRIBUTE_REPARSE_POINT`.
const ATTRIBUT_POINT_ANALYSE: u32 = 0x400;

/// Vrai si les métadonnées désignent un point d'analyse Windows (lien,
/// jonction, fichier de fournisseur cloud...).
fn point_analyse(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & ATTRIBUT_POINT_ANALYSE != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

/// Lit un fichier ordinaire (ni lien ni dossier) d'au plus
/// [`TAILLE_MAX_PAQUET`] octets. Le genre est vérifié sur le chemin (sans
/// suivre de lien) PUIS sur le fichier réellement ouvert.
/// `refuser_points_analyse` : refuse aussi tout point d'analyse Windows
/// (dossier des effets installés, que RustPiz écrit lui-même) ; à l'import,
/// seuls les liens sont refusés, pour accepter les fichiers OneDrive « à la
/// demande » (points d'analyse de fournisseur cloud).
pub fn lire_paquet(chemin: &Path, refuser_points_analyse: bool) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(chemin).map_err(|e| format!("lecture impossible : {e}"))?;
    let genre = meta.file_type();
    if genre.is_symlink() || !genre.is_file() {
        return Err("ce n'est pas un fichier ordinaire (dossier ou lien refusé)".into());
    }
    if refuser_points_analyse && point_analyse(&meta) {
        return Err("point d'analyse Windows (lien, jonction...) refusé".into());
    }
    if meta.len() > TAILLE_MAX_PAQUET as u64 {
        return Err(format!(
            "fichier de {} octets (maximum {TAILLE_MAX_PAQUET} octets)",
            meta.len()
        ));
    }
    let fichier = File::open(chemin).map_err(|e| format!("ouverture impossible : {e}"))?;
    // Le chemin a pu être remplacé entre les deux appels : on revérifie le
    // fichier ouvert.
    let ouvert = fichier
        .metadata()
        .map_err(|e| format!("lecture impossible : {e}"))?;
    if !ouvert.is_file() || (refuser_points_analyse && point_analyse(&ouvert)) {
        return Err("ce n'est pas un fichier ordinaire (dossier ou lien refusé)".into());
    }
    if ouvert.len() > TAILLE_MAX_PAQUET as u64 {
        return Err(format!(
            "fichier de {} octets (maximum {TAILLE_MAX_PAQUET} octets)",
            ouvert.len()
        ));
    }
    let mut octets = Vec::with_capacity(ouvert.len() as usize);
    fichier
        .take(TAILLE_MAX_PAQUET as u64 + 1)
        .read_to_end(&mut octets)
        .map_err(|e| format!("lecture impossible : {e}"))?;
    if octets.len() > TAILLE_MAX_PAQUET {
        return Err(format!("fichier de plus de {TAILLE_MAX_PAQUET} octets"));
    }
    Ok(octets)
}

/// Charge un fichier du dossier (nom de fichier = `<id>.rpfx`).
fn charger_fichier(chemin: &Path, nom_fichier: &str) -> Result<EffetPerso, String> {
    let octets = lire_paquet(chemin, true)?;
    let valide = validation::analyser(&octets).map_err(|e| e.to_string())?;
    let attendu = valide.manifeste.id().nom_fichier();
    if !nom_fichier.eq_ignore_ascii_case(&attendu) {
        return Err(format!(
            "le fichier doit s'appeler « {attendu} » (identifiant de son effet.toml)"
        ));
    }
    let empreinte = crate::maj::empreinte::sha256(&octets)
        .map_err(|e| format!("empreinte SHA-256 impossible : {e}"))?;
    Ok(EffetPerso {
        valide,
        empreinte,
        chemin: chemin.to_path_buf(),
    })
}

/// Relit le dossier des effets perso et remplace le registre.
pub fn recharger() {
    let dossier = dossier();
    let mut effets: Vec<Rc<EffetPerso>> = Vec::new();
    let mut ignores = 0usize;
    match fs::read_dir(&dossier) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => logging::avertir(&format!(
            "Effets perso : dossier des effets illisible ({e}) — aucun effet perso chargé."
        )),
        Ok(entrees) => {
            // Noms triés : ordre de chargement déterministe.
            let mut noms: Vec<(String, PathBuf)> = Vec::new();
            for entree in entrees.flatten() {
                let chemin = entree.path();
                if !extension_rpfx(&chemin) {
                    // `*.rpfx.tmp` (écriture interrompue) et autres : ignorés.
                    continue;
                }
                match entree.file_name().to_str() {
                    Some(n) => noms.push((n.to_string(), chemin)),
                    None => {
                        logging::avertir(
                            "Effet perso ignoré : nom de fichier non Unicode — renommez-le.",
                        );
                        ignores += 1;
                    }
                }
            }
            noms.sort();
            for (rang, (nom, chemin)) in noms.into_iter().enumerate() {
                if rang >= EFFETS_MAX {
                    logging::avertir(&format!(
                        "Effet perso ignoré : {nom} — plus de {EFFETS_MAX} fichiers .rpfx dans le \
                         dossier des effets."
                    ));
                    ignores += 1;
                    continue;
                }
                match charger_fichier(&chemin, &nom) {
                    Ok(e) if effets.iter().any(|x| x.id() == e.id()) => {
                        logging::avertir(&format!(
                            "Effet perso ignoré : {nom} — identifiant « {} » déjà chargé.",
                            e.id().as_str()
                        ));
                        ignores += 1;
                    }
                    Ok(e) => {
                        logging::info(&format!(
                            "Effet perso chargé : {nom} — perso:{} « {} » v{}{}, SHA-256 {}.",
                            e.id().as_str(),
                            e.nom(),
                            e.valide.manifeste.version_texte(),
                            if e.valide.shader.is_some() {
                                ", avec shader"
                            } else {
                                ""
                            },
                            e.empreinte_hex()
                        ));
                        effets.push(Rc::new(e));
                    }
                    Err(raison) => {
                        logging::avertir(&format!(
                            "Effet perso ignoré : {nom} — {}",
                            texte_journal(&raison)
                        ));
                        ignores += 1;
                    }
                }
            }
        }
    }
    logging::info(&format!(
        "Effets perso : {} chargé(s), {ignores} ignoré(s).",
        effets.len()
    ));
    let remplace = REGISTRE.with(|r| match r.try_borrow_mut() {
        Ok(mut r) => {
            r.effets = effets;
            r.ignores = ignores;
            true
        }
        Err(_) => false,
    });
    if !remplace {
        logging::avertir("Effets perso : registre occupé, rechargement non appliqué.");
    }
}
