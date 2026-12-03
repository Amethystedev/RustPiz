//! Effet perso INSTALLÉ (module pur, propre à RustPiz).
//!
//! [`EffetPerso`] : contenu validé ([`EffetValide`], bibliothèque
//! `rustpiz-rpfx`), empreinte SHA-256 du fichier (son identité, clé du
//! cache des shaders) et chemin. [`ResumePerso`] : ligne de la liste de la
//! fenêtre Paramètres.

use std::path::PathBuf;

pub use rustpiz_rpfx::EffetValide;
use rustpiz_rpfx::IdPerso;

use crate::animations::effets_shader::CleShader;

/// Effet perso installé.
#[derive(Debug, Clone, PartialEq)]
pub struct EffetPerso {
    pub valide: EffetValide,
    /// SHA-256 du fichier `.rpfx`.
    pub empreinte: [u8; 32],
    /// Chemin du fichier installé.
    pub chemin: PathBuf,
}

impl EffetPerso {
    pub fn id(&self) -> &IdPerso {
        self.valide.manifeste.id()
    }

    pub fn nom(&self) -> &str {
        self.valide.manifeste.nom()
    }

    /// Clé du cache des shaders (`None` : effet sans shader).
    pub fn cle_shader(&self) -> Option<CleShader> {
        self.valide
            .shader
            .as_ref()
            .map(|_| CleShader::Perso(self.empreinte))
    }

    /// Empreinte en hexadécimal minuscule (64 caractères).
    pub fn empreinte_hex(&self) -> String {
        hex(&self.empreinte)
    }
}

/// Résumé d'un effet installé (liste de la fenêtre Paramètres).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumePerso {
    pub id: IdPerso,
    pub nom: String,
    pub auteur: String,
    /// Version « X.Y.Z ».
    pub version: String,
    pub avec_shader: bool,
    /// Clé du cache des shaders (`None` : effet sans shader).
    pub cle: Option<CleShader>,
}

impl ResumePerso {
    pub fn depuis(e: &EffetPerso) -> ResumePerso {
        let m = &e.valide.manifeste;
        ResumePerso {
            id: m.id().clone(),
            nom: m.nom().to_string(),
            auteur: m.auteur().to_string(),
            version: m.version_texte(),
            avec_shader: e.valide.shader.is_some(),
            cle: e.cle_shader(),
        }
    }
}

/// Trie des résumés par nom (sans tenir compte de la casse), puis par id.
pub fn trier(resumes: &mut [ResumePerso]) {
    resumes.sort_by(|a, b| {
        a.nom
            .to_lowercase()
            .cmp(&b.nom.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
}

/// Hexadécimal minuscule.
pub fn hex(octets: &[u8]) -> String {
    const CHIFFRES: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(octets.len() * 2);
    for &o in octets {
        for q in [o >> 4, o & 0x0F] {
            s.push(CHIFFRES.get(q as usize).map(|&c| c as char).unwrap_or('0'));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustpiz_rpfx::exemples::REBOND;
    use rustpiz_rpfx::manifeste;

    #[test]
    fn accesseurs_effet_perso() {
        let (m, c) = manifeste::analyser(REBOND.effet_toml, false).expect("rebond");
        let e = EffetPerso {
            valide: EffetValide {
                manifeste: m,
                chronologie: c,
                shader: None,
                apercu_present: false,
            },
            empreinte: [0x5a; 32],
            chemin: PathBuf::from("rebond.rpfx"),
        };
        assert_eq!(e.id().as_str(), "rebond");
        assert_eq!(e.nom(), "Rebond");
        assert_eq!(e.empreinte_hex(), "5a".repeat(32));
        assert_eq!(e.cle_shader(), None);
    }

    #[test]
    fn resume_et_tri() {
        let (m, c) = manifeste::analyser(REBOND.effet_toml, false).expect("rebond");
        let e = EffetPerso {
            valide: EffetValide {
                manifeste: m,
                chronologie: c,
                shader: None,
                apercu_present: false,
            },
            empreinte: [1; 32],
            chemin: PathBuf::from("rebond.rpfx"),
        };
        let r = ResumePerso::depuis(&e);
        assert_eq!(r.id.as_str(), "rebond");
        assert_eq!(r.nom, "Rebond");
        assert_eq!(r.version, "1.0.0");
        assert!(!r.avec_shader && r.cle.is_none());
        let autre = |id: &str, nom: &str| ResumePerso {
            id: IdPerso::nouveau(id).expect("id"),
            nom: nom.into(),
            ..r.clone()
        };
        let mut v = vec![
            autre("b", "zeta"),
            autre("c", "Alpha"),
            autre("a", "alpha"),
            r.clone(),
        ];
        trier(&mut v);
        let ids: Vec<&str> = v.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["a", "c", "rebond", "b"]);
    }

    #[test]
    fn hexadecimal() {
        assert_eq!(hex(&[]), "");
        assert_eq!(hex(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
        assert_eq!(hex(&[0xabu8; 32]).len(), 64);
    }
}
