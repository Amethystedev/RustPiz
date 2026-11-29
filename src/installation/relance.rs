//! Relance de RustPiz depuis la cible (v0.7.1) : lancement de la nouvelle
//! instance par l'ancienne, attente de la fin de l'ancienne par la nouvelle.

use std::fmt;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, FILETIME, HANDLE, WAIT_OBJECT_0,
    WAIT_TIMEOUT,
};
use windows::core::PWSTR;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject,
    DETACHED_PROCESS, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
};

use super::decision::{surveiller_survie, DOSSIER_CIBLE, PAS_SURVIE_MS, SURVIE_LANCEMENT_MS};

/// FILETIME en entier (100 ns depuis 1601).
fn filetime(f: FILETIME) -> u64 {
    (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)
}

/// Date de création d'un processus ouvert.
unsafe fn creation_de(h: HANDLE) -> Option<u64> {
    let (mut creation, mut fin, mut noyau, mut utilisateur) =
        (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    GetProcessTimes(h, &mut creation, &mut fin, &mut noyau, &mut utilisateur).ok()?;
    Some(filetime(creation))
}

/// Date de création du processus courant (protège la nouvelle instance
/// contre un identifiant de processus recyclé).
pub fn creation_processus_courant() -> Option<u64> {
    unsafe { creation_de(GetCurrentProcess()) }
}

/// Attente maximale de la fin d'une nouvelle instance arrêtée de force (ms).
const ATTENTE_ARRET_FORCE_MS: u32 = 2000;

/// Arrête un processus lancé dont l'état est illisible : le lancement est
/// annoncé en échec, il ne doit pas prendre le relais plus tard.
fn arreter_enfant(enfant: &mut Child) {
    if let Err(e) = enfant.kill() {
        crate::logging::avertir(&format!(
            "Installation : arrêt de la nouvelle instance (pid {}) impossible ({e}).",
            enfant.id()
        ));
    }
    // Attente bornée (`Child::wait` ne l'est pas).
    let attente = unsafe { WaitForSingleObject(HANDLE(enfant.as_raw_handle()), ATTENTE_ARRET_FORCE_MS) };
    if attente != WAIT_OBJECT_0 {
        crate::logging::avertir(&format!(
            "Installation : fin de la nouvelle instance (pid {}) non constatée.",
            enfant.id()
        ));
    }
}

/// Échec du lancement de la nouvelle instance.
#[derive(Debug)]
pub enum ErreurLancement {
    /// Création du processus impossible.
    Creation(io::Error),
    /// Le processus est sorti pendant la surveillance (il aurait dû attendre
    /// la fin de cette instance).
    SortieImmediate(ExitStatus),
    /// État du processus illisible : traité comme un échec (cette instance
    /// continue plutôt que de risquer de ne laisser aucune instance).
    Verification(io::Error),
}

impl fmt::Display for ErreurLancement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErreurLancement::Creation(e) => write!(f, "{e}"),
            ErreurLancement::SortieImmediate(statut) => match statut.code() {
                Some(code) => write!(f, "la nouvelle instance s'est arrêtée aussitôt (code de sortie {code:#x})"),
                None => f.write_str("la nouvelle instance s'est arrêtée aussitôt"),
            },
            ErreurLancement::Verification(e) => {
                write!(f, "état de la nouvelle instance illisible après son lancement ({e})")
            }
        }
    }
}

/// Lance `cible` avec `args` (dossier courant `C:\scripts`, entrées/sorties
/// nulles, processus détaché) sans surveillance ; le `Child` rendu garde la
/// poignée du processus (mise à jour, v0.8.0 : poignée de main, gardien).
/// Aucune poignée de RustPiz n'est héritée (fichiers, événements et mutex
/// sont créés non héritables).
pub fn lancer_detache(cible: &str, args: &[String]) -> io::Result<Child> {
    Command::new(cible)
        .args(args)
        .current_dir(DOSSIER_CIBLE)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(DETACHED_PROCESS.0)
        .spawn()
}

/// Lance `cible` avec `args` (dossier courant `C:\scripts`, entrées/sorties
/// nulles, processus détaché), puis vérifie pendant
/// [`SURVIE_LANCEMENT_MS`] qu'il est toujours en vie : en fonctionnement
/// normal il attend la fin de cette instance et ne sort pas. Renvoie son pid.
/// État illisible : le processus est arrêté avant de renvoyer l'erreur.
///
/// Attente bloquante (1,5 s au plus) sur le fil de l'interface, sans pompe
/// de messages : aucun menu ne peut s'ouvrir pendant ce délai (pas de
/// « Quitter » possible ; les clics sur l'icône restent en file et
/// disparaissent avec la fenêtre si l'instance s'arrête ensuite) ; une fin
/// de session (`WM_QUERYENDSESSION`, message envoyé) est retardée d'autant,
/// bien en deçà du délai accordé par Windows.
pub fn lancer(cible: &str, args: &[String]) -> Result<u32, ErreurLancement> {
    let mut enfant = lancer_detache(cible, args).map_err(ErreurLancement::Creation)?;
    let pid = enfant.id();
    let survie = surveiller_survie(
        SURVIE_LANCEMENT_MS,
        PAS_SURVIE_MS,
        || enfant.try_wait(),
        |ms| std::thread::sleep(std::time::Duration::from_millis(u64::from(ms))),
    );
    // `Child` détruit sans attente : le processus continue seul.
    match survie {
        Ok(None) => Ok(pid),
        Ok(Some(statut)) => Err(ErreurLancement::SortieImmediate(statut)),
        Err(e) => {
            arreter_enfant(&mut enfant);
            Err(ErreurLancement::Verification(e))
        }
    }
}

/// Fin de l'ancienne instance vue par la nouvelle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinAncien {
    /// Terminée pendant l'attente.
    Terminee,
    /// Déjà terminée (aucun processus de ce numéro).
    DejaTerminee,
    /// Le numéro désigne un autre processus (date de création différente) :
    /// l'ancienne instance est terminée.
    PidRecycle,
    /// Toujours en cours au bout du délai.
    DelaiDepasse,
    /// Processus inaccessible (droits) : état inconnu.
    AccesRefuse,
}

impl FinAncien {
    /// Vrai si l'ancienne instance est terminée de façon certaine.
    pub fn terminee(self) -> bool {
        matches!(self, FinAncien::Terminee | FinAncien::DejaTerminee | FinAncien::PidRecycle)
    }

    pub fn description(self) -> &'static str {
        match self {
            FinAncien::Terminee => "terminée",
            FinAncien::DejaTerminee => "déjà terminée",
            FinAncien::PidRecycle => "terminée (numéro de processus réutilisé)",
            FinAncien::DelaiDepasse => "toujours en cours après le délai d'attente",
            FinAncien::AccesRefuse => "inaccessible (accès refusé)",
        }
    }
}

/// Attend (au plus `delai_ms`) la fin du processus `pid` créé à `creation`.
pub fn attendre_fin(pid: u32, creation: u64, delai_ms: u32) -> FinAncien {
    unsafe {
        let h = match OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(h) => h,
            // Numéro inconnu : processus déjà terminé. Accès refusé (ou toute
            // autre erreur) : état inconnu, l'ancien exécutable sera conservé.
            Err(e) if e.code() == ERROR_INVALID_PARAMETER.to_hresult() => return FinAncien::DejaTerminee,
            Err(e) => {
                if e.code() != ERROR_ACCESS_DENIED.to_hresult() {
                    crate::logging::avertir(&format!(
                        "Installation : OpenProcess({pid}) a échoué ({:#010x}).",
                        e.code().0 as u32
                    ));
                }
                return FinAncien::AccesRefuse;
            }
        };
        let resultat = match creation_de(h) {
            None => FinAncien::AccesRefuse,
            Some(c) if c != creation => FinAncien::PidRecycle,
            Some(_) => {
                let attente = WaitForSingleObject(h, delai_ms);
                if attente == WAIT_OBJECT_0 {
                    FinAncien::Terminee
                } else if attente == WAIT_TIMEOUT {
                    FinAncien::DelaiDepasse
                } else {
                    FinAncien::AccesRefuse
                }
            }
        };
        let _ = CloseHandle(h);
        resultat
    }
}

/// Attente maximale de la fin d'une nouvelle instance arrêtée par la mise à
/// jour (ms).
const ATTENTE_ARRET_MAJ_MS: u32 = 5_000;

/// Vrai si `enfant` est terminé (état illisible : faux).
pub fn enfant_termine(enfant: &mut Child) -> bool {
    matches!(enfant.try_wait(), Ok(Some(_)))
}

/// Arrête `enfant` (s'il vit encore) et attend sa fin (5 s au plus). Vrai si
/// sa fin est constatée.
pub fn tuer(enfant: &mut Child) -> bool {
    if enfant_termine(enfant) {
        return true;
    }
    if let Err(e) = enfant.kill() {
        crate::logging::avertir(&format!(
            "Mise à jour : arrêt de la nouvelle instance (pid {}) : {e}.",
            enfant.id()
        ));
    }
    // SÛRETÉ : poignée de processus possédée par `enfant`, vivante ici.
    let attente = unsafe { WaitForSingleObject(HANDLE(enfant.as_raw_handle()), ATTENTE_ARRET_MAJ_MS) };
    attente == WAIT_OBJECT_0 || enfant_termine(enfant)
}

/// Poignée d'un processus (SYNCHRONIZE | QUERY_LIMITED_INFORMATION), fermée
/// à la destruction.
pub struct ProcessusTenu(HANDLE);

impl Drop for ProcessusTenu {
    fn drop(&mut self) {
        // SÛRETÉ : poignée possédée, fermée une seule fois.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl ProcessusTenu {
    /// Chemin Win32 de l'image du processus (`QueryFullProcessImageNameW`).
    pub fn image(&self) -> Option<String> {
        let mut tampon = vec![0u16; 32_768];
        let mut taille = tampon.len() as u32;
        // SÛRETÉ : tampon de `taille` unités vivant pendant l'appel ; la
        // taille écrite (sans NUL) est bornée par celle fournie.
        unsafe {
            QueryFullProcessImageNameW(self.0, PROCESS_NAME_WIN32, PWSTR(tampon.as_mut_ptr()), &mut taille).ok()?;
        }
        let n = (taille as usize).min(tampon.len());
        String::from_utf16(&tampon[..n]).ok()
    }

    /// Attend (au plus `delai_ms`) la fin du processus ; vrai si terminé.
    pub fn attendre_fin(&self, delai_ms: u32) -> bool {
        // SÛRETÉ : poignée possédée, ouverte avec SYNCHRONIZE.
        unsafe { WaitForSingleObject(self.0, delai_ms) == WAIT_OBJECT_0 }
    }
}

/// Ouvre le processus `pid` créé à `creation` et garde sa poignée (protège
/// contre un numéro recyclé pendant toute la suite). Erreur : sa fin (déjà
/// terminé, numéro réutilisé) ou un accès impossible.
pub fn ouvrir_ancien(pid: u32, creation: u64) -> Result<ProcessusTenu, FinAncien> {
    // SÛRETÉ : appel sans pointeur ; la poignée est confiée aussitôt à
    // `ProcessusTenu`.
    let h = match unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(h) => ProcessusTenu(h),
        Err(e) if e.code() == ERROR_INVALID_PARAMETER.to_hresult() => return Err(FinAncien::DejaTerminee),
        Err(_) => return Err(FinAncien::AccesRefuse),
    };
    // SÛRETÉ : poignée valide (QUERY_LIMITED_INFORMATION).
    match unsafe { creation_de(h.0) } {
        None => Err(FinAncien::AccesRefuse),
        Some(c) if c != creation => Err(FinAncien::PidRecycle),
        Some(_) => Ok(h),
    }
}
