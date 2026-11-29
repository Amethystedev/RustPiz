//! Réessais de l'ajout de l'icône dans la zone de notification : décision
//! PURE (testée sur l'hôte), pilotée par un minuteur dans `tray.rs`.
//!
//! Une série est ouverte quand l'ajout échoue (shell pas encore prêt à
//! l'ouverture de session, Explorateur en cours de redémarrage). Elle est
//! bornée à [`REESSAIS_MAX`] essais.

/// Intervalle entre deux essais (ms).
pub const PERIODE_MS: u32 = 2000;
/// Nombre d'essais d'une série, après l'échec qui l'a ouverte (2 min).
pub const REESSAIS_MAX: u32 = 60;

/// Chemin qui a ouvert la série.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origine {
    /// Ajout initial au démarrage : un abandon est signalé par une boîte.
    Demarrage,
    /// Barre des tâches recréée (« TaskbarCreated ») : jamais de boîte.
    BarreRecreee,
}

/// Série de réessais en cours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Serie {
    pub origine: Origine,
    /// Réessais déjà échoués.
    pub echecs: u32,
}

/// Décision après l'échec d'un réessai.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suite {
    /// Attendre le prochain essai.
    Continuer(Serie),
    /// Dernier essai échoué.
    Abandonner { boite: bool },
}

/// Ouvre une série, ou repart de zéro si une série `precedente` est en
/// cours (nouvelle barre des tâches). Une série de démarrage le reste : son
/// abandon doit toujours être signalé.
pub fn ouvrir(precedente: Option<Serie>, origine: Origine) -> Serie {
    let origine = match precedente {
        Some(s) if s.origine == Origine::Demarrage => Origine::Demarrage,
        _ => origine,
    };
    Serie { origine, echecs: 0 }
}

/// Suite à donner à l'échec d'un réessai de `serie`.
pub fn apres_echec(serie: Serie) -> Suite {
    let echecs = serie.echecs.saturating_add(1);
    if echecs >= REESSAIS_MAX {
        Suite::Abandonner { boite: serie.origine == Origine::Demarrage }
    } else {
        Suite::Continuer(Serie { echecs, ..serie })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nombre de réessais jusqu'à l'abandon, et boîte demandée ou non.
    fn derouler(mut serie: Serie) -> (u32, bool) {
        for essai in 1..=10 * REESSAIS_MAX {
            match apres_echec(serie) {
                Suite::Continuer(s) => serie = s,
                Suite::Abandonner { boite } => return (essai, boite),
            }
        }
        panic!("série non bornée");
    }

    #[test]
    fn series_bornees() {
        assert_eq!(derouler(ouvrir(None, Origine::Demarrage)), (REESSAIS_MAX, true));
        assert_eq!(derouler(ouvrir(None, Origine::BarreRecreee)), (REESSAIS_MAX, false));
        let duree = PERIODE_MS * REESSAIS_MAX;
        assert!((60_000..=120_000).contains(&duree));
        let saturee = Serie { origine: Origine::BarreRecreee, echecs: u32::MAX };
        assert_eq!(apres_echec(saturee), Suite::Abandonner { boite: false });
    }

    #[test]
    fn reouverture() {
        let demarrage = Serie { origine: Origine::Demarrage, echecs: 59 };
        assert_eq!(
            ouvrir(Some(demarrage), Origine::BarreRecreee),
            Serie { origine: Origine::Demarrage, echecs: 0 }
        );
        let barre = Serie { origine: Origine::BarreRecreee, echecs: 12 };
        assert_eq!(
            ouvrir(Some(barre), Origine::BarreRecreee),
            Serie { origine: Origine::BarreRecreee, echecs: 0 }
        );
        assert_eq!(ouvrir(Some(barre), Origine::Demarrage).origine, Origine::Demarrage);
    }
}
