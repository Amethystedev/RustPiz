//! Liste des effets d'ouverture / fermeture de la fenêtre de paramètres
//! (v0.9.0, logique pure) : effets intégrés puis effets perso importés.
//!
//! Chaque entrée garde le nom de la configuration (`zoom`, `perso:<id>`…)
//! qu'écrira « Valider ». Un effet perso choisi dans `config.toml` mais
//! introuvable (fichier supprimé ou refusé) reste dans la liste, en dernière
//! position et sélectionné, avec la mention du repli : « Valider » ne
//! change donc pas la configuration en silence.

use crate::animations::perso::IdPerso;
use crate::animations::EffetAnimation;

/// Nom de configuration de l'effet sélectionné à défaut (comme le défaut
/// de `config.toml`).
pub const EFFET_PAR_DEFAUT: &str = "zoom";

/// Élément de la liste déroulante des effets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntreeEffet {
    /// Nom écrit dans `config.toml` (`effet_fenetre`).
    pub nom_config: String,
    /// Texte affiché.
    pub libelle: String,
}

/// Libellé d'un effet perso installé.
pub fn libelle_perso(nom: &str, disponible: bool) -> String {
    if disponible {
        format!("{nom} (perso)")
    } else {
        format!("{nom} (perso) (indisponible : voir journal)")
    }
}

/// Libellé d'un effet perso choisi dans la configuration mais introuvable.
pub fn libelle_introuvable(id: &IdPerso) -> String {
    format!("{} (perso introuvable : Fondu utilisé)", id.as_str())
}

/// Nom de configuration normalisé : effet intégré (alias et casse acceptés)
/// -> son nom canonique ; effet perso -> `perso:<id>` en minuscules ;
/// sinon le texte nettoyé (espaces retirés, minuscules).
pub fn normaliser(nom: &str) -> String {
    if let Some(e) = EffetAnimation::depuis_nom(nom) {
        return e.nom_config().to_string();
    }
    if let Some(id) = IdPerso::depuis_nom_config(nom) {
        return id.nom_config();
    }
    nom.trim().to_lowercase()
}

/// Construit la liste : `integres` (nom de configuration, libellé) dans
/// l'ordre donné (celui de `EffetAnimation::TOUS`), puis `perso` (nom de
/// configuration `perso:<id>`, libellé de [`libelle_perso`]), dans l'ordre
/// donné. Sélection : l'entrée de `courant` (normalisé) ; un effet perso
/// absent est ajouté à la fin ([`libelle_introuvable`]) et sélectionné ;
/// sinon [`EFFET_PAR_DEFAUT`] (à défaut la première entrée).
pub fn construire(
    integres: &[(String, String)],
    perso: &[(String, String)],
    courant: &str,
) -> (Vec<EntreeEffet>, usize) {
    let mut entrees: Vec<EntreeEffet> = integres
        .iter()
        .chain(perso.iter())
        .map(|(nom_config, libelle)| EntreeEffet {
            nom_config: nom_config.clone(),
            libelle: libelle.clone(),
        })
        .collect();
    let courant = normaliser(courant);
    if let Some(i) = entrees.iter().position(|e| e.nom_config == courant) {
        return (entrees, i);
    }
    if let Some(id) = IdPerso::depuis_nom_config(&courant) {
        let i = entrees.len();
        entrees.push(EntreeEffet {
            nom_config: id.nom_config(),
            libelle: libelle_introuvable(&id),
        });
        return (entrees, i);
    }
    let defaut = entrees
        .iter()
        .position(|e| e.nom_config == EFFET_PAR_DEFAUT)
        .unwrap_or(0);
    (entrees, defaut)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn integres() -> Vec<(String, String)> {
        EffetAnimation::TOUS
            .iter()
            .map(|e| (e.nom_config().to_string(), e.libelle_menu()))
            .collect()
    }

    fn perso() -> Vec<(String, String)> {
        vec![
            ("perso:rebond".to_string(), libelle_perso("Rebond", true)),
            ("perso:vague".to_string(), libelle_perso("Vague", false)),
        ]
    }

    #[test]
    fn ordre_integres_puis_perso() {
        let (l, _) = construire(&integres(), &perso(), "zoom");
        assert_eq!(l.len(), EffetAnimation::TOUS.len() + 2);
        for (e, i) in l.iter().zip(EffetAnimation::TOUS) {
            assert_eq!(e.nom_config, i.nom_config());
        }
        let n = EffetAnimation::TOUS.len();
        assert_eq!(l[n].nom_config, "perso:rebond");
        assert_eq!(l[n].libelle, "Rebond (perso)");
        assert_eq!(
            l[n + 1].libelle,
            "Vague (perso) (indisponible : voir journal)"
        );
    }

    #[test]
    fn selection() {
        let n = EffetAnimation::TOUS.len();
        let index = |c: &str| construire(&integres(), &perso(), c).1;
        let pos = |e: EffetAnimation| {
            EffetAnimation::TOUS
                .iter()
                .position(|x| *x == e)
                .unwrap_or(99)
        };
        assert_eq!(index("zoom"), pos(EffetAnimation::Zoom));
        assert_eq!(index("fondu"), pos(EffetAnimation::Fondu));
        // Alias, casse et espaces d'un effet intégré.
        assert_eq!(index(" TV "), pos(EffetAnimation::Television));
        assert_eq!(index("aucun"), pos(EffetAnimation::Aucun));
        // Effet perso installé (préfixe insensible à la casse).
        assert_eq!(index("perso:vague"), n + 1);
        assert_eq!(index(" PERSO:Rebond "), n);
    }

    #[test]
    fn perso_introuvable_conserve() {
        let n = EffetAnimation::TOUS.len();
        let (l, i) = construire(&integres(), &perso(), "perso:Disparu");
        assert_eq!(l.len(), n + 3);
        assert_eq!(i, n + 2);
        assert_eq!(l[i].nom_config, "perso:disparu");
        assert_eq!(l[i].libelle, "disparu (perso introuvable : Fondu utilisé)");
        // Sans aucun effet perso installé : idem.
        let (l, i) = construire(&integres(), &[], "perso:x");
        assert_eq!((l.len(), i), (n + 1, n));
        assert_eq!(l[i].nom_config, "perso:x");
    }

    #[test]
    fn repli_zoom() {
        let zoom = EffetAnimation::TOUS
            .iter()
            .position(|e| *e == EffetAnimation::Zoom)
            .unwrap_or(99);
        for courant in ["", "inconnu", "perso:", "perso:Bad id!", "perso:con"] {
            let (l, i) = construire(&integres(), &perso(), courant);
            assert_eq!(l.len(), EffetAnimation::TOUS.len() + 2, "{courant}");
            assert_eq!(i, zoom, "{courant}");
        }
        // Sans « zoom » : première entrée.
        let (_, i) = construire(&[("fondu".into(), "Fondu".into())], &[], "inconnu");
        assert_eq!(i, 0);
        // Liste vide : index 0 (aucune entrée, la liste n'a pas de sélection).
        let (l, i) = construire(&[], &[], "inconnu");
        assert!(l.is_empty() && i == 0);
    }

    #[test]
    fn normalisation() {
        assert_eq!(normaliser(" Rétrécissement "), "retrecissement");
        assert_eq!(normaliser("Perso:ABC"), "perso:abc");
        assert_eq!(normaliser(" Inconnu "), "inconnu");
    }
}
