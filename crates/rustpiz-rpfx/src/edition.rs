//! Modèle d'ÉDITION d'un effet perso et écriture de `effet.toml` (module
//! pur, sans Win32).
//!
//! [`ModeleEffet`] est la forme modifiable du manifeste : tous ses champs
//! sont publics et gardent les valeurs EXACTES lues ou saisies (temps dans
//! l'unité choisie, valeurs en `f64`, options absentes distinguées des
//! valeurs par défaut). Il n'est pas validé : [`ModeleEffet::valider`]
//! produit le texte `effet.toml` par [`ModeleEffet::vers_toml`] puis le
//! relit avec l'analyseur du format ([`manifeste::analyser`]) : un modèle
//! accepté donne donc exactement ce que RustPiz lira.
//!
//! Écriture déterministe : clés racine dans un ordre fixe, options absentes
//! omises, tables `[pistes.<clé>]` dans l'ordre de [`Cible`], nombres au
//! format le plus court qui se relit à l'identique. Aller-retour garanti :
//! `ModeleEffet::depuis_toml(&m.vers_toml()) == Ok(m)` pour tout modèle
//! dont les textes et les nombres sont représentables en TOML (les
//! commentaires d'un fichier d'origine ne sont pas conservés).
//!
//! [`EffetEdition`] regroupe le modèle, le shader, l'aperçu et le
//! LISEZMOI : c'est l'unité qu'un éditeur ouvre et enregistre en `.rpfx`.

use std::collections::BTreeMap;

use crate::chronologie::{Chronologie, Cible, Interp};
use crate::courbes::Courbe;
use crate::ecrivain::{self, ErreurEcriture};
use crate::manifeste::{self, ErreurManifeste, Manifeste, CENTRE_DEFAUT, FORMAT_MAX};
use crate::modele::EffetValide;
use crate::paquet::{self, Paquet};
use crate::validation::{self, ErreurEffet};

/// Unité des temps `t` des images clés (clé `temps`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UniteTemps {
    /// Fraction de la durée (0 à 1) ; valeur par défaut (clé omise).
    #[default]
    Normalise,
    /// Millisecondes (0 à `duree_ms`).
    Ms,
}

impl UniteTemps {
    /// Valeur de la clé `temps`.
    pub fn nom(self) -> &'static str {
        match self {
            UniteTemps::Normalise => "normalise",
            UniteTemps::Ms => "ms",
        }
    }

    /// Unité nommée dans effet.toml.
    pub fn depuis_nom(nom: &str) -> Option<UniteTemps> {
        match nom {
            "normalise" => Some(UniteTemps::Normalise),
            "ms" => Some(UniteTemps::Ms),
            _ => None,
        }
    }
}

/// Courbe de la progression 0 -> 1 d'un effet à shader (clé
/// `courbe_progression`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CourbeProgression {
    Lineaire,
    Entree,
    Sortie,
    EntreeSortie,
}

impl CourbeProgression {
    /// Toutes les courbes permises.
    pub const TOUTES: [CourbeProgression; 4] = [
        CourbeProgression::Lineaire,
        CourbeProgression::Entree,
        CourbeProgression::Sortie,
        CourbeProgression::EntreeSortie,
    ];

    /// Valeur de la clé `courbe_progression`.
    pub fn nom(self) -> &'static str {
        match self {
            CourbeProgression::Lineaire => "lineaire",
            CourbeProgression::Entree => "entree",
            CourbeProgression::Sortie => "sortie",
            CourbeProgression::EntreeSortie => "entree_sortie",
        }
    }

    /// Courbe nommée dans effet.toml.
    pub fn depuis_nom(nom: &str) -> Option<CourbeProgression> {
        CourbeProgression::TOUTES
            .into_iter()
            .find(|c| c.nom() == nom)
    }

    /// Courbe cubique correspondante (celle de [`Manifeste::courbe_progression`]).
    pub fn courbe(self) -> Courbe {
        match self {
            CourbeProgression::Lineaire => Courbe::Lineaire,
            CourbeProgression::Entree => Courbe::EntreeCubique,
            CourbeProgression::Sortie => Courbe::SortieCubique,
            CourbeProgression::EntreeSortie => Courbe::EntreeSortieCubique,
        }
    }

    /// Courbe de progression correspondant à une courbe cubique (`None`
    /// pour `Constante`, jamais produite par le format).
    pub fn depuis_courbe(c: Courbe) -> Option<CourbeProgression> {
        match c {
            Courbe::Lineaire => Some(CourbeProgression::Lineaire),
            Courbe::EntreeCubique => Some(CourbeProgression::Entree),
            Courbe::SortieCubique => Some(CourbeProgression::Sortie),
            Courbe::EntreeSortieCubique => Some(CourbeProgression::EntreeSortie),
            Courbe::Constante => None,
        }
    }
}

/// Image clé modifiable : `t` dans l'unité du modèle, `interp` absente =
/// linéaire (et obligatoirement absente sur la première image).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageEdition {
    pub t: f64,
    pub v: f64,
    pub interp: Option<Interp>,
}

/// Manifeste modifiable (voir l'en-tête du module).
#[derive(Debug, Clone, PartialEq)]
pub struct ModeleEffet {
    pub format: i64,
    pub id: String,
    pub nom: String,
    pub auteur: String,
    /// « X.Y.Z ».
    pub version: String,
    pub licence: String,
    /// Vide = clé omise.
    pub description: String,
    pub duree_ms: i64,
    pub temps: UniteTemps,
    /// `None` = clé omise (centre (0.5, 0.5)).
    pub centre: Option<[f64; 2]>,
    /// `None` = clé omise (0) ; réservée aux effets à shader.
    pub marge: Option<f64>,
    /// `None` = clé omise (linéaire) ; réservée aux effets à shader.
    pub courbe_progression: Option<CourbeProgression>,
    pub pistes: BTreeMap<Cible, Vec<ImageEdition>>,
}

impl ModeleEffet {
    /// Nouveau modèle minimal et VALIDE sans shader : fondu de 300 ms
    /// (opacité 1 -> 0), version 1.0.0, licence CC0-1.0. L'identifiant et
    /// le nom ne sont pas vérifiés ici (voir [`ModeleEffet::valider`]).
    pub fn nouveau(id: &str, nom: &str, auteur: &str) -> ModeleEffet {
        let mut pistes = BTreeMap::new();
        pistes.insert(
            Cible::Opacite,
            vec![
                ImageEdition {
                    t: 0.0,
                    v: 1.0,
                    interp: None,
                },
                ImageEdition {
                    t: 1.0,
                    v: 0.0,
                    interp: None,
                },
            ],
        );
        ModeleEffet {
            format: FORMAT_MAX,
            id: id.to_string(),
            nom: nom.to_string(),
            auteur: auteur.to_string(),
            version: "1.0.0".to_string(),
            licence: "CC0-1.0".to_string(),
            description: String::new(),
            duree_ms: 300,
            temps: UniteTemps::Normalise,
            centre: None,
            marge: None,
            courbe_progression: None,
            pistes,
        }
    }

    /// Lit un `effet.toml` SANS en vérifier les bornes (un éditeur doit
    /// pouvoir ouvrir un effet à corriger). Refusés : TOML invalide, clé
    /// inconnue, piste, interpolation, unité ou courbe inconnue,
    /// `particules`. Clés obligatoires absentes : texte vide, `format`
    /// = [`FORMAT_MAX`], `duree_ms` = 0 (refusées ensuite par
    /// [`ModeleEffet::valider`]). Commentaires non conservés.
    pub fn depuis_toml(texte: &str) -> Result<ModeleEffet, ErreurManifeste> {
        let brut = manifeste::lire_brut(texte)?;
        if brut.particules.is_some() {
            return Err(ErreurManifeste::new(
                "particules",
                "réservé à un format futur (non pris en charge en format 1)",
            ));
        }
        let temps = match brut.temps.as_deref() {
            None => UniteTemps::Normalise,
            Some(n) => UniteTemps::depuis_nom(n).ok_or_else(|| {
                ErreurManifeste::new("temps", "valeurs permises : « normalise » ou « ms »")
            })?,
        };
        let courbe_progression = match brut.courbe_progression.as_deref() {
            None => None,
            Some(n) => Some(CourbeProgression::depuis_nom(n).ok_or_else(|| {
                ErreurManifeste::new(
                    "courbe_progression",
                    "valeurs permises : lineaire, entree, sortie, entree_sortie",
                )
            })?),
        };
        let mut pistes = BTreeMap::new();
        for (cle, piste) in &brut.pistes {
            let chemin = format!("pistes.{cle}");
            let cible = Cible::depuis_cle(cle)
                .ok_or_else(|| ErreurManifeste::new(&chemin, "piste inconnue"))?;
            let mut images = Vec::with_capacity(piste.images.len());
            for (k, image) in piste.images.iter().enumerate() {
                let interp = match image.interp.as_deref() {
                    None => None,
                    Some(n) => Some(Interp::depuis_nom(n).ok_or_else(|| {
                        ErreurManifeste::new(
                            format!("{chemin}.images[{k}].interp"),
                            "valeurs permises : lineaire, palier, entree, sortie, entree_sortie",
                        )
                    })?),
                };
                images.push(ImageEdition {
                    t: image.t,
                    v: image.v,
                    interp,
                });
            }
            pistes.insert(cible, images);
        }
        Ok(ModeleEffet {
            format: brut.format.unwrap_or(FORMAT_MAX),
            id: brut.id.unwrap_or_default(),
            nom: brut.nom.unwrap_or_default(),
            auteur: brut.auteur.unwrap_or_default(),
            version: brut.version.unwrap_or_default(),
            licence: brut.licence.unwrap_or_default(),
            description: brut.description,
            duree_ms: brut.duree_ms.unwrap_or(0),
            temps,
            centre: brut.centre,
            marge: brut.marge,
            courbe_progression,
            pistes,
        })
    }

    /// Modèle équivalent à un manifeste et une chronologie validés (temps en
    /// millisecondes ; options à leur valeur par défaut omises ;
    /// interpolations linéaires omises). Relu par l'analyseur, il redonne le
    /// même manifeste et la même chronologie aux arrondis des temps près
    /// (< 1e-9 s) ; les valeurs `f32` sont écrites au plus court et se
    /// relisent à l'identique.
    pub fn depuis_valide(m: &Manifeste, c: &Chronologie) -> ModeleEffet {
        let duree_ms = i64::try_from(m.duree().as_millis()).unwrap_or(i64::MAX);
        let centre = if m.centre() == CENTRE_DEFAUT {
            None
        } else {
            Some([f32_court(m.centre().0), f32_court(m.centre().1)])
        };
        let marge = if m.marge() == 0.0 {
            None
        } else {
            Some(f32_court(m.marge()))
        };
        let courbe_progression = match CourbeProgression::depuis_courbe(m.courbe_progression()) {
            Some(CourbeProgression::Lineaire) | None => None,
            autre => autre,
        };
        let mut pistes = BTreeMap::new();
        for cible in c.cibles() {
            let images = c
                .images(cible)
                .unwrap_or(&[])
                .iter()
                .enumerate()
                .map(|(k, i)| ImageEdition {
                    t: if k == 0 { 0.0 } else { temps_ms(i.t, duree_ms) },
                    v: f32_court(i.v),
                    interp: match (k, i.interp) {
                        (0, _) | (_, Interp::Lineaire) => None,
                        (_, autre) => Some(autre),
                    },
                })
                .collect();
            pistes.insert(cible, images);
        }
        ModeleEffet {
            format: FORMAT_MAX,
            id: m.id().as_str().to_string(),
            nom: m.nom().to_string(),
            auteur: m.auteur().to_string(),
            version: m.version_texte(),
            licence: m.licence().to_string(),
            description: m.description().to_string(),
            duree_ms,
            temps: UniteTemps::Ms,
            centre,
            marge,
            courbe_progression,
            pistes,
        }
    }

    /// Texte `effet.toml` (déterministe, voir l'en-tête du module).
    pub fn vers_toml(&self) -> String {
        let mut s = String::with_capacity(512);
        let ligne = |s: &mut String, cle: &str, valeur: String| {
            s.push_str(cle);
            s.push_str(" = ");
            s.push_str(&valeur);
            s.push('\n');
        };
        ligne(&mut s, "format", self.format.to_string());
        ligne(&mut s, "id", chaine(&self.id));
        ligne(&mut s, "nom", chaine(&self.nom));
        ligne(&mut s, "auteur", chaine(&self.auteur));
        ligne(&mut s, "version", chaine(&self.version));
        ligne(&mut s, "licence", chaine(&self.licence));
        if !self.description.is_empty() {
            ligne(&mut s, "description", chaine(&self.description));
        }
        ligne(&mut s, "duree_ms", self.duree_ms.to_string());
        if self.temps != UniteTemps::Normalise {
            ligne(&mut s, "temps", chaine(self.temps.nom()));
        }
        if let Some([x, y]) = self.centre {
            ligne(&mut s, "centre", format!("[{}, {}]", nombre(x), nombre(y)));
        }
        if let Some(m) = self.marge {
            ligne(&mut s, "marge", nombre(m));
        }
        if let Some(c) = self.courbe_progression {
            ligne(&mut s, "courbe_progression", chaine(c.nom()));
        }
        for (cible, images) in &self.pistes {
            // `Cible::P(k)` avec k >= 8 n'a pas de clé : écrite sous un nom
            // inconnu, elle sera refusée à la validation (jamais perdue en
            // silence).
            let cle = match cible.cle() {
                Some(c) => c.to_string(),
                None => match cible {
                    Cible::P(k) => format!("p{k}"),
                    _ => String::from("inconnue"),
                },
            };
            s.push_str(&format!("\n[pistes.{cle}]\nimages = [\n"));
            for i in images {
                s.push_str(&format!("  {{ t = {}, v = {}", nombre(i.t), nombre(i.v)));
                if let Some(interp) = i.interp {
                    s.push_str(&format!(", interp = {}", chaine(interp.nom())));
                }
                s.push_str(" },\n");
            }
            s.push_str("]\n");
        }
        s
    }

    /// Valide le modèle par l'analyseur du format (texte de
    /// [`ModeleEffet::vers_toml`]). `avec_shader` : le paquet contiendra
    /// `shader.hlsl`.
    pub fn valider(&self, avec_shader: bool) -> Result<(Manifeste, Chronologie), ErreurManifeste> {
        manifeste::analyser(&self.vers_toml(), avec_shader)
    }
}

/// Texte `effet.toml` équivalent à un manifeste et une chronologie validés
/// (voir [`ModeleEffet::depuis_valide`]).
pub fn texte_toml(m: &Manifeste, c: &Chronologie) -> String {
    ModeleEffet::depuis_valide(m, c).vers_toml()
}

/// Effet en cours d'édition : manifeste modifiable et fichiers annexes.
#[derive(Debug, Clone, PartialEq)]
pub struct EffetEdition {
    pub modele: ModeleEffet,
    /// Texte de `shader.hlsl` (`None` : effet de composition).
    pub shader: Option<String>,
    /// Octets de `apercu.png` (doit commencer par la signature PNG).
    pub apercu: Option<Vec<u8>>,
    /// Octets de `LISEZMOI.txt`.
    pub lisezmoi: Option<Vec<u8>>,
}

impl EffetEdition {
    /// Ouvre un `.rpfx` pour l'éditer : archive lue par le lecteur du
    /// format (mêmes refus), manifeste lu sans vérification des bornes
    /// (voir [`ModeleEffet::depuis_toml`]), shader non vérifié.
    pub fn depuis_rpfx(octets: &[u8]) -> Result<EffetEdition, ErreurEffet> {
        let p = paquet::lire(octets)?;
        Ok(EffetEdition {
            modele: ModeleEffet::depuis_toml(&p.effet_toml)?,
            shader: p.shader,
            apercu: p.apercu,
            lisezmoi: p.lisezmoi,
        })
    }

    /// Contenu du paquet (`effet.toml` régénéré depuis le modèle).
    pub fn paquet(&self) -> Paquet {
        Paquet {
            effet_toml: self.modele.vers_toml(),
            shader: self.shader.clone(),
            apercu: self.apercu.clone(),
            lisezmoi: self.lisezmoi.clone(),
        }
    }

    /// Validation complète, sans écrire (mêmes règles que la lecture).
    pub fn valider(&self) -> Result<EffetValide, ErreurEffet> {
        validation::valider_contenu(&self.paquet())
    }

    /// Octets du fichier `.rpfx` (refus si le lecteur le refuserait).
    pub fn ecrire_rpfx(&self) -> Result<Vec<u8>, ErreurEcriture> {
        ecrivain::ecrire(&self.paquet())
    }
}

/// Chaîne TOML (guillemets et échappements faits par la crate `toml`).
fn chaine(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
}

/// Nombre TOML au format le plus court qui se relit à l'identique.
fn nombre(x: f64) -> String {
    if x.is_nan() {
        "nan".to_string()
    } else if x.is_infinite() {
        if x > 0.0 { "inf" } else { "-inf" }.to_string()
    } else {
        // `{:?}` : représentation la plus courte relue à l'identique, avec
        // toujours un point ou un exposant (« 1.0 », « 1e-7 », « 1e20 »).
        format!("{x:?}")
    }
}

/// Valeur `f64` dont l'écriture la plus courte redonne exactement `v`
/// une fois relue puis convertie en `f32` (comme le fait l'analyseur).
fn f32_court(v: f32) -> f64 {
    let court = format!("{v:?}").parse::<f64>().unwrap_or(v as f64);
    if court as f32 == v {
        court
    } else {
        v as f64
    }
}

/// Temps en millisecondes d'une image clé (secondes), sans dépasser la fin
/// (`duree_ms`) ; ramené au microseconde près s'il n'en diffère que d'un
/// bruit d'arrondi (écriture lisible : « 105.0 » plutôt que
/// « 105.00000000000001 »).
fn temps_ms(t_s: f64, duree_ms: i64) -> f64 {
    let ms = t_s * 1000.0;
    let arrondi = (ms * 1000.0).round() / 1000.0;
    let ms = if (arrondi - ms).abs() < 1e-9 {
        arrondi
    } else {
        ms
    };
    ms.min(duree_ms as f64).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exemples;
    use crate::manifeste::exemples::{REBOND, VAGUE};

    /// Chronologies égales aux arrondis des temps près.
    fn chronologies_proches(a: &Chronologie, b: &Chronologie) {
        assert_eq!(a.duree(), b.duree());
        assert_eq!(
            a.cibles().collect::<Vec<_>>(),
            b.cibles().collect::<Vec<_>>()
        );
        for cible in a.cibles() {
            let (x, y) = (a.images(cible).expect("a"), b.images(cible).expect("b"));
            assert_eq!(x.len(), y.len(), "{cible:?}");
            for (i, j) in x.iter().zip(y) {
                assert!((i.t - j.t).abs() < 1e-9, "{cible:?} : {} != {}", i.t, j.t);
                assert_eq!(i.v, j.v, "{cible:?}");
                assert_eq!(i.interp, j.interp, "{cible:?}");
            }
        }
    }

    #[test]
    fn aller_retour_exact_du_modele() {
        for (texte, shader) in [
            (REBOND, false),
            (VAGUE, true),
            (exemples::REBOND.effet_toml, false),
            (exemples::VAGUE.effet_toml, true),
            (exemples::DISSOLUTION.effet_toml, true),
            (exemples::GABARIT_MANIFESTE_SHADER, true),
        ] {
            let m = ModeleEffet::depuis_toml(texte).expect("modèle");
            let t = m.vers_toml();
            assert_eq!(ModeleEffet::depuis_toml(&t).expect("relu"), m, "{t}");
            // Déterministe.
            assert_eq!(m.vers_toml(), t);
            // Même résultat d'analyse que le texte d'origine (temps dans la
            // même unité : égalité exacte).
            assert_eq!(
                m.valider(shader).expect("valide"),
                manifeste::analyser(texte, shader).expect("origine"),
                "{t}"
            );
        }
    }

    #[test]
    fn textes_et_nombres_speciaux() {
        let mut m = ModeleEffet::nouveau("x", "Nom \"cité\" \\ é 😀", "A'b");
        m.description = "ligne 1\nligne 2\t« fin »".to_string();
        m.centre = Some([0.1, 1.0]);
        m.temps = UniteTemps::Ms;
        m.duree_ms = 1000;
        m.pistes.insert(
            Cible::Rotation,
            vec![
                ImageEdition {
                    t: 0.0,
                    v: -0.0,
                    interp: None,
                },
                ImageEdition {
                    t: 1e-7,
                    v: 1e20,
                    interp: Some(Interp::Palier),
                },
                ImageEdition {
                    t: 0.1 + 0.2,
                    v: -720.0,
                    interp: Some(Interp::EntreeSortie),
                },
                ImageEdition {
                    t: f64::NAN,
                    v: f64::INFINITY,
                    interp: None,
                },
                ImageEdition {
                    t: 1.0 / 3.0,
                    v: f64::NEG_INFINITY,
                    interp: None,
                },
            ],
        );
        let t = m.vers_toml();
        let relu = ModeleEffet::depuis_toml(&t).expect("relu");
        // NaN != NaN : comparaison champ par champ.
        assert_eq!(relu.nom, m.nom);
        assert_eq!(relu.auteur, m.auteur);
        assert_eq!(relu.description, m.description);
        assert_eq!(relu.centre, m.centre);
        let (a, b) = (&relu.pistes[&Cible::Rotation], &m.pistes[&Cible::Rotation]);
        for (i, j) in a.iter().zip(b) {
            assert!(i.t == j.t || (i.t.is_nan() && j.t.is_nan()));
            assert_eq!(i.v.to_bits(), j.v.to_bits());
            assert_eq!(i.interp, j.interp);
        }
        // Invalide (valeurs hors bornes) : refusé par l'analyseur.
        assert!(m.valider(false).is_err());
    }

    #[test]
    fn nouveau_est_valide() {
        let m = ModeleEffet::nouveau("fondu", "Fondu", "Moi");
        let (man, chrono) = m.valider(false).expect("valide");
        assert_eq!(man.id().as_str(), "fondu");
        assert!(chrono.contient(Cible::Opacite));
        // Identifiant invalide : refusé à la validation seulement.
        assert_eq!(
            ModeleEffet::nouveau("Fondu", "F", "M")
                .valider(false)
                .expect_err("id")
                .chemin,
            "id"
        );
    }

    #[test]
    fn depuis_valide_equivalent() {
        for ex in exemples::TOUS {
            let shader = ex.shader.is_some();
            let (m, c) = manifeste::analyser(ex.effet_toml, shader).expect("exemple");
            let texte = texte_toml(&m, &c);
            let (m2, c2) = manifeste::analyser(&texte, shader).expect(&texte);
            assert_eq!(m2, m, "{texte}");
            chronologies_proches(&c, &c2);
            // Idempotent : réécrire le résultat redonne le même texte.
            assert_eq!(texte_toml(&m2, &c2), texte);
        }
        // Temps lisibles (bruit d'arrondi retiré) : 0.25 x 420 ms = 105 ms.
        let (m, c) = manifeste::analyser(REBOND, false).expect("rebond");
        let t = texte_toml(&m, &c);
        assert!(t.contains("t = 105.0"), "{t}");
        assert!(t.contains("temps = \"ms\""));
        assert!(!t.contains("marge") && !t.contains("courbe_progression") && !t.contains("centre"));
    }

    #[test]
    fn depuis_valide_options_non_par_defaut() {
        let texte = VAGUE.replace("duree_ms = 600", "duree_ms = 600\ncentre = [0.3, 0.7]");
        let (m, c) = manifeste::analyser(&texte, true).expect("vague");
        let modele = ModeleEffet::depuis_valide(&m, &c);
        assert_eq!(modele.centre, Some([0.3, 0.7]));
        assert_eq!(modele.marge, Some(0.05));
        assert_eq!(
            modele.courbe_progression,
            Some(CourbeProgression::EntreeSortie)
        );
        let (m2, c2) = modele.valider(true).expect("valide");
        assert_eq!(m2, m);
        chronologies_proches(&c, &c2);
    }

    #[test]
    fn refus_de_lecture() {
        assert!(ModeleEffet::depuis_toml("format = = 1").is_err());
        assert!(ModeleEffet::depuis_toml(&format!("{REBOND}\ncouleur = 1\n")).is_err());
        assert_eq!(
            ModeleEffet::depuis_toml(&REBOND.replace("[pistes.opacite]", "[pistes.teinte]"))
                .expect_err("piste")
                .chemin,
            "pistes.teinte"
        );
        assert_eq!(
            ModeleEffet::depuis_toml(&REBOND.replace("\"sortie\"", "\"rebond\""))
                .expect_err("interp")
                .chemin,
            "pistes.echelle.images[1].interp"
        );
        assert_eq!(
            ModeleEffet::depuis_toml(&format!("{REBOND}\n[[particules]]\nn = 1\n"))
                .expect_err("particules")
                .chemin,
            "particules"
        );
        // Bornes non vérifiées à l'ouverture.
        let m = ModeleEffet::depuis_toml(&REBOND.replace("duree_ms = 420", "duree_ms = 1"))
            .expect("ouvert");
        assert_eq!(m.duree_ms, 1);
        assert_eq!(m.valider(false).expect_err("bornes").chemin, "duree_ms");
    }

    #[test]
    fn noms_des_enumerations() {
        for u in [UniteTemps::Normalise, UniteTemps::Ms] {
            assert_eq!(UniteTemps::depuis_nom(u.nom()), Some(u));
        }
        for c in CourbeProgression::TOUTES {
            assert_eq!(CourbeProgression::depuis_nom(c.nom()), Some(c));
            assert_eq!(CourbeProgression::depuis_courbe(c.courbe()), Some(c));
        }
        for i in Interp::TOUTES {
            assert_eq!(Interp::depuis_nom(i.nom()), Some(i));
        }
        for c in Cible::TOUTES {
            let cle = c.cle().expect("clé");
            assert_eq!(Cible::depuis_cle(cle), Some(c));
        }
        assert_eq!(Cible::P(8).cle(), None);
        let mut triees = Cible::TOUTES;
        triees.sort();
        assert_eq!(triees, Cible::TOUTES);
    }

    #[test]
    fn effet_edition_rpfx() {
        for ex in exemples::TOUS {
            let octets = ex.ecrire_rpfx().expect("écriture");
            let e = EffetEdition::depuis_rpfx(&octets).expect("ouverture");
            assert_eq!(e.shader.as_deref(), ex.shader);
            let valide = e.valider().expect("valide");
            let relu =
                EffetEdition::depuis_rpfx(&e.ecrire_rpfx().expect("réécriture")).expect("relu");
            assert_eq!(relu, e);
            assert_eq!(relu.valider().expect("valide"), valide);
        }
        assert!(EffetEdition::depuis_rpfx(b"PK").is_err());
    }
}
