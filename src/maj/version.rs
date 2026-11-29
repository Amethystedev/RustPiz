//! Numéros de version « X.Y.Z » (v0.8.0, module PUR : aucun type Windows,
//! testé hors de Windows).
//!
//! Analyse STRICTE : trois composants décimaux ASCII, sans zéro de tête
//! (sauf « 0 » lui-même), sans signe, espace ni suffixe (« -beta », « +x »),
//! chacun tenant sur 16 bits (comme les champs de VERSIONINFO). Une étiquette
//! de release est « v » minuscule suivi d'une version stricte.

use std::fmt;

/// Version `majeur.mineur.correctif`. L'ordre est lexicographique sur
/// (majeur, mineur, correctif) : 0.10.0 > 0.9.9.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub majeur: u16,
    pub mineur: u16,
    pub correctif: u16,
}

/// Un composant strict : chiffres ASCII seulement, pas de zéro de tête, 16
/// bits au plus.
fn composant(texte: &str) -> Option<u16> {
    let octets = texte.as_bytes();
    if octets.is_empty() || octets.len() > 5 || !octets.iter().all(u8::is_ascii_digit) {
        return None;
    }
    if octets.len() > 1 && octets[0] == b'0' {
        return None;
    }
    texte.parse::<u16>().ok()
}

impl Version {
    pub const fn new(majeur: u16, mineur: u16, correctif: u16) -> Version {
        Version { majeur, mineur, correctif }
    }

    /// Analyse stricte de « X.Y.Z ».
    pub fn analyser(texte: &str) -> Option<Version> {
        let mut parties = texte.split('.');
        let majeur = composant(parties.next()?)?;
        let mineur = composant(parties.next()?)?;
        let correctif = composant(parties.next()?)?;
        if parties.next().is_some() {
            return None;
        }
        Some(Version { majeur, mineur, correctif })
    }

    /// Analyse d'une étiquette de release « vX.Y.Z » (« v » minuscule).
    pub fn depuis_tag(tag: &str) -> Option<Version> {
        Version::analyser(tag.strip_prefix('v')?)
    }

    /// Étiquette de release correspondante (« vX.Y.Z »).
    pub fn tag(&self) -> String {
        format!("v{self}")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.majeur, self.mineur, self.correctif)
    }
}

/// Vrai si la version publiée doit être proposée : STRICTEMENT plus récente
/// que la version courante (jamais d'égalité ni de rétrogradation).
pub fn proposable(publiee: Version, courante: Version) -> bool {
    publiee > courante
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyse_stricte() {
        assert_eq!(Version::analyser("0.8.0"), Some(Version::new(0, 8, 0)));
        assert_eq!(Version::analyser("1.22.333"), Some(Version::new(1, 22, 333)));
        assert_eq!(Version::analyser("65535.0.10"), Some(Version::new(65535, 0, 10)));
        for refus in [
            "", "0", "0.8", "0.8.0.0", "00.8.0", "0.08.0", "0.8.00", "v0.8.0", "V0.8.0", " 0.8.0",
            "0.8.0 ", "0.8.0-beta", "0.8.0+1", "+0.8.0", "-0.8.0", "0..0", ".0.0", "0.0.", "0.8.x",
            "65536.0.0", "0.8.٣", "0.8.0\n", "0,8,0", "１.0.0", "999999.0.0",
        ] {
            assert_eq!(Version::analyser(refus), None, "{refus:?}");
        }
    }

    #[test]
    fn etiquettes() {
        assert_eq!(Version::depuis_tag("v0.6.2"), Some(Version::new(0, 6, 2)));
        assert_eq!(Version::new(0, 8, 0).tag(), "v0.8.0");
        assert_eq!(Version::new(0, 8, 0).to_string(), "0.8.0");
        for refus in ["0.6.2", "V0.6.2", "vv0.6.2", "v0.6.2-rc1", "v 0.6.2", "release-0.6.2", "v"] {
            assert_eq!(Version::depuis_tag(refus), None, "{refus:?}");
        }
        // Aller-retour.
        for v in [Version::new(0, 0, 0), Version::new(0, 10, 0), Version::new(12, 3, 45)] {
            assert_eq!(Version::depuis_tag(&v.tag()), Some(v));
            assert_eq!(Version::analyser(&v.to_string()), Some(v));
        }
    }

    #[test]
    fn ordre_et_proposition() {
        let v = |t: &str| Version::analyser(t).expect("version");
        assert!(v("0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        assert!(v("0.8.1") > v("0.8.0"));
        assert!(proposable(v("0.8.1"), v("0.8.0")));
        assert!(proposable(v("0.10.0"), v("0.9.9")));
        // Jamais d'égalité ni de rétrogradation.
        assert!(!proposable(v("0.8.0"), v("0.8.0")));
        assert!(!proposable(v("0.7.9"), v("0.8.0")));
        assert!(!proposable(v("0.6.2"), v("0.8.0")));
    }
}
