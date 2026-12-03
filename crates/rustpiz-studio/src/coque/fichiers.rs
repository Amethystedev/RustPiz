//! Entrées-sorties de fichiers (Win32) : lecture bornée d'un `.rpfx`,
//! écriture ATOMIQUE, boîtes « Ouvrir » / « Enregistrer sous », dossier
//! `%APPDATA%` (Roaming) et dossier d'installation des effets de RustPiz.
//!
//! Contenu NON FIABLE : un fichier ouvert n'est lu qu'après contrôle de sa
//! taille (au plus la taille maximale d'un paquet, 1 Mio, vérifiée AVANT la
//! lecture puis sur le fichier ouvert, et la lecture elle-même est bornée),
//! puis confié à `Document::ouvrir` (lecteur du format, sans panique).
//!
//! Écriture atomique : fichier temporaire dans le MÊME dossier (création
//! exclusive), écriture, `sync_all`, puis `MoveFileExW(REPLACE_EXISTING |
//! WRITE_THROUGH)` ; en cas d'échec le temporaire est supprimé et la cible
//! reste intacte. Refus : cible qui est un lien, une jonction ou un dossier,
//! nom de fichier invalide ou réservé, cible en lecture seule.

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rustpiz_rpfx::paquet::TAILLE_MAX_PAQUET;
use rustpiz_studio::fichiers::{avec_extension_rpfx, chemin_temporaire, verifier_nom_fichier};
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OFN_DONTADDTORECENT, OFN_ENABLESIZING, OFN_EXPLORER, OFN_FILEMUSTEXIST,
    OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_NOREADONLYRETURN, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Shell::{SHGetKnownFolderPath, FOLDERID_RoamingAppData, KF_FLAG_DEFAULT};

/// `FILE_ATTRIBUTE_REPARSE_POINT` et `FILE_ATTRIBUTE_READONLY`.
const ATTRIBUT_POINT_ANALYSE: u32 = 0x400;
const ATTRIBUT_LECTURE_SEULE: u32 = 0x1;
/// Taille du tampon des boîtes de fichiers (caractères UTF-16).
const TAMPON_CHEMIN: usize = 32_768;

/// Chaîne large terminée par NUL.
fn large_os(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

/// Dossier `%APPDATA%` (Roaming) de l'utilisateur, par l'API du shell.
pub(crate) fn dossier_appdata() -> Result<PathBuf, String> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, None)
            .map_err(|e| format!("dossier AppData introuvable ({e})"))?;
        let chemin = p.to_string().map(PathBuf::from);
        CoTaskMemFree(Some(p.0 as *const core::ffi::c_void));
        chemin.map_err(|_| "dossier AppData illisible".to_string())
    }
}

/// Vrai si les métadonnées désignent un lien symbolique ou une jonction
/// (std range les jonctions parmi les liens sous Windows).
fn est_lien(m: &fs::Metadata) -> bool {
    m.file_type().is_symlink()
}

/// Lit un fichier `.rpfx` : fichier ordinaire (ni dossier ni lien), au plus
/// [`TAILLE_MAX_PAQUET`] octets (taille vérifiée AVANT la lecture, puis sur
/// le fichier ouvert, et lecture bornée). Les fichiers OneDrive « à la
/// demande » (points d'analyse non liens) sont acceptés.
pub(crate) fn lire_fichier(chemin: &Path) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(chemin).map_err(|e| format!("lecture impossible : {e}"))?;
    if est_lien(&meta) || !meta.is_file() {
        return Err("ce n'est pas un fichier ordinaire (dossier ou lien refusé)".into());
    }
    let trop = |n: u64| format!("fichier de {n} octets : un effet fait au plus {TAILLE_MAX_PAQUET} octets");
    if meta.len() > TAILLE_MAX_PAQUET as u64 {
        return Err(trop(meta.len()));
    }
    let fichier = fs::File::open(chemin).map_err(|e| format!("ouverture impossible : {e}"))?;
    let ouvert = fichier.metadata().map_err(|e| format!("lecture impossible : {e}"))?;
    if !ouvert.is_file() {
        return Err("ce n'est pas un fichier ordinaire".into());
    }
    if ouvert.len() > TAILLE_MAX_PAQUET as u64 {
        return Err(trop(ouvert.len()));
    }
    let mut octets = Vec::with_capacity(ouvert.len() as usize);
    fichier.take(TAILLE_MAX_PAQUET as u64 + 1).read_to_end(&mut octets).map_err(|e| format!("lecture impossible : {e}"))?;
    if octets.len() > TAILLE_MAX_PAQUET {
        return Err(format!("fichier de plus de {TAILLE_MAX_PAQUET} octets"));
    }
    Ok(octets)
}

/// Jeton du nom du fichier temporaire (heure, processus, compteur).
fn jeton() -> u64 {
    static COMPTEUR: AtomicU64 = AtomicU64::new(0);
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    n ^ ((std::process::id() as u64) << 32) ^ COMPTEUR.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// Contrôle d'une cible existante. `refuser_points_analyse` : refuse aussi
/// tout point d'analyse (dossier des effets de RustPiz, qui les ignore).
fn verifier_cible(cible: &Path, refuser_points_analyse: bool) -> Result<(), String> {
    match fs::symlink_metadata(cible) {
        Ok(m) => {
            if est_lien(&m) || m.is_dir() || (refuser_points_analyse && m.file_attributes() & ATTRIBUT_POINT_ANALYSE != 0) {
                return Err("la destination est un lien, une jonction ou un dossier : refusée".into());
            }
            if m.file_attributes() & ATTRIBUT_LECTURE_SEULE != 0 {
                return Err("la destination est en lecture seule".into());
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("destination illisible : {e}")),
    }
}

/// Écrit `octets` dans `cible` de façon ATOMIQUE (voir l'en-tête).
///
/// Remarque : après un arrêt brutal (coupure, processus tué), des fichiers
/// temporaires `~*.tmp` peuvent subsister dans le dossier de destination.
/// Ils sont ignorés par RustPiz (seuls les `.rpfx` sont lus) et ne sont pas
/// purgés automatiquement.
pub(crate) fn ecrire_atomique(cible: &Path, octets: &[u8], refuser_points_analyse: bool) -> Result<(), String> {
    let nom = cible.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    verifier_nom_fichier(&nom)?;
    let dossier = cible.parent().filter(|p| !p.as_os_str().is_empty()).ok_or("dossier de destination absent")?;
    let meta_dossier = fs::metadata(dossier).map_err(|e| format!("dossier de destination inaccessible : {e}"))?;
    if !meta_dossier.is_dir() {
        return Err("le dossier de destination n'est pas un dossier".into());
    }
    verifier_cible(cible, refuser_points_analyse)?;
    let temporaire = chemin_temporaire(cible, jeton()).ok_or("nom de fichier temporaire impossible")?;
    let ecrit = (|| -> std::io::Result<()> {
        let mut f = OpenOptions::new().write(true).create_new(true).open(&temporaire)?;
        f.write_all(octets)?;
        f.sync_all()
    })();
    if let Err(e) = ecrit {
        let _ = fs::remove_file(&temporaire);
        return Err(format!("écriture impossible : {e}"));
    }
    let (source, destination) = (large_os(&temporaire), large_os(cible));
    let remplace = unsafe {
        MoveFileExW(PCWSTR(source.as_ptr()), PCWSTR(destination.as_ptr()), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)
    };
    if let Err(e) = remplace {
        let _ = fs::remove_file(&temporaire);
        return Err(format!("remplacement du fichier impossible ({e})"));
    }
    Ok(())
}

/// Vérifie (et crée si absent) un dossier : doit être un vrai dossier, ni
/// lien ni jonction ni point d'analyse.
pub(crate) fn assurer_dossier(dossier: &Path) -> Result<(), String> {
    let verifier = |m: &fs::Metadata| -> Result<(), String> {
        if est_lien(m) || m.file_attributes() & ATTRIBUT_POINT_ANALYSE != 0 {
            return Err(format!("{} est un lien ou une jonction : refusé", dossier.display()));
        }
        if !m.is_dir() {
            return Err(format!("{} n'est pas un dossier", dossier.display()));
        }
        Ok(())
    };
    match fs::symlink_metadata(dossier) {
        Ok(m) => verifier(&m),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(dossier).map_err(|e| format!("création de {} impossible : {e}", dossier.display()))?;
            let m = fs::symlink_metadata(dossier).map_err(|e| format!("{} illisible : {e}", dossier.display()))?;
            verifier(&m)
        }
        Err(e) => Err(format!("{} illisible : {e}", dossier.display())),
    }
}

/// Boîte « Ouvrir » ou « Enregistrer sous » ; COM en STA autour de l'appel
/// (comme RustPiz). `None` : annulation ou échec.
unsafe fn boite_fichier(hwnd: HWND, enregistrer: bool, propose: &str) -> Option<PathBuf> {
    let mut tampon = vec![0u16; TAMPON_CHEMIN];
    for (i, c) in propose.encode_utf16().take(TAMPON_CHEMIN - 1).enumerate() {
        tampon[i] = c;
    }
    let filtre: Vec<u16> = "Effets RustPiz (*.rpfx)\0*.rpfx\0\0".encode_utf16().collect();
    let commun = OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY | OFN_DONTADDTORECENT | OFN_EXPLORER | OFN_ENABLESIZING;
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filtre.as_ptr()),
        nFilterIndex: 1,
        lpstrFile: PWSTR(tampon.as_mut_ptr()),
        nMaxFile: TAMPON_CHEMIN as u32,
        lpstrDefExt: w!("rpfx"),
        lpstrTitle: if enregistrer { w!("Enregistrer l'effet") } else { w!("Ouvrir un effet RustPiz") },
        Flags: if enregistrer { commun | OFN_OVERWRITEPROMPT | OFN_NOREADONLYRETURN } else { commun | OFN_FILEMUSTEXIST },
        ..Default::default()
    };
    let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    let choisi = if enregistrer { GetSaveFileNameW(&mut ofn).as_bool() } else { GetOpenFileNameW(&mut ofn).as_bool() };
    // Annulation (0) ou échec de la boîte : rien n'est ouvert ni écrit.
    let echec = if choisi { 0 } else { CommDlgExtendedError().0 };
    // S_OK / S_FALSE équilibrés ; RPC_E_CHANGED_MODE (autre modèle) : rien.
    if com.is_ok() {
        CoUninitialize();
    }
    if !choisi {
        if echec != 0 {
            super::principale::noter_message(&format!("Boîte de fichiers en échec (code {echec:#x})."), super::etat::Gravite::Erreur);
        }
        return None;
    }
    let fin = tampon.iter().position(|c| *c == 0).unwrap_or(tampon.len());
    (fin > 0).then(|| PathBuf::from(OsString::from_wide(&tampon[..fin])))
}

/// Boîte « Ouvrir » (fichiers `.rpfx`).
pub(crate) unsafe fn choisir_ouverture(hwnd: HWND) -> Option<PathBuf> {
    boite_fichier(hwnd, false, "")
}

/// Boîte « Enregistrer sous » ; l'extension `.rpfx` est imposée (ajoutée
/// si l'utilisateur en a tapé une autre). Renvoie aussi vrai si
/// l'extension a été AJOUTÉE (la confirmation d'écrasement de la boîte ne
/// portait alors pas sur ce nom).
pub(crate) unsafe fn choisir_enregistrement(hwnd: HWND, propose: &str) -> Option<(PathBuf, bool)> {
    let choisi = boite_fichier(hwnd, true, propose)?;
    let final_ = avec_extension_rpfx(&choisi);
    let ajoutee = final_ != choisi;
    Some((final_, ajoutee))
}
