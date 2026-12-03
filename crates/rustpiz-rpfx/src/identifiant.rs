//! Identifiant d'un effet perso (module pur, sans Win32).
//!
//! Un identifiant est la seule donnée venue d'un paquet `.rpfx` qui sert à
//! construire un chemin (`<id>.rpfx` dans le dossier des effets) et un nom
//! de configuration (`perso:<id>`). Il est donc très restreint :
//! `^[a-z][a-z0-9_-]{0,31}$`, et jamais un nom de périphérique réservé de
//! Windows (`con`, `prn`, `aux`, `nul`, `com1`..`com9`, `lpt1`..`lpt9`).

use std::fmt;

/// Préfixe des effets perso dans `effet_fenetre` (config.toml).
pub const PREFIXE: &str = "perso:";

/// Longueur maximale d'un identifiant (caractères ASCII).
pub const LONGUEUR_MAX: usize = 32;

/// Noms de périphériques réservés par Windows (refusés comme nom de fichier).
const RESERVES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Identifiant validé d'un effet perso (invariant garanti par [`IdPerso::nouveau`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct IdPerso(String);

impl IdPerso {
    /// Valide `texte` tel quel (aucune conversion de casse, aucun rognage).
    pub fn nouveau(texte: &str) -> Result<IdPerso, String> {
        let n = texte.chars().count();
        if n == 0 {
            return Err("identifiant vide".to_string());
        }
        if n > LONGUEUR_MAX {
            return Err(format!(
                "identifiant trop long ({n} caractères, {LONGUEUR_MAX} au plus)"
            ));
        }
        let mut octets = texte.bytes();
        match octets.next() {
            Some(b'a'..=b'z') => {}
            _ => {
                return Err(
                    "l'identifiant doit commencer par une lettre minuscule (a à z)".to_string(),
                )
            }
        }
        if !octets.all(|o| matches!(o, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-')) {
            return Err(
                "l'identifiant ne peut contenir que des lettres minuscules sans accent, des \
                 chiffres, « _ » et « - »"
                    .to_string(),
            );
        }
        if RESERVES.contains(&texte) {
            return Err(format!(
                "« {texte} » est un nom réservé par Windows et ne peut pas servir d'identifiant"
            ));
        }
        Ok(IdPerso(texte.to_string()))
    }

    /// Identifiant seul (sans préfixe).
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Nom dans config.toml : `perso:<id>`.
    pub fn nom_config(&self) -> String {
        format!("{PREFIXE}{}", self.0)
    }

    /// Nom du fichier installé : `<id>.rpfx`.
    pub fn nom_fichier(&self) -> String {
        format!("{}.rpfx", self.0)
    }

    /// Lit un nom de configuration `perso:<id>` : espaces rognés, préfixe
    /// insensible à la casse, identifiant mis en minuscules puis validé.
    /// `None` si ce n'est pas un nom d'effet perso valide.
    pub fn depuis_nom_config(nom: &str) -> Option<IdPerso> {
        let nom = nom.trim();
        let prefixe = nom.get(..PREFIXE.len())?;
        if !prefixe.eq_ignore_ascii_case(PREFIXE) {
            return None;
        }
        let reste = nom.get(PREFIXE.len()..)?;
        IdPerso::nouveau(&reste.to_ascii_lowercase()).ok()
    }
}

impl fmt::Display for IdPerso {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bornes_de_longueur() {
        assert!(IdPerso::nouveau("a").is_ok());
        let max = format!("a{}", "b".repeat(LONGUEUR_MAX - 1));
        assert!(IdPerso::nouveau(&max).is_ok());
        let trop = format!("a{}", "b".repeat(LONGUEUR_MAX));
        assert!(IdPerso::nouveau(&trop).is_err());
        assert!(IdPerso::nouveau("").is_err());
        assert!(IdPerso::nouveau("rebond_2-x9").is_ok());
    }

    #[test]
    fn refus_caracteres() {
        for mauvais in [
            "Rebond", "reBond", "re bond", " rebond", "re.bond", "re/bond", "re\\bond", "1abc",
            "_abc", "-abc", "ébond", "rebond\0", "..", "a:b",
        ] {
            assert!(IdPerso::nouveau(mauvais).is_err(), "{mauvais:?}");
        }
    }

    #[test]
    fn noms_reserves_windows() {
        for r in ["con", "prn", "aux", "nul", "com1", "com9", "lpt1", "lpt9"] {
            assert!(IdPerso::nouveau(r).is_err(), "{r}");
        }
        for ok in [
            "com",
            "com0",
            "com10",
            "lpt",
            "console",
            "nul2x",
            "auxiliaire",
        ] {
            assert!(IdPerso::nouveau(ok).is_ok(), "{ok}");
        }
    }

    #[test]
    fn noms_derives() {
        let id = IdPerso::nouveau("rebond").expect("id");
        assert_eq!(id.as_str(), "rebond");
        assert_eq!(id.nom_config(), "perso:rebond");
        assert_eq!(id.nom_fichier(), "rebond.rpfx");
        assert_eq!(id.to_string(), "rebond");
    }

    #[test]
    fn prefixe_casse_et_espaces() {
        let attendu = IdPerso::nouveau("rebond").expect("id");
        for nom in [
            "perso:rebond",
            "PERSO:rebond",
            "  Perso:REBOND  ",
            "perso:Rebond",
        ] {
            assert_eq!(
                IdPerso::depuis_nom_config(nom).as_ref(),
                Some(&attendu),
                "{nom}"
            );
        }
        for nom in [
            "rebond",
            "perso:",
            "perso: rebond",
            "perso:con",
            "persos:rebond",
            "perso",
            "",
            "perso:re/bond",
            "zoom",
            "pérso:rebond",
        ] {
            assert!(IdPerso::depuis_nom_config(nom).is_none(), "{nom}");
        }
    }
}
