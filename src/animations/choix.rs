//! Effet d'ouverture / fermeture choisi (module pur, v0.9.0).
//!
//! [`EffetAnimation`] (catalogue des effets intégrés) reste intact ; un
//! effet perso importé (`effet_fenetre = "perso:<id>"`) passe par
//! [`ChoixEffet::Perso`]. [`resoudre`] convertit le nom de la configuration
//! en choix, avec repli sur « Fondu » si l'effet perso est introuvable.

use std::rc::Rc;

use super::catalogue::{EffetAnimation, Moteur};
use super::perso::{EffetPerso, IdPerso};
use super::plan::SourceShader;

/// Effet choisi pour les animations d'ouverture / fermeture.
#[derive(Debug, Clone)]
pub enum ChoixEffet {
    Integre(EffetAnimation),
    Perso(Rc<EffetPerso>),
}

impl ChoixEffet {
    /// Vrai pour « Aucun » (aucune animation).
    pub fn est_aucun(&self) -> bool {
        matches!(self, ChoixEffet::Integre(EffetAnimation::Aucun))
    }

    /// Nom de la configuration (`zoom`, `perso:<id>`…).
    pub fn nom_config(&self) -> String {
        match self {
            ChoixEffet::Integre(e) => e.nom_config().to_string(),
            ChoixEffet::Perso(p) => p.id().nom_config(),
        }
    }

    /// Nom affiché.
    pub fn nom(&self) -> String {
        match self {
            ChoixEffet::Integre(e) => e.nom().to_string(),
            ChoixEffet::Perso(p) => format!("{} (perso)", p.nom()),
        }
    }

    /// Source du shader de l'effet (`None` : effet de composition).
    pub fn source_shader(&self) -> Option<SourceShader> {
        match self {
            ChoixEffet::Integre(e) if e.moteur() == Moteur::Shader => {
                Some(SourceShader::Integre(*e))
            }
            ChoixEffet::Integre(_) => None,
            ChoixEffet::Perso(p) if p.valide.shader.is_some() => {
                Some(SourceShader::Perso(p.clone()))
            }
            ChoixEffet::Perso(_) => None,
        }
    }
}

impl PartialEq for ChoixEffet {
    fn eq(&self, autre: &Self) -> bool {
        match (self, autre) {
            (ChoixEffet::Integre(a), ChoixEffet::Integre(b)) => a == b,
            (ChoixEffet::Perso(a), ChoixEffet::Perso(b)) => {
                a.id() == b.id() && a.empreinte == b.empreinte
            }
            _ => false,
        }
    }
}

/// Résultat de la résolution d'un nom d'effet.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolution {
    pub choix: ChoixEffet,
    /// Message à journaliser (effet perso introuvable).
    pub avertissement: Option<String>,
}

/// Résout le nom de la configuration : effet intégré, effet perso trouvé
/// par `trouver`, effet perso absent (repli « Fondu » + avertissement), ou
/// nom inconnu (« Aucun », déjà signalé par la validation de la
/// configuration).
pub fn resoudre(nom: &str, trouver: &impl Fn(&IdPerso) -> Option<Rc<EffetPerso>>) -> Resolution {
    if let Some(e) = EffetAnimation::depuis_nom(nom) {
        return Resolution {
            choix: ChoixEffet::Integre(e),
            avertissement: None,
        };
    }
    match IdPerso::depuis_nom_config(nom) {
        Some(id) => match trouver(&id) {
            Some(p) => Resolution {
                choix: ChoixEffet::Perso(p),
                avertissement: None,
            },
            None => Resolution {
                choix: ChoixEffet::Integre(EffetAnimation::Fondu),
                avertissement: Some(format!(
                    "effet perso « {} » introuvable : repli Fondu",
                    id.as_str()
                )),
            },
        },
        None => Resolution {
            choix: ChoixEffet::Integre(EffetAnimation::Aucun),
            avertissement: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::animations::perso::exemple_rebond;

    fn rebond() -> Rc<EffetPerso> {
        Rc::new(EffetPerso {
            valide: exemple_rebond(),
            empreinte: [7; 32],
            chemin: PathBuf::from("rebond.rpfx"),
        })
    }

    #[test]
    fn integres_resolus_sans_avertissement() {
        let aucun = |_: &IdPerso| -> Option<Rc<EffetPerso>> { panic!("pas de recherche") };
        for e in EffetAnimation::TOUS {
            let r = resoudre(e.nom_config(), &aucun);
            assert_eq!(r.choix, ChoixEffet::Integre(e));
            assert!(r.avertissement.is_none());
            assert_eq!(r.choix.nom_config(), e.nom_config());
            assert_eq!(r.choix.est_aucun(), e == EffetAnimation::Aucun);
            assert_eq!(
                r.choix.source_shader().map(|s| s.cle()),
                (e.moteur() == Moteur::Shader)
                    .then_some(crate::animations::effets_shader::CleShader::Integre(e))
            );
        }
        assert_eq!(
            resoudre(" Zoom ", &aucun).choix,
            ChoixEffet::Integre(EffetAnimation::Zoom)
        );
    }

    #[test]
    fn perso_trouve() {
        let e = rebond();
        let trouver = |id: &IdPerso| (id.as_str() == "rebond").then(|| e.clone());
        let r = resoudre("Perso:Rebond", &trouver);
        assert!(r.avertissement.is_none());
        assert!(matches!(&r.choix, ChoixEffet::Perso(p) if Rc::ptr_eq(p, &e)));
        assert_eq!(r.choix.nom_config(), "perso:rebond");
        assert_eq!(r.choix.nom(), "Rebond (perso)");
        assert!(!r.choix.est_aucun());
        // Sans shader : composition.
        assert!(r.choix.source_shader().is_none());
    }

    #[test]
    fn perso_absent_repli_fondu() {
        let r = resoudre("perso:disparu", &|_: &IdPerso| None);
        assert_eq!(r.choix, ChoixEffet::Integre(EffetAnimation::Fondu));
        let a = r.avertissement.expect("avertissement");
        assert!(a.contains("disparu") && a.contains("Fondu"), "{a}");
    }

    #[test]
    fn inconnu_aucun() {
        for nom in ["", "n'importe quoi", "perso:", "perso:A B", "perso:con"] {
            let r = resoudre(nom, &|_: &IdPerso| None);
            assert_eq!(r.choix, ChoixEffet::Integre(EffetAnimation::Aucun), "{nom}");
            assert!(r.avertissement.is_none());
        }
    }
}
