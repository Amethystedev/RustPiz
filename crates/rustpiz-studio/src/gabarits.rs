//! Modèles de départ d'un nouvel effet (logique pure).
//!
//! Tous produisent un document VALIDE (enregistrable tel quel) et non
//! modifié. Les exemples viennent de `rustpiz-rpfx` (fichiers de
//! `exemples-effets/`, source unique) ; les commentaires de leurs
//! `effet.toml` ne sont pas conservés (le modèle d'édition ne les garde pas).

use rustpiz_rpfx::{exemples, EffetEdition, ModeleEffet};

use crate::edition::Document;

/// Modèle de départ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gabarit {
    /// Effet minimal sans shader : fondu de 300 ms.
    Vide,
    /// Exemple « Rebond » (sans shader : échelle et opacité).
    Rebond,
    /// Exemple « Vague » (shader, p0 et p1).
    Vague,
    /// Exemple « Dissolution » (shader, liseré coloré).
    Dissolution,
    /// Shader vierge : gabarit HLSL commenté et manifeste minimal.
    ShaderVierge,
}

impl Gabarit {
    /// Tous les modèles, dans l'ordre d'affichage.
    pub const TOUS: [Gabarit; 5] = [Gabarit::Vide, Gabarit::Rebond, Gabarit::Vague, Gabarit::Dissolution, Gabarit::ShaderVierge];

    /// Libellé affiché.
    pub fn libelle(self) -> &'static str {
        match self {
            Gabarit::Vide => "Effet vide (fondu)",
            Gabarit::Rebond => "Exemple : Rebond",
            Gabarit::Vague => "Exemple : Vague (shader)",
            Gabarit::Dissolution => "Exemple : Dissolution (shader)",
            Gabarit::ShaderVierge => "Shader vierge (gabarit HLSL)",
        }
    }

    /// Description courte.
    pub fn description(self) -> &'static str {
        match self {
            Gabarit::Vide => "Une piste d'opacité de 1 à 0 en 300 ms, à compléter.",
            Gabarit::Rebond => "La fenêtre gonfle légèrement puis se réduit à rien (sans shader).",
            Gabarit::Vague => "La fenêtre ondule puis s'efface ; amplitude et fréquence par p0 et p1.",
            Gabarit::Dissolution => "La fenêtre se dissout avec un liseré lumineux (couleur par p1 à p3).",
            Gabarit::ShaderVierge => "Un shader de fondu commenté, point de départ d'un effet programmé.",
        }
    }

    /// Effet correspondant.
    pub fn effet(self) -> EffetEdition {
        let exemple = |e: exemples::Exemple| EffetEdition {
            // Les exemples sont valides (testé dans rustpiz-rpfx) ; repli
            // sur l'effet vide par prudence.
            modele: ModeleEffet::depuis_toml(e.effet_toml).unwrap_or_else(|_| modele_vide()),
            shader: e.shader.map(str::to_string),
            apercu: None,
            lisezmoi: None,
        };
        match self {
            Gabarit::Vide => EffetEdition { modele: modele_vide(), shader: None, apercu: None, lisezmoi: None },
            Gabarit::Rebond => exemple(exemples::REBOND),
            Gabarit::Vague => exemple(exemples::VAGUE),
            Gabarit::Dissolution => exemple(exemples::DISSOLUTION),
            Gabarit::ShaderVierge => EffetEdition {
                modele: ModeleEffet::depuis_toml(exemples::GABARIT_MANIFESTE_SHADER).unwrap_or_else(|_| modele_vide()),
                shader: Some(exemples::GABARIT_SHADER.to_string()),
                apercu: None,
                lisezmoi: None,
            },
        }
    }

    /// Nouveau document (non modifié, sans chemin).
    pub fn document(self) -> Document {
        Document::nouveau(self.effet(), None)
    }
}

/// Effet vide valide : fondu de 300 ms, identifiant `mon_effet`.
fn modele_vide() -> ModeleEffet {
    let mut m = ModeleEffet::nouveau("mon_effet", "Mon effet", "Moi");
    m.description = "Effet créé avec RustPiz Studio.".to_string();
    m
}

/// Texte du gabarit de shader (réexport pour la coque).
pub const GABARIT_SHADER: &str = exemples::GABARIT_SHADER;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tous_les_gabarits_sont_valides_et_propres() {
        for g in Gabarit::TOUS {
            let d = g.document();
            assert!(d.problemes().is_empty(), "{g:?} : {:?}", d.problemes());
            assert!(!d.est_modifie());
            assert!(d.chemin().is_none());
            assert!(d.octets_rpfx().is_ok(), "{g:?}");
            assert!(!g.libelle().is_empty() && !g.description().is_empty());
        }
        assert!(!Gabarit::Vide.document().a_shader());
        assert!(Gabarit::ShaderVierge.document().a_shader());
        assert_eq!(Gabarit::ShaderVierge.document().shader(), Some(GABARIT_SHADER));
        assert_eq!(Gabarit::Vide.document().modele().id, "mon_effet");
        assert_eq!(Gabarit::Rebond.document().modele().id, "rebond");
        let ids: Vec<_> = Gabarit::TOUS.iter().map(|g| g.document().modele().id.clone()).collect();
        assert_eq!(ids.len(), 5);
    }
}
