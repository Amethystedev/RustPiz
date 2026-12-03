//! Manifeste `effet.toml` d'un effet perso, format 1 (module pur).
//!
//! Le texte vient d'un tiers : désérialisation stricte
//! (`deny_unknown_fields` partout), puis validation complète des bornes.
//! Le résultat est un [`Manifeste`] (métadonnées) et une [`Chronologie`]
//! (pistes en secondes, décrivant la FERMETURE).
//!
//! Compatibilité future : une version de RustPiz accepte les formats
//! 1..=N ; toute nouvelle clé incrémente `format`. `[[particules]]` est
//! réservé (refusé en format 1).

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use serde::Deserialize;

use crate::chronologie::{Chronologie, Cible, ImageCle, Interp};
use crate::courbes::Courbe;
use crate::identifiant::IdPerso;

/// Dernier format compris.
pub const FORMAT_MAX: i64 = 1;
/// Durée d'un effet (ms).
pub const DUREE_MIN_MS: i64 = 100;
pub const DUREE_MAX_MS: i64 = 2000;
/// Images clés par piste et au total.
pub const IMAGES_PAR_PISTE_MAX: usize = 32;
pub const IMAGES_MAX: usize = 160;
/// Écart minimal entre deux images clés (ms).
pub const ECART_MIN_MS: f64 = 2.0;
/// Marge maximale (fraction de min(largeur, hauteur)) d'un effet à shader.
pub const MARGE_MAX: f64 = 0.25;
/// Tolérance de neutralité à t = 0 (écart permis à la valeur neutre).
pub const TOLERANCE_NEUTRE: f64 = 1e-3;
/// Seuil « invisible » de l'état final (opacité ou échelle) d'un effet
/// sans shader.
pub const SEUIL_INVISIBLE: f64 = 0.01;
/// Longueur maximale d'un message d'erreur TOML repris.
const MESSAGE_TOML_MAX: usize = 300;
/// Longueurs maximales (caractères, après rognage) des textes.
pub const NOM_MAX: usize = 40;
pub const AUTEUR_MAX: usize = 60;
pub const LICENCE_MAX: usize = 40;
pub const DESCRIPTION_MAX: usize = 300;
/// Caractères permis dans `licence`, en plus des lettres et chiffres ASCII.
pub const LICENCE_PONCTUATION: &str = " .+()-";
/// Valeur maximale de chaque partie de `version` (« X.Y.Z »).
pub const VERSION_PARTIE_MAX: u16 = 9999;
/// Centre par défaut des transformations (fraction de l'image).
pub const CENTRE_DEFAUT: (f32, f32) = (0.5, 0.5);

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ManifesteBrut {
    pub(crate) format: Option<i64>,
    pub(crate) id: Option<String>,
    pub(crate) nom: Option<String>,
    pub(crate) auteur: Option<String>,
    pub(crate) version: Option<String>,
    pub(crate) licence: Option<String>,
    #[serde(default)]
    pub(crate) description: String,
    pub(crate) duree_ms: Option<i64>,
    pub(crate) temps: Option<String>,
    pub(crate) centre: Option<[f64; 2]>,
    pub(crate) marge: Option<f64>,
    pub(crate) courbe_progression: Option<String>,
    #[serde(default)]
    pub(crate) pistes: BTreeMap<String, PisteBrute>,
    pub(crate) particules: Option<toml::Value>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PisteBrute {
    pub(crate) images: Vec<ImageBrute>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ImageBrute {
    pub(crate) t: f64,
    pub(crate) v: f64,
    pub(crate) interp: Option<String>,
}

/// Erreur de manifeste : `chemin` désigne la clé fautive
/// (ex. `pistes.echelle.images[2].t`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErreurManifeste {
    pub chemin: String,
    pub motif: String,
}

impl ErreurManifeste {
    pub(crate) fn new(chemin: impl Into<String>, motif: impl Into<String>) -> ErreurManifeste {
        ErreurManifeste {
            chemin: chemin.into(),
            motif: motif.into(),
        }
    }
}

impl fmt::Display for ErreurManifeste {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.chemin.is_empty() {
            write!(f, "effet.toml : {}", self.motif)
        } else {
            write!(f, "effet.toml, {} : {}", self.chemin, self.motif)
        }
    }
}

impl std::error::Error for ErreurManifeste {}

/// Métadonnées validées d'un effet perso.
#[derive(Debug, Clone, PartialEq)]
pub struct Manifeste {
    id: IdPerso,
    nom: String,
    auteur: String,
    version: (u16, u16, u16),
    licence: String,
    description: String,
    duree: Duration,
    centre: (f32, f32),
    marge: f32,
    courbe_progression: Courbe,
}

impl Manifeste {
    pub fn id(&self) -> &IdPerso {
        &self.id
    }
    pub fn nom(&self) -> &str {
        &self.nom
    }
    pub fn auteur(&self) -> &str {
        &self.auteur
    }
    /// Version (majeure, mineure, correctif).
    pub fn version(&self) -> (u16, u16, u16) {
        self.version
    }
    /// Version « X.Y.Z ».
    pub fn version_texte(&self) -> String {
        let (a, b, c) = self.version;
        format!("{a}.{b}.{c}")
    }
    pub fn licence(&self) -> &str {
        &self.licence
    }
    pub fn description(&self) -> &str {
        &self.description
    }
    pub fn duree(&self) -> Duration {
        self.duree
    }
    /// Centre des transformations (fraction de l'image).
    pub fn centre(&self) -> (f32, f32) {
        self.centre
    }
    /// Marge (fraction de min(largeur, hauteur)), effets à shader.
    pub fn marge(&self) -> f32 {
        self.marge
    }
    /// Courbe de la progression 0 -> 1 (effets à shader).
    pub fn courbe_progression(&self) -> Courbe {
        self.courbe_progression
    }
}

/// Tronque un texte à `max` caractères.
fn tronquer(texte: &str, max: usize) -> String {
    let mut s: String = texte.chars().take(max).collect();
    if texte.chars().nth(max).is_some() {
        s.push('…');
    }
    s
}

/// Numéro de ligne (1..) d'une position en octets.
fn ligne_de(texte: &str, octet: usize) -> usize {
    texte
        .get(..octet.min(texte.len()))
        .map(|t| t.matches('\n').count() + 1)
        .unwrap_or(1)
}

fn obligatoire<T>(v: Option<T>, cle: &str) -> Result<T, ErreurManifeste> {
    v.ok_or_else(|| ErreurManifeste::new(cle, "clé obligatoire absente"))
}

/// Nombre maximal de lignes de `description`.
pub const LIGNES_DESCRIPTION_MAX: usize = 8;

/// Caractères invisibles ou de mise en forme refusés dans les textes
/// affichés (catégories Unicode Cf, Zl et Zp : marques bidirectionnelles,
/// caractères de largeur nulle, séparateurs U+2028 / U+2029, étiquettes...).
/// Liste explicite des plages de Unicode 15 (aucune crate ajoutée).
fn invisible(c: char) -> bool {
    matches!(
        u32::from(c),
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x2028..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

/// Refus des caractères invisibles ou de mise en forme (voir [`invisible`]).
fn sans_invisible(v: &str, cle: &str) -> Result<(), ErreurManifeste> {
    match v.chars().find(|c| invisible(*c)) {
        Some(c) => Err(ErreurManifeste::new(
            cle,
            format!(
                "caractère invisible ou de mise en forme U+{:04X} interdit (direction du texte, \
                 largeur nulle, séparateur de ligne...)",
                u32::from(c)
            ),
        )),
        None => Ok(()),
    }
}

/// Texte court : rogné, 1..=max caractères, sans caractère de contrôle ni
/// caractère invisible.
fn texte_court(v: Option<String>, cle: &str, max: usize) -> Result<String, ErreurManifeste> {
    let v = obligatoire(v, cle)?;
    let v = v.trim();
    let n = v.chars().count();
    if n == 0 || n > max {
        return Err(ErreurManifeste::new(
            cle,
            format!("doit contenir de 1 à {max} caractères"),
        ));
    }
    if v.chars().any(char::is_control) {
        return Err(ErreurManifeste::new(
            cle,
            "ne doit pas contenir de caractère de contrôle",
        ));
    }
    sans_invisible(v, cle)?;
    Ok(v.to_string())
}

fn version(v: Option<String>) -> Result<(u16, u16, u16), ErreurManifeste> {
    let v = obligatoire(v, "version")?;
    let erreur = || ErreurManifeste::new("version", "format attendu « X.Y.Z » (0 à 9999 chacun)");
    let mut parties = v.split('.');
    let mut lire = || -> Result<u16, ErreurManifeste> {
        let p = parties.next().ok_or_else(erreur)?;
        if p.is_empty() || p.len() > 4 || !p.bytes().all(|o| o.is_ascii_digit()) {
            return Err(erreur());
        }
        // 4 chiffres au plus : toujours <= VERSION_PARTIE_MAX.
        p.parse::<u16>().map_err(|_| erreur())
    };
    let (a, b, c) = (lire()?, lire()?, lire()?);
    if parties.next().is_some() {
        return Err(erreur());
    }
    Ok((a, b, c))
}

/// Désérialisation stricte de `effet.toml` (aucune borne vérifiée ici).
pub(crate) fn lire_brut(texte: &str) -> Result<ManifesteBrut, ErreurManifeste> {
    toml::from_str(texte).map_err(|e| {
        let ligne = e.span().map(|s| ligne_de(texte, s.start));
        let motif = tronquer(e.message().trim(), MESSAGE_TOML_MAX);
        match ligne {
            Some(l) => ErreurManifeste::new("", format!("ligne {l} : {motif}")),
            None => ErreurManifeste::new("", motif),
        }
    })
}

/// Analyse `effet.toml`. `avec_shader` : le paquet contient `shader.hlsl`.
pub fn analyser(
    texte: &str,
    avec_shader: bool,
) -> Result<(Manifeste, Chronologie), ErreurManifeste> {
    let brut = lire_brut(texte)?;

    // Format.
    let format = obligatoire(brut.format, "format")?;
    if format > FORMAT_MAX {
        return Err(ErreurManifeste::new(
            "format",
            format!(
                "format {format} plus récent que celui compris par cette version de RustPiz \
                 ({FORMAT_MAX}) : mettez RustPiz à jour"
            ),
        ));
    }
    if format < 1 {
        return Err(ErreurManifeste::new("format", "doit valoir 1"));
    }
    if brut.particules.is_some() {
        return Err(ErreurManifeste::new(
            "particules",
            "réservé à un format futur (non pris en charge en format 1)",
        ));
    }

    // Métadonnées.
    let id = IdPerso::nouveau(&obligatoire(brut.id, "id")?)
        .map_err(|m| ErreurManifeste::new("id", m))?;
    let nom = texte_court(brut.nom, "nom", NOM_MAX)?;
    let auteur = texte_court(brut.auteur, "auteur", AUTEUR_MAX)?;
    let version = version(brut.version)?;
    let licence = texte_court(brut.licence, "licence", LICENCE_MAX)?;
    if !licence
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || LICENCE_PONCTUATION.contains(c))
    {
        return Err(ErreurManifeste::new(
            "licence",
            "caractères permis : lettres, chiffres, espace et . + ( ) -",
        ));
    }
    let description = brut.description.trim().to_string();
    if description.chars().count() > DESCRIPTION_MAX {
        return Err(ErreurManifeste::new(
            "description",
            format!("{DESCRIPTION_MAX} caractères au plus"),
        ));
    }
    if description.chars().any(|c| c.is_control() && c != '\n') {
        return Err(ErreurManifeste::new(
            "description",
            "ne doit pas contenir de caractère de contrôle",
        ));
    }
    sans_invisible(&description, "description")?;
    if description.lines().count() > LIGNES_DESCRIPTION_MAX {
        return Err(ErreurManifeste::new(
            "description",
            format!("{LIGNES_DESCRIPTION_MAX} lignes au plus"),
        ));
    }

    // Temps.
    let duree_ms = obligatoire(brut.duree_ms, "duree_ms")?;
    if !(DUREE_MIN_MS..=DUREE_MAX_MS).contains(&duree_ms) {
        return Err(ErreurManifeste::new(
            "duree_ms",
            format!("doit être comprise entre {DUREE_MIN_MS} et {DUREE_MAX_MS}"),
        ));
    }
    let duree_s = duree_ms as f64 / 1000.0;
    // Facteur : unité de `t` -> secondes ; `fin` : dernier `t` permis.
    let (vers_secondes, fin, vers_ms) = match brut.temps.as_deref() {
        None | Some("normalise") => (duree_s, 1.0, duree_ms as f64),
        Some("ms") => (0.001, duree_ms as f64, 1.0),
        Some(_) => {
            return Err(ErreurManifeste::new(
                "temps",
                "valeurs permises : « normalise » ou « ms »",
            ))
        }
    };
    let centre = match brut.centre {
        None => CENTRE_DEFAUT,
        Some([x, y]) => {
            if !(x.is_finite()
                && y.is_finite()
                && (0.0..=1.0).contains(&x)
                && (0.0..=1.0).contains(&y))
            {
                return Err(ErreurManifeste::new(
                    "centre",
                    "valeurs entre 0 et 1 attendues",
                ));
            }
            (x as f32, y as f32)
        }
    };
    let marge = match brut.marge {
        None => 0.0,
        Some(_) if !avec_shader => {
            return Err(ErreurManifeste::new(
                "marge",
                "réservée aux effets avec shader.hlsl",
            ))
        }
        Some(m) => {
            if !(m.is_finite() && (0.0..=MARGE_MAX).contains(&m)) {
                return Err(ErreurManifeste::new(
                    "marge",
                    format!("doit être comprise entre 0 et {MARGE_MAX}"),
                ));
            }
            m as f32
        }
    };
    let courbe_progression = match brut.courbe_progression.as_deref() {
        None => Courbe::Lineaire,
        Some(_) if !avec_shader => {
            return Err(ErreurManifeste::new(
                "courbe_progression",
                "réservée aux effets avec shader.hlsl",
            ))
        }
        Some("lineaire") => Courbe::Lineaire,
        Some("entree") => Courbe::EntreeCubique,
        Some("sortie") => Courbe::SortieCubique,
        Some("entree_sortie") => Courbe::EntreeSortieCubique,
        Some(_) => {
            return Err(ErreurManifeste::new(
                "courbe_progression",
                "valeurs permises : lineaire, entree, sortie, entree_sortie",
            ))
        }
    };

    // Pistes.
    let mut pistes: BTreeMap<Cible, Vec<ImageCle>> = BTreeMap::new();
    let mut total = 0usize;
    for (cle, piste) in &brut.pistes {
        let chemin = format!("pistes.{cle}");
        let cible = Cible::depuis_cle(cle).ok_or_else(|| {
            ErreurManifeste::new(
                &chemin,
                "piste inconnue (decalage_x, decalage_y, echelle, echelle_x, echelle_y, \
                 rotation, opacite, flou, p0 à p7)",
            )
        })?;
        match cible {
            Cible::Flou if avec_shader => {
                return Err(ErreurManifeste::new(
                    &chemin,
                    "le flou est interdit avec shader.hlsl",
                ))
            }
            Cible::P(_) if !avec_shader => {
                return Err(ErreurManifeste::new(
                    &chemin,
                    "les paramètres p0 à p7 exigent shader.hlsl",
                ))
            }
            _ => {}
        }
        let n = piste.images.len();
        if n == 0 || n > IMAGES_PAR_PISTE_MAX {
            return Err(ErreurManifeste::new(
                format!("{chemin}.images"),
                format!("de 1 à {IMAGES_PAR_PISTE_MAX} images clés par piste"),
            ));
        }
        total = total.saturating_add(n);
        if total > IMAGES_MAX {
            return Err(ErreurManifeste::new(
                format!("{chemin}.images"),
                format!("{IMAGES_MAX} images clés au plus pour tout l'effet"),
            ));
        }
        let (min, max) = cible.bornes();
        let mut images = Vec::with_capacity(n);
        let mut t_precedent_ms: Option<f64> = None;
        for (k, image) in piste.images.iter().enumerate() {
            let ch = |champ: &str| format!("{chemin}.images[{k}].{champ}");
            if !image.t.is_finite() || image.t < 0.0 {
                return Err(ErreurManifeste::new(
                    ch("t"),
                    "temps fini et positif attendu",
                ));
            }
            if image.t > fin {
                return Err(ErreurManifeste::new(
                    ch("t"),
                    "au-delà de la fin de l'effet",
                ));
            }
            let t_ms = image.t * vers_ms;
            match t_precedent_ms {
                None => {
                    if image.t != 0.0 {
                        return Err(ErreurManifeste::new(
                            ch("t"),
                            "la première image clé doit être à t = 0",
                        ));
                    }
                    if image.interp.is_some() {
                        return Err(ErreurManifeste::new(
                            ch("interp"),
                            "la première image clé n'a pas d'interpolation",
                        ));
                    }
                }
                Some(avant) => {
                    if t_ms - avant < ECART_MIN_MS - 1e-9 {
                        return Err(ErreurManifeste::new(
                            ch("t"),
                            "temps strictement croissants, espacés d'au moins 2 ms",
                        ));
                    }
                }
            }
            t_precedent_ms = Some(t_ms);
            if !image.v.is_finite() || image.v < min || image.v > max {
                return Err(ErreurManifeste::new(
                    ch("v"),
                    format!("valeur finie entre {min} et {max} attendue"),
                ));
            }
            let interp = match image.interp.as_deref() {
                None => Interp::Lineaire,
                Some(nom) => Interp::depuis_nom(nom).ok_or_else(|| {
                    ErreurManifeste::new(
                        ch("interp"),
                        "valeurs permises : lineaire, palier, entree, sortie, entree_sortie",
                    )
                })?,
            };
            if k == 0 {
                if let Some(neutre) = cible.neutre() {
                    if (image.v - neutre as f64).abs() > TOLERANCE_NEUTRE {
                        return Err(ErreurManifeste::new(
                            ch("v"),
                            format!(
                                "à t = 0 la fenêtre doit être intacte (valeur {neutre} attendue)"
                            ),
                        ));
                    }
                }
            }
            images.push(ImageCle {
                t: image.t * vers_secondes,
                v: image.v as f32,
                interp,
            });
        }
        pistes.insert(cible, images);
    }
    if pistes.contains_key(&Cible::Echelle)
        && (pistes.contains_key(&Cible::EchelleX) || pistes.contains_key(&Cible::EchelleY))
    {
        return Err(ErreurManifeste::new(
            "pistes.echelle",
            "« echelle » est exclusive avec « echelle_x » et « echelle_y »",
        ));
    }
    if !avec_shader {
        if pistes.is_empty() {
            return Err(ErreurManifeste::new(
                "pistes",
                "au moins une piste est nécessaire sans shader.hlsl",
            ));
        }
        let finale = |c: Cible| {
            pistes
                .get(&c)
                .and_then(|v| v.last())
                .map(|i| i.v as f64 <= SEUIL_INVISIBLE)
                .unwrap_or(false)
        };
        if ![
            Cible::Opacite,
            Cible::Echelle,
            Cible::EchelleX,
            Cible::EchelleY,
        ]
        .into_iter()
        .any(finale)
        {
            return Err(ErreurManifeste::new(
                "pistes",
                "sans shader.hlsl, la fenêtre doit finir invisible (opacite ou échelle <= 0.01 \
                 à la dernière image clé)",
            ));
        }
    }

    let manifeste = Manifeste {
        id,
        nom,
        auteur,
        version,
        licence,
        description,
        duree: Duration::from_millis(duree_ms as u64),
        centre,
        marge,
        courbe_progression,
    };
    Ok((manifeste, Chronologie::nouvelle(pistes, duree_s)))
}

#[cfg(test)]
pub(crate) mod exemples {
    //! Manifestes de référence partagés par les tests.

    /// Exemple « rebond » du plan (sans shader).
    pub const REBOND: &str = r#"
format = 1
id = "rebond"
nom = "Rebond"
auteur = "RustPiz"
version = "1.0.0"
licence = "CC0-1.0"
duree_ms = 420

[pistes.echelle]
images = [
  { t = 0, v = 1 },
  { t = 0.25, v = 1.06, interp = "sortie" },
  { t = 1, v = 0, interp = "entree" },
]

[pistes.opacite]
images = [
  { t = 0, v = 1 },
  { t = 0.45, v = 1 },
  { t = 1, v = 0 },
]
"#;

    /// Exemple avec shader (« vague »).
    pub const VAGUE: &str = r#"
format = 1
id = "vague"
nom = "Vague"
auteur = "RustPiz"
version = "1.0.0"
licence = "CC0-1.0"
description = "La fenêtre ondule puis s'efface."
duree_ms = 600
marge = 0.05
courbe_progression = "entree_sortie"

[pistes.p0]
images = [ { t = 0, v = 0 }, { t = 0.5, v = 18, interp = "sortie" }, { t = 1, v = 30 } ]

[pistes.p1]
images = [ { t = 0, v = 6 } ]

[pistes.opacite]
images = [ { t = 0, v = 1 }, { t = 0.6, v = 1 }, { t = 1, v = 0, interp = "entree" } ]

[pistes.decalage_y]
images = [ { t = 0, v = 0 }, { t = 1, v = 0.04, interp = "entree" } ]
"#;
}

#[cfg(test)]
mod tests {
    use super::exemples::{REBOND, VAGUE};
    use super::*;

    fn erreur(texte: &str, shader: bool) -> ErreurManifeste {
        match analyser(texte, shader) {
            Err(e) => e,
            Ok(_) => panic!("refus attendu pour :\n{texte}"),
        }
    }

    /// REBOND avec une ligne remplacée.
    fn rebond_avec(avant: &str, apres: &str) -> String {
        assert!(REBOND.contains(avant), "{avant}");
        REBOND.replacen(avant, apres, 1)
    }

    #[test]
    fn exemple_rebond_complet() {
        let (m, c) = analyser(REBOND, false).expect("rebond");
        assert_eq!(m.id().as_str(), "rebond");
        assert_eq!(m.nom(), "Rebond");
        assert_eq!(m.version(), (1, 0, 0));
        assert_eq!(m.version_texte(), "1.0.0");
        assert_eq!(m.licence(), "CC0-1.0");
        assert_eq!(m.duree(), Duration::from_millis(420));
        assert_eq!(m.centre(), (0.5, 0.5));
        assert_eq!(m.marge(), 0.0);
        assert_eq!(m.courbe_progression(), Courbe::Lineaire);
        assert!((c.duree() - 0.42).abs() < 1e-12);
        let im = c.images(Cible::Echelle).expect("échelle");
        assert_eq!(im.len(), 3);
        assert!((im[1].t - 0.105).abs() < 1e-12);
        assert_eq!(im[1].interp, Interp::Sortie);
        assert_eq!(im[2].interp, Interp::Entree);
        let p = c.piste(Cible::Echelle, 1.0).expect("piste");
        assert!((p.duree_totale() - 0.42).abs() < 1e-9);
        assert!(p.valeur_finale().abs() < 1e-6);
    }

    #[test]
    fn exemple_vague_avec_shader() {
        let (m, c) = analyser(VAGUE, true).expect("vague");
        assert_eq!(m.auteur(), "RustPiz");
        assert_eq!(m.description(), "La fenêtre ondule puis s'efface.");
        assert_eq!(m.courbe_progression(), Courbe::EntreeSortieCubique);
        assert!((m.marge() - 0.05).abs() < 1e-6);
        assert!(c.contient(Cible::P(0)) && c.contient(Cible::P(1)));
        // Sans shader : refusé (marge, courbe, p0...).
        assert!(analyser(VAGUE, false).is_err());
    }

    #[test]
    fn refus_cle_inconnue() {
        let e = erreur(
            &rebond_avec("duree_ms = 420", "duree_ms = 420\ncouleur = 3"),
            false,
        );
        assert!(e.motif.contains("ligne"), "{e}");
        let e = erreur(
            &rebond_avec("{ t = 0.45, v = 1 }", "{ t = 0.45, v = 1, w = 2 }"),
            false,
        );
        assert!(!e.motif.is_empty());
        let e = erreur(&rebond_avec("[pistes.opacite]", "[pistes.couleur]"), false);
        assert_eq!(e.chemin, "pistes.couleur");
    }

    #[test]
    fn refus_format_2_et_particules() {
        let e = erreur(&rebond_avec("format = 1", "format = 2"), false);
        assert!(e.motif.contains("plus récent"), "{e}");
        assert_eq!(
            erreur(&rebond_avec("format = 1", "format = 0"), false).chemin,
            "format"
        );
        let e = erreur(&format!("{REBOND}\n[[particules]]\nnombre = 10\n"), false);
        assert_eq!(e.chemin, "particules");
        assert!(e.motif.contains("réservé"));
    }

    #[test]
    fn refus_duree_hors_bornes() {
        for d in ["99", "2001", "0", "-5"] {
            let e = erreur(
                &rebond_avec("duree_ms = 420", &format!("duree_ms = {d}")),
                false,
            );
            assert_eq!(e.chemin, "duree_ms", "{d}");
        }
        assert!(analyser(&rebond_avec("duree_ms = 420", "duree_ms = 100"), false).is_ok());
        assert!(analyser(&rebond_avec("duree_ms = 420", "duree_ms = 2000"), false).is_ok());
    }

    #[test]
    fn refus_metadonnees() {
        assert_eq!(
            erreur(&rebond_avec("id = \"rebond\"", "id = \"Rebond\""), false).chemin,
            "id"
        );
        let long = "x".repeat(41);
        assert_eq!(
            erreur(
                &rebond_avec("nom = \"Rebond\"", &format!("nom = \"{long}\"")),
                false
            )
            .chemin,
            "nom"
        );
        assert_eq!(
            erreur(
                &rebond_avec("nom = \"Rebond\"", "nom = \"a\\u0007b\""),
                false
            )
            .chemin,
            "nom"
        );
        for v in ["1.0", "1.0.0.0", "1.a.0", "10000.0.0", "-1.0.0", "1..0", ""] {
            let e = erreur(
                &rebond_avec("version = \"1.0.0\"", &format!("version = \"{v}\"")),
                false,
            );
            assert_eq!(e.chemin, "version", "{v}");
        }
        assert!(analyser(
            &rebond_avec("version = \"1.0.0\"", "version = \"9999.0.12\""),
            false
        )
        .is_ok());
        assert_eq!(
            erreur(
                &rebond_avec("licence = \"CC0-1.0\"", "licence = \"MIT/X\""),
                false
            )
            .chemin,
            "licence"
        );
        assert_eq!(
            erreur(&rebond_avec("auteur = \"RustPiz\"\n", ""), false).chemin,
            "auteur"
        );
    }

    #[test]
    fn refus_caracteres_invisibles() {
        for (cle, avant) in [
            ("nom", "nom = \"Rebond\""),
            ("auteur", "auteur = \"RustPiz\""),
        ] {
            for c in [
                "\\u202E",
                "\\u200B",
                "\\u2028",
                "\\u2029",
                "\\uFEFF",
                "\\u00AD",
                "\\u2066",
                "\\U000E0041",
            ] {
                let (k, v) = avant.split_once(" = ").expect("=");
                let nouveau = format!("{k} = \"{}{c}x\"", v.trim_matches('"'));
                let e = erreur(&rebond_avec(avant, &nouveau), false);
                assert_eq!(e.chemin, cle, "{c}");
                assert!(e.motif.contains("invisible"), "{c} : {e}");
            }
        }
        let e = erreur(
            &rebond_avec(
                "duree_ms = 420",
                "description = \"a\\u202Eb\"\nduree_ms = 420",
            ),
            false,
        );
        assert_eq!(e.chemin, "description");
        // Licence : déjà limitée à l'ASCII.
        assert_eq!(
            erreur(
                &rebond_avec("licence = \"CC0-1.0\"", "licence = \"MIT\\u200B\""),
                false
            )
            .chemin,
            "licence"
        );
        // Accents, emoji et espace insécable restent permis.
        assert!(analyser(
            &rebond_avec(
                "nom = \"Rebond\"",
                "nom = \"Rebond été \\u00A0 \\U0001F600\""
            ),
            false
        )
        .is_ok());
        assert!(!invisible('é') && !invisible(' ') && invisible('\u{200D}'));
    }

    #[test]
    fn description_huit_lignes() {
        let huit = ["ligne"; 8].join("\\n");
        let neuf = ["ligne"; 9].join("\\n");
        let avec = |d: &str| {
            rebond_avec(
                "duree_ms = 420",
                &format!("description = \"{d}\"\nduree_ms = 420"),
            )
        };
        let (m, _) = analyser(&avec(&huit), false).expect("8 lignes");
        assert_eq!(m.description().lines().count(), 8);
        let e = erreur(&avec(&neuf), false);
        assert_eq!(e.chemin, "description");
        assert!(e.motif.contains('8'), "{e}");
    }

    #[test]
    fn refus_trop_d_images() {
        let mut t = String::from(
            "format = 1\nid = \"x\"\nnom = \"X\"\nauteur = \"A\"\nversion = \"1.0.0\"\n\
             licence = \"MIT\"\nduree_ms = 1000\ntemps = \"ms\"\n[pistes.opacite]\nimages = [",
        );
        for k in 0..33 {
            let v = if k == 32 { 0.0 } else { 1.0 };
            t.push_str(&format!("{{ t = {}, v = {v} }},", k * 10));
        }
        t.push_str("]\n");
        assert_eq!(erreur(&t, false).chemin, "pistes.opacite.images");
        // 160 au total : 6 pistes de 30 images (180) refusées.
        let mut t = String::from(
            "format = 1\nid = \"x\"\nnom = \"X\"\nauteur = \"A\"\nversion = \"1.0.0\"\n\
             licence = \"MIT\"\nduree_ms = 1000\ntemps = \"ms\"\n",
        );
        for k in 0..6 {
            t.push_str(&format!("[pistes.p{k}]\nimages = ["));
            for i in 0..30 {
                t.push_str(&format!("{{ t = {}, v = 0 }},", i * 10));
            }
            t.push_str("]\n");
        }
        assert!(erreur(&t, true).motif.contains("160"));
    }

    #[test]
    fn refus_temps() {
        // Non croissant.
        let e = erreur(
            &rebond_avec("{ t = 0.45, v = 1 }", "{ t = 0, v = 1 }"),
            false,
        );
        assert_eq!(e.chemin, "pistes.opacite.images[1].t");
        // Écart < 2 ms (420 ms : 0.001 normalisé = 0.42 ms).
        let e = erreur(
            &rebond_avec("{ t = 0.45, v = 1 }", "{ t = 0.001, v = 1 }"),
            false,
        );
        assert_eq!(e.chemin, "pistes.opacite.images[1].t");
        // Au-delà de la fin.
        let e = erreur(
            &rebond_avec("{ t = 0.45, v = 1 }", "{ t = 1.5, v = 1 }"),
            false,
        );
        assert_eq!(e.chemin, "pistes.opacite.images[1].t");
        // Première image non nulle ou avec interpolation.
        let e = erreur(
            &rebond_avec(
                "{ t = 0, v = 1 },\n  { t = 0.45",
                "{ t = 0.1, v = 1 },\n  { t = 0.45",
            ),
            false,
        );
        assert_eq!(e.chemin, "pistes.opacite.images[0].t");
        let e = erreur(
            &rebond_avec(
                "{ t = 0, v = 1 },\n  { t = 0.45",
                "{ t = 0, v = 1, interp = \"entree\" },\n  { t = 0.45",
            ),
            false,
        );
        assert_eq!(e.chemin, "pistes.opacite.images[0].interp");
        // Interpolation inconnue.
        let e = erreur(
            &rebond_avec("interp = \"sortie\"", "interp = \"rebond\""),
            false,
        );
        assert_eq!(e.chemin, "pistes.echelle.images[1].interp");
        // Unité inconnue.
        assert_eq!(
            erreur(
                &rebond_avec("duree_ms = 420", "duree_ms = 420\ntemps = \"s\""),
                false
            )
            .chemin,
            "temps"
        );
    }

    #[test]
    fn refus_non_neutre_a_t0() {
        let e = erreur(
            &rebond_avec(
                "{ t = 0, v = 1 },\n  { t = 0.25",
                "{ t = 0, v = 0.9 },\n  { t = 0.25",
            ),
            false,
        );
        assert_eq!(e.chemin, "pistes.echelle.images[0].v");
        // Tolérance 1e-3.
        assert!(analyser(
            &rebond_avec(
                "{ t = 0, v = 1 },\n  { t = 0.25",
                "{ t = 0, v = 1.0005 },\n  { t = 0.25"
            ),
            false
        )
        .is_ok());
    }

    #[test]
    fn refus_composition_finale_visible() {
        let visible = REBOND
            .replacen("{ t = 1, v = 0 },\n]\n", "{ t = 1, v = 0.5 },\n]\n", 1)
            .replacen("{ t = 1, v = 0, interp", "{ t = 1, v = 0.2, interp", 1);
        let e = erreur(&visible, false);
        assert_eq!(e.chemin, "pistes");
        // L'échelle seule à 0.01 suffit.
        let echelle = REBOND.replacen("{ t = 1, v = 0 },\n]\n", "{ t = 1, v = 0.5 },\n]\n", 1);
        assert!(analyser(&echelle, false).is_ok());
        // Sans aucune piste.
        let sans = "format = 1\nid = \"x\"\nnom = \"X\"\nauteur = \"A\"\nversion = \"1.0.0\"\n\
                    licence = \"MIT\"\nduree_ms = 300\n";
        assert_eq!(erreur(sans, false).chemin, "pistes");
        // Avec shader : aucune exigence.
        assert!(analyser(sans, true).is_ok());
    }

    #[test]
    fn refus_shader_selon_les_pistes() {
        let p0 = "[pistes.p0]\nimages = [ { t = 0, v = 1 } ]\n";
        let e = erreur(&format!("{REBOND}{p0}"), false);
        assert_eq!(e.chemin, "pistes.p0");
        assert!(analyser(&format!("{REBOND}{p0}"), true).is_ok());
        let flou = "[pistes.flou]\nimages = [ { t = 0, v = 0 }, { t = 1, v = 10 } ]\n";
        assert!(analyser(&format!("{REBOND}{flou}"), false).is_ok());
        assert_eq!(
            erreur(&format!("{REBOND}{flou}"), true).chemin,
            "pistes.flou"
        );
        // Flou hors bornes.
        let flou = "[pistes.flou]\nimages = [ { t = 0, v = 0 }, { t = 1, v = 51 } ]\n";
        assert_eq!(
            erreur(&format!("{REBOND}{flou}"), false).chemin,
            "pistes.flou.images[1].v"
        );
        // Marge et courbe sans shader.
        assert_eq!(
            erreur(
                &rebond_avec("duree_ms = 420", "duree_ms = 420\nmarge = 0.1"),
                false
            )
            .chemin,
            "marge"
        );
        assert_eq!(
            erreur(
                &rebond_avec(
                    "duree_ms = 420",
                    "duree_ms = 420\ncourbe_progression = \"entree\""
                ),
                false
            )
            .chemin,
            "courbe_progression"
        );
        assert_eq!(
            erreur(
                &rebond_avec("duree_ms = 420", "duree_ms = 420\nmarge = 0.3"),
                true
            )
            .chemin,
            "marge"
        );
    }

    #[test]
    fn refus_echelle_exclusive() {
        let ex = "[pistes.echelle_x]\nimages = [ { t = 0, v = 1 } ]\n";
        assert_eq!(
            erreur(&format!("{REBOND}{ex}"), false).chemin,
            "pistes.echelle"
        );
    }

    #[test]
    fn refus_valeurs_non_finies() {
        for v in ["nan", "inf", "-inf"] {
            let e = erreur(
                &rebond_avec("{ t = 0.45, v = 1 }", &format!("{{ t = 0.45, v = {v} }}")),
                false,
            );
            assert_eq!(e.chemin, "pistes.opacite.images[1].v", "{v}");
            let e = erreur(
                &rebond_avec("{ t = 0.45, v = 1 }", &format!("{{ t = {v}, v = 1 }}")),
                false,
            );
            assert_eq!(e.chemin, "pistes.opacite.images[1].t", "{v}");
        }
        let e = erreur(
            &rebond_avec("duree_ms = 420", "duree_ms = 420\ncentre = [0.5, nan]"),
            false,
        );
        assert_eq!(e.chemin, "centre");
        let e = erreur(
            &rebond_avec("duree_ms = 420", "duree_ms = 420\ncentre = [0.5, 1.5]"),
            false,
        );
        assert_eq!(e.chemin, "centre");
    }

    #[test]
    fn temps_ms_egal_normalise() {
        let ms = REBOND
            .replacen("duree_ms = 420", "duree_ms = 420\ntemps = \"ms\"", 1)
            .replacen("t = 0.25,", "t = 105,", 1)
            .replacen("{ t = 1, v = 0, interp", "{ t = 420, v = 0, interp", 1)
            .replacen("t = 0.45,", "t = 189,", 1)
            .replacen("{ t = 1, v = 0 }", "{ t = 420, v = 0 }", 1);
        let (_, a) = analyser(REBOND, false).expect("normalisé");
        let (_, b) = analyser(&ms, false).expect("ms");
        for cible in [Cible::Echelle, Cible::Opacite] {
            let (pa, pb) = (a.images(cible).expect("a"), b.images(cible).expect("b"));
            assert_eq!(pa.len(), pb.len());
            for (x, y) in pa.iter().zip(pb) {
                assert!((x.t - y.t).abs() < 1e-9, "{cible:?} {} {}", x.t, y.t);
                assert_eq!(x.v, y.v);
                assert_eq!(x.interp, y.interp);
            }
        }
    }

    #[test]
    fn message_toml_tronque() {
        let e = erreur("format = = =", false);
        assert!(e.motif.chars().count() <= MESSAGE_TOML_MAX + 20);
        assert!(e.to_string().starts_with("effet.toml"));
        assert_eq!(tronquer(&"é".repeat(400), 300).chars().count(), 301);
    }
}
