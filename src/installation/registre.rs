//! Entrée de démarrage de Windows (v0.7.1), compte courant uniquement :
//! - `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, valeur
//!   `RustPiz` (REG_SZ, chemin entre guillemets) ;
//! - `HKCU\…\Explorer\StartupApproved\Run`, valeur `RustPiz` (REG_BINARY,
//!   1er octet impair = démarrage désactivé par l'utilisateur dans le
//!   Gestionnaire des tâches ou les Paramètres).
//!
//! Lectures : tailles relues (valeur modifiée entre deux appels), type
//! vérifié, terminaison NUL absente ou multiple tolérée. Valeur ou clé
//! absente = pas une erreur.

use std::fmt;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_BINARY,
    REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE, REG_SAM_FLAGS, REG_SZ, REG_VALUE_TYPE,
};

use super::decision::{Approbation, NOM_VALEUR_RUN, OCTETS_APPROBATION_ACTIVE};
use crate::logging;

/// Clé `Run` du compte courant.
const CLE_RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Clé `StartupApproved\Run` du compte courant.
const CLE_APPROBATION: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
/// Taille maximale acceptée d'une valeur lue (octets).
const TAILLE_MAX: u32 = 64 * 1024;

/// Erreur du registre.
#[derive(Debug, Clone, Copy)]
pub struct ErreurRegistre {
    pub operation: &'static str,
    pub code: WIN32_ERROR,
}

impl fmt::Display for ErreurRegistre {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = windows::core::Error::from(self.code.to_hresult()).message();
        write!(f, "registre, {} : {message} (code {})", self.operation, self.code.0)
    }
}

/// Clé ouverte, fermée à la destruction.
struct Cle(HKEY);

impl Drop for Cle {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

fn nom_valeur() -> Vec<u16> {
    NOM_VALEUR_RUN.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Ouvre une clé existante (`None` : absente).
unsafe fn ouvrir(chemin: PCWSTR, acces: REG_SAM_FLAGS, operation: &'static str) -> Result<Option<Cle>, ErreurRegistre> {
    let mut hkey = HKEY::default();
    let code = RegOpenKeyExW(HKEY_CURRENT_USER, chemin, None, acces, &mut hkey);
    if code == ERROR_SUCCESS {
        Ok(Some(Cle(hkey)))
    } else if code == ERROR_FILE_NOT_FOUND {
        Ok(None)
    } else {
        Err(ErreurRegistre { operation, code })
    }
}

/// Ouvre une clé, créée si absente.
unsafe fn creer(chemin: PCWSTR, operation: &'static str) -> Result<Cle, ErreurRegistre> {
    let mut hkey = HKEY::default();
    let code = RegCreateKeyExW(
        HKEY_CURRENT_USER,
        chemin,
        None,
        PCWSTR::null(),
        REG_OPTION_NON_VOLATILE,
        KEY_SET_VALUE | KEY_QUERY_VALUE,
        None,
        &mut hkey,
        None,
    );
    if code == ERROR_SUCCESS {
        Ok(Cle(hkey))
    } else {
        Err(ErreurRegistre { operation, code })
    }
}

/// Lit la valeur `RustPiz` brute (type + octets) ; `None` : absente.
unsafe fn lire_brut(cle: &Cle, operation: &'static str) -> Result<Option<(REG_VALUE_TYPE, Vec<u8>)>, ErreurRegistre> {
    let nom = nom_valeur();
    // La valeur peut grandir entre la mesure et la lecture : quelques essais.
    for _ in 0..4 {
        let mut taille = 0u32;
        let mut genre = REG_VALUE_TYPE::default();
        let code = RegQueryValueExW(cle.0, PCWSTR(nom.as_ptr()), None, Some(&mut genre), None, Some(&mut taille));
        if code == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if code != ERROR_SUCCESS {
            return Err(ErreurRegistre { operation, code });
        }
        if taille > TAILLE_MAX {
            return Err(ErreurRegistre { operation, code: ERROR_MORE_DATA });
        }
        let mut octets = vec![0u8; taille as usize];
        let mut lu = taille;
        let code = RegQueryValueExW(
            cle.0,
            PCWSTR(nom.as_ptr()),
            None,
            Some(&mut genre),
            Some(octets.as_mut_ptr()),
            Some(&mut lu),
        );
        if code == ERROR_MORE_DATA {
            continue;
        }
        if code == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if code != ERROR_SUCCESS {
            return Err(ErreurRegistre { operation, code });
        }
        octets.truncate((lu as usize).min(octets.len()));
        return Ok(Some((genre, octets)));
    }
    Err(ErreurRegistre { operation, code: ERROR_MORE_DATA })
}

/// Chaîne d'une valeur REG_SZ (octet impair final ignoré, coupée au 1er NUL).
fn chaine_depuis_octets(octets: &[u8]) -> String {
    let (paires, _) = octets.as_chunks::<2>();
    let unites: Vec<u16> = paires.iter().map(|p| u16::from_le_bytes(*p)).collect();
    let fin = unites.iter().position(|u| *u == 0).unwrap_or(unites.len());
    String::from_utf16_lossy(&unites[..fin])
}

/// Valeur `Run\RustPiz` (`None` : absente). Valeur d'un autre type :
/// chaîne vide (elle ne pointe vers rien ; journalisé).
pub fn lire_run() -> Result<Option<String>, ErreurRegistre> {
    unsafe {
        let Some(cle) = ouvrir(CLE_RUN, KEY_QUERY_VALUE, "ouverture de Run")? else { return Ok(None) };
        match lire_brut(&cle, "lecture de Run\\RustPiz")? {
            None => Ok(None),
            Some((genre, octets)) if genre == REG_SZ || genre == REG_EXPAND_SZ => Ok(Some(chaine_depuis_octets(&octets))),
            Some((genre, _)) => {
                logging::avertir(&format!(
                    "Installation : Run\\RustPiz a un type inattendu ({}) : considérée comme ne pointant vers rien.",
                    genre.0
                ));
                Ok(Some(String::new()))
            }
        }
    }
}

/// Écrit `Run\RustPiz` (REG_SZ terminée par NUL), clé créée si besoin.
pub fn ecrire_run(valeur: &str) -> Result<(), ErreurRegistre> {
    let octets: Vec<u8> = valeur
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let nom = nom_valeur();
    unsafe {
        let cle = creer(CLE_RUN, "création de Run")?;
        let code = RegSetValueExW(cle.0, PCWSTR(nom.as_ptr()), None, REG_SZ, Some(&octets));
        if code != ERROR_SUCCESS {
            return Err(ErreurRegistre { operation: "écriture de Run\\RustPiz", code });
        }
    }
    Ok(())
}

/// Supprime la valeur `RustPiz` de la clé `chemin` (absente : succès).
unsafe fn supprimer_valeur(chemin: PCWSTR, operation: &'static str) -> Result<(), ErreurRegistre> {
    let Some(cle) = ouvrir(chemin, KEY_SET_VALUE, operation)? else { return Ok(()) };
    let nom = nom_valeur();
    let code = RegDeleteValueW(cle.0, PCWSTR(nom.as_ptr()));
    if code == ERROR_SUCCESS || code == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(ErreurRegistre { operation, code })
    }
}

/// Supprime `Run\RustPiz` (absente : succès).
pub fn supprimer_run() -> Result<(), ErreurRegistre> {
    unsafe { supprimer_valeur(CLE_RUN, "suppression de Run\\RustPiz") }
}

/// État de `StartupApproved\Run\RustPiz`.
pub fn lire_approbation() -> Result<Approbation, ErreurRegistre> {
    unsafe {
        let Some(cle) = ouvrir(CLE_APPROBATION, KEY_QUERY_VALUE, "ouverture de StartupApproved\\Run")? else {
            return Ok(Approbation::Absente);
        };
        Ok(match lire_brut(&cle, "lecture de StartupApproved\\Run\\RustPiz")? {
            None => Approbation::Absente,
            Some((genre, octets)) if genre == REG_BINARY => Approbation::depuis_octets(Some(&octets)),
            Some(_) => Approbation::Illisible,
        })
    }
}

/// Réactive le démarrage SEULEMENT s'il a été désactivé (valeur absente ou
/// illisible : rien n'est écrit). Vrai si une écriture a eu lieu.
pub fn activer_approbation_si_desactivee() -> Result<bool, ErreurRegistre> {
    if lire_approbation()? != Approbation::Desactivee {
        return Ok(false);
    }
    let nom = nom_valeur();
    unsafe {
        let Some(cle) = ouvrir(CLE_APPROBATION, KEY_SET_VALUE, "ouverture de StartupApproved\\Run")? else {
            return Ok(false);
        };
        let code = RegSetValueExW(cle.0, PCWSTR(nom.as_ptr()), None, REG_BINARY, Some(&OCTETS_APPROBATION_ACTIVE));
        if code != ERROR_SUCCESS {
            return Err(ErreurRegistre { operation: "écriture de StartupApproved\\Run\\RustPiz", code });
        }
    }
    Ok(true)
}

/// Supprime `StartupApproved\Run\RustPiz` (absente : succès).
pub fn supprimer_approbation() -> Result<(), ErreurRegistre> {
    unsafe { supprimer_valeur(CLE_APPROBATION, "suppression de StartupApproved\\Run\\RustPiz") }
}
