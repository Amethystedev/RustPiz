//! Évaluation des pistes d'un modèle en cours d'édition (logique pure).
//!
//! Le modèle édité ([`ModeleEffet`]) n'est pas forcément valide (un effet
//! ouvert pour être corrigé, une description en cours de saisie...) : on ne
//! peut donc pas toujours passer par [`rustpiz_rpfx::Chronologie`], qui
//! n'existe qu'après validation. Ce module reproduit EXACTEMENT la
//! construction de `Chronologie::piste` de la bibliothèque (mêmes
//! conversions de temps et de valeurs, mêmes segments, même palier de
//! [`SAUT_PALIER`], piste complétée jusqu'à la durée) à partir du modèle
//! brut ; l'équivalence est vérifiée par les tests sur des modèles valides.
//! Sur un modèle invalide, l'évaluation reste définie (segments de durée
//! nulle ou négative ignorés, valeurs non finies remplacées par la valeur
//! neutre) et ne panique jamais.

use std::collections::BTreeMap;

use rustpiz_rpfx::chronologie::SAUT_PALIER;
use rustpiz_rpfx::{Cible, Courbe, Interp, ModeleEffet, Piste, UniteTemps};

/// Image clé exprimée en millisecondes depuis le début de la fermeture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageMs {
    pub t_ms: f64,
    pub v: f64,
    /// Interpolation effective du segment qui arrive à l'image.
    pub interp: Interp,
}

/// Facteur « unité du modèle -> millisecondes ».
pub fn facteur_ms(modele: &ModeleEffet) -> f64 {
    match modele.temps {
        UniteTemps::Normalise => modele.duree_ms as f64,
        UniteTemps::Ms => 1.0,
    }
}

/// Durée de l'effet en millisecondes (0 si négative).
pub fn duree_ms(modele: &ModeleEffet) -> f64 {
    (modele.duree_ms.max(0)) as f64
}

/// Images clés d'une piste, en millisecondes (vide si la piste est absente).
pub fn images_ms(modele: &ModeleEffet, cible: Cible) -> Vec<ImageMs> {
    let f = facteur_ms(modele);
    modele
        .pistes
        .get(&cible)
        .map(|images| {
            images
                .iter()
                .map(|i| ImageMs { t_ms: i.t * f, v: i.v, interp: i.interp.unwrap_or(Interp::Lineaire) })
                .collect()
        })
        .unwrap_or_default()
}

/// Valeur neutre d'une cible (paramètres libres : 0).
pub fn neutre(cible: Cible) -> f64 {
    cible.neutre().map(f64::from).unwrap_or(0.0)
}

/// Piste (temps en secondes, valeurs `f32` comme le moteur) de la cible,
/// construite comme `Chronologie::piste(cible, 1.0)`.
pub fn piste(modele: &ModeleEffet, cible: Cible) -> Option<Piste> {
    let images = modele.pistes.get(&cible)?;
    let premiere = images.first()?;
    let vers_s = match modele.temps {
        UniteTemps::Normalise => modele.duree_ms as f64 / 1000.0,
        UniteTemps::Ms => 0.001,
    };
    let v32 = |v: f64| {
        let v = v as f32;
        if v.is_finite() {
            v
        } else {
            neutre(cible) as f32
        }
    };
    let mut p = Piste::constante(v32(premiere.v));
    let mut t_prec = premiere.t * vers_s;
    let mut v_prec = v32(premiere.v);
    for image in images.iter().skip(1) {
        let t = image.t * vers_s;
        let dt = t - t_prec;
        let v = v32(image.v);
        p = match image.interp.unwrap_or(Interp::Lineaire) {
            Interp::Lineaire => p.puis(dt, v, Courbe::Lineaire),
            Interp::Entree => p.puis(dt, v, Courbe::EntreeCubique),
            Interp::Sortie => p.puis(dt, v, Courbe::SortieCubique),
            Interp::EntreeSortie => p.puis(dt, v, Courbe::EntreeSortieCubique),
            Interp::Palier => p.puis(dt - SAUT_PALIER, v_prec, Courbe::Constante).puis(SAUT_PALIER, v, Courbe::Constante),
        };
        t_prec = t;
        v_prec = v;
    }
    Some(p.completer(modele.duree_ms.max(0) as f64 / 1000.0))
}

/// État visuel d'une fenêtre à un instant (valeurs des pistes standard,
/// neutres pour les pistes absentes ; paramètres libres p0..p7).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EtatTransformation {
    /// Fraction de la largeur de la fenêtre.
    pub decalage_x: f64,
    /// Fraction de la hauteur de la fenêtre.
    pub decalage_y: f64,
    pub echelle_x: f64,
    pub echelle_y: f64,
    /// Degrés, positif = sens horaire.
    pub rotation_deg: f64,
    pub opacite: f64,
    /// Écart type du flou (px de la fenêtre).
    pub flou_px: f64,
    pub p: [f64; 8],
}

impl EtatTransformation {
    /// Fenêtre intacte.
    pub const NEUTRE: EtatTransformation = EtatTransformation {
        decalage_x: 0.0,
        decalage_y: 0.0,
        echelle_x: 1.0,
        echelle_y: 1.0,
        rotation_deg: 0.0,
        opacite: 1.0,
        flou_px: 0.0,
        p: [0.0; 8],
    };
}

/// Pistes d'un modèle prêtes à être évaluées (temps de FERMETURE).
#[derive(Debug, Clone, PartialEq)]
pub struct Evaluateur {
    pistes: BTreeMap<Cible, Piste>,
}

impl Evaluateur {
    pub fn new(modele: &ModeleEffet) -> Evaluateur {
        let pistes = modele.pistes.keys().filter_map(|c| piste(modele, *c).map(|p| (*c, p))).collect();
        Evaluateur { pistes }
    }

    /// Valeur de la cible au temps `t_ms` de la chronologie (fermeture),
    /// `None` si la piste est absente.
    pub fn valeur(&self, cible: Cible, t_ms: f64) -> Option<f64> {
        let t = if t_ms.is_finite() { t_ms / 1000.0 } else { 0.0 };
        self.pistes.get(&cible).map(|p| p.valeur_a(t) as f64)
    }

    /// État visuel au temps `t_ms` de la chronologie (fermeture). Comme le
    /// moteur : `echelle` (uniforme) l'emporte sur `echelle_x`/`echelle_y`.
    pub fn etat(&self, t_ms: f64) -> EtatTransformation {
        let v = |c: Cible| self.valeur(c, t_ms).unwrap_or(neutre(c));
        let (ex, ey) = if self.pistes.contains_key(&Cible::Echelle) {
            (v(Cible::Echelle), v(Cible::Echelle))
        } else {
            (v(Cible::EchelleX), v(Cible::EchelleY))
        };
        EtatTransformation {
            decalage_x: v(Cible::DecalageX),
            decalage_y: v(Cible::DecalageY),
            echelle_x: ex,
            echelle_y: ey,
            rotation_deg: v(Cible::Rotation),
            opacite: v(Cible::Opacite),
            flou_px: v(Cible::Flou),
            p: std::array::from_fn(|k| v(Cible::P(k as u8))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustpiz_rpfx::{exemples, manifeste, ImageEdition};

    fn modele_test(temps: UniteTemps) -> ModeleEffet {
        let mut m = ModeleEffet::nouveau("essai", "Essai", "Moi");
        m.duree_ms = 800;
        m.temps = temps;
        let f = if temps == UniteTemps::Ms { 800.0 } else { 1.0 };
        let im = |t: f64, v: f64, i: Option<Interp>| ImageEdition { t: t * f, v, interp: i };
        m.pistes.insert(
            Cible::Opacite,
            vec![im(0.0, 1.0, None), im(0.3, 0.7, Some(Interp::Palier)), im(0.6, 0.2, Some(Interp::EntreeSortie)), im(1.0, 0.0, Some(Interp::Entree))],
        );
        m.pistes.insert(Cible::Rotation, vec![im(0.0, 0.0, None), im(0.5, 90.0, Some(Interp::Sortie))]);
        m.pistes.insert(Cible::DecalageX, vec![im(0.0, 0.0, None), im(0.25, -0.4, None), im(0.9, 1.5, None)]);
        m.pistes.insert(Cible::EchelleY, vec![im(0.0, 1.0, None), im(1.0, 0.3, None)]);
        m.pistes.insert(Cible::Flou, vec![im(0.0, 0.0, None), im(0.7, 12.0, None)]);
        m
    }

    /// Comparaison avec la chronologie validée de la bibliothèque.
    fn equivalent_a_la_bibliotheque(m: &ModeleEffet, shader: bool) {
        let (_, chrono) = m.valider(shader).expect("modèle valide");
        let e = Evaluateur::new(m);
        for cible in chrono.cibles() {
            let reference = chrono.piste(cible, 1.0).expect("piste");
            let mienne = piste(m, cible).expect("piste");
            assert_eq!(mienne.segments().len(), reference.segments().len(), "{cible:?}");
            for k in 0..=400 {
                let t = k as f64 / 400.0 * chrono.duree() * 1.02;
                let (a, b) = (reference.valeur_a(t), mienne.valeur_a(t));
                assert!((a - b).abs() <= 1e-6 * a.abs().max(1.0), "{cible:?} t={t} : {a} != {b}");
                let ev = e.valeur(cible, t * 1000.0).expect("valeur");
                assert!((ev - a as f64).abs() <= 1e-5 * (a.abs() as f64).max(1.0));
            }
        }
    }

    #[test]
    fn identique_a_la_chronologie_validee() {
        equivalent_a_la_bibliotheque(&modele_test(UniteTemps::Normalise), false);
        equivalent_a_la_bibliotheque(&modele_test(UniteTemps::Ms), false);
        for ex in exemples::TOUS {
            let m = ModeleEffet::depuis_toml(ex.effet_toml).expect("exemple");
            equivalent_a_la_bibliotheque(&m, ex.shader.is_some());
        }
        // Forme « ms » produite par la bibliothèque à partir d'un effet validé.
        let (man, chrono) = manifeste::analyser(exemples::REBOND.effet_toml, false).expect("rebond");
        equivalent_a_la_bibliotheque(&ModeleEffet::depuis_valide(&man, &chrono), false);
    }

    #[test]
    fn images_en_millisecondes() {
        let m = modele_test(UniteTemps::Normalise);
        let im = images_ms(&m, Cible::Opacite);
        assert_eq!(im.len(), 4);
        assert_eq!(im[1].t_ms, 0.3 * 800.0);
        assert_eq!(im[0].interp, Interp::Lineaire);
        assert_eq!(im[1].interp, Interp::Palier);
        let m2 = modele_test(UniteTemps::Ms);
        assert_eq!(images_ms(&m2, Cible::Opacite)[1].t_ms, 0.3 * 800.0);
        assert!(images_ms(&m, Cible::P(0)).is_empty());
        assert_eq!(duree_ms(&m), 800.0);
    }

    #[test]
    fn etat_et_valeurs_neutres() {
        let m = modele_test(UniteTemps::Normalise);
        let e = Evaluateur::new(&m);
        let debut = e.etat(0.0);
        assert_eq!(debut, EtatTransformation::NEUTRE);
        let fin = e.etat(800.0);
        assert!(fin.opacite.abs() < 1e-6);
        assert!((fin.rotation_deg - 90.0).abs() < 1e-4);
        assert!((fin.decalage_x - 1.5).abs() < 1e-6);
        assert!((fin.echelle_y - 0.3).abs() < 1e-6);
        assert_eq!(fin.echelle_x, 1.0);
        assert!((fin.flou_px - 12.0).abs() < 1e-5);
        // Palier : valeur tenue jusqu'à 1 ms avant l'image (240 ms).
        assert!((e.valeur(Cible::Opacite, 238.0).expect("v") - 1.0).abs() < 1e-6);
        assert!((e.valeur(Cible::Opacite, 240.0).expect("v") - 0.7).abs() < 1e-6);
        // Échelle uniforme prioritaire.
        let mut m2 = m.clone();
        m2.pistes.insert(Cible::Echelle, vec![ImageEdition { t: 0.0, v: 1.0, interp: None }, ImageEdition { t: 1.0, v: 2.0, interp: None }]);
        let fin = Evaluateur::new(&m2).etat(800.0);
        assert_eq!((fin.echelle_x, fin.echelle_y), (2.0, 2.0));
        assert_eq!(e.valeur(Cible::P(2), 0.0), None);
    }

    #[test]
    fn modele_invalide_sans_panique() {
        let mut m = modele_test(UniteTemps::Normalise);
        m.duree_ms = -5;
        m.pistes.insert(
            Cible::Echelle,
            vec![
                ImageEdition { t: 0.5, v: f64::NAN, interp: Some(Interp::Palier) },
                ImageEdition { t: 0.1, v: f64::INFINITY, interp: Some(Interp::Palier) },
                ImageEdition { t: f64::NAN, v: 3.0, interp: None },
            ],
        );
        m.pistes.insert(Cible::Rotation, vec![]);
        let e = Evaluateur::new(&m);
        for t in [f64::NAN, -1.0, 0.0, 1e300, f64::INFINITY] {
            let s = e.etat(t);
            assert!(s.echelle_x.is_finite() && s.opacite.is_finite(), "{t}");
        }
        assert_eq!(e.valeur(Cible::Rotation, 0.0), None);
    }
}
