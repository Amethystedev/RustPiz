//! Commandes de RustPiz Studio (logique pure) : identifiants des menus,
//! libellés, raccourcis clavier, libellés dynamiques « Annuler / Rétablir ».
//!
//! Chaque commande a un identifiant Win32 (`WM_COMMAND`) unique et stable ;
//! [`Commande::depuis_id`] est l'inverse exact de [`Commande::id`] (testé).
//! Raccourcis : la table [`ACCELERATEURS`] (Ctrl+N/O/S, Ctrl+Maj+S, Ctrl+Z,
//! Ctrl+Y, Ctrl+Maj+Z, F1) est traduite par la boucle de messages, quel que
//! soit le contrôle qui a le focus. Espace (lecture) et Suppr (image clé)
//! ne sont PAS des accélérateurs : ils agissent seulement quand l'aperçu ou
//! la timeline a le focus (sinon on ne pourrait plus taper d'espace dans un
//! champ) ; le menu les affiche quand même.

use rustpiz_rpfx::{Cible, Interp};

use crate::edition::{nom_interp, nom_piste};
use crate::gabarits::Gabarit;
use crate::lecture::VITESSES;

/// Commande de l'application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Commande {
    /// Nouveau document depuis un modèle (index de [`Gabarit::TOUS`]).
    Nouveau(usize),
    Ouvrir,
    Enregistrer,
    EnregistrerSous,
    Installer,
    Quitter,
    Annuler,
    Retablir,
    SupprimerImage,
    /// Ajoute une image clé à la tête de lecture sur la piste choisie.
    AjouterImageTete,
    /// Ajoute une piste (index de [`Cible::TOUTES`]).
    AjouterPiste(usize),
    SupprimerPiste,
    /// Interpolation de l'image clé choisie (index de [`Interp::TOUTES`]).
    Interpolation(usize),
    AjouterShader,
    RetirerShader,
    LectureBasculer,
    Boucle,
    SensFermeture,
    SensOuverture,
    /// Vitesse de lecture (index de [`VITESSES`]).
    Vitesse(usize),
    ToutVoir,
    ZoomPlus,
    ZoomMoins,
    APropos,
}

const BASE_NOUVEAU: u16 = 110;
const BASE_PISTE: u16 = 400;
const BASE_INTERP: u16 = 440;
const BASE_VITESSE: u16 = 460;

/// Commandes simples (sans paramètre) et leurs identifiants.
const SIMPLES: [(Commande, u16); 19] = [
    (Commande::Ouvrir, 101),
    (Commande::Enregistrer, 102),
    (Commande::EnregistrerSous, 103),
    (Commande::Installer, 104),
    (Commande::Quitter, 105),
    (Commande::Annuler, 201),
    (Commande::Retablir, 202),
    (Commande::SupprimerImage, 203),
    (Commande::AjouterImageTete, 204),
    (Commande::SupprimerPiste, 205),
    (Commande::AjouterShader, 206),
    (Commande::RetirerShader, 207),
    (Commande::LectureBasculer, 301),
    (Commande::Boucle, 302),
    (Commande::SensFermeture, 303),
    (Commande::SensOuverture, 304),
    (Commande::ToutVoir, 305),
    (Commande::ZoomPlus, 306),
    (Commande::ZoomMoins, 307),
];

/// Identifiant de « À propos ».
const ID_A_PROPOS: u16 = 501;

impl Commande {
    /// Identifiant `WM_COMMAND` (toujours > 100 et < 600).
    pub fn id(self) -> u16 {
        match self {
            Commande::Nouveau(k) => BASE_NOUVEAU + k.min(Gabarit::TOUS.len() - 1) as u16,
            Commande::AjouterPiste(k) => BASE_PISTE + k.min(Cible::TOUTES.len() - 1) as u16,
            Commande::Interpolation(k) => BASE_INTERP + k.min(Interp::TOUTES.len() - 1) as u16,
            Commande::Vitesse(k) => BASE_VITESSE + k.min(VITESSES.len() - 1) as u16,
            Commande::APropos => ID_A_PROPOS,
            c => SIMPLES.iter().find(|(s, _)| *s == c).map(|(_, id)| *id).unwrap_or(0),
        }
    }

    /// Commande d'un identifiant (`None` : inconnu).
    pub fn depuis_id(id: u16) -> Option<Commande> {
        let dans = |base: u16, n: usize| (id >= base && ((id - base) as usize) < n).then(|| (id - base) as usize);
        if let Some(k) = dans(BASE_NOUVEAU, Gabarit::TOUS.len()) {
            return Some(Commande::Nouveau(k));
        }
        if let Some(k) = dans(BASE_PISTE, Cible::TOUTES.len()) {
            return Some(Commande::AjouterPiste(k));
        }
        if let Some(k) = dans(BASE_INTERP, Interp::TOUTES.len()) {
            return Some(Commande::Interpolation(k));
        }
        if let Some(k) = dans(BASE_VITESSE, VITESSES.len()) {
            return Some(Commande::Vitesse(k));
        }
        if id == ID_A_PROPOS {
            return Some(Commande::APropos);
        }
        SIMPLES.iter().find(|(_, i)| *i == id).map(|(c, _)| *c)
    }

    /// Raccourci affiché dans le menu.
    pub fn raccourci(self) -> Option<&'static str> {
        Some(match self {
            Commande::Nouveau(0) => "Ctrl+N",
            Commande::Ouvrir => "Ctrl+O",
            Commande::Enregistrer => "Ctrl+S",
            Commande::EnregistrerSous => "Ctrl+Maj+S",
            Commande::Annuler => "Ctrl+Z",
            Commande::Retablir => "Ctrl+Y",
            Commande::SupprimerImage => "Suppr",
            Commande::AjouterImageTete => "Entrée",
            Commande::LectureBasculer => "Espace",
            Commande::ToutVoir => "0",
            Commande::ZoomPlus => "+",
            Commande::ZoomMoins => "-",
            Commande::APropos => "F1",
            _ => return None,
        })
    }

    /// Libellé du menu (avec `&` de mnémonique, sans raccourci).
    pub fn libelle(self) -> String {
        match self {
            Commande::Nouveau(k) => Gabarit::TOUS.get(k).map(|g| echapper(g.libelle())).unwrap_or_default(),
            Commande::Ouvrir => "&Ouvrir…".into(),
            Commande::Enregistrer => "&Enregistrer".into(),
            Commande::EnregistrerSous => "Enregistrer &sous…".into(),
            Commande::Installer => "&Installer dans RustPiz…".into(),
            Commande::Quitter => "&Quitter".into(),
            Commande::Annuler => "&Annuler".into(),
            Commande::Retablir => "&Rétablir".into(),
            Commande::SupprimerImage => "&Supprimer l'image clé".into(),
            Commande::AjouterImageTete => "Ajouter une image clé à la &tête de lecture".into(),
            Commande::AjouterPiste(k) => Cible::TOUTES.get(k).map(|c| echapper(&nom_piste(*c))).unwrap_or_default(),
            Commande::SupprimerPiste => "Supprimer la &piste choisie".into(),
            Commande::Interpolation(k) => Interp::TOUTES.get(k).map(|i| echapper(nom_interp(*i))).unwrap_or_default(),
            Commande::AjouterShader => "Ajouter un s&hader (gabarit)".into(),
            Commande::RetirerShader => "Retirer le s&hader".into(),
            Commande::LectureBasculer => "&Lecture / Pause".into(),
            Commande::Boucle => "&Boucle".into(),
            Commande::SensFermeture => "Sens : &Fermeture".into(),
            Commande::SensOuverture => "Sens : &Ouverture".into(),
            Commande::Vitesse(k) => VITESSES.get(k).map(|v| libelle_vitesse(*v)).unwrap_or_default(),
            Commande::ToutVoir => "&Voir toute la durée".into(),
            Commande::ZoomPlus => "&Zoom avant".into(),
            Commande::ZoomMoins => "Zoom a&rrière".into(),
            Commande::APropos => "À &propos de RustPiz Studio…".into(),
        }
    }

    /// Texte complet d'une entrée de menu : libellé + tabulation + raccourci.
    pub fn texte_menu(self) -> String {
        avec_raccourci(&self.libelle(), self.raccourci())
    }
}

/// Double les `&` (texte affiché tel quel dans un menu).
pub fn echapper(texte: &str) -> String {
    texte.replace('&', "&&")
}

/// Libellé + raccourci aligné à droite (tabulation des menus Win32).
pub fn avec_raccourci(libelle: &str, raccourci: Option<&str>) -> String {
    match raccourci {
        Some(r) => format!("{libelle}\t{r}"),
        None => libelle.to_string(),
    }
}

/// Libellé d'une vitesse (« 0,25× »).
pub fn libelle_vitesse(v: f64) -> String {
    format!("{}×", crate::texte::nombre_fr(v, 2))
}

/// Texte de l'entrée « Annuler » selon la prochaine opération annulable
/// (`Document::libelle_annuler`) : « &Annuler : Ajouter une image clé ».
pub fn texte_annuler(operation: Option<&str>) -> String {
    let base = match operation {
        Some(o) => format!("&Annuler : {}", echapper(o)),
        None => "&Annuler".to_string(),
    };
    avec_raccourci(&base, Commande::Annuler.raccourci())
}

/// Texte de l'entrée « Rétablir » (`Document::libelle_retablir`).
pub fn texte_retablir(operation: Option<&str>) -> String {
    let base = match operation {
        Some(o) => format!("&Rétablir : {}", echapper(o)),
        None => "&Rétablir".to_string(),
    };
    avec_raccourci(&base, Commande::Retablir.raccourci())
}

/// Codes de touches virtuelles Win32 utilisés par les raccourcis.
pub mod vk {
    pub const F1: u16 = 0x70;
    pub const N: u16 = 0x4E;
    pub const O: u16 = 0x4F;
    pub const S: u16 = 0x53;
    pub const Y: u16 = 0x59;
    pub const Z: u16 = 0x5A;
}

/// Raccourci global (table d'accélérateurs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accelerateur {
    pub touche: u16,
    pub ctrl: bool,
    pub maj: bool,
    pub commande: Commande,
}

/// Table des accélérateurs.
pub const ACCELERATEURS: [Accelerateur; 8] = [
    Accelerateur { touche: vk::N, ctrl: true, maj: false, commande: Commande::Nouveau(0) },
    Accelerateur { touche: vk::O, ctrl: true, maj: false, commande: Commande::Ouvrir },
    Accelerateur { touche: vk::S, ctrl: true, maj: false, commande: Commande::Enregistrer },
    Accelerateur { touche: vk::S, ctrl: true, maj: true, commande: Commande::EnregistrerSous },
    Accelerateur { touche: vk::Z, ctrl: true, maj: false, commande: Commande::Annuler },
    Accelerateur { touche: vk::Y, ctrl: true, maj: false, commande: Commande::Retablir },
    Accelerateur { touche: vk::Z, ctrl: true, maj: true, commande: Commande::Retablir },
    Accelerateur { touche: vk::F1, ctrl: false, maj: false, commande: Commande::APropos },
];

/// Toutes les commandes (tests, construction des menus).
pub fn toutes() -> Vec<Commande> {
    let mut v: Vec<Commande> = SIMPLES.iter().map(|(c, _)| *c).collect();
    v.extend((0..Gabarit::TOUS.len()).map(Commande::Nouveau));
    v.extend((0..Cible::TOUTES.len()).map(Commande::AjouterPiste));
    v.extend((0..Interp::TOUTES.len()).map(Commande::Interpolation));
    v.extend((0..VITESSES.len()).map(Commande::Vitesse));
    v.push(Commande::APropos);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn identifiants_uniques_et_reversibles() {
        let toutes = toutes();
        let mut vus = HashSet::new();
        for c in &toutes {
            let id = c.id();
            assert!((100..600).contains(&id), "{c:?} {id}");
            assert!(vus.insert(id), "doublon {id} ({c:?})");
            assert_eq!(Commande::depuis_id(id), Some(*c));
            assert!(!c.libelle().is_empty(), "{c:?}");
        }
        assert_eq!(Commande::depuis_id(0), None);
        assert_eq!(Commande::depuis_id(599), None);
        assert_eq!(Commande::depuis_id(BASE_PISTE + 16), None);
        // Index hors bornes ramené au dernier (jamais d'identifiant inconnu).
        assert_eq!(Commande::depuis_id(Commande::Vitesse(99).id()), Some(Commande::Vitesse(VITESSES.len() - 1)));
    }

    #[test]
    fn libelles_dynamiques() {
        assert_eq!(texte_annuler(None), "&Annuler\tCtrl+Z");
        assert_eq!(texte_annuler(Some("Ajouter une image clé")), "&Annuler : Ajouter une image clé\tCtrl+Z");
        assert_eq!(texte_retablir(Some("A & B")), "&Rétablir : A && B\tCtrl+Y");
        assert_eq!(Commande::Enregistrer.texte_menu(), "&Enregistrer\tCtrl+S");
        assert_eq!(Commande::Installer.texte_menu(), "&Installer dans RustPiz…");
        assert_eq!(libelle_vitesse(0.25), "0,25×");
        assert_eq!(Commande::Vitesse(3).libelle(), "1×");
        assert_eq!(Commande::AjouterPiste(0).libelle(), "Décalage X");
    }

    #[test]
    fn accelerateurs_coherents() {
        let mut vus = HashSet::new();
        for a in ACCELERATEURS {
            assert!(vus.insert((a.touche, a.ctrl, a.maj)), "raccourci en double {a:?}");
            assert!(Commande::depuis_id(a.commande.id()).is_some());
        }
        // Chaque raccourci affiché par une commande qui est un accélérateur
        // correspond à une entrée de la table.
        for (c, attendu) in [
            (Commande::Nouveau(0), (vk::N, true, false)),
            (Commande::Ouvrir, (vk::O, true, false)),
            (Commande::Enregistrer, (vk::S, true, false)),
            (Commande::EnregistrerSous, (vk::S, true, true)),
            (Commande::Annuler, (vk::Z, true, false)),
            (Commande::Retablir, (vk::Y, true, false)),
            (Commande::APropos, (vk::F1, false, false)),
        ] {
            assert!(ACCELERATEURS.iter().any(|a| a.commande == c && (a.touche, a.ctrl, a.maj) == attendu), "{c:?}");
        }
    }
}
