//! Chronologie d'un effet perso (module pur, sans Win32).
//!
//! La chronologie décrit toujours la **fermeture** (t = 0 : fenêtre intacte).
//! Chaque cible porte une suite d'images clés déjà validées par
//! [`manifeste`](super::manifeste) : temps en secondes strictement croissants
//! (écart >= 2 ms), première image à t = 0, dernière <= durée. Elle est
//! convertie en [`Piste`]s (segments cubiques de `courbes`) de durée
//! exactement égale à celle de l'effet ; l'ouverture est obtenue par
//! inversion temporelle, comme pour les effets intégrés.

use std::collections::BTreeMap;

use crate::courbes::{Courbe, Piste};

/// Sens de l'animation (déplacé de RustPiz `plan.rs` en v0.9.1, qui le
/// réexporte).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sens {
    /// La fenêtre apparaît.
    Ouverture,
    /// La fenêtre disparaît.
    Fermeture,
}

/// Grandeur animée par une piste.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cible {
    /// Fraction de la largeur de l'image.
    DecalageX,
    /// Fraction de la hauteur de l'image.
    DecalageY,
    /// Échelle uniforme (exclusive avec `EchelleX` / `EchelleY`).
    Echelle,
    EchelleX,
    EchelleY,
    /// Degrés, positif = sens horaire.
    Rotation,
    Opacite,
    /// Écart-type du flou (px), effets sans shader seulement.
    Flou,
    /// Paramètre libre `p0`..`p7` du shader.
    P(u8),
}

impl Cible {
    /// Toutes les cibles, dans l'ordre de tri (celui des tables
    /// `[pistes.<clé>]` écrites par [`ModeleEffet::vers_toml`](crate::ModeleEffet::vers_toml)).
    pub const TOUTES: [Cible; 16] = [
        Cible::DecalageX,
        Cible::DecalageY,
        Cible::Echelle,
        Cible::EchelleX,
        Cible::EchelleY,
        Cible::Rotation,
        Cible::Opacite,
        Cible::Flou,
        Cible::P(0),
        Cible::P(1),
        Cible::P(2),
        Cible::P(3),
        Cible::P(4),
        Cible::P(5),
        Cible::P(6),
        Cible::P(7),
    ];

    /// Clé de la piste dans effet.toml (`decalage_x`, ..., `p0`..`p7`) ;
    /// `None` pour un paramètre libre hors de `P(0)`..`P(7)`.
    pub fn cle(self) -> Option<&'static str> {
        Some(match self {
            Cible::DecalageX => "decalage_x",
            Cible::DecalageY => "decalage_y",
            Cible::Echelle => "echelle",
            Cible::EchelleX => "echelle_x",
            Cible::EchelleY => "echelle_y",
            Cible::Rotation => "rotation",
            Cible::Opacite => "opacite",
            Cible::Flou => "flou",
            Cible::P(0) => "p0",
            Cible::P(1) => "p1",
            Cible::P(2) => "p2",
            Cible::P(3) => "p3",
            Cible::P(4) => "p4",
            Cible::P(5) => "p5",
            Cible::P(6) => "p6",
            Cible::P(7) => "p7",
            Cible::P(_) => return None,
        })
    }

    /// Vrai pour `p0`..`p7` (pistes réservées aux effets à shader).
    pub fn est_parametre(self) -> bool {
        matches!(self, Cible::P(_))
    }

    /// Cible permise selon la présence de `shader.hlsl` : `flou` est
    /// interdit avec shader, `p0`..`p7` l'exigent.
    pub fn permise(self, avec_shader: bool) -> bool {
        match self {
            Cible::Flou => !avec_shader,
            Cible::P(k) => avec_shader && k < 8,
            _ => true,
        }
    }

    /// Cible désignée par une clé de `[pistes.<clé>]`.
    pub fn depuis_cle(cle: &str) -> Option<Cible> {
        Some(match cle {
            "decalage_x" => Cible::DecalageX,
            "decalage_y" => Cible::DecalageY,
            "echelle" => Cible::Echelle,
            "echelle_x" => Cible::EchelleX,
            "echelle_y" => Cible::EchelleY,
            "rotation" => Cible::Rotation,
            "opacite" => Cible::Opacite,
            "flou" => Cible::Flou,
            "p0" => Cible::P(0),
            "p1" => Cible::P(1),
            "p2" => Cible::P(2),
            "p3" => Cible::P(3),
            "p4" => Cible::P(4),
            "p5" => Cible::P(5),
            "p6" => Cible::P(6),
            "p7" => Cible::P(7),
            _ => return None,
        })
    }

    /// Bornes (incluses) des valeurs de la cible.
    pub fn bornes(self) -> (f64, f64) {
        match self {
            Cible::DecalageX | Cible::DecalageY => (-2.0, 2.0),
            Cible::Echelle | Cible::EchelleX | Cible::EchelleY => (0.0, 4.0),
            Cible::Rotation => (-720.0, 720.0),
            Cible::Opacite => (0.0, 1.0),
            Cible::Flou => (0.0, 50.0),
            Cible::P(_) => (-10_000.0, 10_000.0),
        }
    }

    /// Valeur neutre (fenêtre intacte) ; `None` pour les paramètres libres.
    pub fn neutre(self) -> Option<f32> {
        match self {
            Cible::DecalageX | Cible::DecalageY | Cible::Rotation | Cible::Flou => Some(0.0),
            Cible::Echelle | Cible::EchelleX | Cible::EchelleY | Cible::Opacite => Some(1.0),
            Cible::P(_) => None,
        }
    }
}

/// Interpolation du segment qui ARRIVE à une image clé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interp {
    Lineaire,
    /// Valeur tenue puis saut à l'image clé.
    Palier,
    Entree,
    Sortie,
    EntreeSortie,
}

impl Interp {
    /// Toutes les interpolations (ordre d'affichage).
    pub const TOUTES: [Interp; 5] = [
        Interp::Lineaire,
        Interp::Palier,
        Interp::Entree,
        Interp::Sortie,
        Interp::EntreeSortie,
    ];

    /// Nom dans effet.toml (`lineaire`, `palier`, `entree`, `sortie`,
    /// `entree_sortie`).
    pub fn nom(self) -> &'static str {
        match self {
            Interp::Lineaire => "lineaire",
            Interp::Palier => "palier",
            Interp::Entree => "entree",
            Interp::Sortie => "sortie",
            Interp::EntreeSortie => "entree_sortie",
        }
    }

    /// Interpolation nommée dans effet.toml.
    pub fn depuis_nom(nom: &str) -> Option<Interp> {
        Some(match nom {
            "lineaire" => Interp::Lineaire,
            "palier" => Interp::Palier,
            "entree" => Interp::Entree,
            "sortie" => Interp::Sortie,
            "entree_sortie" => Interp::EntreeSortie,
            _ => return None,
        })
    }
}

/// Durée du saut d'un palier (s) : la valeur atteint l'image clé 1 ms avant.
pub const SAUT_PALIER: f64 = 0.001;

/// Image clé (temps en secondes depuis le début de la fermeture).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageCle {
    pub t: f64,
    pub v: f32,
    pub interp: Interp,
}

/// Ensemble des pistes d'un effet perso (fermeture).
#[derive(Debug, Clone, PartialEq)]
pub struct Chronologie {
    pistes: BTreeMap<Cible, Vec<ImageCle>>,
    /// Durée totale (s).
    duree: f64,
}

impl Chronologie {
    /// Construit une chronologie à partir d'images clés DÉJÀ validées.
    pub(crate) fn nouvelle(pistes: BTreeMap<Cible, Vec<ImageCle>>, duree: f64) -> Chronologie {
        Chronologie { pistes, duree }
    }

    /// Durée totale (s).
    pub fn duree(&self) -> f64 {
        self.duree
    }

    /// Vrai si la cible a une piste.
    pub fn contient(&self, cible: Cible) -> bool {
        self.pistes.contains_key(&cible)
    }

    /// Cibles présentes (ordre croissant).
    pub fn cibles(&self) -> impl Iterator<Item = Cible> + '_ {
        self.pistes.keys().copied()
    }

    /// Valeurs minimale et maximale des images clés de la cible.
    pub fn extremes(&self, cible: Cible) -> Option<(f32, f32)> {
        let images = self.pistes.get(&cible)?;
        let mut it = images.iter().map(|i| i.v);
        let premier = it.next()?;
        Some(it.fold((premier, premier), |(a, b), v| (a.min(v), b.max(v))))
    }

    /// Images clés de la cible (temps en secondes depuis le début de la
    /// fermeture).
    pub fn images(&self, cible: Cible) -> Option<&[ImageCle]> {
        self.pistes.get(&cible).map(Vec::as_slice)
    }

    /// Piste de FERMETURE de la cible, valeurs multipliées par `facteur`,
    /// durée exactement égale à celle de l'effet.
    pub fn piste(&self, cible: Cible, facteur: f32) -> Option<Piste> {
        let images = self.pistes.get(&cible)?;
        let premiere = images.first()?;
        let mut piste = Piste::constante(premiere.v * facteur);
        let mut precedente = premiere;
        for image in images.iter().skip(1) {
            let dt = image.t - precedente.t;
            let v = image.v * facteur;
            piste = match image.interp {
                Interp::Lineaire => piste.puis(dt, v, Courbe::Lineaire),
                Interp::Entree => piste.puis(dt, v, Courbe::EntreeCubique),
                Interp::Sortie => piste.puis(dt, v, Courbe::SortieCubique),
                Interp::EntreeSortie => piste.puis(dt, v, Courbe::EntreeSortieCubique),
                Interp::Palier => piste
                    .puis(dt - SAUT_PALIER, precedente.v * facteur, Courbe::Constante)
                    .puis(SAUT_PALIER, v, Courbe::Constante),
            };
            precedente = image;
        }
        Some(piste.completer(self.duree))
    }
}

/// Valeurs des uniformes de chronologie pour une image (shader perso).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ValeursUniformes {
    /// Décalage (px).
    pub decalage: [f32; 2],
    pub echelle: [f32; 2],
    /// Centre des transformations (px, repère de l'image).
    pub centre: [f32; 2],
    /// Radians, positif = sens horaire.
    pub rotation: f32,
    /// Temps normalisé de FERMETURE (0 = intacte, 1 = fin).
    pub t: f32,
    pub opacite: f32,
    pub p: [f32; 8],
}

/// Pistes des uniformes d'un shader perso, prêtes pour le sens demandé.
#[derive(Debug, Clone, PartialEq)]
pub struct PistesUniformes {
    pub decalage_x_px: Option<Piste>,
    pub decalage_y_px: Option<Piste>,
    pub echelle_x: Option<Piste>,
    pub echelle_y: Option<Piste>,
    pub rotation_rad: Option<Piste>,
    pub opacite: Option<Piste>,
    pub p: [Option<Piste>; 8],
    pub centre_px: [f32; 2],
    /// Durée (s).
    pub duree: f64,
    pub sens: Sens,
}

impl PistesUniformes {
    /// Pistes de la chronologie pour une image de `largeur` x `hauteur` px,
    /// centre en fraction de l'image. Ouverture : chaque piste inversée.
    pub fn construire(
        chronologie: &Chronologie,
        sens: Sens,
        largeur: f32,
        hauteur: f32,
        centre: (f32, f32),
    ) -> PistesUniformes {
        let orienter = |p: Option<Piste>| {
            p.map(|p| match sens {
                Sens::Fermeture => p,
                Sens::Ouverture => p.inverser_temps(),
            })
        };
        let piste = |c: Cible, f: f32| orienter(chronologie.piste(c, f));
        let (echelle_x, echelle_y) = if chronologie.contient(Cible::Echelle) {
            (piste(Cible::Echelle, 1.0), piste(Cible::Echelle, 1.0))
        } else {
            (piste(Cible::EchelleX, 1.0), piste(Cible::EchelleY, 1.0))
        };
        PistesUniformes {
            decalage_x_px: piste(Cible::DecalageX, largeur),
            decalage_y_px: piste(Cible::DecalageY, hauteur),
            echelle_x,
            echelle_y,
            rotation_rad: piste(Cible::Rotation, std::f32::consts::PI / 180.0),
            opacite: piste(Cible::Opacite, 1.0),
            p: std::array::from_fn(|k| piste(Cible::P(k as u8), 1.0)),
            centre_px: [centre.0 * largeur, centre.1 * hauteur],
            duree: chronologie.duree(),
            sens,
        }
    }

    /// Valeurs au temps `t_s` (s) depuis le début de l'animation.
    pub fn evaluer(&self, t_s: f64) -> ValeursUniformes {
        let v =
            |p: &Option<Piste>, neutre: f32| p.as_ref().map(|p| p.valeur_a(t_s)).unwrap_or(neutre);
        let u = if self.duree > 0.0 && t_s.is_finite() {
            (t_s / self.duree).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let t = match self.sens {
            Sens::Fermeture => u,
            Sens::Ouverture => 1.0 - u,
        } as f32;
        ValeursUniformes {
            decalage: [v(&self.decalage_x_px, 0.0), v(&self.decalage_y_px, 0.0)],
            echelle: [v(&self.echelle_x, 1.0), v(&self.echelle_y, 1.0)],
            centre: self.centre_px,
            rotation: v(&self.rotation_rad, 0.0),
            t,
            opacite: v(&self.opacite, 1.0),
            p: std::array::from_fn(|k| self.p.get(k).map(|p| v(p, 0.0)).unwrap_or(0.0)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(t: f64, v: f32, interp: Interp) -> ImageCle {
        ImageCle { t, v, interp }
    }

    fn chrono() -> Chronologie {
        let mut pistes = BTreeMap::new();
        pistes.insert(
            Cible::Echelle,
            vec![
                image(0.0, 1.0, Interp::Lineaire),
                image(0.1, 1.06, Interp::Sortie),
                image(0.42, 0.0, Interp::Entree),
            ],
        );
        pistes.insert(
            Cible::Opacite,
            vec![
                image(0.0, 1.0, Interp::Lineaire),
                image(0.2, 0.5, Interp::Palier),
                image(0.3, 0.0, Interp::EntreeSortie),
            ],
        );
        pistes.insert(
            Cible::Rotation,
            vec![
                image(0.0, 0.0, Interp::Lineaire),
                image(0.42, 90.0, Interp::Lineaire),
            ],
        );
        pistes.insert(
            Cible::DecalageX,
            vec![
                image(0.0, 0.0, Interp::Lineaire),
                image(0.42, 0.5, Interp::Lineaire),
            ],
        );
        pistes.insert(
            Cible::P(3),
            vec![
                image(0.0, 7.0, Interp::Lineaire),
                image(0.21, -3.0, Interp::Lineaire),
            ],
        );
        Chronologie::nouvelle(pistes, 0.42)
    }

    #[test]
    fn duree_exacte() {
        let c = chrono();
        for cible in c.cibles().collect::<Vec<_>>() {
            let p = c.piste(cible, 1.0).expect("piste");
            assert!((p.duree_totale() - 0.42).abs() < 1e-9, "{cible:?}");
            for w in p.segments().windows(2) {
                assert!(w[1].debut >= w[0].debut + w[0].duree, "{cible:?}");
            }
        }
        // Piste courte complétée par un palier.
        let p = c.piste(Cible::P(3), 1.0).expect("p3");
        assert!((p.valeur_a(0.3) + 3.0).abs() < 1e-4);
        assert!(c.piste(Cible::Flou, 1.0).is_none());
    }

    #[test]
    fn palier_saute_a_l_image() {
        let c = chrono();
        let p = c.piste(Cible::Opacite, 1.0).expect("opacité");
        // Avant l'image (0,2 s) : valeur précédente tenue.
        assert!((p.valeur_a(0.05) - 1.0).abs() < 1e-6);
        assert!((p.valeur_a(0.19) - 1.0).abs() < 1e-6);
        // À l'image (à 1 ms près) : nouvelle valeur.
        assert!((p.valeur_a(0.1995) - 0.5).abs() < 1e-6);
        assert!((p.valeur_a(0.2) - 0.5).abs() < 1e-6);
        assert!((p.valeur_a(0.3) - 0.0).abs() < 1e-6);
        // Entrée-sortie : à mi-segment, mi-valeur.
        assert!((p.valeur_a(0.25) - 0.25).abs() < 1e-4);
    }

    #[test]
    fn facteur_et_extremes() {
        let c = chrono();
        assert_eq!(c.extremes(Cible::Echelle), Some((0.0, 1.06)));
        assert_eq!(c.extremes(Cible::Flou), None);
        assert!(c.contient(Cible::P(3)) && !c.contient(Cible::P(2)));
        let p = c.piste(Cible::DecalageX, 1000.0).expect("dx");
        assert!((p.valeur_finale() - 500.0).abs() < 1e-3);
    }

    #[test]
    fn inversion_finit_neutre() {
        let c = chrono();
        let u = PistesUniformes::construire(&c, Sens::Ouverture, 800.0, 600.0, (0.5, 0.5));
        let fin = u.evaluer(u.duree);
        assert!((fin.echelle[0] - 1.0).abs() < 1e-5 && (fin.echelle[1] - 1.0).abs() < 1e-5);
        assert!((fin.opacite - 1.0).abs() < 1e-5);
        assert!(fin.rotation.abs() < 1e-5);
        assert!(fin.decalage[0].abs() < 1e-3);
        assert!(fin.t.abs() < 1e-6);
        // Début de l'ouverture = fin de la fermeture.
        let debut = u.evaluer(0.0);
        assert!(debut.echelle[0].abs() < 1e-5);
        assert!((debut.t - 1.0).abs() < 1e-6);
        assert!((debut.decalage[0] - 400.0).abs() < 1e-2);
        assert!((debut.rotation - std::f32::consts::FRAC_PI_2).abs() < 1e-4);
    }

    #[test]
    fn uniformes_neutres_et_t_selon_le_sens() {
        let vide = Chronologie::nouvelle(BTreeMap::new(), 0.5);
        for sens in [Sens::Fermeture, Sens::Ouverture] {
            let u = PistesUniformes::construire(&vide, sens, 100.0, 50.0, (0.25, 1.0));
            let v = u.evaluer(0.125);
            assert_eq!(v.decalage, [0.0, 0.0]);
            assert_eq!(v.echelle, [1.0, 1.0]);
            assert_eq!(v.rotation, 0.0);
            assert_eq!(v.opacite, 1.0);
            assert_eq!(v.p, [0.0; 8]);
            assert_eq!(v.centre, [25.0, 50.0]);
            let attendu = match sens {
                Sens::Fermeture => 0.25,
                Sens::Ouverture => 0.75,
            };
            assert!((v.t - attendu).abs() < 1e-6, "{sens:?}");
            assert!(u.evaluer(f64::NAN).t.is_finite());
            // Avant le début : t de fermeture = 0 (fermeture) ou 1 (ouverture).
            let avant = if sens == Sens::Fermeture { 0.0 } else { 1.0 };
            assert!((u.evaluer(-1.0).t - avant).abs() < 1e-6);
        }
    }

    #[test]
    fn parametres_libres() {
        let c = chrono();
        let u = PistesUniformes::construire(&c, Sens::Fermeture, 10.0, 10.0, (0.5, 0.5));
        let v = u.evaluer(0.0);
        assert!((v.p[3] - 7.0).abs() < 1e-6);
        assert_eq!(v.p[0], 0.0);
        let v = u.evaluer(1.0);
        assert!((v.p[3] + 3.0).abs() < 1e-5);
    }
}
