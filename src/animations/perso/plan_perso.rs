//! Plans d'animation des effets perso (module pur, sans Win32).
//!
//! Effet SANS shader : [`Plan::Composition`] joué par DirectComposition
//! (opacité, échelles, décalages, rotation, flou), exactement comme les
//! effets intégrés du moteur Composition. Effet AVEC shader :
//! [`Plan::Shader`] dont la source est le shader du paquet, avec les pistes
//! de la chronologie transmises au shader comme uniformes.
//!
//! La chronologie décrit la fermeture ; l'ouverture est obtenue par
//! inversion temporelle de chaque piste (comme `plan.rs`).

use std::rc::Rc;

use rustpiz_rpfx::{Cible, PistesUniformes};

use super::modele::EffetPerso;
use crate::animations::courbes::Piste;
use crate::animations::effets_shader::{self, Marge};
use crate::animations::plan::{
    Plan, PlanAnimation, PlanShader, Sens, SourceShader, Taille, RAYON_COINS,
};

/// Marge maximale (px) autour de la fenêtre de surimpression (borne du
/// format, définie dans `rustpiz-rpfx`).
pub const MARGE_MAX_PX: i32 = rustpiz_rpfx::MARGE_MAX_PX;
/// Marge ajoutée au débordement calculé d'un effet de composition (px).
const MARGE_SUPPLEMENTAIRE_PX: f32 = 2.0;

/// Plan de l'effet perso pour le sens et la taille donnés. `None` pour une
/// taille nulle ou une durée invalide.
pub fn construire(effet: &Rc<EffetPerso>, sens: Sens, taille: Taille) -> Option<Plan> {
    if taille.largeur == 0 || taille.hauteur == 0 {
        return None;
    }
    let duree = effet.valide.manifeste.duree().as_secs_f64();
    if !(duree.is_finite() && duree > 0.0) {
        return None;
    }
    if effet.valide.shader.is_some() {
        Some(Plan::Shader(construire_shader(effet, sens, taille, duree)))
    } else {
        Some(Plan::Composition(construire_composition(
            effet, sens, taille, duree,
        )))
    }
}

/// Oriente une piste de fermeture selon le sens.
fn orienter(p: Option<Piste>, sens: Sens) -> Option<Piste> {
    p.map(|p| match sens {
        Sens::Fermeture => p,
        Sens::Ouverture => p.inverser_temps(),
    })
}

fn construire_shader(effet: &Rc<EffetPerso>, sens: Sens, taille: Taille, duree: f64) -> PlanShader {
    let m = &effet.valide.manifeste;
    let fermeture = Piste::constante(0.0).puis(duree, 1.0, m.courbe_progression());
    let progression = match sens {
        Sens::Fermeture => fermeture,
        Sens::Ouverture => fermeture.inverser_temps(),
    };
    let marge = Marge::Fraction {
        part: m.marge(),
        max_px: MARGE_MAX_PX,
    };
    PlanShader {
        source: SourceShader::Perso(effet.clone()),
        duree,
        marge_px: effets_shader::marge_px(marge, taille),
        progression,
        rayon_coins: RAYON_COINS,
        uniformes: Some(Box::new(PistesUniformes::construire(
            &effet.valide.chronologie,
            sens,
            taille.largeur as f32,
            taille.hauteur as f32,
            m.centre(),
        ))),
    }
}

fn construire_composition(
    effet: &Rc<EffetPerso>,
    sens: Sens,
    taille: Taille,
    duree: f64,
) -> PlanAnimation {
    let c = &effet.valide.chronologie;
    let (cx, cy) = effet.valide.manifeste.centre();
    let l = taille.largeur as f32;
    let h = taille.hauteur as f32;
    let piste = |cible: Cible, facteur: f32| orienter(c.piste(cible, facteur), sens);
    let (echelle_x, echelle_y) = if c.contient(Cible::Echelle) {
        (piste(Cible::Echelle, 1.0), piste(Cible::Echelle, 1.0))
    } else {
        (piste(Cible::EchelleX, 1.0), piste(Cible::EchelleY, 1.0))
    };
    PlanAnimation {
        duree,
        marge_px: marge_composition(effet, taille),
        opacite: piste(Cible::Opacite, 1.0),
        echelle_x,
        echelle_y,
        centre: (cx * l, cy * h),
        decalage_y: piste(Cible::DecalageY, h),
        flou: piste(Cible::Flou, 1.0),
        rayon_coins: RAYON_COINS,
        decalage_x: piste(Cible::DecalageX, l),
        rotation: piste(Cible::Rotation, 1.0),
    }
}

/// Plus grande valeur absolue des images clés de la cible (0 si absente).
fn amplitude(effet: &EffetPerso, cible: Cible) -> f32 {
    effet
        .valide
        .chronologie
        .extremes(cible)
        .map(|(a, b)| a.abs().max(b.abs()))
        .unwrap_or(0.0)
}

/// Marge d'un effet de composition : débordement maximal possible
/// (décalages, agrandissement, rotation), plus 3 fois le plus grand écart
/// type du flou (étalement visible d'un flou gaussien), plus 2 px,
/// plafonnée à [`MARGE_MAX_PX`] (240 px). Au-delà du plafond (grands
/// décalages, forte rotation d'une grande fenêtre), l'image est coupée au
/// bord de la surimpression : limite assumée et documentée.
pub fn marge_composition(effet: &EffetPerso, taille: Taille) -> i32 {
    let l = taille.largeur as f32;
    let h = taille.hauteur as f32;
    let dx = amplitude(effet, Cible::DecalageX) * l;
    let dy = amplitude(effet, Cible::DecalageY) * h;
    let echelle_max = [Cible::Echelle, Cible::EchelleX, Cible::EchelleY]
        .into_iter()
        .filter_map(|cible| effet.valide.chronologie.extremes(cible).map(|(_, b)| b))
        .fold(1.0f32, f32::max);
    let agrandissement = (echelle_max - 1.0).max(0.0) * l.max(h);
    let rotation = if amplitude(effet, Cible::Rotation) != 0.0 {
        ((l * l + h * h).sqrt() - l.min(h)) / 2.0
    } else {
        0.0
    };
    let flou = 3.0 * amplitude(effet, Cible::Flou);
    let v = (dx + dy + agrandissement + rotation + flou).ceil() + MARGE_SUPPLEMENTAIRE_PX;
    if v.is_finite() {
        (v as i32).clamp(0, MARGE_MAX_PX)
    } else {
        MARGE_MAX_PX
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::animations::effets_shader::CleShader;
    use rustpiz_rpfx::exemples::{REBOND, VAGUE};
    use rustpiz_rpfx::{hlsl, manifeste, EffetValide};

    const TAILLE: Taille = Taille {
        largeur: 1200,
        hauteur: 800,
    };

    fn effet(toml: &str, shader: Option<&str>, empreinte: u8) -> Rc<EffetPerso> {
        let (m, c) = manifeste::analyser(toml, shader.is_some()).expect("manifeste");
        Rc::new(EffetPerso {
            valide: EffetValide {
                manifeste: m,
                chronologie: c,
                shader: shader.map(|s| hlsl::verifier(s).expect("hlsl")),
                apercu_present: false,
            },
            empreinte: [empreinte; 32],
            chemin: PathBuf::from("x.rpfx"),
        })
    }

    fn composition(e: &Rc<EffetPerso>, sens: Sens, t: Taille) -> PlanAnimation {
        match construire(e, sens, t) {
            Some(Plan::Composition(p)) => p,
            autre => panic!("composition attendue : {autre:?}"),
        }
    }

    fn fin(p: &Option<Piste>, neutre: f32) -> f32 {
        p.as_ref().map(|p| p.valeur_finale()).unwrap_or(neutre)
    }

    const TOURNE: &str = r#"
format = 1
id = "tourne"
nom = "Tourne"
auteur = "Test"
version = "1.0.0"
licence = "CC0-1.0"
duree_ms = 500
centre = [0.5, 1.0]

[pistes.rotation]
images = [{ t = 0, v = 0 }, { t = 1, v = 90, interp = "entree" }]

[pistes.decalage_x]
images = [{ t = 0, v = 0 }, { t = 1, v = 0.1 }]

[pistes.echelle_x]
images = [{ t = 0, v = 1 }, { t = 0.5, v = 1.5 }, { t = 1, v = 0 }]

[pistes.flou]
images = [{ t = 0, v = 0 }, { t = 1, v = 10 }]
"#;

    #[test]
    fn rebond_composition() {
        let e = effet(REBOND.effet_toml, None, 1);
        for sens in [Sens::Ouverture, Sens::Fermeture] {
            let p = composition(&e, sens, TAILLE);
            assert!((p.duree - 0.42).abs() < 1e-9);
            assert!(p.echelle_x.is_some() && p.echelle_y.is_some());
            assert_eq!(p.echelle_x, p.echelle_y);
            assert!(p.opacite.is_some());
            assert!(p.decalage_x.is_none() && p.rotation.is_none() && p.flou.is_none());
            assert_eq!(p.centre, (600.0, 400.0));
            assert!((p.rayon_coins - 8.0).abs() < f32::EPSILON);
            for piste in [&p.opacite, &p.echelle_x, &p.echelle_y]
                .into_iter()
                .flatten()
            {
                assert!((piste.duree_totale() - p.duree).abs() < 1e-9);
            }
        }
        // Fermeture : finit invisible ; ouverture : finit à l'état normal.
        let f = composition(&e, Sens::Fermeture, TAILLE);
        assert!(fin(&f.opacite, 1.0) < 1e-4);
        let o = composition(&e, Sens::Ouverture, TAILLE);
        assert!((fin(&o.opacite, 1.0) - 1.0).abs() < 1e-4);
        assert!((fin(&o.echelle_x, 1.0) - 1.0).abs() < 1e-4);
        // Agrandissement à 1,06 : marge = ceil(0,06 x 1200) + 2 (arrondi f32).
        assert!((74..=75).contains(&f.marge_px), "{}", f.marge_px);
    }

    #[test]
    fn rotation_decalage_x_et_marge_bornee() {
        let e = effet(TOURNE, None, 2);
        let f = composition(&e, Sens::Fermeture, TAILLE);
        assert_eq!(f.centre, (600.0, 800.0));
        assert!((fin(&f.rotation, 0.0) - 90.0).abs() < 1e-3);
        assert!((fin(&f.decalage_x, 0.0) - 120.0).abs() < 1e-3);
        assert!(f.echelle_x.is_some() && f.echelle_y.is_none());
        assert!(f.flou.is_some());
        // Débordement > 240 px : plafonné.
        assert_eq!(f.marge_px, MARGE_MAX_PX);
        let o = composition(&e, Sens::Ouverture, TAILLE);
        assert!(fin(&o.rotation, 0.0).abs() < 1e-3);
        assert!(fin(&o.decalage_x, 0.0).abs() < 1e-3);
        assert!((o.rotation.as_ref().expect("r").valeur_initiale() - 90.0).abs() < 1e-3);
        // Petite fenêtre : marge calculée, non plafonnée.
        let petite = Taille {
            largeur: 100,
            hauteur: 100,
        };
        // dx 10 + agrandissement 50 + rotation (141,42 - 100)/2 = 20,71
        // + flou 3 x 10 = 30 -> 111 + 2.
        assert_eq!(marge_composition(&e, petite), 113);
        // Flou seul : 3 sigma + 2 px.
        let flou = effet(
            &TOURNE
                .replace("[pistes.rotation]\nimages = [{ t = 0, v = 0 }, { t = 1, v = 90, interp = \"entree\" }]\n", "")
                .replace("[pistes.decalage_x]\nimages = [{ t = 0, v = 0 }, { t = 1, v = 0.1 }]\n", "")
                .replace("{ t = 0.5, v = 1.5 }, ", ""),
            None,
            6,
        );
        assert_eq!(marge_composition(&flou, petite), 32);
        assert!(construire(
            &e,
            Sens::Fermeture,
            Taille {
                largeur: 0,
                hauteur: 5
            }
        )
        .is_none());
    }

    #[test]
    fn plan_shader_perso() {
        let e = effet(VAGUE.effet_toml, VAGUE.shader, 3);
        for sens in [Sens::Ouverture, Sens::Fermeture] {
            let p = match construire(&e, sens, TAILLE) {
                Some(Plan::Shader(p)) => p,
                autre => panic!("shader attendu : {autre:?}"),
            };
            assert_eq!(p.source.cle(), CleShader::Perso([3; 32]));
            assert_eq!(p.source.nom(), format!("{} (perso)", e.nom()));
            assert!((p.duree - e.valide.manifeste.duree().as_secs_f64()).abs() < 1e-9);
            assert!((p.progression.duree_totale() - p.duree).abs() < 1e-9);
            let attendu = effets_shader::marge_px(
                Marge::Fraction {
                    part: e.valide.manifeste.marge(),
                    max_px: MARGE_MAX_PX,
                },
                TAILLE,
            );
            assert_eq!(p.marge_px, attendu);
            assert!(p.marge_px > 0 && p.marge_px <= MARGE_MAX_PX);
            let u = p.uniformes.as_ref().expect("uniformes");
            assert_eq!(u.sens, sens);
            let (debut, fin) = (p.progression.valeur_a(0.0), p.progression.valeur_a(p.duree));
            match sens {
                Sens::Fermeture => {
                    assert!(debut.abs() < 1e-6 && (fin - 1.0).abs() < 1e-6);
                    assert!(u.evaluer(0.0).t.abs() < 1e-6);
                }
                Sens::Ouverture => {
                    assert!((debut - 1.0).abs() < 1e-6 && fin.abs() < 1e-6);
                    assert!((u.evaluer(0.0).t - 1.0).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn cle_distincte_par_empreinte() {
        let a = effet(VAGUE.effet_toml, VAGUE.shader, 4);
        let b = effet(VAGUE.effet_toml, VAGUE.shader, 5);
        let sa = SourceShader::Perso(a);
        let sb = SourceShader::Perso(b);
        assert_ne!(sa.cle(), sb.cle());
        assert_ne!(sa, sb);
        assert_eq!(sa, sa.clone());
    }
}
