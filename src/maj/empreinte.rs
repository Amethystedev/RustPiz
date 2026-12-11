//! SHA-256 et aléa par BCrypt (v0.8.0) : `BCryptHash` avec le pseudo-handle
//! `BCRYPT_SHA256_ALG_HANDLE` (Windows 10+, aucun fournisseur à ouvrir ni à
//! fermer) et `BCryptGenRandom` avec `BCRYPT_USE_SYSTEM_PREFERRED_RNG`.
//! Utilisables depuis n'importe quel fil.

use windows::Win32::Security::Cryptography::{
    BCryptGenRandom, BCryptHash, BCRYPT_SHA1_ALG_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
};

/// Taille maximale hachée en un appel (`BCryptHash` prend une longueur sur
/// 32 bits ; la crate convertit avec `try_into().unwrap()`, d'où ce
/// contrôle préalable, très au-delà des 64 Mio admis pour l'exécutable).
const TAILLE_MAX: usize = u32::MAX as usize;

/// SHA-256 de `donnees`.
pub fn sha256(donnees: &[u8]) -> Result<[u8; 32], String> {
    if donnees.len() > TAILLE_MAX {
        return Err(format!("{} octets : trop grand pour BCryptHash", donnees.len()));
    }
    let mut sortie = [0u8; 32];
    // SÛRETÉ : pseudo-handle d'algorithme constant (aucune ressource à
    // libérer) ; entrée et sortie sont des tranches valides dont la crate
    // transmet les longueurs exactes (32 octets = taille d'un SHA-256) ;
    // pas de secret (HMAC désactivé).
    let statut = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, donnees, &mut sortie) };
    if statut.is_ok() {
        Ok(sortie)
    } else {
        Err(format!("BCryptHash a échoué (NTSTATUS {:#010x})", statut.0 as u32))
    }
}

/// SHA-1 de `donnees` : seulement pour comparer les SHA de blob git des
/// fichiers de langue.
pub fn sha1(donnees: &[u8]) -> Result<[u8; 20], String> {
    if donnees.len() > TAILLE_MAX {
        return Err(format!("{} octets : trop grand pour BCryptHash", donnees.len()));
    }
    let mut sortie = [0u8; 20];
    // SÛRETÉ : comme `sha256` (sortie de 20 octets = taille d'un SHA-1).
    let statut = unsafe { BCryptHash(BCRYPT_SHA1_ALG_HANDLE, None, donnees, &mut sortie) };
    if statut.is_ok() {
        Ok(sortie)
    } else {
        Err(format!("BCryptHash a échoué (NTSTATUS {:#010x})", statut.0 as u32))
    }
}

/// Remplit `tampon` d'octets aléatoires (générateur préféré du système) :
/// jeton des événements de la poignée de main.
pub fn aleatoire(tampon: &mut [u8]) -> Result<(), String> {
    if tampon.len() > TAILLE_MAX {
        return Err("tampon trop grand pour BCryptGenRandom".to_string());
    }
    // SÛRETÉ : aucun handle d'algorithme (None) avec
    // BCRYPT_USE_SYSTEM_PREFERRED_RNG, comme l'exige l'API ; la tranche est
    // valide et sa longueur exacte est transmise par la crate.
    let statut = unsafe { BCryptGenRandom(None, tampon, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if statut.is_ok() {
        Ok(())
    } else {
        Err(format!("BCryptGenRandom a échoué (NTSTATUS {:#010x})", statut.0 as u32))
    }
}
