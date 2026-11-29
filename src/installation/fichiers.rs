//! Opérations sur les fichiers de l'installation (v0.7.1) : identité des
//! fichiers, dossier `C:\scripts`, copie vérifiée et remplacement de la
//! cible, suppression sûre de l'ancien exécutable.
//!
//! Règles :
//! - les fichiers sont comparés par IDENTITÉ (volume + index de fichier,
//!   128 bits si disponible), jamais par leur nom (casse, noms courts 8.3,
//!   préfixe `\\?\` sans effet) ;
//! - aucune écriture à travers un lien : `C:\scripts` peut être modifiable
//!   par d'autres comptes et le temporaire a un nom fixe ; une entrée
//!   préexistante à ce nom est supprimée ELLE-MÊME (lien non suivi), puis la
//!   copie est créée par `CopyFileW(bFailIfExists = TRUE)` et vérifiée sans
//!   suivre les liens (fichier ordinaire, distinct de la source, contenu
//!   identique) ; aucun nettoyage ne peut supprimer la source ;
//! - en cas de doute (lecture impossible), une erreur est renvoyée : jamais
//!   de supposition destructive.

use std::fmt;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::Path;

use windows::core::{Error, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_INVALID_FUNCTION,
    ERROR_INVALID_PARAMETER, ERROR_LOCK_VIOLATION, ERROR_NOT_SUPPORTED, ERROR_PATH_NOT_FOUND,
    ERROR_SHARING_VIOLATION, GENERIC_READ, GENERIC_WRITE, HANDLE,
};
use windows::Win32::Storage::FileSystem::{
    CopyFileW, CreateFileW, FileBasicInfo, FileDispositionInfo, FileDispositionInfoEx, FileIdInfo,
    FileRenameInfo, GetFileInformationByHandle, GetFileInformationByHandleEx, MoveFileExW, ReOpenFile,
    SetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, CREATE_NEW, DELETE, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_REPARSE_POINT, FILE_BASIC_INFO, FILE_DISPOSITION_FLAG_DELETE,
    FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE, FILE_DISPOSITION_FLAG_POSIX_SEMANTICS,
    FILE_DISPOSITION_INFO, FILE_DISPOSITION_INFO_EX, FILE_DISPOSITION_INFO_EX_FLAGS,
    FILE_FLAGS_AND_ATTRIBUTES,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO, FILE_READ_ATTRIBUTES,
    FILE_RENAME_INFO, FILE_WRITE_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_MODE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, OPEN_EXISTING,
};

use super::decision::{
    chemin_ancien_acceptable, chemin_cible, chemin_temporaire, chemin_win32, code_reessayable,
    contenus_identiques, decision_lecture_seule, decision_suppression, delai_reessai_ms,
    BudgetReessais, Emplacement, FaitsSuppression, LectureSeule, RefusSuppression,
    DOSSIER_CIBLE,
};
use super::protocole::IdFichier;
use super::transaction::{
    tampon_renommage, FaitsFichier, Residu, RENOMMAGE_DECALAGE_LONGUEUR, RENOMMAGE_DECALAGE_NOM,
    RENOMMAGE_DECALAGE_RACINE, RENOMMAGE_DECALAGE_REMPLACER, RENOMMAGE_TAILLE_STRUCTURE,
};
use crate::logging;
use crate::maj::binaire;
use crate::maj::version::Version;

/// Erreur d'une opération sur les fichiers.
#[derive(Debug)]
pub enum ErreurFichier {
    /// Appel Windows en échec.
    Windows { operation: &'static str, chemin: String, erreur: Error },
    /// Lecture en échec.
    Io { operation: &'static str, chemin: String, erreur: io::Error },
    /// L'exécutable en cours est introuvable.
    ExeIntrouvable(String),
    /// `C:\scripts` est un lien / point de reparse, ou n'est pas un dossier.
    DossierLien,
    /// Création de `C:\scripts` impossible.
    CreationDossier(io::Error),
    /// La cible est un dossier ou un lien (jamais remplacée).
    CibleInvalide,
    /// L'entrée au nom du temporaire ne peut pas être supprimée sans risque.
    TemporaireRefuse(&'static str),
    /// La copie n'est pas un fichier ordinaire ou diffère de la source.
    CopieDifferente(&'static str),
    /// Après le remplacement, la cible n'est pas la copie vérifiée.
    CibleNonConforme,
    /// La cible existante est en lecture seule et l'attribut n'a pas été
    /// retiré (raison).
    CibleLectureSeule(String),
    /// Suppression de l'ancien exécutable refusée.
    Refus(RefusSuppression),
    /// Mise à jour (v0.8.0) : fichier tenu non conforme (raison).
    NonConforme(String),
}

/// Code Win32 d'une erreur Windows (HRESULT 0x8007xxxx), sinon le HRESULT.
fn code_win32(e: &Error) -> u32 {
    let h = e.code().0 as u32;
    if h & 0xFFFF_0000 == 0x8007_0000 {
        h & 0xFFFF
    } else {
        h
    }
}

/// Vrai si l'erreur signifie « fichier ou chemin absent ».
fn est_absent(e: &Error) -> bool {
    let code = code_win32(e);
    code == ERROR_FILE_NOT_FOUND.0 || code == ERROR_PATH_NOT_FOUND.0
}

impl ErreurFichier {
    /// Vrai si l'erreur peut venir d'un fichier en cours d'utilisation par
    /// un autre programme (ou une autre session).
    pub fn fichier_utilise(&self) -> bool {
        let code = match self {
            ErreurFichier::Windows { erreur, .. } => code_win32(erreur),
            ErreurFichier::Io { erreur, .. } => erreur.raw_os_error().unwrap_or(0) as u32,
            _ => return false,
        };
        code == ERROR_SHARING_VIOLATION.0 || code == ERROR_ACCESS_DENIED.0 || code == ERROR_LOCK_VIOLATION.0
    }

    /// Vrai si l'appel a échoué parce que la destination d'un renommage
    /// existe déjà (`ERROR_ALREADY_EXISTS` / `ERROR_FILE_EXISTS`).
    pub fn destination_existe(&self) -> bool {
        match self {
            ErreurFichier::Windows { erreur, .. } => matches!(code_win32(erreur), 80 | 183),
            _ => false,
        }
    }

    /// Vrai si un réessai a un sens (erreur d'E/S ; jamais pour un refus).
    fn transitoire(&self) -> bool {
        matches!(self, ErreurFichier::Windows { .. } | ErreurFichier::Io { .. })
    }
}

impl fmt::Display for ErreurFichier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErreurFichier::Windows { operation, chemin, erreur } => write!(
                f,
                "{operation} « {chemin} » : {} ({:#010x})",
                erreur.message(),
                erreur.code().0 as u32
            ),
            ErreurFichier::Io { operation, chemin, erreur } => {
                write!(f, "{operation} « {chemin} » : {erreur}")
            }
            ErreurFichier::ExeIntrouvable(d) => write!(f, "exécutable en cours introuvable ({d})"),
            ErreurFichier::DossierLien => {
                write!(f, "{DOSSIER_CIBLE} est un lien, une jonction ou n'est pas un dossier")
            }
            ErreurFichier::CreationDossier(e) => write!(f, "création de {DOSSIER_CIBLE} : {e}"),
            ErreurFichier::CibleInvalide => {
                write!(f, "{} est un dossier ou un lien", chemin_cible())
            }
            ErreurFichier::TemporaireRefuse(r) => {
                write!(f, "entrée existante « {} » non supprimée : {r}", chemin_temporaire())
            }
            ErreurFichier::CopieDifferente(r) => write!(f, "copie vérifiée en échec : {r}"),
            ErreurFichier::CibleNonConforme => write!(
                f,
                "{} n'est pas la copie vérifiée après le remplacement",
                chemin_cible()
            ),
            ErreurFichier::CibleLectureSeule(r) => write!(
                f,
                "{} est en lecture seule et cet attribut n'a pas été retiré ({r}) ; retirez \
                 l'attribut « Lecture seule » de ce fichier (Propriétés) puis réessayez",
                chemin_cible()
            ),
            ErreurFichier::Refus(r) => write!(f, "suppression refusée : {r}"),
            ErreurFichier::NonConforme(r) => f.write_str(r),
        }
    }
}

/// Chaîne large terminée par NUL d'un chemin (sans perte : `OsStr`), pour
/// un appel Win32 direct : préfixe `\\?\` remis au-delà de 248 unités
/// (`decision::chemin_win32` ; le manifeste n'a pas `longPathAware`).
fn large_chemin(p: &Path) -> Vec<u16> {
    let brut: Vec<u16> = p.as_os_str().encode_wide().collect();
    let mut v = chemin_win32(&brut);
    v.push(0);
    v
}

/// Comme [`large_chemin`], pour un texte (ancien exécutable, chemin long
/// possible ; les chemins de `C:\scripts` sont courts et inchangés).
fn large_win32(t: &str) -> Vec<u16> {
    let mut v = chemin_win32(&t.encode_utf16().collect::<Vec<u16>>());
    v.push(0);
    v
}

/// Chaîne large terminée par NUL d'un texte.
fn large(t: &str) -> Vec<u16> {
    t.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Poignée fermée à la destruction.
struct Poignee(HANDLE);

impl Drop for Poignee {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Identité d'un fichier.
#[derive(Debug, Clone, Copy)]
pub struct Identite {
    volume: u32,
    index: u64,
    /// Identifiant 128 bits (`FileIdInfo`), si disponible.
    etendue: Option<(u64, [u8; 16])>,
    attributs: u32,
    /// Nombre de noms (liens durs) du fichier.
    liens: u32,
}

impl Identite {
    /// Même fichier (identifiant 128 bits si les deux l'ont, sinon volume +
    /// index 64 bits).
    pub fn meme_fichier(&self, autre: &Identite) -> bool {
        match (self.etendue, autre.etendue) {
            (Some(a), Some(b)) => a == b,
            _ => self.volume == autre.volume && self.index == autre.index,
        }
    }

    pub fn point_de_reparse(&self) -> bool {
        self.attributs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
    }

    pub fn repertoire(&self) -> bool {
        self.attributs & FILE_ATTRIBUTE_DIRECTORY.0 != 0
    }

    /// Fichier ordinaire (ni dossier ni point de reparse).
    pub fn ordinaire(&self) -> bool {
        !self.point_de_reparse() && !self.repertoire()
    }

    /// Identité transmise par le protocole de relance (v0.8.0).
    pub fn id_fichier(&self) -> IdFichier {
        IdFichier::depuis_parties(self.volume, self.index, self.etendue)
    }

    /// Nombre de noms (liens durs).
    pub fn liens(&self) -> u32 {
        self.liens
    }
}

/// Ouvre `chemin` (chaîne large terminée par NUL).
unsafe fn ouvrir(
    chemin: &[u16],
    acces: u32,
    partage: FILE_SHARE_MODE,
    drapeaux: FILE_FLAGS_AND_ATTRIBUTES,
) -> windows::core::Result<HANDLE> {
    CreateFileW(PCWSTR(chemin.as_ptr()), acces, partage, None, OPEN_EXISTING, drapeaux, None)
}

/// Identité du fichier ouvert par `h`.
unsafe fn identite_poignee(h: HANDLE) -> windows::core::Result<Identite> {
    let mut infos = BY_HANDLE_FILE_INFORMATION::default();
    GetFileInformationByHandle(h, &mut infos)?;
    let mut id = FILE_ID_INFO::default();
    let etendue = GetFileInformationByHandleEx(
        h,
        FileIdInfo,
        &mut id as *mut FILE_ID_INFO as *mut core::ffi::c_void,
        std::mem::size_of::<FILE_ID_INFO>() as u32,
    )
    .ok()
    .map(|_| (id.VolumeSerialNumber, id.FileId.Identifier));
    Ok(Identite {
        volume: infos.dwVolumeSerialNumber,
        index: (u64::from(infos.nFileIndexHigh) << 32) | u64::from(infos.nFileIndexLow),
        etendue,
        attributs: infos.dwFileAttributes,
        liens: infos.nNumberOfLinks,
    })
}

/// Identité de `chemin` (`None` : absent). `suivre_liens` : identité du
/// fichier pointé (sinon celle du lien lui-même).
unsafe fn identite_large(
    chemin: &[u16],
    affichage: &str,
    suivre_liens: bool,
) -> Result<Option<Identite>, ErreurFichier> {
    let drapeaux = if suivre_liens {
        FILE_FLAG_BACKUP_SEMANTICS
    } else {
        FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT
    };
    let partage = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let h = match ouvrir(chemin, FILE_READ_ATTRIBUTES.0, partage, drapeaux) {
        Ok(h) => Poignee(h),
        Err(e) if est_absent(&e) => return Ok(None),
        Err(erreur) => {
            return Err(ErreurFichier::Windows {
                operation: "ouverture",
                chemin: affichage.to_string(),
                erreur,
            })
        }
    };
    identite_poignee(h.0).map(Some).map_err(|erreur| ErreurFichier::Windows {
        operation: "identité",
        chemin: affichage.to_string(),
        erreur,
    })
}

/// Identité d'un texte de chemin.
fn identite_texte(chemin: &str, suivre_liens: bool) -> Result<Option<Identite>, ErreurFichier> {
    unsafe { identite_large(&large(chemin), chemin, suivre_liens) }
}

/// Identité de l'exécutable en cours (liens suivis : le fichier réel).
pub fn identite_courant(courant: &Path) -> Result<Identite, ErreurFichier> {
    let affichage = courant.to_string_lossy();
    match unsafe { identite_large(&large_chemin(courant), &affichage, true)? } {
        Some(id) => Ok(id),
        None => Err(ErreurFichier::ExeIntrouvable(affichage.into_owned())),
    }
}

/// Vérifie `C:\scripts` : vrai s'il existe (dossier ordinaire). Absent :
/// créé si `creer`, sinon faux. Lien, jonction ou fichier : erreur.
pub fn verifier_dossier_cible(creer: bool) -> Result<bool, ErreurFichier> {
    match identite_texte(DOSSIER_CIBLE, false)? {
        Some(id) if id.repertoire() && !id.point_de_reparse() => Ok(true),
        Some(_) => Err(ErreurFichier::DossierLien),
        None if !creer => Ok(false),
        None => {
            match std::fs::create_dir(DOSSIER_CIBLE) {
                Ok(()) => logging::info(&format!("Installation : dossier {DOSSIER_CIBLE} créé.")),
                // Créé entre-temps : examiné ci-dessous.
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(ErreurFichier::CreationDossier(e)),
            }
            match identite_texte(DOSSIER_CIBLE, false)? {
                Some(id) if id.repertoire() && !id.point_de_reparse() => Ok(true),
                Some(_) => Err(ErreurFichier::DossierLien),
                None => Err(ErreurFichier::CreationDossier(io::Error::from(io::ErrorKind::NotFound))),
            }
        }
    }
}

/// Constat de l'emplacement de l'exécutable en cours.
#[derive(Debug, Clone, Copy)]
pub struct Constat {
    pub emplacement: Emplacement,
    /// La cible existe mais est un dossier ou un lien (jamais remplacée).
    pub cible_invalide: bool,
    /// Identité de l'exécutable en cours.
    pub courant: Identite,
}

/// Emplacement de l'exécutable en cours : `Cible` seulement si la cible est
/// un fichier ordinaire et le MÊME fichier ; cible absente (ou dossier
/// absent) = `Ailleurs`. Toute lecture impossible = erreur.
pub fn emplacement_courant(courant: &Path, dossier_existe: bool) -> Result<Constat, ErreurFichier> {
    let id_courant = identite_courant(courant)?;
    let cible = if dossier_existe { identite_texte(&chemin_cible(), false)? } else { None };
    let (emplacement, cible_invalide) = match cible {
        None => (Emplacement::Ailleurs, false),
        Some(c) if !c.ordinaire() => (Emplacement::Ailleurs, true),
        Some(c) if c.meme_fichier(&id_courant) => (Emplacement::Cible, false),
        Some(_) => (Emplacement::Ailleurs, false),
    };
    Ok(Constat { emplacement, cible_invalide, courant: id_courant })
}

/// Marque le fichier de `h` (ouvert avec `DELETE`) pour suppression à la
/// fermeture : sémantique POSIX (le nom disparaît tout de suite) et lecture
/// seule ignorée si Windows le permet, sinon suppression classique.
unsafe fn marquer_suppression(h: HANDLE) -> windows::core::Result<()> {
    let etendue = FILE_DISPOSITION_INFO_EX {
        Flags: FILE_DISPOSITION_INFO_EX_FLAGS(
            FILE_DISPOSITION_FLAG_DELETE.0
                | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS.0
                | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE.0,
        ),
    };
    match SetFileInformationByHandle(
        h,
        FileDispositionInfoEx,
        &etendue as *const FILE_DISPOSITION_INFO_EX as *const core::ffi::c_void,
        std::mem::size_of::<FILE_DISPOSITION_INFO_EX>() as u32,
    ) {
        Ok(()) => Ok(()),
        // Sémantique étendue non prise en charge (FAT, partages réseau…).
        Err(e)
            if code_win32(&e) == ERROR_INVALID_PARAMETER.0
                || code_win32(&e) == ERROR_NOT_SUPPORTED.0
                || code_win32(&e) == ERROR_INVALID_FUNCTION.0 =>
        {
            let simple = FILE_DISPOSITION_INFO { DeleteFile: true };
            SetFileInformationByHandle(
                h,
                FileDispositionInfo,
                &simple as *const FILE_DISPOSITION_INFO as *const core::ffi::c_void,
                std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        }
        Err(e) => Err(e),
    }
}

/// Pose `attributs` sur le fichier de `h` (`FILE_BASIC_INFO`, dates
/// inchangées). Poignée ROUVERTE sur le même objet fichier (`ReOpenFile` :
/// aucun nom n'est résolu, donc aucun lien n'est suivi ; un point de reparse
/// ouvert avec `FILE_FLAG_OPEN_REPARSE_POINT` reste le lien lui-même), avec
/// le seul droit d'écrire les attributs (non soumis au partage).
unsafe fn ecrire_attributs(h: HANDLE, attributs: u32) -> windows::core::Result<()> {
    let h2 = Poignee(ReOpenFile(
        h,
        FILE_READ_ATTRIBUTES.0 | FILE_WRITE_ATTRIBUTES.0,
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
        FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
    )?);
    // Dates à 0 : inchangées ; attributs jamais nuls (0 = inchangé).
    let infos = FILE_BASIC_INFO { FileAttributes: attributs, ..Default::default() };
    SetFileInformationByHandle(
        h2.0,
        FileBasicInfo,
        &infos as *const FILE_BASIC_INFO as *const core::ffi::c_void,
        std::mem::size_of::<FILE_BASIC_INFO>() as u32,
    )
}

/// Supprime l'ENTRÉE `chemin` elle-même (un lien est supprimé sans être
/// suivi). Refus si c'est un dossier ou le même fichier que l'exécutable
/// en cours. Absente : rien à faire.
unsafe fn supprimer_entree_sans_suivre(chemin: &str, courant: &Identite) -> Result<(), ErreurFichier> {
    let large_ = large(chemin);
    let partage = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let drapeaux = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
    let h = match ouvrir(&large_, DELETE.0 | FILE_READ_ATTRIBUTES.0, partage, drapeaux) {
        Ok(h) => Poignee(h),
        Err(e) if est_absent(&e) => return Ok(()),
        Err(erreur) => {
            return Err(ErreurFichier::Windows { operation: "ouverture", chemin: chemin.to_string(), erreur })
        }
    };
    let id = identite_poignee(h.0).map_err(|erreur| ErreurFichier::Windows {
        operation: "identité",
        chemin: chemin.to_string(),
        erreur,
    })?;
    if id.repertoire() {
        return Err(ErreurFichier::TemporaireRefuse("c'est un dossier"));
    }
    if id.meme_fichier(courant) {
        return Err(ErreurFichier::TemporaireRefuse("c'est le fichier de l'exécutable en cours"));
    }
    let echec = |erreur| ErreurFichier::Windows { operation: "suppression", chemin: chemin.to_string(), erreur };
    match marquer_suppression(h.0) {
        Ok(()) => Ok(()),
        // Suppression classique (FAT, réseau : lecture seule non ignorée)
        // refusée sur une entrée en lecture seule : attribut retiré sur la
        // poignée (un seul nom : aucun autre fichier touché), nouvel essai,
        // attribut rétabli si l'essai échoue encore.
        Err(erreur) if code_win32(&erreur) == ERROR_ACCESS_DENIED.0 => {
            match decision_lecture_seule(id.attributs, id.liens) {
                LectureSeule::Rien => Err(echec(erreur)),
                LectureSeule::AutresNoms => Err(ErreurFichier::TemporaireRefuse(
                    "en lecture seule et lié à d'autres noms (liens durs)",
                )),
                LectureSeule::Retirer { nouveaux } => {
                    ecrire_attributs(h.0, nouveaux).map_err(|erreur| ErreurFichier::Windows {
                        operation: "retrait de l'attribut lecture seule de",
                        chemin: chemin.to_string(),
                        erreur,
                    })?;
                    marquer_suppression(h.0).map_err(|erreur| {
                        let _ = ecrire_attributs(h.0, id.attributs);
                        echec(erreur)
                    })
                }
            }
        }
        Err(erreur) => Err(echec(erreur)),
    }
    // Suppression effective à la fermeture de `h`.
}

/// Nettoyage best effort du temporaire (jamais la source : identité vérifiée).
unsafe fn nettoyer_temporaire(courant: &Identite) {
    if let Err(e) = supprimer_entree_sans_suivre(&chemin_temporaire(), courant) {
        logging::avertir(&format!("Installation : temporaire non supprimé ({e})."));
    }
}

/// Exécute `f`, réessayé tant qu'il échoue sur une violation de partage ou
/// un accès refusé (fichier tenu brièvement par un antivirus…), dans la
/// limite de `budget` (durée totale bornée : fil de l'interface). Le budget
/// est fourni par l'appelant : un seul pour toute l'installation v0.7.1
/// ([`installer_fichier`]), un seul par transaction de mise à jour
/// (placement + retour arrière, avec réessais de secours garantis aux
/// restaurations) ; les suppressions de la nouvelle instance et le
/// nettoyage au démarrage ont le leur.
fn avec_reessais<T>(
    budget: &mut BudgetReessais,
    operation: &str,
    mut f: impl FnMut() -> windows::core::Result<T>,
) -> windows::core::Result<T> {
    loop {
        match f() {
            Err(e) if code_reessayable(code_win32(&e)) => match budget.prochain() {
                Some(ms) => {
                    logging::avertir(&format!(
                        "Installation : {operation} en échec ({:#010x}) ; nouvel essai dans {ms} ms.",
                        e.code().0 as u32
                    ));
                    std::thread::sleep(std::time::Duration::from_millis(u64::from(ms)));
                }
                None => return Err(e),
            },
            r => return r,
        }
    }
}

/// Attribut « lecture seule » retiré d'une cible existante (à rétablir si
/// le remplacement échoue).
struct LectureSeuleRetiree {
    identite: Identite,
    attributs: u32,
}

/// Cible existante en lecture seule : `MoveFileExW(REPLACE_EXISTING)` la
/// refuserait (accès refusé). L'attribut est retiré, sur la poignée de
/// l'entrée elle-même (lien non suivi), SEULEMENT pour un fichier ordinaire
/// à un seul nom qui n'est pas l'exécutable en cours ; sinon refus explicite.
/// Absente ou pas en lecture seule : rien.
unsafe fn preparer_cible(
    large_cible: &[u16],
    courant: &Identite,
) -> Result<Option<LectureSeuleRetiree>, ErreurFichier> {
    let cible = chemin_cible();
    let partage = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let drapeaux = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
    let h = match ouvrir(large_cible, FILE_READ_ATTRIBUTES.0, partage, drapeaux) {
        Ok(h) => Poignee(h),
        Err(e) if est_absent(&e) => return Ok(None),
        Err(erreur) => return Err(ErreurFichier::Windows { operation: "ouverture", chemin: cible, erreur }),
    };
    let id = identite_poignee(h.0)
        .map_err(|erreur| ErreurFichier::Windows { operation: "identité", chemin: cible.clone(), erreur })?;
    match decision_lecture_seule(id.attributs, id.liens) {
        LectureSeule::Rien => Ok(None),
        _ if !id.ordinaire() => Err(ErreurFichier::CibleInvalide),
        _ if id.meme_fichier(courant) => Err(ErreurFichier::CibleLectureSeule(
            "c'est le fichier de l'exécutable en cours".to_string(),
        )),
        LectureSeule::AutresNoms => Err(ErreurFichier::CibleLectureSeule(
            "le fichier a d'autres noms (liens durs) : l'attribut leur est commun".to_string(),
        )),
        LectureSeule::Retirer { nouveaux } => {
            ecrire_attributs(h.0, nouveaux)
                .map_err(|e| ErreurFichier::CibleLectureSeule(format!("{} ({:#010x})", e.message(), e.code().0 as u32)))?;
            logging::info(&format!("Installation : attribut lecture seule retiré de {cible} avant remplacement."));
            Ok(Some(LectureSeuleRetiree { identite: id, attributs: id.attributs }))
        }
    }
}

/// Remplacement en échec : attribut « lecture seule » rétabli sur la cible,
/// seulement si l'entrée est toujours le même fichier ordinaire.
unsafe fn retablir_lecture_seule(large_cible: &[u16], retiree: &LectureSeuleRetiree) {
    let cible = chemin_cible();
    let partage = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let drapeaux = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
    let resultat = ouvrir(large_cible, FILE_READ_ATTRIBUTES.0, partage, drapeaux).and_then(|h| {
        let h = Poignee(h);
        let id = identite_poignee(h.0)?;
        if !id.ordinaire() || !id.meme_fichier(&retiree.identite) {
            return Ok(false);
        }
        ecrire_attributs(h.0, retiree.attributs).map(|_| true)
    });
    match resultat {
        Ok(true) => logging::info(&format!("Installation : attribut lecture seule rétabli sur {cible}.")),
        Ok(false) => logging::avertir(&format!(
            "Installation : {cible} a changé, attribut lecture seule non rétabli."
        )),
        Err(e) => logging::avertir(&format!(
            "Installation : attribut lecture seule non rétabli sur {cible} ({:#010x}).",
            e.code().0 as u32
        )),
    }
}

/// Copie vérifiée de l'exécutable en cours vers le temporaire, puis
/// remplacement de la cible (`MoveFileExW`, REPLACE_EXISTING |
/// WRITE_THROUGH). La cible doit avoir été reconnue « non invalide » par
/// [`emplacement_courant`].
///
/// Pendant la vérification et le remplacement, le temporaire reste ouvert
/// SANS partage en écriture (contenu figé) ; après le remplacement, la cible
/// doit être ce même fichier (sinon erreur : elle a été substituée).
///
/// Lecture seule : `CopyFileW` conserve l'attribut de la source ; il est
/// retiré de la copie vérifiée (sinon chaque mise à jour suivante serait
/// refusée) et, si besoin, d'une cible existante ordinaire avant son
/// remplacement (rétabli si le remplacement échoue). Ouverture du temporaire
/// et remplacement : réessais bornés sur violation de partage / accès refusé.
pub fn installer_fichier(courant: &Path, id_courant: &Identite) -> Result<(), ErreurFichier> {
    let temporaire = chemin_temporaire();
    let cible = chemin_cible();
    let source = large_chemin(courant);
    let large_tmp = large(&temporaire);
    let large_cible = large(&cible);
    let mut budget = BudgetReessais::default();
    unsafe {
        // 1. Entrée préexistante au nom du temporaire : supprimée elle-même.
        supprimer_entree_sans_suivre(&temporaire, id_courant)?;
        // 2. Copie (flux alternatifs conservés) ; échoue si le nom existe.
        if let Err(erreur) = CopyFileW(PCWSTR(source.as_ptr()), PCWSTR(large_tmp.as_ptr()), true) {
            return Err(ErreurFichier::Windows { operation: "copie vers", chemin: temporaire, erreur });
        }
        // 3. Vérification sans suivre les liens, écrivains exclus.
        let ouverture = avec_reessais(&mut budget, "ouverture de la copie", || {
            ouvrir(
                &large_tmp,
                GENERIC_READ.0,
                FILE_SHARE_READ | FILE_SHARE_DELETE,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            )
        });
        let h = match ouverture {
            Ok(h) => h,
            Err(erreur) => {
                nettoyer_temporaire(id_courant);
                return Err(ErreurFichier::Windows { operation: "ouverture", chemin: temporaire, erreur });
            }
        };
        // La poignée appartient désormais à `copie` (fermée à sa destruction).
        let copie = File::from_raw_handle(h.0);
        let poignee = HANDLE(copie.as_raw_handle());
        let id_copie = match identite_poignee(poignee) {
            Ok(id) => id,
            Err(erreur) => {
                drop(copie);
                nettoyer_temporaire(id_courant);
                return Err(ErreurFichier::Windows { operation: "identité", chemin: temporaire, erreur });
            }
        };
        if id_copie.meme_fichier(id_courant) {
            // Surtout aucun nettoyage : ce serait la source.
            return Err(ErreurFichier::CopieDifferente("la copie est le fichier source"));
        }
        if !id_copie.ordinaire() {
            drop(copie);
            nettoyer_temporaire(id_courant);
            return Err(ErreurFichier::CopieDifferente("la copie n'est pas un fichier ordinaire"));
        }
        // Une copie fraîche n'a qu'un nom : un autre nom (lien dur créé
        // entre-temps) partagerait son contenu et ses attributs.
        if id_copie.liens > 1 {
            drop(copie);
            nettoyer_temporaire(id_courant);
            return Err(ErreurFichier::CopieDifferente("la copie a d'autres noms (liens durs)"));
        }
        let identique = File::open(courant)
            .map_err(|erreur| ErreurFichier::Io {
                operation: "lecture",
                chemin: courant.to_string_lossy().into_owned(),
                erreur,
            })
            .and_then(|src| {
                contenus_identiques(&copie, src).map_err(|erreur| ErreurFichier::Io {
                    operation: "comparaison",
                    chemin: temporaire.clone(),
                    erreur,
                })
            });
        match identique {
            Ok(true) => {}
            Ok(false) => {
                drop(copie);
                nettoyer_temporaire(id_courant);
                return Err(ErreurFichier::CopieDifferente("contenu différent de la source"));
            }
            Err(e) => {
                drop(copie);
                nettoyer_temporaire(id_courant);
                return Err(e);
            }
        }
        // 4. Lecture seule héritée de la source : retirée de la copie
        // vérifiée (sur sa poignée : ni lien suivi, ni autre fichier touché).
        if let LectureSeule::Retirer { nouveaux } = decision_lecture_seule(id_copie.attributs, id_copie.liens) {
            if let Err(erreur) = ecrire_attributs(poignee, nouveaux) {
                drop(copie);
                nettoyer_temporaire(id_courant);
                return Err(ErreurFichier::Windows {
                    operation: "retrait de l'attribut lecture seule de",
                    chemin: temporaire,
                    erreur,
                });
            }
            logging::info("Installation : attribut lecture seule (hérité de la source) retiré de la copie.");
        }
        // 5. Cible existante en lecture seule : attribut retiré.
        let retiree = match preparer_cible(&large_cible, id_courant) {
            Ok(r) => r,
            Err(e) => {
                drop(copie);
                nettoyer_temporaire(id_courant);
                return Err(e);
            }
        };
        // 6. Remplacement de la cible (entrée remplacée, lien non suivi).
        let remplacement = avec_reessais(&mut budget, "remplacement de la cible", || {
            MoveFileExW(
                PCWSTR(large_tmp.as_ptr()),
                PCWSTR(large_cible.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        });
        if let Err(erreur) = remplacement {
            if let Some(r) = &retiree {
                retablir_lecture_seule(&large_cible, r);
            }
            drop(copie);
            nettoyer_temporaire(id_courant);
            return Err(ErreurFichier::Windows { operation: "remplacement de", chemin: cible, erreur });
        }
        // 7. La cible doit être la copie vérifiée (toujours ouverte).
        let conforme = identite_texte(&cible, false)?.is_some_and(|c| c.meme_fichier(&id_copie));
        drop(copie);
        if !conforme {
            return Err(ErreurFichier::CibleNonConforme);
        }
    }
    logging::info(&format!("Installation : {} remplacé par une copie vérifiée.", chemin_cible()));
    Ok(())
}

/// Issue de la suppression de l'ancien exécutable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueSuppression {
    Supprime,
    /// Déjà absent (rien à faire).
    DejaAbsent,
}

/// Vrai si l'exécutable en cours est la cible installée (fichier ordinaire,
/// même identité).
fn courant_est_cible(courant: &Path) -> Result<bool, ErreurFichier> {
    let id = identite_courant(courant)?;
    Ok(identite_texte(&chemin_cible(), false)?.is_some_and(|c| c.ordinaire() && c.meme_fichier(&id)))
}

/// Une tentative de suppression (voir [`supprimer_ancien_si_sur`]).
unsafe fn tenter_suppression(
    ancien: &str,
    courant: &Path,
    id_courant: &Identite,
) -> Result<IssueSuppression, ErreurFichier> {
    // Préfixe `\\?\` remis pour un chemin long (sinon « chemin
    // introuvable » serait pris pour « déjà absent »).
    let large_ = large_win32(ancien);
    // Partage en lecture SEUL : personne ne peut écrire, renommer ni
    // supprimer ce fichier pendant l'examen ; lien non suivi.
    let h = match ouvrir(
        &large_,
        DELETE.0 | GENERIC_READ.0,
        FILE_SHARE_READ,
        FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
    ) {
        Ok(h) => h,
        Err(e) if est_absent(&e) => return Ok(IssueSuppression::DejaAbsent),
        Err(erreur) => {
            return Err(ErreurFichier::Windows { operation: "ouverture", chemin: ancien.to_string(), erreur })
        }
    };
    let fichier = File::from_raw_handle(h.0);
    let poignee = HANDLE(fichier.as_raw_handle());
    let id = identite_poignee(poignee).map_err(|erreur| ErreurFichier::Windows {
        operation: "identité",
        chemin: ancien.to_string(),
        erreur,
    })?;
    let mut faits = FaitsSuppression {
        courant_est_cible: true,
        meme_fichier_que_courant: id.meme_fichier(id_courant),
        point_de_reparse: id.point_de_reparse(),
        repertoire: id.repertoire(),
        contenu_identique: false,
    };
    if !faits.meme_fichier_que_courant && id.ordinaire() {
        let source = File::open(courant).map_err(|erreur| ErreurFichier::Io {
            operation: "lecture",
            chemin: courant.to_string_lossy().into_owned(),
            erreur,
        })?;
        faits.contenu_identique = contenus_identiques(&fichier, source).map_err(|erreur| ErreurFichier::Io {
            operation: "comparaison",
            chemin: ancien.to_string(),
            erreur,
        })?;
    }
    decision_suppression(true, &faits).map_err(ErreurFichier::Refus)?;
    marquer_suppression(poignee).map_err(|erreur| ErreurFichier::Windows {
        operation: "suppression",
        chemin: ancien.to_string(),
        erreur,
    })?;
    // Suppression effective à la fermeture.
    drop(fichier);
    Ok(IssueSuppression::Supprime)
}

/// Supprime l'ancien exécutable SEULEMENT s'il est sûr de le faire
/// (`decision::decision_suppression`) : l'exécutable en cours est la cible,
/// chemin acceptable, et sur la poignée même de la suppression (partage en
/// lecture seul, lien non suivi) : ni le fichier en cours, ni un lien, ni un
/// dossier, contenu identique. Réessais bornés pour les erreurs d'E/S
/// seulement (ancien processus pas encore libéré), jamais pour un refus.
pub fn supprimer_ancien_si_sur(ancien: &str, courant: &Path) -> Result<IssueSuppression, ErreurFichier> {
    let valide = chemin_ancien_acceptable(ancien);
    let est_cible = courant_est_cible(courant)?;
    let prealable = FaitsSuppression { courant_est_cible: est_cible, ..Default::default() };
    if !est_cible || !valide {
        return Err(ErreurFichier::Refus(
            decision_suppression(valide, &prealable).err().unwrap_or(RefusSuppression::CheminInvalide),
        ));
    }
    let id_courant = identite_courant(courant)?;
    let mut essai = 0;
    loop {
        match unsafe { tenter_suppression(ancien, courant, &id_courant) } {
            Ok(issue) => return Ok(issue),
            Err(e) if e.transitoire() => match delai_reessai_ms(essai) {
                Some(ms) => {
                    logging::avertir(&format!(
                        "Installation : suppression de l'ancien exécutable, essai {} en échec ({e}) ; \
                         nouvel essai dans {ms} ms.",
                        essai + 1
                    ));
                    std::thread::sleep(std::time::Duration::from_millis(u64::from(ms)));
                    essai += 1;
                }
                None => return Err(e),
            },
            Err(e) => return Err(e),
        }
    }
}

// ---------------------------------------------------------------------------
// Mise à jour (v0.8.0) : primitives PAR POIGNÉE.
//
// Toutes les ouvertures ne suivent pas les liens (`FILE_FLAG_OPEN_REPARSE_POINT`
// : un lien est ouvert lui-même, puis refusé car non ordinaire) et partagent
// la LECTURE SEULE : tant que la poignée est tenue, personne ne peut écrire,
// renommer ni supprimer le fichier (un écrivain déjà présent fait échouer
// l'ouverture : réessais bornés, puis erreur). Les décisions de suppression
// sont prises sur des faits relevés sur la poignée même de la suppression.
// ---------------------------------------------------------------------------

// Disposition de FILE_RENAME_INFO attendue par `transaction::tampon_renommage`
// (vérifiée à la compilation contre la définition de la crate `windows`).
const _: () = {
    assert!(std::mem::offset_of!(FILE_RENAME_INFO, Anonymous) == RENOMMAGE_DECALAGE_REMPLACER);
    assert!(std::mem::offset_of!(FILE_RENAME_INFO, RootDirectory) == RENOMMAGE_DECALAGE_RACINE);
    assert!(std::mem::offset_of!(FILE_RENAME_INFO, FileNameLength) == RENOMMAGE_DECALAGE_LONGUEUR);
    assert!(std::mem::offset_of!(FILE_RENAME_INFO, FileName) == RENOMMAGE_DECALAGE_NOM);
    assert!(std::mem::size_of::<FILE_RENAME_INFO>() == RENOMMAGE_TAILLE_STRUCTURE);
    assert!(std::mem::align_of::<FILE_RENAME_INFO>() <= 8);
};

/// Lecture maximale d'un fichier examiné (VERSIONINFO) : au-delà, version
/// inconnue (jamais un exécutable RustPiz : 64 Mio au plus).
const LECTURE_MAX: usize = 128 * 1024 * 1024;

/// Accès d'une poignée tenue (partage : lecture seule dans les deux cas).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acces {
    /// `DELETE | GENERIC_READ` : renommage, suppression, lecture.
    Modification,
    /// `GENERIC_READ` seul : compatible avec le chargeur de `CreateProcessW`
    /// quel que soit son mode de partage (il partage toujours la lecture).
    Lecture,
}

impl Acces {
    fn droits(self) -> u32 {
        match self {
            Acces::Modification => DELETE.0 | GENERIC_READ.0,
            Acces::Lecture => GENERIC_READ.0,
        }
    }
}

/// Fichier ouvert et TENU (poignée possédée par `fichier`, fermée à sa
/// destruction ; pour une suppression, effective à ce moment).
pub struct FichierTenu {
    fichier: File,
    pub identite: Identite,
    /// Nom courant (mis à jour par [`renommer_tenu`]).
    pub chemin: String,
    pub acces: Acces,
}

impl FichierTenu {
    fn poignee(&self) -> HANDLE {
        HANDLE(self.fichier.as_raw_handle())
    }

    /// Contenu lu PAR CETTE POIGNÉE depuis le début ; `None` s'il dépasse
    /// `max` octets.
    pub fn lire_tout(&self, max: usize) -> Result<Option<Vec<u8>>, ErreurFichier> {
        let erreur = |erreur| ErreurFichier::Io { operation: "lecture", chemin: self.chemin.clone(), erreur };
        let mut f = &self.fichier;
        f.seek(SeekFrom::Start(0)).map_err(erreur)?;
        let mut contenu = Vec::new();
        f.take(max as u64 + 1).read_to_end(&mut contenu).map_err(erreur)?;
        Ok((contenu.len() <= max).then_some(contenu))
    }

    /// Version du VERSIONINFO RustPiz lu sur cette poignée (`None` : absent,
    /// autre produit, fichier trop grand ou non ordinaire).
    pub fn version(&self) -> Result<Option<Version>, ErreurFichier> {
        if !self.identite.ordinaire() {
            return Ok(None);
        }
        Ok(self.lire_tout(LECTURE_MAX)?.and_then(|c| binaire::identite_embarquee(&c).ok()).map(|i| i.version))
    }

    /// Faits des règles de suppression (`transaction.rs`), relevés sur cette
    /// poignée.
    pub fn faits(&self, courant: &Identite) -> Result<FaitsFichier, ErreurFichier> {
        let id = &self.identite;
        Ok(FaitsFichier {
            ordinaire: id.ordinaire(),
            point_de_reparse: id.point_de_reparse(),
            liens: id.liens,
            est_courant: id.meme_fichier(courant),
            identite: id.id_fichier(),
            version: self.version()?,
        })
    }
}

/// Ouvre et tient `chemin` (lien non suivi, partage en lecture seule).
/// `None` : absent. Violation de partage / accès refusé réessayés dans la
/// limite de `budget` (fichier tenu brièvement par un antivirus).
pub fn ouvrir_tenu(chemin: &str, acces: Acces, budget: &mut BudgetReessais) -> Result<Option<FichierTenu>, ErreurFichier> {
    let large_ = large_win32(chemin);
    let ouverture = avec_reessais(budget, "ouverture", || unsafe {
        // SÛRETÉ : chemin terminé par NUL vivant pendant l'appel ; la poignée
        // rendue est immédiatement confiée à un `File` (fermée à sa
        // destruction).
        ouvrir(&large_, acces.droits(), FILE_SHARE_READ, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
    });
    let h = match ouverture {
        Ok(h) => h,
        Err(e) if est_absent(&e) => return Ok(None),
        Err(erreur) => return Err(ErreurFichier::Windows { operation: "ouverture", chemin: chemin.to_string(), erreur }),
    };
    // SÛRETÉ : poignée valide, possédée par personne d'autre.
    let fichier = unsafe { File::from_raw_handle(h.0) };
    // SÛRETÉ : poignée valide ouverte ci-dessus (FILE_READ_ATTRIBUTES compris).
    let identite = unsafe { identite_poignee(HANDLE(fichier.as_raw_handle())) }
        .map_err(|erreur| ErreurFichier::Windows { operation: "identité", chemin: chemin.to_string(), erreur })?;
    Ok(Some(FichierTenu { fichier, identite, chemin: chemin.to_string(), acces }))
}

/// Ferme `f` puis rouvre le MÊME nom avec `acces` : le fichier doit être le
/// même (identité), ordinaire, à un seul nom. Entre la fermeture et la
/// réouverture un tiers peut agir : l'identité le révèle (et le contenu,
/// pour un exécutable, est revérifié par l'appelant sur la nouvelle poignée).
pub fn rouvrir(f: FichierTenu, acces: Acces, budget: &mut BudgetReessais) -> Result<FichierTenu, ErreurFichier> {
    let FichierTenu { fichier, identite, chemin, .. } = f;
    drop(fichier);
    let nouveau = ouvrir_tenu(&chemin, acces, budget)?
        .ok_or_else(|| ErreurFichier::NonConforme(format!("« {chemin} » a disparu")))?;
    if !nouveau.identite.meme_fichier(&identite) {
        return Err(ErreurFichier::NonConforme(format!("« {chemin} » a été remplacé par un autre fichier")));
    }
    if !nouveau.identite.ordinaire() || nouveau.identite.liens != 1 {
        return Err(ErreurFichier::NonConforme(format!(
            "« {chemin} » n'est plus un fichier ordinaire à un seul nom"
        )));
    }
    Ok(nouveau)
}

/// Destination de renommage PRÉPARÉE (tampon `FILE_RENAME_INFO` construit
/// d'avance : rien ne peut plus échouer avant l'appel système, voir la mise
/// en place du nouvel exécutable).
pub struct Destination {
    pub texte: String,
    tampon: Vec<u64>,
    taille: u32,
}

impl Destination {
    /// Chemin complet (même volume). Refus : nom vide, NUL ou trop long.
    pub fn new(chemin: &str) -> Result<Destination, ErreurFichier> {
        let nom: Vec<u16> = chemin.encode_utf16().collect();
        let (tampon, taille) = tampon_renommage(&nom, false)
            .ok_or_else(|| ErreurFichier::NonConforme(format!("nom de destination refusé : {chemin}")))?;
        Ok(Destination { texte: chemin.to_string(), tampon, taille })
    }
}

/// Renomme le fichier de `f` (ouvert avec `DELETE`) en `destination`
/// (même volume), PAR SA POIGNÉE (`FILE_RENAME_INFO`, remplacement refusé :
/// une destination existante fait échouer l'appel). Réessais dans la limite
/// de `budget` (antivirus, image tout juste libérée).
pub fn renommer_tenu(f: &mut FichierTenu, destination: &Destination, budget: &mut BudgetReessais) -> Result<(), ErreurFichier> {
    let h = f.poignee();
    let (tampon, taille) = (&destination.tampon, destination.taille);
    avec_reessais(budget, "renommage", || unsafe {
        // SÛRETÉ : `tampon` (aligné sur 8 octets, disposition vérifiée à la
        // compilation) vit pendant l'appel ; `taille` <= sa longueur en
        // octets ; poignée ouverte avec DELETE.
        SetFileInformationByHandle(h, FileRenameInfo, tampon.as_ptr() as *const core::ffi::c_void, taille)
    })
    .map_err(|erreur| ErreurFichier::Windows { operation: "renommage de", chemin: f.chemin.clone(), erreur })?;
    logging::info(&format!("Mise à jour : « {} » renommé en « {} ».", f.chemin, destination.texte));
    f.chemin = destination.texte.clone();
    Ok(())
}

/// Marque le fichier de `f` (ouvert avec `DELETE`) pour suppression à sa
/// fermeture (réessais dans la limite de `budget` : image d'un processus qui
/// vient de finir). En cas d'échec, `f` reste utilisable (mise de côté).
pub fn marquer_tenu(f: &FichierTenu, budget: &mut BudgetReessais) -> Result<(), ErreurFichier> {
    let h = f.poignee();
    // SÛRETÉ : poignée ouverte avec DELETE, vivante pendant l'appel.
    avec_reessais(budget, "suppression", || unsafe { marquer_suppression(h) })
        .map_err(|erreur| ErreurFichier::Windows { operation: "suppression de", chemin: f.chemin.clone(), erreur })
}

/// Supprime le fichier de `f` (ouvert avec `DELETE`) : marqué sur sa
/// poignée ([`marquer_tenu`]), effectif à la fermeture. L'appelant a décidé
/// sur `f.faits()`.
pub fn supprimer_tenu(f: FichierTenu, budget: &mut BudgetReessais) -> Result<(), ErreurFichier> {
    marquer_tenu(&f, budget)?;
    logging::info(&format!("Mise à jour : « {} » supprimé.", f.chemin));
    drop(f);
    Ok(())
}

/// Identité de `chemin` (lien non suivi ; `None` : absent).
pub fn identite_chemin(chemin: &str) -> Result<Option<Identite>, ErreurFichier> {
    unsafe { identite_large(&large_win32(chemin), chemin, false) }
}

/// Identité du fichier désigné par `chemin`, liens suivis (image d'un
/// processus).
pub fn identite_chemin_suivi(chemin: &str) -> Result<Option<Identite>, ErreurFichier> {
    unsafe { identite_large(&large_win32(chemin), chemin, true) }
}

/// Supprime, best effort, un temporaire que NOUS venons de créer (`h`
/// ouverte avec DELETE sur ce fichier).
fn abandonner_temporaire(h: HANDLE, chemin: &str) {
    // SÛRETÉ : poignée valide ouverte avec DELETE par l'appelant.
    if let Err(e) = unsafe { marquer_suppression(h) } {
        logging::avertir(&format!(
            "Mise à jour : temporaire « {chemin} » non supprimé ({:#010x}) ; nettoyé au prochain démarrage.",
            e.code().0 as u32
        ));
    }
}

/// Étape 2 du placement : écrit `octets` (déjà entièrement vérifiés en
/// mémoire) dans `C:\scripts\RustPiz.exe.maj.tmp`, puis le rouvre
/// (`GENERIC_READ | DELETE`, partage en lecture seule, lien non suivi) et
/// contrôle SUR CETTE POIGNÉE : même fichier que celui créé, ordinaire, un
/// seul nom, distinct de l'exécutable en cours, contenu relu identique et
/// SHA-256 (BCrypt) == `sha256`. La fermeture entre l'écriture et la
/// réouverture est couverte par ces contrôles : une fois la poignée tenue,
/// plus personne ne peut écrire, renommer ni supprimer le fichier.
///
/// Le nom doit être libre (résidus nettoyés par les préalables) :
/// `CREATE_NEW` + `FILE_FLAG_OPEN_REPARSE_POINT` échoue sur toute entrée
/// existante, lien compris (jamais d'écriture à travers un lien). En cas
/// d'échec, un temporaire créé par nous est supprimé (best effort).
pub fn ecrire_temporaire_maj(
    octets: &[u8],
    sha256: &[u8; 32],
    courant: &Identite,
    budget: &mut BudgetReessais,
) -> Result<FichierTenu, ErreurFichier> {
    let chemin = Residu::Temporaire.chemin();
    let large_ = large(&chemin);
    let windows = |operation, erreur| ErreurFichier::Windows { operation, chemin: chemin.clone(), erreur };
    // SÛRETÉ : chemin terminé par NUL vivant pendant l'appel ; poignée
    // confiée aussitôt à un `File`.
    let h = unsafe {
        CreateFileW(
            PCWSTR(large_.as_ptr()),
            GENERIC_WRITE.0 | DELETE.0 | FILE_READ_ATTRIBUTES.0,
            FILE_SHARE_MODE(0),
            None,
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT,
            None,
        )
    }
    .map_err(|e| windows("création de", e))?;
    // SÛRETÉ : poignée valide, possédée par personne d'autre.
    let mut ecrit = unsafe { File::from_raw_handle(h.0) };
    let hc = HANDLE(ecrit.as_raw_handle());
    if let Err(erreur) = ecrit.write_all(octets).and_then(|_| ecrit.sync_all()) {
        abandonner_temporaire(hc, &chemin);
        return Err(ErreurFichier::Io { operation: "écriture de", chemin, erreur });
    }
    // SÛRETÉ : poignée valide (FILE_READ_ATTRIBUTES).
    let id_cree = match unsafe { identite_poignee(hc) } {
        Ok(id) => id,
        Err(e) => {
            abandonner_temporaire(hc, &chemin);
            return Err(windows("identité", e));
        }
    };
    drop(ecrit);
    let tenu = ouvrir_tenu(&chemin, Acces::Modification, budget)?
        .ok_or_else(|| ErreurFichier::NonConforme(format!("« {chemin} » a disparu après son écriture")))?;
    if !tenu.identite.meme_fichier(&id_cree) {
        // Pas notre fichier : surtout ne pas le supprimer (résidu examiné
        // par les règles au prochain démarrage).
        return Err(ErreurFichier::NonConforme(format!("« {chemin} » a été remplacé après son écriture")));
    }
    let refus = if tenu.identite.meme_fichier(courant) {
        Some("c'est le fichier de l'exécutable en cours")
    } else if !tenu.identite.ordinaire() {
        Some("ce n'est pas un fichier ordinaire")
    } else if tenu.identite.liens != 1 {
        Some("il a d'autres noms (liens durs)")
    } else {
        None
    };
    if let Some(r) = refus {
        return Err(ErreurFichier::NonConforme(format!("« {chemin} » refusé après son écriture : {r}")));
    }
    let conforme = match tenu.lire_tout(octets.len()) {
        Ok(Some(relu)) => relu == octets && crate::maj::empreinte::sha256(&relu).is_ok_and(|h| &h == sha256),
        Ok(None) => false,
        Err(e) => {
            abandonner_temporaire(tenu.poignee(), &chemin);
            return Err(e);
        }
    };
    if !conforme {
        abandonner_temporaire(tenu.poignee(), &chemin);
        return Err(ErreurFichier::NonConforme(format!(
            "« {chemin} » relu différent du téléchargement vérifié (taille ou SHA-256)"
        )));
    }
    logging::info(&format!("Mise à jour : « {chemin} » écrit et relu conforme ({} octets, SHA-256 vérifié).", octets.len()));
    Ok(tenu)
}

/// Contenu de `f` relu PAR SA POIGNÉE == `taille` octets de SHA-256 `sha256`.
pub fn contenu_conforme(f: &FichierTenu, taille: usize, sha256: &[u8; 32]) -> Result<bool, ErreurFichier> {
    Ok(match f.lire_tout(taille)? {
        Some(relu) => relu.len() == taille && crate::maj::empreinte::sha256(&relu).is_ok_and(|h| &h == sha256),
        None => false,
    })
}
