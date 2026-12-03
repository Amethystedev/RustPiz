//! Document en cours d'édition (logique pure).
//!
//! [`Document`] = un effet `.rpfx` modifiable ([`rustpiz_rpfx::EffetEdition`]
//! éclaté : modèle du manifeste, shader, aperçu PNG, LISEZMOI) + chemin
//! éventuel + historique annuler/rétablir + état « modifié depuis
//! l'enregistrement ».
//!
//! ## Règles
//!
//! - Toutes les opérations sur les images clés et les pistes conservent
//!   les règles du format POUR LA PISTE TOUCHÉE (bornes des valeurs, première
//!   image à t = 0 et neutre, temps croissants espacés de 2 ms, fin de
//!   l'effet, 32 images par piste, 160 au total, pistes permises selon le
//!   shader, exclusivité de `echelle`). Une opération qui les violerait est
//!   REFUSÉE ([`Refus`], message en français) ; un glisser est BORNÉ (la
//!   valeur est ramenée dans les bornes et un message l'explique). Les temps
//!   sont manipulés en millisecondes et convertis dans l'unité du modèle
//!   (`temps = "normalise"` ou `"ms"`, conservée à l'enregistrement).
//! - Deux règles globales peuvent être temporairement fausses pendant
//!   l'édition et sont seulement SIGNALÉES ([`Document::problemes`]) :
//!   « sans shader, la fenêtre doit finir invisible » et les métadonnées en
//!   cours de saisie (un nom vide, un identifiant invalide...). La valeur
//!   saisie est conservée telle quelle, le message dit ce qui ne va pas.
//! - Un document ouvert depuis un fichier peut être invalide de toutes les
//!   manières (la bibliothèque l'ouvre sans vérifier les bornes pour qu'on
//!   puisse le corriger) : les opérations ne vérifient que ce qu'elles
//!   touchent, la liste des problèmes dit le reste.
//! - Rien n'est jamais écrit sans validation complète par la bibliothèque
//!   (`EffetEdition::valider`, puis l'écrivain qui revalide et relit) :
//!   [`Document::octets_rpfx`] refuse tant qu'il reste un problème.
//! - Annuler/rétablir : [`HISTORIQUE_MAX`] entrées au plus (les plus
//!   anciennes sont oubliées) ; un glisser complet (souris enfoncée puis
//!   relâchée) et une saisie continue dans un même champ forment UNE seule
//!   entrée (fusion jusqu'à [`Document::sceller`]).
//!
//! Les messages de validation des métadonnées viennent de la bibliothèque
//! (mêmes règles et mêmes textes que RustPiz) : chaque champ est vérifié
//! en le plaçant dans un modèle par ailleurs valide.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use rustpiz_rpfx::chronologie::Cible;
use rustpiz_rpfx::manifeste::{DUREE_MAX_MS, DUREE_MIN_MS, ECART_MIN_MS, IMAGES_MAX, IMAGES_PAR_PISTE_MAX, MARGE_MAX, TOLERANCE_NEUTRE};
use rustpiz_rpfx::paquet::{APERCU_MAX, LISEZMOI_MAX, SHADER_MAX, SIGNATURE_PNG};
use rustpiz_rpfx::{exemples, hlsl, CourbeProgression, EffetEdition, EffetValide, ImageEdition, Interp, ModeleEffet, UniteTemps};

use crate::evaluation::{self, Evaluateur, ImageMs};

/// Nombre maximal d'entrées « annuler ».
pub const HISTORIQUE_MAX: usize = 200;
/// Longueur maximale (caractères) d'un texte saisi dans un champ, quel qu'il
/// soit (protection mémoire ; les vraies bornes du format sont bien plus
/// basses et signalées par la validation).
pub const SAISIE_MAX: usize = 4096;

/// Opération refusée : message prêt à afficher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refus {
    pub message: String,
}

impl Refus {
    pub fn new(message: impl Into<String>) -> Refus {
        Refus { message: message.into() }
    }
}

impl fmt::Display for Refus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Refus {}

/// Résultat d'une opération d'édition.
pub type Resultat<T> = Result<T, Refus>;

/// Champ du document (pour situer un problème).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Champ {
    Format,
    Id,
    Nom,
    Auteur,
    Version,
    Licence,
    Description,
    Duree,
    Temps,
    Centre,
    Marge,
    CourbeProgression,
    Pistes,
    Shader,
    Apercu,
    Lisezmoi,
    /// Archive dans son ensemble (tailles cumulées...).
    Paquet,
}

impl Champ {
    /// Champs textuels modifiables par [`Document::definir_texte`].
    pub const TEXTES: [Champ; 6] = [Champ::Id, Champ::Nom, Champ::Auteur, Champ::Version, Champ::Licence, Champ::Description];

    /// Libellé affiché.
    pub fn libelle(self) -> &'static str {
        match self {
            Champ::Format => "Format",
            Champ::Id => "Identifiant",
            Champ::Nom => "Nom",
            Champ::Auteur => "Auteur",
            Champ::Version => "Version",
            Champ::Licence => "Licence",
            Champ::Description => "Description",
            Champ::Duree => "Durée",
            Champ::Temps => "Unité des temps",
            Champ::Centre => "Centre",
            Champ::Marge => "Marge",
            Champ::CourbeProgression => "Courbe de progression",
            Champ::Pistes => "Pistes",
            Champ::Shader => "Shader",
            Champ::Apercu => "Aperçu",
            Champ::Lisezmoi => "LISEZMOI",
            Champ::Paquet => "Paquet",
        }
    }

    /// Clé du manifeste correspondante (préfixe des chemins d'erreur).
    fn cle(self) -> Option<&'static str> {
        Some(match self {
            Champ::Format => "format",
            Champ::Id => "id",
            Champ::Nom => "nom",
            Champ::Auteur => "auteur",
            Champ::Version => "version",
            Champ::Licence => "licence",
            Champ::Description => "description",
            Champ::Duree => "duree_ms",
            Champ::Temps => "temps",
            Champ::Centre => "centre",
            Champ::Marge => "marge",
            Champ::CourbeProgression => "courbe_progression",
            Champ::Pistes => "pistes",
            _ => return None,
        })
    }

    /// Champ désigné par un chemin d'erreur du manifeste.
    pub fn depuis_chemin(chemin: &str) -> Champ {
        let tete = chemin.split('.').next().unwrap_or("");
        [
            Champ::Format,
            Champ::Id,
            Champ::Nom,
            Champ::Auteur,
            Champ::Version,
            Champ::Licence,
            Champ::Description,
            Champ::Duree,
            Champ::Temps,
            Champ::Centre,
            Champ::Marge,
            Champ::CourbeProgression,
            Champ::Pistes,
        ]
        .into_iter()
        .find(|c| c.cle() == Some(tete))
        .unwrap_or(Champ::Paquet)
    }
}

/// Problème de validation du document.
#[derive(Debug, Clone, PartialEq)]
pub struct Probleme {
    pub champ: Champ,
    /// Piste en cause (problème de piste).
    pub cible: Option<Cible>,
    /// Index de l'image clé en cause (0..).
    pub image: Option<usize>,
    /// Ligne du shader (1..).
    pub ligne: Option<u32>,
    /// Message complet, prêt à afficher.
    pub message: String,
}

/// Désignation d'une image clé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SelImage {
    pub cible: Cible,
    pub index: usize,
}

/// Résultat d'un déplacement borné (glisser).
#[derive(Debug, Clone, PartialEq)]
pub struct Bornage {
    /// Temps réellement appliqué (ms).
    pub t_ms: f64,
    /// Valeur réellement appliquée.
    pub v: f64,
    /// Explication si la demande a été bornée.
    pub message: Option<String>,
}

/// Nom affiché d'une piste.
pub fn nom_piste(c: Cible) -> String {
    match c {
        Cible::DecalageX => "Décalage X".into(),
        Cible::DecalageY => "Décalage Y".into(),
        Cible::Echelle => "Échelle".into(),
        Cible::EchelleX => "Échelle X".into(),
        Cible::EchelleY => "Échelle Y".into(),
        Cible::Rotation => "Rotation".into(),
        Cible::Opacite => "Opacité".into(),
        Cible::Flou => "Flou".into(),
        Cible::P(k) => format!("p{k}"),
    }
}

/// Unité affichée des valeurs d'une piste.
pub fn unite_piste(c: Cible) -> &'static str {
    match c {
        Cible::DecalageX => "× largeur",
        Cible::DecalageY => "× hauteur",
        Cible::Echelle | Cible::EchelleX | Cible::EchelleY => "×",
        Cible::Rotation => "°",
        Cible::Opacite => "",
        Cible::Flou => "px",
        Cible::P(_) => "",
    }
}

/// Nom affiché d'une interpolation.
pub fn nom_interp(i: Interp) -> &'static str {
    match i {
        Interp::Lineaire => "Linéaire",
        Interp::Palier => "Palier",
        Interp::Entree => "Entrée (démarrage lent)",
        Interp::Sortie => "Sortie (arrivée lente)",
        Interp::EntreeSortie => "Entrée et sortie",
    }
}

/// Clé de fusion de l'historique.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CleFusion {
    Glisser(u64),
    Champ(Champ),
    Shader,
    Centre,
}

/// Contenu versionné du document.
#[derive(Debug, Clone, PartialEq)]
struct Etat {
    modele: ModeleEffet,
    /// Texte du shader actif (`None` : effet de composition).
    shader: Option<Rc<str>>,
    /// Texte conservé quand le shader est désactivé (réactivation).
    shader_inactif: Option<Rc<str>>,
    apercu: Option<Rc<[u8]>>,
    lisezmoi: Option<Rc<[u8]>>,
}

#[derive(Debug, Clone)]
struct Entree {
    etat: Etat,
    revision: u64,
    libelle: String,
}

/// Effet en cours d'édition.
#[derive(Debug, Clone)]
pub struct Document {
    etat: Etat,
    chemin: Option<PathBuf>,
    annuler: VecDeque<Entree>,
    retablir: Vec<Entree>,
    fusion: Option<CleFusion>,
    revision: u64,
    compteur: u64,
    revision_enregistree: Option<u64>,
}

/// Arrondi d'affichage des valeurs créées par l'éditeur (4 décimales ;
/// 2 pour la rotation en degrés).
fn arrondir(c: Cible, v: f64) -> f64 {
    let pas = if c == Cible::Rotation { 100.0 } else { 10_000.0 };
    let r = (v * pas).round() / pas;
    if r.is_finite() {
        r
    } else {
        v
    }
}

/// Facteur unité -> ms et dernier `t` permis (unité du modèle).
fn unite(m: &ModeleEffet) -> (f64, f64) {
    match m.temps {
        UniteTemps::Normalise => (m.duree_ms as f64, 1.0),
        UniteTemps::Ms => (1.0, m.duree_ms as f64),
    }
}

/// Temps en unité du modèle depuis des millisecondes (borné à la fin).
fn vers_unite(m: &ModeleEffet, t_ms: f64) -> f64 {
    let (f, fin) = unite(m);
    if f <= 0.0 {
        return 0.0;
    }
    (t_ms / f).clamp(0.0, fin.max(0.0))
}

fn contexte_image(c: Cible, k: usize) -> String {
    format!("{}, image clé {}", nom_piste(c), k + 1)
}

/// Vérifie une piste selon les règles du format (mêmes tests et mêmes
/// tolérances que `manifeste::analyser`).
fn verifier_piste(m: &ModeleEffet, c: Cible, images: &[ImageEdition], avec_shader: bool) -> Resultat<()> {
    if !c.permise(avec_shader) {
        return Err(Refus::new(match c {
            Cible::Flou => "Le flou est interdit avec un shader.".to_string(),
            Cible::P(k) if k < 8 => "Les paramètres p0 à p7 exigent un shader : activez-le d'abord.".to_string(),
            _ => format!("Piste inconnue ({}).", nom_piste(c)),
        }));
    }
    let n = images.len();
    if n == 0 || n > IMAGES_PAR_PISTE_MAX {
        return Err(Refus::new(format!("{} : de 1 à {IMAGES_PAR_PISTE_MAX} images clés par piste.", nom_piste(c))));
    }
    let (vers_ms, fin) = unite(m);
    let (min, max) = c.bornes();
    let mut precedent: Option<f64> = None;
    for (k, i) in images.iter().enumerate() {
        let ctx = contexte_image(c, k);
        if !i.t.is_finite() || i.t < 0.0 {
            return Err(Refus::new(format!("{ctx} : temps fini et positif attendu.")));
        }
        if i.t > fin {
            return Err(Refus::new(format!("{ctx} : au-delà de la fin de l'effet.")));
        }
        let t_ms = i.t * vers_ms;
        match precedent {
            None => {
                if i.t != 0.0 {
                    return Err(Refus::new(format!("{ctx} : la première image clé doit être à t = 0.")));
                }
                if i.interp.is_some() {
                    return Err(Refus::new(format!("{ctx} : la première image clé n'a pas d'interpolation.")));
                }
            }
            Some(avant) => {
                if t_ms - avant < ECART_MIN_MS - 1e-9 {
                    return Err(Refus::new(format!(
                        "{ctx} : les images clés doivent être espacées d'au moins {} ms.",
                        ECART_MIN_MS
                    )));
                }
            }
        }
        precedent = Some(t_ms);
        if !i.v.is_finite() || i.v < min || i.v > max {
            return Err(Refus::new(format!("{ctx} : valeur entre {min} et {max} attendue.")));
        }
        if k == 0 {
            if let Some(neutre) = c.neutre() {
                if (i.v - neutre as f64).abs() > TOLERANCE_NEUTRE {
                    return Err(Refus::new(format!(
                        "{ctx} : à t = 0 la fenêtre doit être intacte (valeur {neutre} attendue)."
                    )));
                }
            }
        }
    }
    Ok(())
}

/// Vérifie les pistes d'un modèle modifié en bloc (durée, unité) : refus
/// seulement pour une piste VALIDE avant le changement et invalide après
/// (une piste déjà fausse d'un fichier ouvert ne bloque pas le reste).
fn verifier_pistes_touchees(avant: &ModeleEffet, apres: &ModeleEffet, avec_shader: bool) -> Resultat<()> {
    for (c, images) in &apres.pistes {
        let valide_avant = avant.pistes.get(c).map(|i| verifier_piste(avant, *c, i, avec_shader).is_ok()).unwrap_or(false);
        if valide_avant {
            verifier_piste(apres, *c, images, avec_shader)?;
        }
    }
    Ok(())
}

/// Nombre total d'images clés du modèle.
fn total_images(m: &ModeleEffet) -> usize {
    m.pistes.values().map(Vec::len).sum()
}

/// Modèle minimal valide (avec ou sans shader) servant à vérifier un champ
/// isolément.
fn modele_de_reference() -> ModeleEffet {
    ModeleEffet::nouveau("a", "A", "A")
}

/// Erreur de la bibliothèque si elle concerne `champ`.
fn erreur_du_champ(m: &ModeleEffet, avec_shader: bool, champ: Champ) -> Option<rustpiz_rpfx::ErreurManifeste> {
    match m.valider(avec_shader) {
        Err(e) if Champ::depuis_chemin(&e.chemin) == champ => Some(e),
        _ => None,
    }
}

/// Cible et index d'image d'un chemin `pistes.<clé>.images[k]...`.
fn situer_piste(chemin: &str) -> (Option<Cible>, Option<usize>) {
    let mut parties = chemin.split('.');
    parties.next();
    let cible = parties.next().and_then(Cible::depuis_cle);
    let image = parties.next().and_then(|p| p.strip_prefix("images[")).and_then(|p| p.split(']').next()).and_then(|k| k.parse().ok());
    (cible, image)
}

impl Document {
    /// Document neuf sur un effet (non modifié, sans chemin).
    pub fn nouveau(effet: EffetEdition, chemin: Option<PathBuf>) -> Document {
        Document {
            etat: Etat {
                modele: effet.modele,
                shader: effet.shader.map(Rc::from),
                shader_inactif: None,
                apercu: effet.apercu.map(Rc::from),
                lisezmoi: effet.lisezmoi.map(Rc::from),
            },
            chemin,
            annuler: VecDeque::new(),
            retablir: Vec::new(),
            fusion: None,
            revision: 0,
            compteur: 0,
            revision_enregistree: Some(0),
        }
    }

    /// Ouvre les octets d'un fichier `.rpfx` (archive lue par le lecteur du
    /// format ; manifeste ouvert même hors bornes).
    pub fn ouvrir(octets: &[u8], chemin: Option<PathBuf>) -> Result<Document, String> {
        EffetEdition::depuis_rpfx(octets).map(|e| Document::nouveau(e, chemin)).map_err(|e| format!("Impossible d'ouvrir l'effet : {e}"))
    }

    // ---- Lecture -------------------------------------------------------

    pub fn modele(&self) -> &ModeleEffet {
        &self.etat.modele
    }

    /// Texte du shader actif.
    pub fn shader(&self) -> Option<&str> {
        self.etat.shader.as_deref()
    }

    pub fn a_shader(&self) -> bool {
        self.etat.shader.is_some()
    }

    pub fn apercu_png(&self) -> Option<&[u8]> {
        self.etat.apercu.as_deref()
    }

    pub fn lisezmoi(&self) -> Option<&[u8]> {
        self.etat.lisezmoi.as_deref()
    }

    pub fn chemin(&self) -> Option<&Path> {
        self.chemin.as_deref()
    }

    /// Modifié depuis l'ouverture ou le dernier enregistrement.
    pub fn est_modifie(&self) -> bool {
        self.revision_enregistree != Some(self.revision)
    }

    /// Titre de fenêtre : « nom du fichier (ou de l'effet) » + « * » si modifié.
    pub fn titre(&self) -> String {
        let base = match &self.chemin {
            Some(c) => c.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            None => {
                let nom = self.etat.modele.nom.trim();
                if nom.is_empty() {
                    "Sans nom".to_string()
                } else {
                    format!("{nom} (non enregistré)")
                }
            }
        };
        if self.est_modifie() {
            format!("{base} *")
        } else {
            base
        }
    }

    /// Nom de fichier proposé à l'enregistrement (`<id>.rpfx`, ou
    /// `effet.rpfx` si l'identifiant est invalide).
    pub fn nom_fichier_propose(&self) -> String {
        match rustpiz_rpfx::IdPerso::nouveau(&self.etat.modele.id) {
            Ok(id) => id.nom_fichier(),
            Err(_) => "effet.rpfx".to_string(),
        }
    }

    /// Durée de l'effet (ms).
    pub fn duree_ms(&self) -> f64 {
        evaluation::duree_ms(&self.etat.modele)
    }

    /// Pistes présentes, dans l'ordre d'affichage (ordre de [`Cible`]).
    pub fn pistes(&self) -> Vec<Cible> {
        self.etat.modele.pistes.keys().copied().collect()
    }

    /// Images clés d'une piste en millisecondes.
    pub fn images_ms(&self, cible: Cible) -> Vec<ImageMs> {
        evaluation::images_ms(&self.etat.modele, cible)
    }

    /// Image clé désignée, en millisecondes.
    pub fn image(&self, sel: SelImage) -> Option<ImageMs> {
        self.images_ms(sel.cible).get(sel.index).copied()
    }

    /// Évaluateur des pistes (aperçu, courbes).
    pub fn evaluateur(&self) -> Evaluateur {
        Evaluateur::new(&self.etat.modele)
    }

    /// Pistes que l'on peut encore ajouter (permises, absentes, compatibles).
    pub fn pistes_ajoutables(&self) -> Vec<Cible> {
        Cible::TOUTES.into_iter().filter(|c| self.verifier_ajout_piste(*c).is_ok()).collect()
    }

    pub fn peut_annuler(&self) -> bool {
        !self.annuler.is_empty()
    }

    pub fn peut_retablir(&self) -> bool {
        !self.retablir.is_empty()
    }

    /// Libellé de la prochaine opération annulable.
    pub fn libelle_annuler(&self) -> Option<&str> {
        self.annuler.back().map(|e| e.libelle.as_str())
    }

    /// Libellé de la prochaine opération rétablissable.
    pub fn libelle_retablir(&self) -> Option<&str> {
        self.retablir.last().map(|e| e.libelle.as_str())
    }

    /// Nombre d'entrées « annuler » (tests, diagnostic).
    pub fn profondeur_annuler(&self) -> usize {
        self.annuler.len()
    }

    /// Effet tel qu'il serait enregistré.
    pub fn effet_edition(&self) -> EffetEdition {
        let e = &self.etat;
        EffetEdition {
            modele: e.modele.clone(),
            shader: e.shader.as_deref().map(str::to_string),
            apercu: e.apercu.as_deref().map(<[u8]>::to_vec),
            lisezmoi: e.lisezmoi.as_deref().map(<[u8]>::to_vec),
        }
    }

    // ---- Historique ----------------------------------------------------

    /// Applique `f` à une copie de l'état ; si elle réussit et change
    /// quelque chose, l'état précédent rejoint l'historique (sauf fusion).
    fn modifier<R>(&mut self, libelle: &str, fusion: Option<CleFusion>, f: impl FnOnce(&mut Etat) -> Resultat<R>) -> Resultat<R> {
        let mut copie = self.etat.clone();
        let r = f(&mut copie)?;
        if copie == self.etat {
            return Ok(r);
        }
        let fusionner = fusion.is_some() && fusion == self.fusion && !self.annuler.is_empty();
        let ancien = std::mem::replace(&mut self.etat, copie);
        if !fusionner {
            self.annuler.push_back(Entree { etat: ancien, revision: self.revision, libelle: libelle.to_string() });
            while self.annuler.len() > HISTORIQUE_MAX {
                self.annuler.pop_front();
            }
        }
        self.retablir.clear();
        self.compteur += 1;
        self.revision = self.compteur;
        self.fusion = fusion;
        Ok(r)
    }

    /// Termine la fusion en cours (fin d'un glisser, perte du focus d'un
    /// champ) : la prochaine modification crée une nouvelle entrée.
    pub fn sceller(&mut self) {
        self.fusion = None;
    }

    /// Annule la dernière opération (faux s'il n'y en a pas).
    pub fn annuler(&mut self) -> bool {
        let Some(e) = self.annuler.pop_back() else { return false };
        let actuel = std::mem::replace(&mut self.etat, e.etat);
        self.retablir.push(Entree { etat: actuel, revision: self.revision, libelle: e.libelle });
        self.revision = e.revision;
        self.fusion = None;
        true
    }

    /// Rétablit l'opération annulée (faux s'il n'y en a pas).
    pub fn retablir(&mut self) -> bool {
        let Some(e) = self.retablir.pop() else { return false };
        let actuel = std::mem::replace(&mut self.etat, e.etat);
        self.annuler.push_back(Entree { etat: actuel, revision: self.revision, libelle: e.libelle });
        self.revision = e.revision;
        self.fusion = None;
        true
    }

    // ---- Images clés ---------------------------------------------------

    fn images(etat: &mut Etat, c: Cible) -> Resultat<&mut Vec<ImageEdition>> {
        etat.modele.pistes.get_mut(&c).ok_or_else(|| Refus::new(format!("La piste {} n'existe pas.", nom_piste(c))))
    }

    /// Ajoute une image clé à `t_ms` sur la piste, avec la valeur interpolée
    /// de la courbe actuelle à cet instant (interpolation linéaire). Renvoie
    /// son index.
    pub fn ajouter_image(&mut self, cible: Cible, t_ms: f64) -> Resultat<usize> {
        if !t_ms.is_finite() {
            return Err(Refus::new("Temps invalide."));
        }
        let duree = self.duree_ms();
        if t_ms <= 0.0 || t_ms > duree {
            return Err(Refus::new(format!(
                "Une nouvelle image clé doit être entre 0 et {} ms (l'image à 0 ms existe toujours).",
                duree
            )));
        }
        let avec_shader = self.a_shader();
        let valeur = self.evaluateur().valeur(cible, t_ms);
        self.modifier("Ajouter une image clé", None, |e| {
            if total_images(&e.modele) >= IMAGES_MAX {
                return Err(Refus::new(format!("{IMAGES_MAX} images clés au plus pour tout l'effet.")));
            }
            let m_copie = e.modele.clone();
            let (f, _) = unite(&m_copie);
            let images = Self::images(e, cible)?;
            if images.len() >= IMAGES_PAR_PISTE_MAX {
                return Err(Refus::new(format!("{} : {IMAGES_PAR_PISTE_MAX} images clés au plus.", nom_piste(cible))));
            }
            if let Some((k, _)) = images.iter().enumerate().find(|(_, i)| (i.t * f - t_ms).abs() < ECART_MIN_MS) {
                return Err(Refus::new(format!(
                    "Trop proche de l'image clé {} : {} ms d'écart au moins.",
                    k + 1,
                    ECART_MIN_MS
                )));
            }
            let (min, max) = cible.bornes();
            let v = arrondir(cible, valeur.unwrap_or_else(|| evaluation::neutre(cible))).clamp(min, max);
            let index = images.iter().position(|i| i.t * f > t_ms).unwrap_or(images.len());
            images.insert(index, ImageEdition { t: vers_unite(&m_copie, t_ms), v, interp: None });
            verifier_piste(&m_copie, cible, images, avec_shader)?;
            Ok(index)
        })
    }

    /// Intervalle de temps permis (ms) pour l'image `sel` : entre ses
    /// voisines (2 ms d'écart) et la fin ; `(0, 0)` pour la première.
    pub fn intervalle_temps(&self, sel: SelImage) -> Option<(f64, f64)> {
        let images = self.images_ms(sel.cible);
        images.get(sel.index)?;
        if sel.index == 0 {
            return Some((0.0, 0.0));
        }
        let duree = self.duree_ms();
        let min = images[sel.index - 1].t_ms + ECART_MIN_MS;
        let max = images.get(sel.index + 1).map(|i| i.t_ms - ECART_MIN_MS).unwrap_or(duree).min(duree);
        Some((min, max.max(min)))
    }

    /// Ouvre une session de glisser : les déplacements suivants portant ce
    /// numéro forment UNE entrée d'historique (jusqu'à [`Document::sceller`]).
    pub fn debut_glisser(&mut self) -> u64 {
        self.fusion = None;
        self.compteur += 1;
        self.compteur
    }

    /// Déplace une image clé en BORNANT temps et valeur (glisser) : la
    /// première image reste à t = 0 (et neutre pour une piste standard),
    /// les autres restent entre leurs voisines (2 ms) et la fin, la valeur
    /// dans les bornes de la piste. `session` : numéro de
    /// [`Document::debut_glisser`] (fusion), ou `None` (entrée isolée).
    pub fn deplacer_image(&mut self, sel: SelImage, t_ms: f64, v: f64, session: Option<u64>) -> Resultat<Bornage> {
        let Some((tmin, tmax)) = self.intervalle_temps(sel) else {
            return Err(Refus::new("Image clé introuvable."));
        };
        let actuelle = self.image(sel).ok_or_else(|| Refus::new("Image clé introuvable."))?;
        let mut messages = Vec::new();
        let t = if !t_ms.is_finite() {
            actuelle.t_ms
        } else if t_ms < tmin || t_ms > tmax {
            if sel.index == 0 {
                if t_ms != 0.0 {
                    messages.push("La première image clé reste à 0 ms.".to_string());
                }
            } else {
                messages.push(format!(
                    "Temps borné entre {} et {} ms (images voisines à {} ms au moins, fin de l'effet).",
                    tmin.round(),
                    tmax.round(),
                    ECART_MIN_MS
                ));
            }
            t_ms.clamp(tmin, tmax)
        } else {
            t_ms
        };
        let (min, max) = sel.cible.bornes();
        let mut valeur = if v.is_finite() { v } else { actuelle.v };
        if sel.index == 0 {
            if let Some(n) = sel.cible.neutre() {
                if (valeur - n as f64).abs() > 1e-12 {
                    messages.push(format!("À 0 ms la fenêtre doit être intacte : valeur {n} imposée."));
                }
                valeur = n as f64;
            }
        }
        if valeur < min || valeur > max {
            messages.push(format!("Valeur bornée entre {min} et {max}."));
            valeur = valeur.clamp(min, max);
        }
        let avec_shader = self.a_shader();
        self.modifier("Déplacer une image clé", session.map(CleFusion::Glisser), |e| {
            let m = e.modele.clone();
            let images = Self::images(e, sel.cible)?;
            let image = images.get_mut(sel.index).ok_or_else(|| Refus::new("Image clé introuvable."))?;
            image.t = if sel.index == 0 { 0.0 } else { vers_unite(&m, t) };
            image.v = valeur;
            verifier_piste(&m, sel.cible, images, avec_shader)
        })?;
        Ok(Bornage { t_ms: t, v: valeur, message: (!messages.is_empty()).then(|| messages.join(" ")) })
    }

    /// Change le temps d'une image clé (saisie numérique) : REFUSÉ hors de
    /// l'intervalle permis.
    pub fn definir_temps(&mut self, sel: SelImage, t_ms: f64) -> Resultat<()> {
        let (tmin, tmax) = self.intervalle_temps(sel).ok_or_else(|| Refus::new("Image clé introuvable."))?;
        if sel.index == 0 {
            return if t_ms == 0.0 { Ok(()) } else { Err(Refus::new("La première image clé est toujours à 0 ms.")) };
        }
        if !t_ms.is_finite() || t_ms < tmin - 1e-9 || t_ms > tmax + 1e-9 {
            return Err(Refus::new(format!(
                "Temps permis pour cette image clé : de {} à {} ms (2 ms d'écart avec ses voisines, fin de l'effet).",
                crate::texte::nombre_fr(tmin, 3),
                crate::texte::nombre_fr(tmax, 3)
            )));
        }
        let v = self.image(sel).map(|i| i.v).unwrap_or(0.0);
        self.deplacer_image(sel, t_ms.clamp(tmin, tmax), v, None).map(|_| ())
    }

    /// Change la valeur d'une image clé (saisie numérique) : REFUSÉ hors
    /// des bornes de la piste ou si la première image cesserait d'être neutre.
    pub fn definir_valeur(&mut self, sel: SelImage, v: f64) -> Resultat<()> {
        let image = self.image(sel).ok_or_else(|| Refus::new("Image clé introuvable."))?;
        let (min, max) = sel.cible.bornes();
        if !v.is_finite() || v < min || v > max {
            return Err(Refus::new(format!("{} : valeur entre {min} et {max} attendue.", nom_piste(sel.cible))));
        }
        if sel.index == 0 {
            if let Some(n) = sel.cible.neutre() {
                if (v - n as f64).abs() > TOLERANCE_NEUTRE {
                    return Err(Refus::new(format!(
                        "À 0 ms la fenêtre doit être intacte : la valeur de la première image clé est {n}."
                    )));
                }
            }
        }
        self.deplacer_image(sel, image.t_ms, v, None).map(|_| ())
    }

    /// Supprime une image clé (la première, à 0 ms, ne peut pas l'être :
    /// supprimer la piste à la place).
    pub fn supprimer_image(&mut self, sel: SelImage) -> Resultat<()> {
        if sel.index == 0 {
            return Err(Refus::new("L'image clé à 0 ms ne peut pas être supprimée : supprimez la piste si elle est inutile."));
        }
        self.modifier("Supprimer une image clé", None, |e| {
            let images = Self::images(e, sel.cible)?;
            if sel.index >= images.len() {
                return Err(Refus::new("Image clé introuvable."));
            }
            images.remove(sel.index);
            Ok(())
        })
    }

    /// Change l'interpolation du segment qui arrive à l'image clé.
    pub fn definir_interp(&mut self, sel: SelImage, interp: Interp) -> Resultat<()> {
        if sel.index == 0 {
            return Err(Refus::new("La première image clé n'a pas d'interpolation (aucun segment n'y arrive)."));
        }
        self.modifier("Changer l'interpolation", None, |e| {
            let images = Self::images(e, sel.cible)?;
            let image = images.get_mut(sel.index).ok_or_else(|| Refus::new("Image clé introuvable."))?;
            image.interp = if interp == Interp::Lineaire { None } else { Some(interp) };
            Ok(())
        })
    }

    // ---- Pistes --------------------------------------------------------

    fn verifier_ajout_piste(&self, c: Cible) -> Resultat<()> {
        let m = &self.etat.modele;
        if !c.permise(self.a_shader()) {
            return Err(Refus::new(match c {
                Cible::Flou => "Le flou est interdit avec un shader.".to_string(),
                Cible::P(k) if k < 8 => "Les paramètres p0 à p7 exigent un shader : activez-le d'abord.".to_string(),
                _ => "Piste inconnue.".to_string(),
            }));
        }
        if m.pistes.contains_key(&c) {
            return Err(Refus::new(format!("La piste {} existe déjà.", nom_piste(c))));
        }
        let echelles_xy = m.pistes.contains_key(&Cible::EchelleX) || m.pistes.contains_key(&Cible::EchelleY);
        if (c == Cible::Echelle && echelles_xy)
            || (matches!(c, Cible::EchelleX | Cible::EchelleY) && m.pistes.contains_key(&Cible::Echelle))
        {
            return Err(Refus::new("« Échelle » est exclusive avec « Échelle X » et « Échelle Y »."));
        }
        if total_images(m) + 2 > IMAGES_MAX {
            return Err(Refus::new(format!("{IMAGES_MAX} images clés au plus pour tout l'effet.")));
        }
        Ok(())
    }

    /// Ajoute une piste neutre : une image à 0 ms et une à la fin, toutes
    /// deux à la valeur neutre (0 pour p0..p7).
    pub fn ajouter_piste(&mut self, cible: Cible) -> Resultat<()> {
        self.verifier_ajout_piste(cible)?;
        let n = evaluation::neutre(cible);
        self.modifier("Ajouter une piste", None, |e| {
            let (f, fin) = unite(&e.modele);
            let mut images = vec![ImageEdition { t: 0.0, v: n, interp: None }];
            if fin * f >= ECART_MIN_MS {
                images.push(ImageEdition { t: fin, v: n, interp: None });
            }
            e.modele.pistes.insert(cible, images);
            Ok(())
        })
    }

    /// Supprime une piste (sans shader, la dernière ne peut pas l'être).
    pub fn supprimer_piste(&mut self, cible: Cible) -> Resultat<()> {
        let m = &self.etat.modele;
        if !m.pistes.contains_key(&cible) {
            return Err(Refus::new(format!("La piste {} n'existe pas.", nom_piste(cible))));
        }
        if !self.a_shader() && m.pistes.len() == 1 {
            return Err(Refus::new("Sans shader, un effet a besoin d'au moins une piste."));
        }
        self.modifier("Supprimer une piste", None, |e| {
            e.modele.pistes.remove(&cible);
            Ok(())
        })
    }

    // ---- Shader --------------------------------------------------------

    /// Active le shader (texte conservé d'une désactivation précédente,
    /// sinon le gabarit). Refusé tant qu'une piste Flou existe.
    pub fn activer_shader(&mut self) -> Resultat<()> {
        if self.a_shader() {
            return Ok(());
        }
        if self.etat.modele.pistes.contains_key(&Cible::Flou) {
            return Err(Refus::new("Le flou est interdit avec un shader : supprimez d'abord la piste Flou."));
        }
        self.modifier("Activer le shader", None, |e| {
            e.shader = Some(e.shader_inactif.take().unwrap_or_else(|| Rc::from(exemples::GABARIT_SHADER)));
            Ok(())
        })
    }

    /// Désactive le shader (texte conservé pour une réactivation ; `marge`
    /// et `courbe_progression`, réservées aux shaders, sont retirées).
    /// Refusé tant qu'une piste p0..p7 existe ou s'il ne resterait aucune
    /// piste.
    pub fn desactiver_shader(&mut self) -> Resultat<()> {
        if !self.a_shader() {
            return Ok(());
        }
        let m = &self.etat.modele;
        if m.pistes.keys().any(|c| c.est_parametre()) {
            return Err(Refus::new("Supprimez d'abord les pistes p0 à p7 : elles n'existent qu'avec un shader."));
        }
        if m.pistes.is_empty() {
            return Err(Refus::new("Sans shader, un effet a besoin d'au moins une piste : ajoutez-en une d'abord."));
        }
        self.modifier("Désactiver le shader", None, |e| {
            e.shader_inactif = e.shader.take();
            e.modele.marge = None;
            e.modele.courbe_progression = None;
            Ok(())
        })
    }

    /// Remplace le texte du shader (saisie continue fusionnée). Refusé
    /// au-delà de la taille maximale du format ou si le shader est inactif.
    /// Le texte n'est pas vérifié ici : voir [`Document::problemes`].
    pub fn definir_shader(&mut self, texte: &str) -> Resultat<()> {
        if !self.a_shader() {
            return Err(Refus::new("Activez d'abord le shader."));
        }
        if texte.len() as u64 > SHADER_MAX {
            return Err(Refus::new(format!("Le shader dépasse {SHADER_MAX} octets.")));
        }
        self.modifier("Modifier le shader", Some(CleFusion::Shader), |e| {
            e.shader = Some(Rc::from(texte));
            Ok(())
        })
    }

    // ---- Métadonnées ---------------------------------------------------

    /// Message de validation d'un champ du modèle (`None` : valide). Mêmes
    /// règles et textes que la bibliothèque (le champ est vérifié dans un
    /// modèle par ailleurs valide).
    pub fn message_champ(&self, champ: Champ) -> Option<String> {
        let m = &self.etat.modele;
        let mut r = modele_de_reference();
        let avec_shader = matches!(champ, Champ::Marge | Champ::CourbeProgression) || self.a_shader();
        match champ {
            Champ::Format => r.format = m.format,
            Champ::Id => r.id = m.id.clone(),
            Champ::Nom => r.nom = m.nom.clone(),
            Champ::Auteur => r.auteur = m.auteur.clone(),
            Champ::Version => r.version = m.version.clone(),
            Champ::Licence => r.licence = m.licence.clone(),
            Champ::Description => r.description = m.description.clone(),
            Champ::Duree => r.duree_ms = m.duree_ms,
            Champ::Centre => r.centre = m.centre,
            Champ::Marge => r.marge = m.marge,
            Champ::CourbeProgression => r.courbe_progression = m.courbe_progression,
            _ => return None,
        }
        if matches!(champ, Champ::Marge | Champ::CourbeProgression) && !self.a_shader() {
            let present = match champ {
                Champ::Marge => m.marge.is_some(),
                _ => m.courbe_progression.is_some(),
            };
            return present.then(|| "réservée aux effets avec shader".to_string());
        }
        erreur_du_champ(&r, avec_shader, champ).map(|e| e.motif)
    }

    /// Change un champ texte (identifiant, nom, auteur, version, licence,
    /// description). La valeur est conservée TELLE QUELLE (saisie en cours) ;
    /// renvoie le message de validation du champ (`None` : valide). Refusé
    /// pour un champ non textuel ou au-delà de [`SAISIE_MAX`] caractères.
    pub fn definir_texte(&mut self, champ: Champ, texte: &str) -> Resultat<Option<String>> {
        if !Champ::TEXTES.contains(&champ) {
            return Err(Refus::new(format!("{} n'est pas un champ texte.", champ.libelle())));
        }
        if texte.chars().count() > SAISIE_MAX {
            return Err(Refus::new(format!("{} : texte trop long.", champ.libelle())));
        }
        let libelle = format!("Modifier : {}", champ.libelle());
        self.modifier(&libelle, Some(CleFusion::Champ(champ)), |e| {
            let m = &mut e.modele;
            let cible = match champ {
                Champ::Id => &mut m.id,
                Champ::Nom => &mut m.nom,
                Champ::Auteur => &mut m.auteur,
                Champ::Version => &mut m.version,
                Champ::Licence => &mut m.licence,
                _ => &mut m.description,
            };
            *cible = texte.to_string();
            Ok(())
        })?;
        Ok(self.message_champ(champ))
    }

    /// Change la durée (100 à 2000 ms). En temps normalisés, les images
    /// suivent la durée ; en millisecondes, `mise_a_l_echelle` les étire,
    /// sinon une image au-delà de la nouvelle fin refuse le changement.
    /// Refusé si deux images se retrouveraient à moins de 2 ms.
    pub fn definir_duree(&mut self, duree_ms: i64, mise_a_l_echelle: bool) -> Resultat<()> {
        if !(DUREE_MIN_MS..=DUREE_MAX_MS).contains(&duree_ms) {
            return Err(Refus::new(format!("Durée : de {DUREE_MIN_MS} à {DUREE_MAX_MS} ms.")));
        }
        let avec_shader = self.a_shader();
        let avant = self.etat.modele.clone();
        self.modifier("Changer la durée", Some(CleFusion::Champ(Champ::Duree)), |e| {
            let ancienne = e.modele.duree_ms;
            let m = &mut e.modele;
            if m.temps == UniteTemps::Ms {
                let rapport = if ancienne > 0 { duree_ms as f64 / ancienne as f64 } else { 1.0 };
                for (c, images) in m.pistes.iter_mut() {
                    for (k, i) in images.iter_mut().enumerate() {
                        if mise_a_l_echelle {
                            i.t = (i.t * rapport).min(duree_ms as f64);
                        } else if i.t > duree_ms as f64 {
                            return Err(Refus::new(format!(
                                "{} est à {} ms, au-delà de la nouvelle durée : déplacez-la ou étirez les images clés.",
                                contexte_image(*c, k),
                                crate::texte::nombre_fr(i.t, 3)
                            )));
                        }
                    }
                }
            }
            m.duree_ms = duree_ms;
            verifier_pistes_touchees(&avant, m, avec_shader).map_err(|r| Refus::new(format!("Durée impossible : {}", r.message)))
        })
    }

    /// Change l'unité des temps écrits dans `effet.toml` (les instants des
    /// images clés ne changent pas).
    pub fn definir_unite_temps(&mut self, u: UniteTemps) -> Resultat<()> {
        if self.etat.modele.temps == u {
            return Ok(());
        }
        if self.etat.modele.duree_ms <= 0 {
            return Err(Refus::new("Corrigez d'abord la durée."));
        }
        let avec_shader = self.a_shader();
        let avant = self.etat.modele.clone();
        self.modifier("Changer l'unité des temps", None, |e| {
            let m = &mut e.modele;
            let d = m.duree_ms as f64;
            for images in m.pistes.values_mut() {
                for i in images.iter_mut() {
                    i.t = match u {
                        UniteTemps::Ms => (i.t * d).min(d),
                        UniteTemps::Normalise => (i.t / d).min(1.0),
                    };
                }
            }
            m.temps = u;
            verifier_pistes_touchees(&avant, m, avec_shader)
        })
    }

    /// Change le centre des transformations (fractions 0 à 1 ; `None` :
    /// défaut 0,5 ; 0,5).
    pub fn definir_centre(&mut self, centre: Option<[f64; 2]>) -> Resultat<()> {
        if let Some([x, y]) = centre {
            if !(x.is_finite() && y.is_finite() && (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)) {
                return Err(Refus::new("Centre : valeurs entre 0 et 1 attendues."));
            }
        }
        self.modifier("Changer le centre", Some(CleFusion::Centre), |e| {
            e.modele.centre = centre;
            Ok(())
        })
    }

    /// Change la marge (shader seulement, 0 à 0,25 ; `None` : clé omise).
    pub fn definir_marge(&mut self, marge: Option<f64>) -> Resultat<()> {
        if !self.a_shader() && marge.is_some() {
            return Err(Refus::new("La marge est réservée aux effets avec shader."));
        }
        if let Some(m) = marge {
            if !(m.is_finite() && (0.0..=MARGE_MAX).contains(&m)) {
                return Err(Refus::new(format!("Marge : de 0 à {MARGE_MAX}.")));
            }
        }
        self.modifier("Changer la marge", Some(CleFusion::Champ(Champ::Marge)), |e| {
            e.modele.marge = marge;
            Ok(())
        })
    }

    /// Change la courbe de progression du shader (`None` : linéaire, clé omise).
    pub fn definir_courbe_progression(&mut self, c: Option<CourbeProgression>) -> Resultat<()> {
        if !self.a_shader() && c.is_some() {
            return Err(Refus::new("La courbe de progression est réservée aux effets avec shader."));
        }
        self.modifier("Changer la courbe de progression", None, |e| {
            e.modele.courbe_progression = c;
            Ok(())
        })
    }

    /// Remplace l'aperçu PNG (`None` : retiré). Refusé sans signature PNG ou
    /// au-delà de la taille maximale du format (jamais décodé).
    pub fn definir_apercu(&mut self, png: Option<Vec<u8>>) -> Resultat<()> {
        if let Some(p) = &png {
            if !p.starts_with(&SIGNATURE_PNG) {
                return Err(Refus::new("L'aperçu doit être une image PNG."));
            }
            if p.len() as u64 > APERCU_MAX {
                return Err(Refus::new(format!("L'aperçu dépasse {} Kio.", APERCU_MAX / 1024)));
            }
        }
        self.modifier("Changer l'aperçu", None, |e| {
            e.apercu = png.map(Rc::from);
            Ok(())
        })
    }

    /// Remplace le texte de `LISEZMOI.txt` (`None` ou vide : retiré).
    pub fn definir_lisezmoi(&mut self, texte: Option<&str>) -> Resultat<()> {
        let octets = texte.filter(|t| !t.is_empty()).map(|t| t.as_bytes().to_vec());
        if let Some(o) = &octets {
            if o.len() as u64 > LISEZMOI_MAX {
                return Err(Refus::new(format!("Le LISEZMOI dépasse {LISEZMOI_MAX} octets.")));
            }
        }
        self.modifier("Modifier le LISEZMOI", Some(CleFusion::Champ(Champ::Lisezmoi)), |e| {
            e.lisezmoi = octets.map(Rc::from);
            Ok(())
        })
    }

    // ---- Validation et enregistrement ----------------------------------

    /// Tous les problèmes connus du document (liste vide : enregistrable).
    /// Métadonnées : un message par champ ; pistes : le premier problème
    /// signalé par la bibliothèque ; shader : le premier refus du
    /// vérificateur ; puis la validation complète du paquet.
    pub fn problemes(&self) -> Vec<Probleme> {
        let mut liste = Vec::new();
        let simple = |champ: Champ, message: String| Probleme { champ, cible: None, image: None, ligne: None, message };
        for champ in [
            Champ::Format,
            Champ::Id,
            Champ::Nom,
            Champ::Auteur,
            Champ::Version,
            Champ::Licence,
            Champ::Description,
            Champ::Duree,
            Champ::Centre,
            Champ::Marge,
            Champ::CourbeProgression,
        ] {
            if let Some(m) = self.message_champ(champ) {
                liste.push(simple(champ, format!("{} : {m}", champ.libelle())));
            }
        }
        // Pistes : vérifiées dans un modèle de référence (durée ramenée dans
        // ses bornes si elle est elle-même fausse).
        let m = &self.etat.modele;
        let mut r = modele_de_reference();
        r.temps = m.temps;
        r.duree_ms = m.duree_ms.clamp(DUREE_MIN_MS, DUREE_MAX_MS);
        r.pistes = m.pistes.clone();
        if let Some(e) = erreur_du_champ(&r, self.a_shader(), Champ::Pistes) {
            let (cible, image) = situer_piste(&e.chemin);
            let lieu = match (cible, image) {
                (Some(c), Some(k)) => contexte_image(c, k),
                (Some(c), None) => nom_piste(c),
                _ => "Pistes".to_string(),
            };
            liste.push(Probleme { champ: Champ::Pistes, cible, image, ligne: None, message: format!("{lieu} : {}", e.motif) });
        }
        if let Some(s) = &self.etat.shader {
            if let Err(e) = hlsl::verifier(s) {
                liste.push(Probleme { champ: Champ::Shader, cible: None, image: None, ligne: e.ligne, message: e.to_string() });
            }
        }
        if liste.is_empty() {
            if let Err(e) = self.effet_edition().valider() {
                liste.push(simple(Champ::Paquet, e.to_string()));
            }
        }
        liste
    }

    /// Validation complète (mêmes règles que RustPiz à l'import).
    pub fn valider(&self) -> Result<EffetValide, String> {
        self.effet_edition().valider().map_err(|e| e.to_string())
    }

    /// Octets du fichier `.rpfx` à écrire. Refusé tant qu'il reste un
    /// problème (premier problème en message) ; l'écrivain de la
    /// bibliothèque revalide et relit l'archive avant de la renvoyer.
    pub fn octets_rpfx(&self) -> Result<Vec<u8>, String> {
        if let Some(p) = self.problemes().into_iter().next() {
            return Err(format!("Enregistrement impossible : {}", p.message));
        }
        self.effet_edition().ecrire_rpfx().map_err(|e| format!("Enregistrement impossible : {e}"))
    }

    /// À appeler APRÈS l'écriture réussie du fichier : le document n'est
    /// plus « modifié » et prend ce chemin.
    pub fn noter_enregistre(&mut self, chemin: PathBuf) {
        self.chemin = Some(chemin);
        self.revision_enregistree = Some(self.revision);
        self.fusion = None;
    }
}

/// Images de toutes les pistes (ms), pour la vue et les tests.
pub fn toutes_images_ms(doc: &Document) -> BTreeMap<Cible, Vec<ImageMs>> {
    doc.pistes().into_iter().map(|c| (c, doc.images_ms(c))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustpiz_rpfx::exemples::{DISSOLUTION, REBOND, VAGUE};

    fn doc_de(ex: rustpiz_rpfx::exemples::Exemple) -> Document {
        let e = EffetEdition::depuis_rpfx(&ex.ecrire_rpfx().expect("écriture")).expect("ouverture");
        Document::nouveau(e, None)
    }

    fn fondu() -> Document {
        Document::nouveau(
            EffetEdition { modele: ModeleEffet::nouveau("fondu", "Fondu", "Moi"), shader: None, apercu: None, lisezmoi: None },
            None,
        )
    }

    /// Le document, réduit aux pistes, est accepté par la bibliothèque (hors
    /// règle « finit invisible »).
    fn pistes_valides(d: &Document) -> bool {
        let mut r = modele_de_reference();
        r.temps = d.modele().temps;
        r.duree_ms = d.modele().duree_ms;
        r.pistes = d.modele().pistes.clone();
        match r.valider(d.a_shader()) {
            Ok(_) => true,
            Err(e) => e.chemin == "pistes" && e.motif.contains("invisible"),
        }
    }

    #[test]
    fn exemples_ouverts_sans_probleme() {
        for ex in rustpiz_rpfx::exemples::TOUS {
            let d = doc_de(ex);
            assert!(d.problemes().is_empty(), "{}: {:?}", ex.id, d.problemes());
            assert!(!d.est_modifie());
            assert_eq!(d.a_shader(), ex.shader.is_some());
            let octets = d.octets_rpfx().expect("enregistrable");
            assert!(rustpiz_rpfx::analyser(&octets).is_ok());
        }
        assert!(Document::ouvrir(b"pas un zip", None).expect_err("refus").starts_with("Impossible d'ouvrir"));
    }

    #[test]
    fn ajouter_image_interpolee_et_triee() {
        let mut d = doc_de(REBOND);
        // Opacité : 1 jusqu'à 0,45 (189 ms), puis linéaire vers 0 à 420 ms.
        let k = d.ajouter_image(Cible::Opacite, 304.5).expect("ajout");
        assert_eq!(k, 2);
        let i = d.image(SelImage { cible: Cible::Opacite, index: 2 }).expect("image");
        assert!((i.t_ms - 304.5).abs() < 1e-9);
        assert!((i.v - 0.5).abs() < 1e-3, "{}", i.v);
        assert_eq!(i.interp, Interp::Lineaire);
        assert!(pistes_valides(&d));
        assert!(d.est_modifie());
        assert_eq!(d.libelle_annuler(), Some("Ajouter une image clé"));
        // Refus : t = 0, au-delà de la fin, trop proche, piste absente.
        assert!(d.ajouter_image(Cible::Opacite, 0.0).is_err());
        assert!(d.ajouter_image(Cible::Opacite, 421.0).is_err());
        assert!(d.ajouter_image(Cible::Opacite, 305.5).expect_err("proche").message.contains("Trop proche"));
        assert!(d.ajouter_image(Cible::Rotation, 100.0).expect_err("absente").message.contains("n'existe pas"));
        assert!(d.ajouter_image(Cible::Opacite, f64::NAN).is_err());
        // Juste à 2 ms : accepté.
        assert!(d.ajouter_image(Cible::Opacite, 306.5).is_ok());
        assert!(pistes_valides(&d));
    }

    #[test]
    fn limites_du_nombre_d_images() {
        let mut d = fondu();
        // 30 nouvelles images (2 existantes) : 32 au plus par piste.
        for k in 1..=30 {
            d.ajouter_image(Cible::Opacite, k as f64 * 9.0).expect("ajout");
        }
        assert_eq!(d.images_ms(Cible::Opacite).len(), 32);
        let r = d.ajouter_image(Cible::Opacite, 280.0).expect_err("plein");
        assert!(r.message.contains("32"), "{}", r.message);
        assert!(pistes_valides(&d));
        // 160 au total : 5 pistes de 32 = 160 -> plus aucune piste.
        for c in [Cible::Echelle, Cible::Rotation, Cible::DecalageX, Cible::DecalageY] {
            d.ajouter_piste(c).expect("piste");
            for k in 1..=30 {
                d.ajouter_image(c, k as f64 * 9.0).expect("ajout");
            }
        }
        assert_eq!(evaluation::images_ms(d.modele(), Cible::DecalageY).len(), 32);
        assert!(d.ajouter_piste(Cible::Flou).expect_err("160").message.contains("160"));
        assert!(d.pistes_ajoutables().is_empty());
        assert!(pistes_valides(&d));
    }

    #[test]
    fn glisser_borne_et_fusionne() {
        let mut d = doc_de(REBOND);
        let sel = SelImage { cible: Cible::Echelle, index: 1 };
        let avant = d.profondeur_annuler();
        let s = d.debut_glisser();
        let b = d.deplacer_image(sel, 200.0, 1.5, Some(s)).expect("1");
        assert_eq!((b.t_ms, b.v, b.message), (200.0, 1.5, None));
        let b = d.deplacer_image(sel, 9999.0, 9.0, Some(s)).expect("2");
        // Bornes : voisine suivante à 420 ms -> 418 ms ; échelle <= 4.
        assert_eq!(b.t_ms, 418.0);
        assert_eq!(b.v, 4.0);
        let m = b.message.expect("message");
        assert!(m.contains("418") && m.contains("entre 0 et 4"), "{m}");
        let b = d.deplacer_image(sel, -50.0, -1.0, Some(s)).expect("3");
        assert_eq!((b.t_ms, b.v), (2.0, 0.0));
        d.sceller();
        // Une seule entrée pour tout le glisser.
        assert_eq!(d.profondeur_annuler(), avant + 1);
        assert!(pistes_valides(&d));
        assert!(d.annuler());
        let i = d.image(sel).expect("image");
        assert!((i.t_ms - 105.0).abs() < 1e-9 && (i.v - 1.06).abs() < 1e-9);
        assert!(!d.est_modifie());
        // Première image : temps et valeur neutres imposés.
        let b = d.deplacer_image(SelImage { cible: Cible::Echelle, index: 0 }, 50.0, 2.0, None).expect("première");
        assert_eq!((b.t_ms, b.v), (0.0, 1.0));
        assert!(b.message.expect("m").contains("intacte"));
        assert!(!d.est_modifie(), "rien n'a changé");
        assert!(d.deplacer_image(SelImage { cible: Cible::Echelle, index: 9 }, 1.0, 1.0, None).is_err());
        // Valeur non finie : conservée.
        let b = d.deplacer_image(sel, 150.0, f64::NAN, None).expect("nan");
        assert!((b.v - 1.06).abs() < 1e-9);
    }

    #[test]
    fn saisies_numeriques_strictes() {
        let mut d = doc_de(REBOND);
        let sel = SelImage { cible: Cible::Echelle, index: 1 };
        assert!(d.definir_temps(sel, 419.0).is_err());
        assert!(d.definir_temps(sel, 1.0).is_err());
        let r = d.definir_temps(sel, f64::INFINITY).expect_err("inf");
        assert!(r.message.contains("de 2 à 418"), "{}", r.message);
        d.definir_temps(sel, 418.0).expect("bord");
        assert!(d.definir_valeur(sel, 4.01).is_err());
        assert!(d.definir_valeur(sel, -0.1).is_err());
        d.definir_valeur(sel, 0.0).expect("0");
        let premiere = SelImage { cible: Cible::Echelle, index: 0 };
        assert!(d.definir_valeur(premiere, 1.1).is_err());
        d.definir_valeur(premiere, 1.0005).expect("tolérance");
        assert!(d.definir_temps(premiere, 3.0).is_err());
        assert!(d.definir_temps(premiere, 0.0).is_ok());
        assert!(pistes_valides(&d));
        assert!(d.problemes().is_empty(), "{:?}", d.problemes());
    }

    #[test]
    fn suppression_et_interpolation() {
        let mut d = doc_de(REBOND);
        assert!(d.supprimer_image(SelImage { cible: Cible::Echelle, index: 0 }).is_err());
        assert!(d.supprimer_image(SelImage { cible: Cible::Echelle, index: 7 }).is_err());
        d.supprimer_image(SelImage { cible: Cible::Echelle, index: 1 }).expect("suppr");
        assert_eq!(d.images_ms(Cible::Echelle).len(), 2);
        assert!(d.definir_interp(SelImage { cible: Cible::Echelle, index: 0 }, Interp::Palier).is_err());
        d.definir_interp(SelImage { cible: Cible::Echelle, index: 1 }, Interp::Palier).expect("palier");
        assert_eq!(d.images_ms(Cible::Echelle)[1].interp, Interp::Palier);
        d.definir_interp(SelImage { cible: Cible::Echelle, index: 1 }, Interp::Lineaire).expect("linéaire");
        // Linéaire = clé omise.
        assert_eq!(d.modele().pistes[&Cible::Echelle][1].interp, None);
        assert!(d.problemes().is_empty());
        for _ in 0..3 {
            assert!(d.annuler());
        }
        assert!(!d.est_modifie());
        assert!(!d.annuler());
    }

    #[test]
    fn pistes_selon_le_shader() {
        let mut d = doc_de(REBOND);
        assert!(d.ajouter_piste(Cible::P(0)).expect_err("p0").message.contains("shader"));
        assert!(d.ajouter_piste(Cible::EchelleX).expect_err("excl").message.contains("exclusive"));
        assert!(d.ajouter_piste(Cible::Echelle).expect_err("existe").message.contains("existe"));
        assert!(d.ajouter_piste(Cible::P(9)).is_err());
        d.ajouter_piste(Cible::Flou).expect("flou");
        assert_eq!(d.images_ms(Cible::Flou).len(), 2);
        assert_eq!(d.images_ms(Cible::Flou)[1].t_ms, 420.0);
        assert!(d.activer_shader().expect_err("flou").message.contains("Flou"));
        d.supprimer_piste(Cible::Flou).expect("suppr");
        d.activer_shader().expect("shader");
        assert_eq!(d.shader(), Some(exemples::GABARIT_SHADER));
        assert!(d.ajouter_piste(Cible::Flou).is_err());
        d.ajouter_piste(Cible::P(3)).expect("p3");
        assert!(d.problemes().is_empty(), "{:?}", d.problemes());
        d.definir_marge(Some(0.1)).expect("marge");
        d.definir_courbe_progression(Some(CourbeProgression::Sortie)).expect("courbe");
        assert!(d.desactiver_shader().expect_err("p3").message.contains("p0 à p7"));
        d.supprimer_piste(Cible::P(3)).expect("suppr p3");
        d.definir_shader("float4 effet(float2 uv, float2 px) { return lire(uv) * (1.0 - progression); }\n").expect("texte");
        d.desactiver_shader().expect("désactivé");
        assert!(!d.a_shader());
        assert_eq!((d.modele().marge, d.modele().courbe_progression), (None, None));
        assert!(d.definir_marge(Some(0.1)).is_err());
        assert!(d.definir_courbe_progression(Some(CourbeProgression::Entree)).is_err());
        assert!(d.definir_shader("x").is_err());
        // Réactivation : le texte précédent revient.
        d.activer_shader().expect("réactivé");
        assert!(d.shader().expect("texte").contains("1.0 - progression"));
        // Sans shader, la dernière piste ne peut pas être supprimée.
        let mut f = fondu();
        assert!(f.supprimer_piste(Cible::Opacite).expect_err("dernière").message.contains("au moins une piste"));
        assert!(f.supprimer_piste(Cible::Rotation).is_err());
        // Avec shader sans aucune piste : désactivation refusée.
        let mut v = doc_de(DISSOLUTION);
        for c in v.pistes() {
            v.supprimer_piste(c).expect("suppr");
        }
        assert!(v.desactiver_shader().expect_err("vide").message.contains("au moins une piste"));
    }

    #[test]
    fn regle_de_fin_invisible_signalee_non_bloquante() {
        let mut d = doc_de(REBOND);
        // Opacité finale remontée à 1 : l'échelle finit encore à 0 -> valide.
        d.deplacer_image(SelImage { cible: Cible::Opacite, index: 2 }, 420.0, 1.0, None).expect("opacité");
        assert!(d.problemes().is_empty());
        // Échelle finale à 0,5 : plus rien n'est invisible -> problème signalé.
        d.deplacer_image(SelImage { cible: Cible::Echelle, index: 2 }, 420.0, 0.5, None).expect("échelle");
        let p = d.problemes();
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!(p[0].champ, Champ::Pistes);
        assert!(p[0].message.contains("invisible"), "{}", p[0].message);
        assert!(d.octets_rpfx().expect_err("refus").contains("invisible"));
    }

    #[test]
    fn metadonnees_validees_par_champ() {
        let mut d = fondu();
        assert_eq!(d.definir_texte(Champ::Nom, "").expect("stocké"), Some("doit contenir de 1 à 40 caractères".into()));
        assert_eq!(d.modele().nom, "");
        assert_eq!(d.definir_texte(Champ::Nom, "Mon effet").expect("ok"), None);
        assert!(d.definir_texte(Champ::Id, "Mon Effet").expect("stocké").is_some());
        assert!(d.definir_texte(Champ::Id, "con").expect("réservé").expect("m").contains("réservé"));
        assert_eq!(d.definir_texte(Champ::Id, "mon_effet").expect("ok"), None);
        assert!(d.definir_texte(Champ::Version, "1.0").expect("v").is_some());
        assert!(d.definir_texte(Champ::Version, "10000.0.0").expect("v").is_some());
        assert_eq!(d.definir_texte(Champ::Version, "2.10.9999").expect("v"), None);
        assert!(d.definir_texte(Champ::Licence, "CC0-1.0 é").expect("l").is_some());
        assert_eq!(d.definir_texte(Champ::Licence, "MIT").expect("l"), None);
        assert!(d.definir_texte(Champ::Auteur, "Moi\u{200B}").expect("invisible").expect("m").contains("invisible"));
        assert_eq!(d.definir_texte(Champ::Auteur, "Moi").expect("ok"), None);
        let longue = "ligne\n".repeat(9);
        assert!(d.definir_texte(Champ::Description, &longue).expect("d").expect("m").contains("lignes"));
        assert_eq!(d.definir_texte(Champ::Description, "").expect("vide"), None);
        assert!(d.definir_texte(Champ::Duree, "3").is_err());
        assert!(d.definir_texte(Champ::Nom, &"x".repeat(SAISIE_MAX + 1)).is_err());
        assert!(d.problemes().is_empty(), "{:?}", d.problemes());
        // Saisie continue dans un même champ : une seule entrée ; un autre
        // champ en crée une nouvelle.
        let n = d.profondeur_annuler();
        d.sceller();
        d.definir_texte(Champ::Nom, "M").expect("1");
        d.definir_texte(Champ::Nom, "Mo").expect("2");
        d.definir_texte(Champ::Nom, "Moo").expect("3");
        assert_eq!(d.profondeur_annuler(), n + 1);
        d.definir_texte(Champ::Auteur, "Lui").expect("autre");
        assert_eq!(d.profondeur_annuler(), n + 2);
        assert_eq!(d.libelle_annuler(), Some("Modifier : Auteur"));
        // Un nom invalide apparaît dans les problèmes.
        d.definir_texte(Champ::Nom, "  ").expect("blanc");
        let p = d.problemes();
        assert_eq!(p[0].champ, Champ::Nom);
        assert!(p[0].message.starts_with("Nom : "));
    }

    #[test]
    fn duree_et_unite() {
        let mut d = doc_de(REBOND);
        assert!(d.definir_duree(99, false).is_err());
        assert!(d.definir_duree(2001, false).is_err());
        // Normalisé : les images suivent.
        d.definir_duree(1000, false).expect("1000");
        assert!((d.images_ms(Cible::Echelle)[1].t_ms - 250.0).abs() < 1e-9);
        d.definir_unite_temps(UniteTemps::Ms).expect("ms");
        assert!((d.images_ms(Cible::Echelle)[1].t_ms - 250.0).abs() < 1e-9);
        assert_eq!(d.modele().pistes[&Cible::Echelle][1].t, 250.0);
        // En ms, réduire sans étirer : refus (image à 1000 ms).
        let r = d.definir_duree(500, false).expect_err("dépasse");
        assert!(r.message.contains("au-delà"), "{}", r.message);
        d.definir_duree(500, true).expect("étiré");
        assert!((d.images_ms(Cible::Echelle)[1].t_ms - 125.0).abs() < 1e-9);
        assert!(d.problemes().is_empty(), "{:?}", d.problemes());
        d.definir_unite_temps(UniteTemps::Normalise).expect("normalisé");
        assert!((d.modele().pistes[&Cible::Echelle][1].t - 0.25).abs() < 1e-12);
        // Écart de 2 ms violé par une réduction : refus, rien ne change.
        let mut f = fondu();
        f.definir_duree(2000, false).expect("2000");
        f.ajouter_image(Cible::Opacite, 2.0).expect("2 ms");
        let avant = f.modele().clone();
        assert!(f.definir_duree(1000, false).expect_err("écart").message.contains("2 ms"));
        assert_eq!(f.modele(), &avant);
    }

    #[test]
    fn centre_marge_apercu_lisezmoi() {
        let mut d = doc_de(VAGUE);
        assert!(d.definir_centre(Some([1.5, 0.5])).is_err());
        assert!(d.definir_centre(Some([f64::NAN, 0.5])).is_err());
        d.definir_centre(Some([0.0, 1.0])).expect("centre");
        d.definir_centre(None).expect("défaut");
        assert!(d.definir_marge(Some(0.3)).is_err());
        d.definir_marge(Some(0.25)).expect("marge");
        assert!(d.definir_apercu(Some(vec![1, 2, 3])).is_err());
        let mut png = SIGNATURE_PNG.to_vec();
        png.extend_from_slice(&[0; 8]);
        d.definir_apercu(Some(png.clone())).expect("png");
        assert_eq!(d.apercu_png(), Some(png.as_slice()));
        let mut gros = SIGNATURE_PNG.to_vec();
        gros.resize(APERCU_MAX as usize + 1, 0);
        assert!(d.definir_apercu(Some(gros)).is_err());
        d.definir_lisezmoi(Some("Bonjour")).expect("lisezmoi");
        assert_eq!(d.lisezmoi(), Some(&b"Bonjour"[..]));
        assert!(d.definir_lisezmoi(Some(&"x".repeat(LISEZMOI_MAX as usize + 1))).is_err());
        let octets = d.octets_rpfx().expect("enregistrable");
        let relu = Document::ouvrir(&octets, None).expect("relu");
        assert_eq!(relu.apercu_png(), Some(png.as_slice()));
        assert_eq!(relu.modele().marge, Some(0.25));
        d.definir_lisezmoi(Some("")).expect("retiré");
        assert_eq!(d.lisezmoi(), None);
    }

    #[test]
    fn historique_borne_et_retablir() {
        let mut d = fondu();
        let sel = SelImage { cible: Cible::Opacite, index: 1 };
        for k in 0..(HISTORIQUE_MAX + 50) {
            d.definir_valeur(sel, (k % 100) as f64 / 100.0 + 0.001).expect("valeur");
        }
        assert_eq!(d.profondeur_annuler(), HISTORIQUE_MAX);
        let mut n = 0;
        while d.annuler() {
            n += 1;
        }
        assert_eq!(n, HISTORIQUE_MAX);
        // Les plus anciennes ont été oubliées : on ne revient pas à l'état initial.
        assert!(d.est_modifie());
        assert!(d.peut_retablir());
        let mut r = 0;
        while d.retablir() {
            r += 1;
        }
        assert_eq!(r, HISTORIQUE_MAX);
        // Une nouvelle opération efface « rétablir ».
        d.annuler();
        assert!(d.peut_retablir());
        d.definir_valeur(sel, 0.123).expect("nouvelle");
        assert!(!d.peut_retablir());
        assert_eq!(d.libelle_retablir(), None);
    }

    #[test]
    fn etat_modifie_et_enregistrement() {
        let mut d = fondu();
        assert!(!d.est_modifie());
        assert_eq!(d.titre(), "Fondu (non enregistré)");
        d.ajouter_image(Cible::Opacite, 100.0).expect("ajout");
        assert!(d.est_modifie());
        assert!(d.titre().ends_with('*'));
        let octets = d.octets_rpfx().expect("octets");
        d.noter_enregistre(PathBuf::from("/tmp/fondu.rpfx"));
        assert!(!d.est_modifie());
        assert_eq!(d.titre(), "fondu.rpfx");
        assert_eq!(d.nom_fichier_propose(), "fondu.rpfx");
        // Annuler après l'enregistrement : modifié ; rétablir : de nouveau propre.
        d.annuler();
        assert!(d.est_modifie());
        d.retablir();
        assert!(!d.est_modifie());
        // Le fichier relu est identique au document.
        let relu = Document::ouvrir(&octets, None).expect("relu");
        assert_eq!(relu.modele(), d.modele());
        // Identifiant invalide : nom proposé générique, enregistrement refusé.
        d.definir_texte(Champ::Id, "X").expect("id");
        assert_eq!(d.nom_fichier_propose(), "effet.rpfx");
        assert!(d.octets_rpfx().expect_err("id").contains("Identifiant"));
        // Opération sans effet : pas d'entrée, pas de modification.
        let mut f = fondu();
        f.definir_centre(None).expect("rien");
        assert!(!f.est_modifie());
        assert!(!f.peut_annuler());
    }

    #[test]
    fn shader_invalide_signale_avec_ligne() {
        let mut d = doc_de(VAGUE);
        d.definir_shader("float4 effet(float2 uv, float2 px)\n{\n#define X 1\n return lire(uv);\n}\n").expect("texte");
        let p = d.problemes();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].champ, Champ::Shader);
        assert_eq!(p[0].ligne, Some(3));
        assert!(d.octets_rpfx().is_err());
        assert!(d.definir_shader(&"x".repeat(SHADER_MAX as usize + 1)).is_err());
    }

    #[test]
    fn document_ouvert_invalide_reste_editable() {
        // Durée hors bornes et piste fausse : ouvert quand même.
        let texte = REBOND.effet_toml.replace("duree_ms = 420", "duree_ms = 50").replace("{ t = 0.45, v = 1 }", "{ t = 0.45, v = 7 }");
        let e = EffetEdition { modele: ModeleEffet::depuis_toml(&texte).expect("ouvert"), shader: None, apercu: None, lisezmoi: None };
        let mut d = Document::nouveau(e, None);
        let p = d.problemes();
        assert!(p.iter().any(|p| p.champ == Champ::Duree), "{p:?}");
        let piste = p.iter().find(|p| p.champ == Champ::Pistes).expect("piste");
        assert_eq!(piste.cible, Some(Cible::Opacite));
        assert_eq!(piste.image, Some(1));
        assert!(piste.message.starts_with("Opacité, image clé 2"), "{}", piste.message);
        // L'échelle (correcte) reste modifiable ; l'opacité aussi après correction.
        d.definir_duree(420, false).expect("durée");
        assert!(d.definir_valeur(SelImage { cible: Cible::Echelle, index: 1 }, 1.1).is_ok());
        assert!(d.ajouter_image(Cible::Opacite, 100.0).is_err(), "la piste fausse refuse un ajout");
        d.deplacer_image(SelImage { cible: Cible::Opacite, index: 1 }, 189.0, 1.0, None).expect("corrigée");
        assert!(d.problemes().is_empty(), "{:?}", d.problemes());
    }

    /// Générateur pseudo-aléatoire reproductible (xorshift).
    struct Alea(u64);
    impl Alea {
        fn suivant(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn reel(&mut self, a: f64, b: f64) -> f64 {
            a + (b - a) * (self.suivant() % 10_000) as f64 / 10_000.0
        }
        fn index(&mut self, n: usize) -> usize {
            if n == 0 {
                0
            } else {
                (self.suivant() % n as u64) as usize
            }
        }
    }

    #[test]
    fn operations_aleatoires_jamais_de_piste_invalide() {
        // Des milliers d'opérations au hasard (valides ou non) : les pistes
        // restent toujours acceptées par la bibliothèque, et annuler tout
        // ramène exactement à l'état initial.
        for (graine, ex) in [(1u64, REBOND), (7, VAGUE), (99, DISSOLUTION)] {
            let mut a = Alea(0x9E37_79B9_7F4A_7C15 ^ graine);
            let mut d = doc_de(ex);
            let initial = d.modele().clone();
            for _ in 0..1500 {
                let pistes = d.pistes();
                let c = if pistes.is_empty() { Cible::Opacite } else { pistes[a.index(pistes.len())] };
                let n = d.images_ms(c).len();
                let sel = SelImage { cible: c, index: a.index(n + 1) };
                let (min, max) = c.bornes();
                let _ = match a.suivant() % 12 {
                    0 => d.ajouter_image(c, a.reel(-10.0, d.duree_ms() + 10.0)).map(|_| ()),
                    1 => d.deplacer_image(sel, a.reel(-50.0, 2100.0), a.reel(min - 1.0, max + 1.0), None).map(|_| ()),
                    2 => d.supprimer_image(sel),
                    3 => d.definir_interp(sel, Interp::TOUTES[a.index(5)]),
                    4 => d.ajouter_piste(Cible::TOUTES[a.index(16)]),
                    5 => d.supprimer_piste(Cible::TOUTES[a.index(16)]),
                    6 => d.definir_duree(a.reel(50.0, 2100.0) as i64, a.suivant().is_multiple_of(2)),
                    7 => d.definir_unite_temps(if a.suivant().is_multiple_of(2) { UniteTemps::Ms } else { UniteTemps::Normalise }),
                    8 => d.definir_valeur(sel, a.reel(min - 1.0, max + 1.0)),
                    9 => d.definir_temps(sel, a.reel(0.0, 2000.0)),
                    10 => {
                        if a.suivant().is_multiple_of(2) {
                            d.activer_shader()
                        } else {
                            d.desactiver_shader()
                        }
                    }
                    _ => {
                        if a.suivant().is_multiple_of(3) {
                            d.annuler();
                        } else {
                            d.retablir();
                        }
                        Ok(())
                    }
                };
                assert!(pistes_valides(&d), "pistes invalides : {:?}", d.modele().pistes);
                // Problème éventuel = seulement la règle de fin invisible.
                for p in d.problemes() {
                    assert!(p.message.contains("invisible") || p.champ == Champ::Shader, "{p:?}");
                }
            }
            while d.annuler() {}
            if d.profondeur_annuler() == 0 && !d.est_modifie() {
                assert_eq!(d.modele(), &initial);
            }
        }
    }

    #[test]
    fn noms_et_champs() {
        for c in Cible::TOUTES {
            assert!(!nom_piste(c).is_empty());
            let _ = unite_piste(c);
        }
        for i in Interp::TOUTES {
            assert!(!nom_interp(i).is_empty());
        }
        assert_eq!(Champ::depuis_chemin("pistes.echelle.images[2].t"), Champ::Pistes);
        assert_eq!(Champ::depuis_chemin("duree_ms"), Champ::Duree);
        assert_eq!(Champ::depuis_chemin(""), Champ::Paquet);
        assert_eq!(situer_piste("pistes.p3.images[12].v"), (Some(Cible::P(3)), Some(12)));
        assert_eq!(situer_piste("pistes.echelle"), (Some(Cible::Echelle), None));
        assert_eq!(situer_piste("pistes"), (None, None));
        let d = doc_de(REBOND);
        assert_eq!(toutes_images_ms(&d).len(), 2);
    }
}
