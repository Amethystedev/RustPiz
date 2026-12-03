//! Lecture d'un paquet d'effet `.rpfx` (module pur, sans Win32).
//!
//! Un `.rpfx` est une archive ZIP standard dont on n'accepte qu'un
//! SOUS-ENSEMBLE strict, lu par ce lecteur maison (la décompression Deflate
//! est confiée à `miniz_oxide`). Le fichier vient d'un tiers : il est traité
//! comme hostile. Règles suivies partout :
//! - chaque taille est bornée AVANT toute allocation ;
//! - lectures par `get()` uniquement (aucune indexation brute), additions
//!   vérifiées (`checked_add`) ;
//! - aucune panique, aucun `unwrap` hors des tests.
//!
//! Sous-ensemble accepté : un seul disque, pas de ZIP64, pas de chiffrement,
//! méthodes 0 (stockée) et 8 (Deflate), 8 entrées au plus prises dans une
//! liste blanche de noms à plat (aucun dossier), sans lien symbolique, sans
//! chevauchement des données, CRC-32 vérifié.

use std::fmt;

/// Taille maximale d'un paquet (octets).
pub const TAILLE_MAX_PAQUET: usize = 1_048_576;
/// Nombre maximal d'entrées dans l'archive.
pub const ENTREES_MAX: usize = 8;
/// Somme maximale des tailles décompressées (octets).
pub const TOTAL_DECOMPRESSE_MAX: u64 = 655_360;
/// Rapport décompressé / compressé maximal (au-delà de 4 096 octets).
pub const RATIO_MAX: u64 = 200;
/// Taille en dessous de laquelle le rapport n'est pas contrôlé.
pub const SEUIL_RATIO: u64 = 4096;
/// Entrées autorisées et leur taille décompressée maximale (octets).
pub const ENTREES_AUTORISEES: [(&str, u64); 4] = [
    (NOM_EFFET_TOML, EFFET_TOML_MAX),
    (NOM_SHADER, SHADER_MAX),
    (NOM_APERCU, APERCU_MAX),
    (NOM_LISEZMOI, LISEZMOI_MAX),
];
/// Noms des entrées (à plat, sensibles à la casse), dans l'ordre d'écriture.
pub const NOM_EFFET_TOML: &str = "effet.toml";
pub const NOM_SHADER: &str = "shader.hlsl";
pub const NOM_APERCU: &str = "apercu.png";
pub const NOM_LISEZMOI: &str = "LISEZMOI.txt";
/// Taille maximale (octets, décompressée) de chaque entrée.
pub const EFFET_TOML_MAX: u64 = 65_536;
pub const SHADER_MAX: u64 = 32_768;
pub const APERCU_MAX: u64 = 524_288;
pub const LISEZMOI_MAX: u64 = 16_384;
/// Longueur maximale d'un nom d'entrée.
pub const NOM_ENTREE_MAX: usize = 64;
const NOM_MAX: usize = NOM_ENTREE_MAX;
/// Longueur maximale du champ « extra » et du commentaire d'une entrée.
const ANNEXE_MAX: usize = 1024;

pub(crate) const SIG_EOCD: u32 = 0x0605_4b50;
pub(crate) const SIG_CENTRAL: u32 = 0x0201_4b50;
pub(crate) const SIG_LOCAL: u32 = 0x0403_4b50;
const TAILLE_EOCD: usize = 22;
const TAILLE_CENTRAL: usize = 46;
const TAILLE_LOCAL: usize = 30;
const COMMENTAIRE_ZIP_MAX: usize = 65_535;
/// Signature PNG (8 premiers octets obligatoires de `apercu.png`).
pub const SIGNATURE_PNG: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];

/// Contenu utile d'un paquet lu et vérifié (sortie de [`lire`], entrée de
/// l'écrivain [`ecrire`](crate::ecrire)).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Paquet {
    /// Texte de `effet.toml` (UTF-8, marque d'ordre des octets retirée).
    pub effet_toml: String,
    /// Texte de `shader.hlsl` s'il est présent (UTF-8, BOM retiré).
    pub shader: Option<String>,
    /// Octets de `apercu.png` (signature PNG vérifiée, jamais décodé).
    pub apercu: Option<Vec<u8>>,
    /// Octets de `LISEZMOI.txt` (texte libre, CRC vérifié, jamais
    /// interprété ; conservé depuis la v0.9.1 pour qu'un éditeur puisse
    /// réécrire le paquet sans le perdre).
    pub lisezmoi: Option<Vec<u8>>,
}

/// Contrôle, AVANT écriture, les bornes que [`lire`] imposera au contenu :
/// taille de chaque entrée, somme des tailles, signature de l'aperçu. Les
/// textes sont mesurés tels qu'ils seront écrits (BOM initial retiré).
pub fn verifier_contenu(contenu: &Paquet) -> Result<(), ErreurPaquet> {
    let mut total: u64 = 0;
    for (nom, octets) in entrees_a_ecrire(contenu) {
        let taille = octets.len() as u64;
        let max = taille_max_entree(nom).unwrap_or(0);
        if taille > max {
            return Err(ErreurPaquet::TailleEntree {
                nom: nom.to_string(),
                taille,
                max,
            });
        }
        total = total.saturating_add(taille);
    }
    if total > TOTAL_DECOMPRESSE_MAX {
        return Err(ErreurPaquet::TotalDecompresse);
    }
    if let Some(png) = &contenu.apercu {
        if !png.starts_with(&SIGNATURE_PNG) {
            return Err(ErreurPaquet::ApercuInvalide);
        }
    }
    Ok(())
}

/// Entrées présentes d'un contenu, dans l'ordre d'écriture, avec les
/// octets écrits (textes sans BOM initial).
pub(crate) fn entrees_a_ecrire(contenu: &Paquet) -> Vec<(&'static str, &[u8])> {
    let sans_bom = |t: &str| -> usize {
        if t.starts_with('\u{feff}') {
            '\u{feff}'.len_utf8()
        } else {
            0
        }
    };
    let mut v: Vec<(&'static str, &[u8])> = Vec::with_capacity(4);
    let t = contenu.effet_toml.as_str();
    v.push((
        NOM_EFFET_TOML,
        t.as_bytes().get(sans_bom(t)..).unwrap_or(&[]),
    ));
    if let Some(t) = contenu.shader.as_deref() {
        v.push((NOM_SHADER, t.as_bytes().get(sans_bom(t)..).unwrap_or(&[])));
    }
    if let Some(a) = contenu.apercu.as_deref() {
        v.push((NOM_APERCU, a));
    }
    if let Some(l) = contenu.lisezmoi.as_deref() {
        v.push((NOM_LISEZMOI, l));
    }
    v
}

/// Motif de refus d'un paquet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurPaquet {
    TropGros {
        taille: usize,
        max: usize,
    },
    PasUnZip,
    Zip64,
    MultiDisque,
    TropDEntrees(usize),
    NomInvalide(String),
    EntreeInattendue(String),
    Dossier(String),
    Doublon(String),
    LienSymbolique(String),
    Chiffre(String),
    Methode {
        nom: String,
        methode: u16,
    },
    TailleEntree {
        nom: String,
        taille: u64,
        max: u64,
    },
    /// Champ « extra » ou commentaire d'entrée démesuré (écart au plan :
    /// variante ajoutée, aucune autre ne convenait).
    Annexe(String),
    Ratio(String),
    Chevauchement,
    EnTeteLocal(String),
    Tronque(String),
    Decompression(String),
    Crc(String),
    TotalDecompresse,
    ApercuInvalide,
    SansManifeste,
    Utf8(String),
}

impl fmt::Display for ErreurPaquet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErreurPaquet::TropGros { taille, max } => {
                write!(f, "fichier trop gros ({taille} octets, {max} au plus)")
            }
            ErreurPaquet::PasUnZip => write!(f, "ce n'est pas une archive ZIP lisible"),
            ErreurPaquet::Zip64 => write!(f, "archive ZIP64 non prise en charge"),
            ErreurPaquet::MultiDisque => {
                write!(f, "archive en plusieurs parties non prise en charge")
            }
            ErreurPaquet::TropDEntrees(n) => write!(
                f,
                "trop de fichiers dans l'archive ({n}, {ENTREES_MAX} au plus)"
            ),
            ErreurPaquet::NomInvalide(n) => write!(f, "nom de fichier invalide : « {n} »"),
            ErreurPaquet::EntreeInattendue(n) => write!(
                f,
                "fichier inattendu « {n} » (seuls effet.toml, shader.hlsl, apercu.png et \
                 LISEZMOI.txt sont permis)"
            ),
            ErreurPaquet::Dossier(n) => write!(
                f,
                "l'archive contient un dossier (« {n} ») : compressez les fichiers eux-mêmes \
                 (effet.toml, shader.hlsl…) et non le dossier qui les contient"
            ),
            ErreurPaquet::Doublon(n) => write!(f, "fichier « {n} » présent deux fois"),
            ErreurPaquet::LienSymbolique(n) => {
                write!(f, "« {n} » est un lien symbolique (refusé)")
            }
            ErreurPaquet::Chiffre(n) => write!(f, "« {n} » est chiffré (refusé)"),
            ErreurPaquet::Methode { nom, methode } => write!(
                f,
                "« {nom} » utilise une méthode de compression non prise en charge ({methode} ; \
                 seules « stockée » et « Deflate » sont permises)"
            ),
            ErreurPaquet::TailleEntree { nom, taille, max } => write!(
                f,
                "« {nom} » est trop gros ({taille} octets, {max} au plus)"
            ),
            ErreurPaquet::Annexe(n) => write!(
                f,
                "« {n} » a un champ supplémentaire ou un commentaire trop long"
            ),
            ErreurPaquet::Ratio(n) => write!(
                f,
                "« {n} » est anormalement compressé (rapport supérieur à {RATIO_MAX})"
            ),
            ErreurPaquet::Chevauchement => {
                write!(
                    f,
                    "les données de deux fichiers de l'archive se chevauchent"
                )
            }
            ErreurPaquet::EnTeteLocal(n) => write!(
                f,
                "en-tête local de « {n} » absent ou incohérent avec le répertoire central"
            ),
            ErreurPaquet::Tronque(n) => write!(f, "archive tronquée ou corrompue ({n})"),
            ErreurPaquet::Decompression(n) => {
                write!(
                    f,
                    "décompression de « {n} » impossible ou taille incorrecte"
                )
            }
            ErreurPaquet::Crc(n) => write!(f, "« {n} » est corrompu (CRC-32 incorrect)"),
            ErreurPaquet::TotalDecompresse => write!(
                f,
                "contenu décompressé trop volumineux ({TOTAL_DECOMPRESSE_MAX} octets au plus)"
            ),
            ErreurPaquet::ApercuInvalide => write!(f, "apercu.png n'est pas une image PNG"),
            ErreurPaquet::SansManifeste => {
                write!(f, "effet.toml absent de l'archive (fichier obligatoire)")
            }
            ErreurPaquet::Utf8(n) => write!(f, "« {n} » n'est pas un texte UTF-8 valide"),
        }
    }
}

impl std::error::Error for ErreurPaquet {}

// ---------------------------------------------------------------------------
// CRC-32 (polynôme réfléchi 0xEDB88320, celui du format ZIP).
// ---------------------------------------------------------------------------

const fn table_crc32() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}

static TABLE_CRC32: [u32; 256] = table_crc32();

/// CRC-32 (ZIP, IEEE 802.3) de `octets` (aussi utilisé par l'écrivain).
pub fn crc32(octets: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &o in octets {
        let i = ((c ^ o as u32) & 0xFF) as usize;
        // `i` < 256 par construction : `get` évite tout de même l'indexation brute.
        c = TABLE_CRC32.get(i).copied().unwrap_or(0) ^ (c >> 8);
    }
    !c
}

// ---------------------------------------------------------------------------
// Lectures bornées.
// ---------------------------------------------------------------------------

fn u16_a(o: &[u8], pos: usize) -> Option<u16> {
    let fin = pos.checked_add(2)?;
    let b = o.get(pos..fin)?;
    Some(u16::from_le_bytes([*b.first()?, *b.get(1)?]))
}

fn u32_a(o: &[u8], pos: usize) -> Option<u32> {
    let fin = pos.checked_add(4)?;
    let b = o.get(pos..fin)?;
    Some(u32::from_le_bytes([
        *b.first()?,
        *b.get(1)?,
        *b.get(2)?,
        *b.get(3)?,
    ]))
}

fn tranche(o: &[u8], pos: usize, longueur: usize) -> Option<&[u8]> {
    o.get(pos..pos.checked_add(longueur)?)
}

/// Nom affichable d'une entrée refusée (octets non imprimables remplacés).
fn nom_affichable(octets: &[u8]) -> String {
    octets
        .iter()
        .take(NOM_MAX)
        .map(|&o| {
            if (0x20..=0x7E).contains(&o) {
                o as char
            } else {
                '?'
            }
        })
        .collect()
}

/// Taille maximale d'une entrée autorisée.
fn taille_max_entree(nom: &str) -> Option<u64> {
    ENTREES_AUTORISEES
        .iter()
        .find(|(n, _)| *n == nom)
        .map(|(_, max)| *max)
}

/// Classe le nom d'une entrée : `Ok(nom)` s'il est dans la liste blanche.
fn verifier_nom(octets: &[u8]) -> Result<String, ErreurPaquet> {
    let affichable = nom_affichable(octets);
    if octets.is_empty()
        || octets.len() > NOM_MAX
        || !octets.iter().all(|o| (0x20..=0x7E).contains(o))
    {
        return Err(ErreurPaquet::NomInvalide(affichable));
    }
    // Uniquement de l'ASCII imprimable à partir d'ici.
    let nom = affichable;
    if nom.contains("..") || nom.contains('\\') || nom.contains(':') || nom.starts_with('/') {
        return Err(ErreurPaquet::NomInvalide(nom));
    }
    if nom.contains('/') {
        return Err(ErreurPaquet::Dossier(nom));
    }
    if taille_max_entree(&nom).is_none() {
        return Err(ErreurPaquet::EntreeInattendue(nom));
    }
    Ok(nom)
}

/// Le champ « extra » contient-il un bloc ZIP64 (id 0x0001) ?
fn extra_zip64(extra: &[u8]) -> bool {
    let mut pos = 0usize;
    loop {
        let (Some(id), Some(taille)) = (u16_a(extra, pos), u16_a(extra, pos.saturating_add(2)))
        else {
            return false;
        };
        if id == 0x0001 {
            return true;
        }
        match pos
            .checked_add(4)
            .and_then(|p| p.checked_add(taille as usize))
        {
            Some(p) if p <= extra.len() => pos = p,
            // Bloc mal formé : le reste est ignoré (seul le ZIP64 importe ici).
            _ => return false,
        }
    }
}

/// Entrée relevée dans le répertoire central.
struct EntreeCentrale {
    nom: String,
    methode: u16,
    crc: u32,
    taille_compressee: u64,
    taille: u64,
    offset_local: usize,
}

/// Lit et vérifie un paquet `.rpfx` (voir l'en-tête du module).
pub fn lire(octets: &[u8]) -> Result<Paquet, ErreurPaquet> {
    // (1) Taille du fichier.
    if octets.len() > TAILLE_MAX_PAQUET {
        return Err(ErreurPaquet::TropGros {
            taille: octets.len(),
            max: TAILLE_MAX_PAQUET,
        });
    }
    // (2) Fin du répertoire central : dans les 22 + 65 535 derniers octets,
    // commentaire d'archive se terminant exactement à la fin du fichier.
    let dernier = octets
        .len()
        .checked_sub(TAILLE_EOCD)
        .ok_or(ErreurPaquet::PasUnZip)?;
    let premier = dernier.saturating_sub(COMMENTAIRE_ZIP_MAX);
    let mut eocd = None;
    for pos in (premier..=dernier).rev() {
        if u32_a(octets, pos) == Some(SIG_EOCD) {
            let commentaire = u16_a(octets, pos + 20).ok_or(ErreurPaquet::PasUnZip)? as usize;
            if pos
                .checked_add(TAILLE_EOCD)
                .and_then(|p| p.checked_add(commentaire))
                == Some(octets.len())
            {
                eocd = Some(pos);
                break;
            }
        }
    }
    let eocd = eocd.ok_or(ErreurPaquet::PasUnZip)?;
    let lire16 = |p: usize| u16_a(octets, p).ok_or(ErreurPaquet::PasUnZip);
    let lire32 = |p: usize| u32_a(octets, p).ok_or(ErreurPaquet::PasUnZip);

    // (3) Disque unique, nombre d'entrées, pas de ZIP64.
    let disque = lire16(eocd + 4)?;
    let disque_cd = lire16(eocd + 6)?;
    let entrees_disque = lire16(eocd + 8)?;
    let entrees_total = lire16(eocd + 10)?;
    let taille_cd = lire32(eocd + 12)?;
    let offset_cd = lire32(eocd + 16)?;
    if entrees_disque == 0xFFFF
        || entrees_total == 0xFFFF
        || taille_cd == 0xFFFF_FFFF
        || offset_cd == 0xFFFF_FFFF
        || disque == 0xFFFF
        || disque_cd == 0xFFFF
    {
        return Err(ErreurPaquet::Zip64);
    }
    if disque != 0 || disque_cd != 0 || entrees_disque != entrees_total {
        return Err(ErreurPaquet::MultiDisque);
    }
    let nombre = entrees_total as usize;
    if nombre > ENTREES_MAX {
        return Err(ErreurPaquet::TropDEntrees(nombre));
    }

    // (4) Le répertoire central précède la fin de répertoire.
    let offset_cd = offset_cd as usize;
    let fin_cd = offset_cd
        .checked_add(taille_cd as usize)
        .filter(|f| *f <= eocd)
        .ok_or_else(|| ErreurPaquet::Tronque("répertoire central".to_string()))?;

    // (5) Répertoire central.
    let mut entrees: Vec<EntreeCentrale> = Vec::with_capacity(nombre);
    let mut total_declare: u64 = 0;
    let mut pos = offset_cd;
    for _ in 0..nombre {
        let fin_fixe = pos
            .checked_add(TAILLE_CENTRAL)
            .filter(|f| *f <= fin_cd)
            .ok_or_else(|| ErreurPaquet::Tronque("répertoire central".to_string()))?;
        if u32_a(octets, pos) != Some(SIG_CENTRAL) {
            return Err(ErreurPaquet::PasUnZip);
        }
        let version_auteur = lire16(pos + 4)?;
        let drapeaux = lire16(pos + 8)?;
        let methode = lire16(pos + 10)?;
        let crc = lire32(pos + 16)?;
        let taille_compressee = lire32(pos + 20)?;
        let taille = lire32(pos + 24)?;
        let l_nom = lire16(pos + 28)? as usize;
        let l_extra = lire16(pos + 30)? as usize;
        let l_comm = lire16(pos + 32)? as usize;
        let disque_debut = lire16(pos + 34)?;
        let attributs_externes = lire32(pos + 38)?;
        let offset_local = lire32(pos + 42)?;

        let fin_entree = fin_fixe
            .checked_add(l_nom)
            .and_then(|p| p.checked_add(l_extra))
            .and_then(|p| p.checked_add(l_comm))
            .filter(|f| *f <= fin_cd)
            .ok_or_else(|| ErreurPaquet::Tronque("répertoire central".to_string()))?;
        let nom_octets = tranche(octets, fin_fixe, l_nom)
            .ok_or_else(|| ErreurPaquet::Tronque("répertoire central".to_string()))?;
        let nom = verifier_nom(nom_octets)?;
        if entrees.iter().any(|e| e.nom == nom) {
            return Err(ErreurPaquet::Doublon(nom));
        }
        if drapeaux & (1 | (1 << 6) | (1 << 13)) != 0 {
            return Err(ErreurPaquet::Chiffre(nom));
        }
        if l_extra > ANNEXE_MAX || l_comm > ANNEXE_MAX {
            return Err(ErreurPaquet::Annexe(nom));
        }
        let extra = tranche(octets, fin_fixe + l_nom, l_extra)
            .ok_or_else(|| ErreurPaquet::Tronque("répertoire central".to_string()))?;
        if extra_zip64(extra)
            || taille == 0xFFFF_FFFF
            || taille_compressee == 0xFFFF_FFFF
            || offset_local == 0xFFFF_FFFF
            || disque_debut == 0xFFFF
        {
            return Err(ErreurPaquet::Zip64);
        }
        if disque_debut != 0 {
            return Err(ErreurPaquet::MultiDisque);
        }
        if version_auteur >> 8 == 3 && (attributs_externes >> 16) & 0xF000 == 0xA000 {
            return Err(ErreurPaquet::LienSymbolique(nom));
        }
        let (taille, taille_compressee) = (taille as u64, taille_compressee as u64);
        match methode {
            0 if taille != taille_compressee => return Err(ErreurPaquet::Decompression(nom)),
            0 | 8 => {}
            autre => {
                return Err(ErreurPaquet::Methode {
                    nom,
                    methode: autre,
                })
            }
        }
        let max = taille_max_entree(&nom).unwrap_or(0);
        if taille > max {
            return Err(ErreurPaquet::TailleEntree { nom, taille, max });
        }
        if taille > SEUIL_RATIO && taille > taille_compressee.saturating_mul(RATIO_MAX) {
            return Err(ErreurPaquet::Ratio(nom));
        }
        total_declare = total_declare.saturating_add(taille);
        entrees.push(EntreeCentrale {
            nom,
            methode,
            crc,
            taille_compressee,
            taille,
            offset_local: offset_local as usize,
        });
        pos = fin_entree;
    }
    if pos != fin_cd {
        return Err(ErreurPaquet::Tronque("répertoire central".to_string()));
    }
    if total_declare > TOTAL_DECOMPRESSE_MAX {
        return Err(ErreurPaquet::TotalDecompresse);
    }

    // (6) En-têtes locaux et intervalles de données.
    let mut intervalles: Vec<(usize, usize)> = Vec::with_capacity(entrees.len());
    let mut donnees: Vec<(usize, usize)> = Vec::with_capacity(entrees.len());
    for e in &entrees {
        let p = e.offset_local;
        let local = || ErreurPaquet::EnTeteLocal(e.nom.clone());
        let fin_fixe = p
            .checked_add(TAILLE_LOCAL)
            .filter(|f| *f <= offset_cd)
            .ok_or_else(local)?;
        if u32_a(octets, p) != Some(SIG_LOCAL) {
            return Err(local());
        }
        let drapeaux = u16_a(octets, p + 6).ok_or_else(local)?;
        let methode = u16_a(octets, p + 8).ok_or_else(local)?;
        let l_nom = u16_a(octets, p + 26).ok_or_else(local)? as usize;
        let l_extra = u16_a(octets, p + 28).ok_or_else(local)? as usize;
        if drapeaux & (1 | (1 << 6) | (1 << 13)) != 0 {
            return Err(ErreurPaquet::Chiffre(e.nom.clone()));
        }
        if methode != e.methode {
            return Err(local());
        }
        let nom_local = tranche(octets, fin_fixe, l_nom).ok_or_else(local)?;
        if nom_local != e.nom.as_bytes() {
            return Err(local());
        }
        let debut = fin_fixe
            .checked_add(l_nom)
            .and_then(|d| d.checked_add(l_extra))
            .ok_or_else(local)?;
        let taille_c = usize::try_from(e.taille_compressee)
            .map_err(|_| ErreurPaquet::Tronque(e.nom.clone()))?;
        let fin = debut
            .checked_add(taille_c)
            .filter(|f| *f <= offset_cd)
            .ok_or_else(|| ErreurPaquet::Tronque(e.nom.clone()))?;
        intervalles.push((p, fin));
        donnees.push((debut, fin));
    }
    intervalles.sort_unstable();
    for paire in intervalles.windows(2) {
        if let [(_, fin_a), (debut_b, _)] = paire {
            if debut_b < fin_a {
                return Err(ErreurPaquet::Chevauchement);
            }
        }
    }

    // (7) Décompression bornée et CRC.
    let mut effet_toml = None;
    let mut shader = None;
    let mut apercu = None;
    let mut lisezmoi = None;
    let mut total: u64 = 0;
    for (e, (debut, fin)) in entrees.iter().zip(donnees) {
        let brut = octets
            .get(debut..fin)
            .ok_or_else(|| ErreurPaquet::Tronque(e.nom.clone()))?;
        let attendu =
            usize::try_from(e.taille).map_err(|_| ErreurPaquet::Decompression(e.nom.clone()))?;
        let contenu = if e.methode == 0 {
            brut.to_vec()
        } else {
            miniz_oxide::inflate::decompress_to_vec_with_limit(brut, attendu)
                .map_err(|_| ErreurPaquet::Decompression(e.nom.clone()))?
        };
        if contenu.len() != attendu {
            return Err(ErreurPaquet::Decompression(e.nom.clone()));
        }
        if crc32(&contenu) != e.crc {
            return Err(ErreurPaquet::Crc(e.nom.clone()));
        }
        total = total.saturating_add(contenu.len() as u64);
        if total > TOTAL_DECOMPRESSE_MAX {
            return Err(ErreurPaquet::TotalDecompresse);
        }
        match e.nom.as_str() {
            "effet.toml" => effet_toml = Some(texte_utf8(contenu, &e.nom)?),
            "shader.hlsl" => shader = Some(texte_utf8(contenu, &e.nom)?),
            "apercu.png" => apercu = Some(contenu),
            // LISEZMOI.txt : vérifié (CRC), conservé sans être interprété.
            NOM_LISEZMOI => lisezmoi = Some(contenu),
            // Impossible : noms filtrés par la liste blanche.
            _ => {}
        }
    }

    // (8) Contenu obligatoire et aperçu.
    let effet_toml = effet_toml.ok_or(ErreurPaquet::SansManifeste)?;
    if let Some(png) = &apercu {
        if !png.starts_with(&SIGNATURE_PNG) {
            return Err(ErreurPaquet::ApercuInvalide);
        }
    }
    Ok(Paquet {
        effet_toml,
        shader,
        apercu,
        lisezmoi,
    })
}

/// Texte UTF-8 d'une entrée, marque d'ordre des octets éventuelle retirée.
fn texte_utf8(contenu: Vec<u8>, nom: &str) -> Result<String, ErreurPaquet> {
    let mut texte = String::from_utf8(contenu).map_err(|_| ErreurPaquet::Utf8(nom.to_string()))?;
    if texte.starts_with('\u{feff}') {
        texte.drain(..'\u{feff}'.len_utf8());
    }
    Ok(texte)
}

#[cfg(test)]
pub(crate) mod ecrivain_test {
    //! Écrivain ZIP minimal pour les tests (fabrique aussi des archives
    //! volontairement défectueuses).

    use super::crc32;

    /// Entrée à écrire.
    #[derive(Clone)]
    pub struct EntreeTest {
        pub nom: Vec<u8>,
        pub donnees: Vec<u8>,
        /// 0 = stockée, 8 = Deflate (autre : données stockées, méthode déclarée).
        pub methode: u16,
        pub drapeaux: u16,
        pub version_auteur: u16,
        pub attributs_externes: u32,
        /// Remplace le CRC calculé.
        pub crc: Option<u32>,
        /// Remplace la taille décompressée déclarée (répertoire central).
        pub taille_declaree: Option<u32>,
        /// Écrit un descripteur de données (bit 3) après les données.
        pub descripteur: bool,
        /// Nom différent dans l'en-tête local.
        pub nom_local: Option<Vec<u8>>,
        /// Champ « extra » du répertoire central.
        pub extra: Vec<u8>,
    }

    impl EntreeTest {
        pub fn new(nom: &str, donnees: &[u8], methode: u16) -> EntreeTest {
            EntreeTest {
                nom: nom.as_bytes().to_vec(),
                donnees: donnees.to_vec(),
                methode,
                drapeaux: 0,
                version_auteur: 20,
                attributs_externes: 0,
                crc: None,
                taille_declaree: None,
                descripteur: false,
                nom_local: None,
                extra: Vec::new(),
            }
        }
    }

    fn p16(v: &mut Vec<u8>, x: u16) {
        v.extend_from_slice(&x.to_le_bytes());
    }
    fn p32(v: &mut Vec<u8>, x: u32) {
        v.extend_from_slice(&x.to_le_bytes());
    }

    /// Archive complète. `nombre_eocd` remplace le nombre d'entrées déclaré.
    pub fn zip(entrees: &[EntreeTest], nombre_eocd: Option<u16>) -> Vec<u8> {
        let mut sortie = Vec::new();
        let mut central = Vec::new();
        for e in entrees {
            let offset = sortie.len() as u32;
            let compresse = if e.methode == 8 {
                miniz_oxide::deflate::compress_to_vec(&e.donnees, 9)
            } else {
                e.donnees.clone()
            };
            let crc = e.crc.unwrap_or_else(|| crc32(&e.donnees));
            let taille = e.taille_declaree.unwrap_or(e.donnees.len() as u32);
            let drapeaux = e.drapeaux | if e.descripteur { 1 << 3 } else { 0 };
            let nom_local = e.nom_local.clone().unwrap_or_else(|| e.nom.clone());
            // En-tête local.
            p32(&mut sortie, 0x0403_4b50);
            p16(&mut sortie, 20);
            p16(&mut sortie, drapeaux);
            p16(&mut sortie, e.methode);
            p16(&mut sortie, 0);
            p16(&mut sortie, 0x21);
            if e.descripteur {
                p32(&mut sortie, 0);
                p32(&mut sortie, 0);
                p32(&mut sortie, 0);
            } else {
                p32(&mut sortie, crc);
                p32(&mut sortie, compresse.len() as u32);
                p32(&mut sortie, taille);
            }
            p16(&mut sortie, nom_local.len() as u16);
            p16(&mut sortie, 0);
            sortie.extend_from_slice(&nom_local);
            sortie.extend_from_slice(&compresse);
            if e.descripteur {
                p32(&mut sortie, 0x0807_4b50);
                p32(&mut sortie, crc);
                p32(&mut sortie, compresse.len() as u32);
                p32(&mut sortie, taille);
            }
            // Répertoire central.
            p32(&mut central, 0x0201_4b50);
            p16(&mut central, e.version_auteur);
            p16(&mut central, 20);
            p16(&mut central, drapeaux);
            p16(&mut central, e.methode);
            p16(&mut central, 0);
            p16(&mut central, 0x21);
            p32(&mut central, crc);
            p32(&mut central, compresse.len() as u32);
            p32(&mut central, taille);
            p16(&mut central, e.nom.len() as u16);
            p16(&mut central, e.extra.len() as u16);
            p16(&mut central, 0);
            p16(&mut central, 0);
            p16(&mut central, 0);
            p32(&mut central, e.attributs_externes);
            p32(&mut central, offset);
            central.extend_from_slice(&e.nom);
            central.extend_from_slice(&e.extra);
        }
        let offset_cd = sortie.len() as u32;
        let n = nombre_eocd.unwrap_or(entrees.len() as u16);
        sortie.extend_from_slice(&central);
        p32(&mut sortie, 0x0605_4b50);
        p16(&mut sortie, 0);
        p16(&mut sortie, 0);
        p16(&mut sortie, n);
        p16(&mut sortie, n);
        p32(&mut sortie, central.len() as u32);
        p32(&mut sortie, offset_cd);
        p16(&mut sortie, 0);
        sortie
    }
}

#[cfg(test)]
mod tests {
    use super::ecrivain_test::{zip, EntreeTest};
    use super::*;

    const TOML: &str = "format = 1\nid = \"rebond\"\n";
    const HLSL: &str = "float4 effet(float2 uv, float2 px) { return lire(uv); }\n";

    fn png() -> Vec<u8> {
        let mut v = SIGNATURE_PNG.to_vec();
        v.extend_from_slice(&[0u8; 40]);
        v
    }

    fn base() -> Vec<EntreeTest> {
        vec![
            EntreeTest::new("effet.toml", TOML.as_bytes(), 8),
            EntreeTest::new("shader.hlsl", HLSL.as_bytes(), 8),
        ]
    }

    fn refus(entrees: &[EntreeTest]) -> ErreurPaquet {
        match lire(&zip(entrees, None)) {
            Err(e) => e,
            Ok(p) => panic!("refus attendu, paquet accepté : {p:?}"),
        }
    }

    #[test]
    fn crc32_vecteurs_connus() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b"a"), 0xE8B7_BE43);
        assert_eq!(
            crc32(b"The quick brown fox jumps over the lazy dog"),
            0x414F_A339
        );
    }

    #[test]
    fn nominal_stocke() {
        let p = lire(&zip(
            &[EntreeTest::new("effet.toml", TOML.as_bytes(), 0)],
            None,
        ))
        .expect("paquet");
        assert_eq!(p.effet_toml, TOML);
        assert!(p.shader.is_none() && p.apercu.is_none());
    }

    #[test]
    fn nominal_deflate_shader_apercu_lisezmoi() {
        let mut e = base();
        e.push(EntreeTest::new("apercu.png", &png(), 0));
        e.push(EntreeTest::new("LISEZMOI.txt", b"Bonjour", 8));
        let p = lire(&zip(&e, None)).expect("paquet");
        assert_eq!(p.effet_toml, TOML);
        assert_eq!(p.shader.as_deref(), Some(HLSL));
        assert_eq!(p.apercu, Some(png()));
        assert_eq!(p.lisezmoi.as_deref(), Some(&b"Bonjour"[..]));
    }

    #[test]
    fn nominal_descripteur_de_donnees() {
        let mut e = base();
        for x in &mut e {
            x.descripteur = true;
        }
        let p = lire(&zip(&e, None)).expect("paquet");
        assert_eq!(p.shader.as_deref(), Some(HLSL));
    }

    #[test]
    fn bom_retire() {
        let mut t = "\u{feff}".as_bytes().to_vec();
        t.extend_from_slice(TOML.as_bytes());
        let p = lire(&zip(&[EntreeTest::new("effet.toml", &t, 8)], None)).expect("paquet");
        assert_eq!(p.effet_toml, TOML);
    }

    #[test]
    fn refus_trop_gros() {
        let v = vec![0u8; TAILLE_MAX_PAQUET + 1];
        assert!(matches!(lire(&v), Err(ErreurPaquet::TropGros { .. })));
    }

    #[test]
    fn refus_pas_un_zip() {
        assert_eq!(lire(b""), Err(ErreurPaquet::PasUnZip));
        assert_eq!(
            lire(b"bonjour tout le monde, pas de zip ici"),
            Err(ErreurPaquet::PasUnZip)
        );
    }

    #[test]
    fn refus_neuf_entrees() {
        let e: Vec<EntreeTest> = (0..9)
            .map(|i| EntreeTest::new(&format!("f{i}.txt"), b"x", 0))
            .collect();
        assert_eq!(refus(&e), ErreurPaquet::TropDEntrees(9));
    }

    #[test]
    fn refus_zip64() {
        let v = zip(&base(), Some(0xFFFF));
        assert_eq!(lire(&v), Err(ErreurPaquet::Zip64));
        let mut e = base();
        e[0].extra = vec![0x01, 0x00, 0x08, 0x00, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(refus(&e), ErreurPaquet::Zip64);
        // Un autre bloc extra est accepté.
        let mut e = base();
        e[0].extra = vec![0x55, 0x54, 0x05, 0x00, 1, 2, 3, 4, 5];
        assert!(lire(&zip(&e, None)).is_ok());
    }

    #[test]
    fn refus_noms() {
        for (nom, attendu) in [
            ("../effet.toml", "invalide"),
            ("/effet.toml", "invalide"),
            ("C:effet.toml", "invalide"),
            ("dossier\\effet.toml", "invalide"),
            ("", "invalide"),
            ("dossier/", "dossier"),
            ("dossier/effet.toml", "dossier"),
            ("autre.txt", "inattendue"),
            ("Effet.toml", "inattendue"),
        ] {
            let mut e = base();
            e.push(EntreeTest::new(nom, b"x", 0));
            let r = refus(&e);
            let ok = match attendu {
                "invalide" => matches!(r, ErreurPaquet::NomInvalide(_)),
                "dossier" => matches!(r, ErreurPaquet::Dossier(_)),
                _ => matches!(r, ErreurPaquet::EntreeInattendue(_)),
            };
            assert!(ok, "{nom:?} : {r:?}");
        }
        let mut e = base();
        e.push(EntreeTest {
            nom: b"apercu\xff.png".to_vec(),
            ..EntreeTest::new("x", b"x", 0)
        });
        assert!(matches!(refus(&e), ErreurPaquet::NomInvalide(_)));
        let mut e = base();
        e.push(EntreeTest::new(&"a".repeat(65), b"x", 0));
        assert!(matches!(refus(&e), ErreurPaquet::NomInvalide(_)));
    }

    #[test]
    fn refus_doublon() {
        let mut e = base();
        e.push(EntreeTest::new("effet.toml", TOML.as_bytes(), 0));
        assert_eq!(refus(&e), ErreurPaquet::Doublon("effet.toml".into()));
    }

    #[test]
    fn refus_lien_unix() {
        let mut e = base();
        e[1].version_auteur = (3 << 8) | 20;
        e[1].attributs_externes = 0o120777 << 16;
        assert_eq!(
            refus(&e),
            ErreurPaquet::LienSymbolique("shader.hlsl".into())
        );
        // Fichier ordinaire Unix : accepté.
        e[1].attributs_externes = 0o100644 << 16;
        assert!(lire(&zip(&e, None)).is_ok());
    }

    #[test]
    fn refus_chiffre() {
        for bit in [0u16, 6, 13] {
            let mut e = base();
            e[0].drapeaux = 1 << bit;
            assert_eq!(
                refus(&e),
                ErreurPaquet::Chiffre("effet.toml".into()),
                "bit {bit}"
            );
        }
    }

    #[test]
    fn refus_bzip2() {
        let mut e = base();
        e[0].methode = 12;
        assert_eq!(
            refus(&e),
            ErreurPaquet::Methode {
                nom: "effet.toml".into(),
                methode: 12
            }
        );
    }

    #[test]
    fn refus_bombe_ratio() {
        let mut e = base();
        e[1] = EntreeTest::new("shader.hlsl", &vec![b' '; 32_000], 8);
        assert_eq!(refus(&e), ErreurPaquet::Ratio("shader.hlsl".into()));
        // Taille déclarée au-delà du maximum de l'entrée.
        let mut e = base();
        e[0] = EntreeTest::new("effet.toml", &vec![b'#'; 70_000], 0);
        assert!(matches!(refus(&e), ErreurPaquet::TailleEntree { .. }));
    }

    #[test]
    fn refus_taille_declaree_mensongere() {
        let mut e = base();
        e[1].taille_declaree = Some(HLSL.len() as u32 + 10);
        assert_eq!(refus(&e), ErreurPaquet::Decompression("shader.hlsl".into()));
        let mut e = base();
        e[1].taille_declaree = Some(HLSL.len() as u32 - 10);
        assert_eq!(refus(&e), ErreurPaquet::Decompression("shader.hlsl".into()));
        // Stockée : tailles compressée et décompressée différentes.
        let mut e = base();
        e[0].methode = 0;
        e[0].taille_declaree = Some(3);
        assert_eq!(refus(&e), ErreurPaquet::Decompression("effet.toml".into()));
    }

    #[test]
    fn refus_crc_faux() {
        let mut e = base();
        e[0].crc = Some(0x1234_5678);
        assert_eq!(refus(&e), ErreurPaquet::Crc("effet.toml".into()));
    }

    #[test]
    fn chevauchement_detecte() {
        // Deux entrées dont l'une est logée dans les données stockées de
        // l'autre : l'en-tête local de « shader.hlsl » est placé dans les
        // données de « LISEZMOI.txt ».
        let shader = EntreeTest::new("shader.hlsl", HLSL.as_bytes(), 0);
        let interne = zip(std::slice::from_ref(&shader), None);
        let cd_interne = u32_a(&interne, interne.len() - 22 + 16).expect("cd") as usize;
        let local_shader = interne[..cd_interne].to_vec();
        let lisezmoi = EntreeTest::new("LISEZMOI.txt", &local_shader, 0);
        let toml = EntreeTest::new("effet.toml", TOML.as_bytes(), 0);
        let mut v = zip(&[toml, lisezmoi, shader], None);
        // Offset local de la 3e entrée centrale -> début des données de LISEZMOI.
        let cd = u32_a(&v, v.len() - 22 + 16).expect("cd") as usize;
        let mut pos = cd;
        for _ in 0..2 {
            let l = u16_a(&v, pos + 28).expect("nom") as usize;
            pos += 46 + l;
        }
        let toml_local = 30 + "effet.toml".len() + TOML.len();
        let donnees_lisezmoi = toml_local + 30 + "LISEZMOI.txt".len();
        v[pos + 42..pos + 46].copy_from_slice(&(donnees_lisezmoi as u32).to_le_bytes());
        assert_eq!(lire(&v), Err(ErreurPaquet::Chevauchement));
    }

    #[test]
    fn refus_en_tete_local_incoherent() {
        let mut e = base();
        e[0].nom_local = Some(b"effet.tomx".to_vec());
        assert_eq!(refus(&e), ErreurPaquet::EnTeteLocal("effet.toml".into()));
        // Méthode différente dans l'en-tête local.
        let mut v = zip(&base(), None);
        v[8] = 0; // méthode locale de la 1re entrée : 8 -> 0
        assert_eq!(
            lire(&v),
            Err(ErreurPaquet::EnTeteLocal("effet.toml".into()))
        );
    }

    #[test]
    fn refus_tronque() {
        let v = zip(&base(), None);
        for n in [1usize, 10, 22, 40, v.len() / 2] {
            assert!(lire(&v[..v.len() - n]).is_err(), "tronqué de {n}");
        }
        // Données coupées : offset du répertoire central incohérent.
        let mut w = v.clone();
        let n = w.len();
        w[n - 6..n - 2].copy_from_slice(&(n as u32).to_le_bytes());
        assert!(lire(&w).is_err());
    }

    #[test]
    fn refus_sans_effet_toml() {
        let e = vec![EntreeTest::new("shader.hlsl", HLSL.as_bytes(), 8)];
        assert_eq!(refus(&e), ErreurPaquet::SansManifeste);
        assert_eq!(lire(&zip(&[], None)), Err(ErreurPaquet::SansManifeste));
    }

    #[test]
    fn refus_apercu_non_png() {
        let mut e = base();
        e.push(EntreeTest::new("apercu.png", b"GIF89a....", 0));
        assert_eq!(refus(&e), ErreurPaquet::ApercuInvalide);
    }

    #[test]
    fn refus_utf8() {
        let e = vec![EntreeTest::new("effet.toml", b"id = \"\xff\"", 0)];
        assert_eq!(refus(&e), ErreurPaquet::Utf8("effet.toml".into()));
    }

    #[test]
    fn total_maximal_accepte() {
        // 524 288 (aperçu) + 65 536 + 32 768 + 16 384 = 638 976 <= 655 360 :
        // des entrées toutes à leur maximum restent acceptées (la limite
        // globale est une défense supplémentaire).
        let mut e = base();
        let mut grand = png();
        grand.resize(524_288, 0);
        e.push(EntreeTest::new("apercu.png", &grand, 0));
        e.push(EntreeTest::new("LISEZMOI.txt", &vec![b'a'; 16_384], 0));
        e[0] = EntreeTest::new("effet.toml", &vec![b'#'; 65_536], 0);
        e[1] = EntreeTest::new("shader.hlsl", &vec![b'/'; 32_768], 0);
        // Somme = 638 976 : acceptée.
        assert!(lire(&zip(&e, None)).is_ok());
    }

    #[test]
    fn messages_en_francais() {
        let m = ErreurPaquet::Dossier("x/".into()).to_string();
        assert!(m.contains("compressez les fichiers"));
        assert!(ErreurPaquet::TropGros { taille: 2, max: 1 }
            .to_string()
            .contains("trop gros"));
    }

    /// Générateur xorshift64 (déterministe).
    struct Xorshift(u64);
    impl Xorshift {
        fn suivant(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
    }

    #[test]
    fn robustesse_mutations_aleatoires() {
        let mut e = base();
        e.push(EntreeTest::new("apercu.png", &png(), 8));
        e.push(EntreeTest::new("LISEZMOI.txt", b"Lisez-moi", 0));
        let modele = zip(&e, None);
        assert!(lire(&modele).is_ok());
        let mut r = Xorshift(0x9E37_79B9_7F4A_7C15);
        for _ in 0..20_000 {
            let mut v = modele.clone();
            let n = 1 + (r.suivant() % 4) as usize;
            for _ in 0..n {
                let i = (r.suivant() % v.len() as u64) as usize;
                match r.suivant() % 4 {
                    0 => v[i] = r.suivant() as u8,
                    1 => v[i] ^= 1 << (r.suivant() % 8),
                    2 => v[i] = 0xFF,
                    _ => v[i] = 0,
                }
            }
            if r.suivant().is_multiple_of(8) {
                let coupe = (r.suivant() % v.len() as u64) as usize;
                v.truncate(coupe);
            }
            // Ne doit jamais paniquer ; le résultat importe peu.
            let _ = lire(&v);
        }
    }
}
