//! Téléchargement au démarrage des fichiers de langue plus récents que ceux
//! de `%APPDATA%\RustPiz\langues` (ou que les copies embarquées). Même
//! réglage que la mise à jour (`verifier_mises_a_jour`).
//!
//! Fil détaché, journal seulement : ni boîte ni notification. Les nouveaux
//! textes sont pris au prochain démarrage ou par « Recharger la
//! configuration ». Aucun nouvel essai avant le prochain démarrage.
//! Règles et adresses : module pur `liste_langues`.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
    FILE_SHARE_WRITE,
};

use super::liste_langues::{self as regles, Distant, Local};
use super::{empreinte, http, ARRET};
use crate::{langue, logging};

/// Échéance de l'ensemble (liste et fichiers).
const ECHEANCE_GLOBALE: Duration = Duration::from_secs(120);

/// Lance la vérification des fichiers de langue dans un fil détaché
/// (appelée une fois, au démarrage).
pub fn demarrer() {
    let fil = std::thread::Builder::new().name("rustpiz-langues".into()).spawn(|| {
        if catch_unwind(AssertUnwindSafe(actualiser)).is_err() {
            logging::erreur("Langues : erreur interne pendant la vérification (voir PANIQUE ci-dessus).");
        }
    });
    if let Err(e) = fil {
        logging::erreur(&format!("Langues : fil de vérification non créé ({e})."));
    }
}

fn actualiser() {
    let echeance = Instant::now() + ECHEANCE_GLOBALE;
    let Some(adresse) = regles::adresse_liste() else {
        return;
    };
    let session = match http::Session::ouvrir() {
        Ok(s) => s,
        Err(e) => return logging::info(&format!("Langues : vérification impossible ({e}).")),
    };
    let json = match session.obtenir_texte(&adresse, regles::TAILLE_MAX_LISTE, &ARRET, echeance) {
        Ok(json) => json,
        Err(e) => return logging::info(&format!("Langues : vérification impossible ({e}).")),
    };
    let fichiers = match regles::analyser_liste(&json) {
        Ok(f) => f,
        Err(raison) => return logging::avertir(&format!("Langues : liste ignorée ({raison}).")),
    };

    let dossier = langue::dossier();
    let (mut recus, mut echecs) = (0u32, 0u32);
    for distant in &fichiers {
        if ARRET.load(Ordering::SeqCst) || Instant::now() >= echeance {
            return logging::info("Langues : vérification interrompue (arrêt ou délai dépassé).");
        }
        match traiter(&session, &dossier, distant, echeance) {
            Ok(true) => {
                recus += 1;
                logging::info(&format!(
                    "Langues : {}.json téléchargé (pris en compte au prochain démarrage ou par « Recharger la \
                     configuration »).",
                    distant.code
                ));
            }
            Ok(false) => {}
            Err(raison) => {
                echecs += 1;
                logging::avertir(&format!("Langues : {}.json ignoré ({raison}).", distant.code));
            }
        }
    }
    logging::info(&format!(
        "Langues : {} fichier(s) publié(s), {recus} téléchargé(s), {echecs} ignoré(s).",
        fichiers.len()
    ));
}

/// Télécharge `distant` s'il diffère de la référence locale ; vrai s'il a
/// été écrit.
fn traiter(session: &http::Session, dossier: &Path, distant: &Distant, echeance: Instant) -> Result<bool, String> {
    let chemin = dossier.join(format!("{}.json", distant.code));
    let local = lire_local(&chemin).map_err(|e| format!("lecture locale : {e}"))?;
    if !regles::a_telecharger(distant, &local, empreinte::sha1)? {
        return Ok(false);
    }
    let adresse = regles::adresse_fichier(&distant.code).ok_or("code de langue non admis")?;
    let contenu = session
        .obtenir_texte(&adresse, regles::TAILLE_MAX_FICHIER, &ARRET, echeance)
        .map_err(|e| e.to_string())?;
    regles::verifier_contenu(distant, &contenu, empreinte::sha1)?;
    ecrire(dossier, &chemin, &contenu).map_err(|e| format!("écriture : {e}"))?;
    Ok(true)
}

fn refus(raison: &str) -> io::Error {
    io::Error::other(raison.to_string())
}

fn reparse(infos: &fs::Metadata) -> bool {
    infos.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
}

/// Ouvre l'entrée elle-même : un lien ou un point de reparse n'est pas suivi.
fn ouvrir_sans_suivre(chemin: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        // Sans FILE_SHARE_DELETE : l'entrée ne peut être ni renommée ni
        // remplacée tant qu'elle est ouverte.
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(chemin)
}

/// Fichier local (absent : [`Local::Absent`] ; lien, dossier ou illisible :
/// erreur, rien n'est remplacé).
fn lire_local(chemin: &Path) -> io::Result<Local> {
    let fichier = match ouvrir_sans_suivre(chemin) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Local::Absent),
        Err(e) => return Err(e),
    };
    let infos = fichier.metadata()?;
    if reparse(&infos) || !infos.is_file() {
        return Err(refus("lien, point de reparse ou dossier à la place du fichier"));
    }
    let mut contenu = Vec::new();
    fichier.take(regles::TAILLE_MAX_FICHIER as u64 + 1).read_to_end(&mut contenu)?;
    Ok(if contenu.len() > regles::TAILLE_MAX_FICHIER { Local::TropGros } else { Local::Contenu(contenu) })
}

/// Écriture atomique : fichier temporaire neuf, puis remplacement.
fn ecrire(dossier: &Path, chemin: &Path, contenu: &[u8]) -> io::Result<()> {
    fs::create_dir_all(dossier)?;
    // Tenu ouvert jusqu'à la fin : le dossier vérifié reste celui écrit.
    let tenu = ouvrir_sans_suivre(dossier)?;
    let infos = tenu.metadata()?;
    if reparse(&infos) || !infos.is_dir() {
        return Err(refus("le dossier des langues est un lien ou un point de reparse"));
    }
    let temporaire = chemin.with_extension("json.tmp");
    // Reste d'une écriture interrompue (un lien est supprimé, pas sa cible).
    match fs::remove_file(&temporaire) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let resultat = (|| {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(&temporaire)?;
        f.write_all(contenu)?;
        f.sync_all()?;
        drop(f);
        // Remplace l'entrée `chemin` (contrôlée par `lire_local`).
        fs::rename(&temporaire, chemin)
    })();
    if resultat.is_err() {
        let _ = fs::remove_file(&temporaire);
    }
    resultat
}
