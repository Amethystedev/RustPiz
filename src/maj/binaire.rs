//! Contrôles de l'exécutable téléchargé (v0.8.0, module PUR : aucun type
//! Windows, testé hors de Windows ; l'empreinte SHA-256 est calculée par
//! Windows dans `empreinte.rs` et passée en paramètre).
//!
//! Entrée HOSTILE : chaque lecture est bornée (`get`, additions vérifiées),
//! aucune panique ni débordement quel que soit le contenu.
//!
//! [`identite_embarquee`] ne cherche PAS la chaîne `VS_VERSION_INFO` dans le
//! fichier (elle peut apparaître ailleurs : code de ce module, DLL
//! d'intégration embarquée en données, fichiers joints…) : elle parcourt
//! l'arbre des ressources PE de l'image (répertoire de données n° 2),
//! type `RT_VERSION` (16), et exige UNE seule ressource de version, de
//! signature `0xFEEF04BD`, avec FileVersion == ProductVersion (4e champ nul)
//! et ProductName « RustPiz ». Les releases <= 0.7.2 n'ont pas de VERSIONINFO :
//! elles ne sont jamais reconnues.

use std::fmt;

use super::github::Release;
use super::version::Version;

/// Nom de produit exigé dans le VERSIONINFO.
pub const PRODUIT: &str = "RustPiz";
/// Signature de `VS_FIXEDFILEINFO`.
const SIGNATURE_VERSION: u32 = 0xFEEF_04BD;
/// `IMAGE_FILE_MACHINE_AMD64`.
const MACHINE_X64: u16 = 0x8664;
/// `IMAGE_FILE_EXECUTABLE_IMAGE`.
const CARAC_EXECUTABLE: u16 = 0x0002;
/// `IMAGE_FILE_DLL`.
const CARAC_DLL: u16 = 0x2000;
/// En-tête optionnel PE32+.
const MAGIC_PE32_PLUS: u16 = 0x20B;
/// `IMAGE_SUBSYSTEM_WINDOWS_GUI`.
const SOUS_SYSTEME_GUI: u16 = 2;
/// `RT_VERSION`.
const RT_VERSION: u32 = 16;
/// Décalage maximal admis de l'en-tête PE (`e_lfanew`).
const E_LFANEW_MAX: usize = 0x1000;
/// Nombre maximal de sections admis.
const SECTIONS_MAX: usize = 96;
/// Nombre maximal d'entrées par répertoire de ressources examiné.
const ENTREES_MAX: usize = 4096;
/// Nombre maximal de blocs enfants examinés par bloc de VERSIONINFO.
const ENFANTS_MAX: usize = 256;
/// Budget GLOBAL d'entrées de répertoires de ressources lues (tous
/// répertoires confondus : des répertoires qui se chevauchent à des
/// décalages différents échappent au contrôle des répertoires visités).
const ENTREES_VISITEES_MAX: usize = 65_536;

/// Raison du refus d'un exécutable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefusBinaire {
    PasMz,
    EnTetePe,
    PasX64,
    PasExecutable,
    EstDll,
    PasPe32Plus,
    PasGui,
    Malforme(&'static str),
    VersionAbsente,
    VersionMultiple(usize),
    VersionInvalide(&'static str),
    ProduitInattendu,
    TailleDifferente { recue: u64, annoncee: u64 },
    EmpreinteDifferente,
    VersionDifferente { trouvee: Version, attendue: Version },
}

impl fmt::Display for RefusBinaire {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RefusBinaire::PasMz => f.write_str("pas un exécutable Windows (signature MZ absente)"),
            RefusBinaire::EnTetePe => f.write_str("en-tête PE absent ou hors du fichier"),
            RefusBinaire::PasX64 => f.write_str("exécutable non x64"),
            RefusBinaire::PasExecutable => f.write_str("image non exécutable"),
            RefusBinaire::EstDll => f.write_str("c'est une DLL"),
            RefusBinaire::PasPe32Plus => f.write_str("image non PE32+"),
            RefusBinaire::PasGui => f.write_str("pas une application graphique Windows"),
            RefusBinaire::Malforme(r) => write!(f, "image malformée ({r})"),
            RefusBinaire::VersionAbsente => {
                f.write_str("aucune information de version (VERSIONINFO) : version antérieure à 0.8.0 ou inconnue")
            }
            RefusBinaire::VersionMultiple(n) => write!(f, "{n} ressources de version (une seule attendue)"),
            RefusBinaire::VersionInvalide(r) => write!(f, "information de version invalide ({r})"),
            RefusBinaire::ProduitInattendu => write!(f, "nom de produit différent de « {PRODUIT} »"),
            RefusBinaire::TailleDifferente { recue, annoncee } => {
                write!(f, "taille reçue {recue} octets, annoncée {annoncee}")
            }
            RefusBinaire::EmpreinteDifferente => f.write_str("empreinte SHA-256 différente de celle annoncée"),
            RefusBinaire::VersionDifferente { trouvee, attendue } => {
                write!(f, "le fichier porte la version {trouvee}, la release annonce {attendue}")
            }
        }
    }
}

/// Identité lue dans le VERSIONINFO de l'image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentiteBinaire {
    pub version: Version,
    pub produit: String,
}

fn u16_a(d: &[u8], o: usize) -> Option<u16> {
    let b = d.get(o..o.checked_add(2)?)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

fn u32_a(d: &[u8], o: usize) -> Option<u32> {
    let b = d.get(o..o.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Arrondi au multiple de 4 supérieur (sans débordement).
fn aligner4(n: usize) -> Option<usize> {
    n.checked_add(3).map(|m| m & !3)
}

/// En-tête de section utile.
#[derive(Debug, Clone, Copy)]
struct Section {
    adresse: u32,
    taille_brute: u32,
    brut: u32,
}

/// Image PE analysée.
struct Pe<'a> {
    image: &'a [u8],
    sections: Vec<Section>,
    /// Répertoire des ressources (RVA, taille), s'il existe.
    ressources: Option<(u32, u32)>,
}

impl<'a> Pe<'a> {
    /// `taille` octets à l'adresse virtuelle `rva`, s'ils sont présents dans
    /// le fichier (données brutes d'une section).
    fn lire_rva(&self, rva: u32, taille: usize) -> Option<&'a [u8]> {
        let rva = rva as usize;
        for s in &self.sections {
            let debut = s.adresse as usize;
            let brut = s.taille_brute as usize;
            if rva < debut {
                continue;
            }
            let decalage = rva - debut;
            if decalage >= brut || taille > brut - decalage {
                continue;
            }
            let fichier = (s.brut as usize).checked_add(decalage)?;
            return self.image.get(fichier..fichier.checked_add(taille)?);
        }
        None
    }
}

/// Analyse les en-têtes : MZ, `e_lfanew` borné, PE, x64, image exécutable
/// non DLL, PE32+, sous-système GUI ; table des sections et répertoire des
/// ressources.
fn analyser_pe(image: &[u8]) -> Result<Pe<'_>, RefusBinaire> {
    if image.get(..2) != Some(b"MZ".as_slice()) {
        return Err(RefusBinaire::PasMz);
    }
    let pe = u32_a(image, 0x3C).ok_or(RefusBinaire::EnTetePe)? as usize;
    if !(0x40..=E_LFANEW_MAX).contains(&pe) || image.get(pe..pe + 4) != Some(b"PE\0\0".as_slice()) {
        return Err(RefusBinaire::EnTetePe);
    }
    let machine = u16_a(image, pe + 4).ok_or(RefusBinaire::EnTetePe)?;
    let nb_sections = u16_a(image, pe + 6).ok_or(RefusBinaire::EnTetePe)? as usize;
    let taille_optionnel = u16_a(image, pe + 20).ok_or(RefusBinaire::EnTetePe)? as usize;
    let caracteristiques = u16_a(image, pe + 22).ok_or(RefusBinaire::EnTetePe)?;
    if machine != MACHINE_X64 {
        return Err(RefusBinaire::PasX64);
    }
    if caracteristiques & CARAC_EXECUTABLE == 0 {
        return Err(RefusBinaire::PasExecutable);
    }
    if caracteristiques & CARAC_DLL != 0 {
        return Err(RefusBinaire::EstDll);
    }
    let optionnel = pe + 24;
    let entete = image
        .get(optionnel..optionnel + taille_optionnel)
        .ok_or(RefusBinaire::Malforme("en-tête optionnel hors du fichier"))?;
    if u16_a(entete, 0) != Some(MAGIC_PE32_PLUS) {
        return Err(RefusBinaire::PasPe32Plus);
    }
    if u16_a(entete, 68).ok_or(RefusBinaire::Malforme("en-tête optionnel tronqué"))? != SOUS_SYSTEME_GUI {
        return Err(RefusBinaire::PasGui);
    }
    let nb_repertoires = u32_a(entete, 108).ok_or(RefusBinaire::Malforme("en-tête optionnel tronqué"))? as usize;
    if nb_repertoires > 16 || 112 + nb_repertoires * 8 > taille_optionnel {
        return Err(RefusBinaire::Malforme("répertoires de données incohérents"));
    }
    let ressources = if nb_repertoires > 2 {
        let rva = u32_a(entete, 128).ok_or(RefusBinaire::Malforme("répertoire des ressources"))?;
        let taille = u32_a(entete, 132).ok_or(RefusBinaire::Malforme("répertoire des ressources"))?;
        (rva != 0 && taille != 0).then_some((rva, taille))
    } else {
        None
    };
    if nb_sections == 0 || nb_sections > SECTIONS_MAX {
        return Err(RefusBinaire::Malforme("nombre de sections"));
    }
    let table = optionnel + taille_optionnel;
    let mut sections = Vec::with_capacity(nb_sections);
    for i in 0..nb_sections {
        let s = table + i * 40;
        let lire = |o: usize| u32_a(image, s + o).ok_or(RefusBinaire::Malforme("table des sections tronquée"));
        sections.push(Section { adresse: lire(12)?, taille_brute: lire(16)?, brut: lire(20)? });
    }
    Ok(Pe { image, sections, ressources })
}

/// Vérifie que `image` est un exécutable x64 graphique (voir
/// [`analyser_pe`]).
pub fn verifier_exe_x64(image: &[u8]) -> Result<(), RefusBinaire> {
    analyser_pe(image).map(|_| ())
}

/// Parcours de l'arbre des ressources : répertoires déjà visités (un
/// sous-répertoire atteint deux fois est refusé : cycle ou partage hostile)
/// et budget global d'entrées.
struct Parcours {
    visites: std::collections::HashSet<usize>,
    entrees: usize,
    max_entrees: usize,
}

impl Parcours {
    fn new(max_entrees: usize) -> Parcours {
        Parcours { visites: std::collections::HashSet::new(), entrees: 0, max_entrees }
    }
}

/// Entrées d'un répertoire de ressources (décalage relatif au début des
/// ressources) : (nom ou identifiant, décalage ou données).
fn entrees(res: &[u8], decalage: usize, parcours: &mut Parcours) -> Result<Vec<(u32, u32)>, RefusBinaire> {
    let malforme = RefusBinaire::Malforme("arbre des ressources");
    if !parcours.visites.insert(decalage) {
        return Err(RefusBinaire::Malforme("sous-répertoire de ressources déjà visité"));
    }
    let nommees = u16_a(res, decalage + 12).ok_or(malforme.clone())? as usize;
    let ids = u16_a(res, decalage + 14).ok_or(malforme.clone())? as usize;
    let total = nommees + ids;
    if total > ENTREES_MAX {
        return Err(malforme);
    }
    parcours.entrees += total;
    if parcours.entrees > parcours.max_entrees {
        return Err(RefusBinaire::Malforme("trop d'entrées de ressources"));
    }
    (0..total)
        .map(|i| {
            let e = decalage + 16 + i * 8;
            Ok((u32_a(res, e).ok_or(malforme.clone())?, u32_a(res, e + 4).ok_or(malforme.clone())?))
        })
        .collect()
}

/// Décalage d'un sous-répertoire (bit de poids fort posé), sinon erreur.
fn sous_repertoire(valeur: u32) -> Result<usize, RefusBinaire> {
    if valeur & 0x8000_0000 == 0 {
        return Err(RefusBinaire::Malforme("feuille de ressource inattendue"));
    }
    Ok((valeur & 0x7FFF_FFFF) as usize)
}

/// Données de TOUTES les ressources de type `RT_VERSION` (tous noms, toutes
/// langues).
fn ressources_version<'a>(pe: &Pe<'a>) -> Result<Vec<&'a [u8]>, RefusBinaire> {
    ressources_version_bornee(pe, ENTREES_VISITEES_MAX)
}

/// [`ressources_version`] avec un budget d'entrées `max_entrees`.
fn ressources_version_bornee<'a>(pe: &Pe<'a>, max_entrees: usize) -> Result<Vec<&'a [u8]>, RefusBinaire> {
    let mut parcours = Parcours::new(max_entrees);
    let Some((rva, taille)) = pe.ressources else {
        return Ok(Vec::new());
    };
    let res = pe
        .lire_rva(rva, taille as usize)
        .ok_or(RefusBinaire::Malforme("répertoire des ressources hors du fichier"))?;
    let mut feuilles = Vec::new();
    for (type_, valeur) in entrees(res, 0, &mut parcours)? {
        // Identifiant numérique (bit de poids fort nul) égal à RT_VERSION.
        if type_ != RT_VERSION {
            continue;
        }
        for (_, noms) in entrees(res, sous_repertoire(valeur)?, &mut parcours)? {
            for (_, langue) in entrees(res, sous_repertoire(noms)?, &mut parcours)? {
                if langue & 0x8000_0000 != 0 {
                    return Err(RefusBinaire::Malforme("niveau de ressource en trop"));
                }
                let entree = langue as usize;
                let donnees_rva = u32_a(res, entree).ok_or(RefusBinaire::Malforme("entrée de données"))?;
                let donnees_taille = u32_a(res, entree + 4).ok_or(RefusBinaire::Malforme("entrée de données"))?;
                let donnees = pe
                    .lire_rva(donnees_rva, donnees_taille as usize)
                    .ok_or(RefusBinaire::Malforme("données de version hors du fichier"))?;
                feuilles.push(donnees);
                if feuilles.len() > ENTREES_MAX {
                    return Err(RefusBinaire::Malforme("trop de ressources de version"));
                }
            }
        }
    }
    Ok(feuilles)
}

/// Bloc de VERSIONINFO (`wLength`, `wValueLength`, `wType`, clé UTF-16,
/// valeur, enfants), décalages relatifs au début des données.
struct Bloc {
    cle: Vec<u16>,
    longueur_valeur: usize,
    texte: bool,
    valeur: usize,
    enfants: usize,
    fin: usize,
}

fn bloc(d: &[u8], debut: usize, limite: usize) -> Option<Bloc> {
    let longueur = u16_a(d, debut)? as usize;
    let longueur_valeur = u16_a(d, debut + 2)? as usize;
    let type_ = u16_a(d, debut + 4)?;
    let fin = debut.checked_add(longueur)?;
    if longueur < 6 || fin > limite || fin > d.len() || type_ > 1 {
        return None;
    }
    let mut cle = Vec::new();
    let mut pos = debut + 6;
    loop {
        if pos + 2 > fin {
            return None;
        }
        let u = u16_a(d, pos)?;
        pos += 2;
        if u == 0 {
            break;
        }
        cle.push(u);
    }
    let valeur = aligner4(pos)?.min(fin);
    let octets_valeur = if type_ == 1 { longueur_valeur.checked_mul(2)? } else { longueur_valeur };
    let enfants = aligner4(valeur.checked_add(octets_valeur)?)?.min(fin);
    Some(Bloc { cle, longueur_valeur, texte: type_ == 1, valeur, enfants, fin })
}

/// Blocs enfants de `parent`.
fn enfants(d: &[u8], parent: &Bloc) -> Option<Vec<Bloc>> {
    let mut resultat = Vec::new();
    let mut pos = parent.enfants;
    while pos + 6 <= parent.fin {
        let b = bloc(d, pos, parent.fin)?;
        pos = aligner4(b.fin)?;
        resultat.push(b);
        if resultat.len() > ENFANTS_MAX {
            return None;
        }
    }
    Some(resultat)
}

fn cle_est(b: &Bloc, texte: &str) -> bool {
    b.cle.iter().copied().eq(texte.encode_utf16())
}

/// Valeur texte d'un bloc `String` (jusqu'au premier NUL ou à la fin du
/// bloc : certains compilateurs comptent `wValueLength` en octets).
fn valeur_texte(d: &[u8], b: &Bloc) -> Option<String> {
    let brut = d.get(b.valeur..b.fin)?;
    let unites: Vec<u16> = (0..brut.len() / 2)
        .map(|i| u16::from_le_bytes([brut[2 * i], brut[2 * i + 1]]))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16(&unites).ok()
}

/// Analyse un VS_VERSIONINFO complet.
fn analyser_versioninfo(d: &[u8]) -> Result<IdentiteBinaire, RefusBinaire> {
    let invalide = RefusBinaire::VersionInvalide;
    let racine = bloc(d, 0, d.len()).ok_or(invalide("structure"))?;
    if !cle_est(&racine, "VS_VERSION_INFO") || racine.texte || racine.longueur_valeur != 52 {
        return Err(invalide("en-tête VS_VERSION_INFO"));
    }
    let fixe = d.get(racine.valeur..racine.valeur + 52).ok_or(invalide("VS_FIXEDFILEINFO tronqué"))?;
    let champ = |o: usize| u32_a(fixe, o).ok_or(invalide("VS_FIXEDFILEINFO tronqué"));
    if champ(0)? != SIGNATURE_VERSION {
        return Err(invalide("signature 0xFEEF04BD absente"));
    }
    let (fichier_ms, fichier_ls) = (champ(8)?, champ(12)?);
    let (produit_ms, produit_ls) = (champ(16)?, champ(20)?);
    if (fichier_ms, fichier_ls) != (produit_ms, produit_ls) {
        return Err(invalide("FileVersion différente de ProductVersion"));
    }
    if fichier_ls & 0xFFFF != 0 {
        return Err(invalide("4e champ de version non nul"));
    }
    let version = Version::new((fichier_ms >> 16) as u16, (fichier_ms & 0xFFFF) as u16, (fichier_ls >> 16) as u16);
    // ProductName : présent au moins une fois, et partout égal à « RustPiz ».
    let mut noms = Vec::new();
    for b in enfants(d, &racine).ok_or(invalide("blocs enfants"))? {
        if !cle_est(&b, "StringFileInfo") {
            continue;
        }
        for table in enfants(d, &b).ok_or(invalide("StringFileInfo"))? {
            for chaine in enfants(d, &table).ok_or(invalide("table de chaînes"))? {
                if cle_est(&chaine, "ProductName") {
                    noms.push(valeur_texte(d, &chaine).ok_or(invalide("ProductName"))?);
                }
            }
        }
    }
    if noms.is_empty() || noms.iter().any(|n| n != PRODUIT) {
        return Err(RefusBinaire::ProduitInattendu);
    }
    Ok(IdentiteBinaire { version, produit: PRODUIT.to_string() })
}

/// Identité RustPiz embarquée dans l'image (voir l'en-tête du module).
pub fn identite_embarquee(image: &[u8]) -> Result<IdentiteBinaire, RefusBinaire> {
    let pe = analyser_pe(image)?;
    let feuilles = ressources_version(&pe)?;
    match feuilles.as_slice() {
        [] => Err(RefusBinaire::VersionAbsente),
        [unique] => analyser_versioninfo(unique),
        plusieurs => Err(RefusBinaire::VersionMultiple(plusieurs.len())),
    }
}

/// Contrôles complets d'un téléchargement, en mémoire : taille == annoncée,
/// SHA-256 (`sha256`, calculé par Windows) == annoncé, exécutable x64
/// graphique, VERSIONINFO RustPiz de version == étiquette de la release.
pub fn verifier_telechargement(
    octets: &[u8],
    release: &Release,
    sha256: &[u8; 32],
) -> Result<IdentiteBinaire, RefusBinaire> {
    let recue = octets.len() as u64;
    if recue != release.taille {
        return Err(RefusBinaire::TailleDifferente { recue, annoncee: release.taille });
    }
    if sha256 != &release.sha256 {
        return Err(RefusBinaire::EmpreinteDifferente);
    }
    verifier_exe_x64(octets)?;
    let identite = identite_embarquee(octets)?;
    if identite.version != release.version {
        return Err(RefusBinaire::VersionDifferente { trouvee: identite.version, attendue: release.version });
    }
    Ok(identite)
}

#[cfg(test)]
mod tests {
    use super::super::url::UrlHttps;
    use super::*;

    fn pad4(b: &mut Vec<u8>) {
        while b.len() % 4 != 0 {
            b.push(0);
        }
    }

    fn utf16z(t: &str) -> Vec<u8> {
        t.encode_utf16().chain(std::iter::once(0)).flat_map(u16::to_le_bytes).collect()
    }

    /// Bloc de VERSIONINFO.
    fn bloc_vi(cle: &str, texte: bool, valeur: &[u8], longueur_valeur: u16, enfants: &[Vec<u8>]) -> Vec<u8> {
        let mut b = vec![0, 0];
        b.extend(longueur_valeur.to_le_bytes());
        b.extend(u16::from(texte).to_le_bytes());
        b.extend(utf16z(cle));
        pad4(&mut b);
        b.extend(valeur);
        for e in enfants {
            pad4(&mut b);
            b.extend(e);
        }
        let n = b.len() as u16;
        b[..2].copy_from_slice(&n.to_le_bytes());
        b
    }

    fn chaine(cle: &str, valeur: &str) -> Vec<u8> {
        bloc_vi(cle, true, &utf16z(valeur), (valeur.encode_utf16().count() + 1) as u16, &[])
    }

    /// Paramètres d'un VERSIONINFO synthétique.
    #[derive(Clone)]
    pub(crate) struct Vi {
        pub fichier: (u32, u32),
        pub produit_v: (u32, u32),
        pub signature: u32,
        pub produit: Option<&'static str>,
    }

    impl Vi {
        pub fn rustpiz(v: Version) -> Vi {
            let ms = (u32::from(v.majeur) << 16) | u32::from(v.mineur);
            let ls = u32::from(v.correctif) << 16;
            Vi { fichier: (ms, ls), produit_v: (ms, ls), signature: SIGNATURE_VERSION, produit: Some(PRODUIT) }
        }
    }

    pub(crate) fn versioninfo(vi: &Vi) -> Vec<u8> {
        let mut fixe = Vec::new();
        for v in [
            vi.signature,
            0x0001_0000,
            vi.fichier.0,
            vi.fichier.1,
            vi.produit_v.0,
            vi.produit_v.1,
            0x3F,
            0,
            0x0004_0004,
            1,
            0,
            0,
            0,
        ] {
            fixe.extend(v.to_le_bytes());
        }
        let mut chaines = vec![chaine("FileDescription", "RustPiz"), chaine("OriginalFilename", "rustpiz.exe")];
        if let Some(p) = vi.produit {
            chaines.push(chaine("ProductName", p));
        }
        chaines.push(chaine("LegalCopyright", "GPL-3.0-only"));
        let table = bloc_vi("040C04B0", true, &[], 0, &chaines);
        let sfi = bloc_vi("StringFileInfo", true, &[], 0, &[table]);
        let mut traduction = Vec::new();
        traduction.extend(0x40Cu16.to_le_bytes());
        traduction.extend(1200u16.to_le_bytes());
        let var = bloc_vi("Translation", false, &traduction, 4, &[]);
        let vfi = bloc_vi("VarFileInfo", true, &[], 0, &[var]);
        bloc_vi("VS_VERSION_INFO", false, &fixe, 52, &[sfi, vfi])
    }

    const VA_RSRC: u32 = 0x1000;

    /// Section de ressources contenant les VERSIONINFO donnés (un nom par
    /// ressource, langue 0x40C), plus une icône (type 3) pour la forme.
    fn section_ressources(versions: &[Vec<u8>]) -> Vec<u8> {
        // Racine : 2 types (3 = icône, 16 = version).
        let mut r = vec![0u8; 16];
        r[14..16].copy_from_slice(&2u16.to_le_bytes());
        let racine_entrees = r.len();
        r.extend([0u8; 16]);
        // Répertoire de l'icône : 0 entrée.
        let rep_icone = r.len();
        r.extend([0u8; 16]);
        // Répertoire des noms de version.
        let rep_noms = r.len();
        let mut noms = vec![0u8; 16];
        noms[14..16].copy_from_slice(&(versions.len() as u16).to_le_bytes());
        r.extend(noms);
        let entrees_noms = r.len();
        r.extend(vec![0u8; 8 * versions.len()]);
        let mut a_remplir = Vec::new();
        for i in 0..versions.len() {
            let rep_langue = r.len();
            let mut l = vec![0u8; 16];
            l[14..16].copy_from_slice(&1u16.to_le_bytes());
            r.extend(l);
            let entree_langue = r.len();
            r.extend([0u8; 8]);
            let donnees = r.len();
            r.extend([0u8; 16]);
            let e = entrees_noms + i * 8;
            r[e..e + 4].copy_from_slice(&((i as u32) + 1).to_le_bytes());
            r[e + 4..e + 8].copy_from_slice(&(0x8000_0000 | rep_langue as u32).to_le_bytes());
            r[entree_langue..entree_langue + 4].copy_from_slice(&0x40Cu32.to_le_bytes());
            r[entree_langue + 4..entree_langue + 8].copy_from_slice(&(donnees as u32).to_le_bytes());
            a_remplir.push(donnees);
        }
        for (i, v) in versions.iter().enumerate() {
            pad4(&mut r);
            let debut = r.len();
            r.extend(v);
            let d = a_remplir[i];
            r[d..d + 4].copy_from_slice(&(VA_RSRC + debut as u32).to_le_bytes());
            r[d + 4..d + 8].copy_from_slice(&(v.len() as u32).to_le_bytes());
        }
        r[racine_entrees..racine_entrees + 4].copy_from_slice(&3u32.to_le_bytes());
        r[racine_entrees + 4..racine_entrees + 8].copy_from_slice(&(0x8000_0000 | rep_icone as u32).to_le_bytes());
        r[racine_entrees + 8..racine_entrees + 12].copy_from_slice(&16u32.to_le_bytes());
        r[racine_entrees + 12..racine_entrees + 16].copy_from_slice(&(0x8000_0000 | rep_noms as u32).to_le_bytes());
        r
    }

    /// PE32+ x64 graphique synthétique : section `.rsrc` (ressources données),
    /// puis section `.rdata` (données arbitraires `leurre`).
    pub(crate) fn pe(versions: &[Vec<u8>], leurre: &[u8]) -> Vec<u8> {
        let rsrc = section_ressources(versions);
        let mut img = vec![0u8; 0x200];
        img[..2].copy_from_slice(b"MZ");
        img[0x3C..0x40].copy_from_slice(&0x40u32.to_le_bytes());
        img[0x40..0x44].copy_from_slice(b"PE\0\0");
        img[0x44..0x46].copy_from_slice(&MACHINE_X64.to_le_bytes());
        img[0x46..0x48].copy_from_slice(&2u16.to_le_bytes());
        img[0x54..0x56].copy_from_slice(&240u16.to_le_bytes());
        img[0x56..0x58].copy_from_slice(&0x0022u16.to_le_bytes());
        let opt = 0x58;
        img[opt..opt + 2].copy_from_slice(&MAGIC_PE32_PLUS.to_le_bytes());
        img[opt + 68..opt + 70].copy_from_slice(&SOUS_SYSTEME_GUI.to_le_bytes());
        img[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes());
        img[opt + 128..opt + 132].copy_from_slice(&VA_RSRC.to_le_bytes());
        img[opt + 132..opt + 136].copy_from_slice(&(rsrc.len() as u32).to_le_bytes());
        let table = opt + 240;
        let brut_rsrc = 0x200u32;
        let taille_rsrc = (rsrc.len() as u32 + 0x1FF) & !0x1FF;
        let brut_rdata = brut_rsrc + taille_rsrc;
        let taille_rdata = (leurre.len() as u32 + 0x1FF) & !0x1FF;
        for (i, (nom, va, taille, brut)) in [
            (b".rsrc\0\0\0", VA_RSRC, taille_rsrc, brut_rsrc),
            (b".rdata\0\0", 0x0100_0000, taille_rdata, brut_rdata),
        ]
        .into_iter()
        .enumerate()
        {
            let s = table + i * 40;
            img[s..s + 8].copy_from_slice(nom);
            img[s + 8..s + 12].copy_from_slice(&taille.to_le_bytes());
            img[s + 12..s + 16].copy_from_slice(&va.to_le_bytes());
            img[s + 16..s + 20].copy_from_slice(&taille.to_le_bytes());
            img[s + 20..s + 24].copy_from_slice(&brut.to_le_bytes());
        }
        img.extend(&rsrc);
        img.resize((brut_rdata) as usize, 0);
        img.extend(leurre);
        img.resize((brut_rdata + taille_rdata) as usize, 0);
        img
    }

    fn v080() -> Version {
        Version::new(0, 8, 0)
    }

    #[test]
    fn exe_synthetique_reconnu() {
        let img = pe(&[versioninfo(&Vi::rustpiz(v080()))], b"");
        assert_eq!(verifier_exe_x64(&img), Ok(()));
        assert_eq!(identite_embarquee(&img), Ok(IdentiteBinaire { version: v080(), produit: PRODUIT.into() }));
        let v = Version::new(1, 65535, 300);
        assert_eq!(identite_embarquee(&pe(&[versioninfo(&Vi::rustpiz(v))], b"")).map(|i| i.version), Ok(v));
    }

    #[test]
    fn leurre_hors_ressources_ignore() {
        // Un VERSIONINFO « RustPiz 9.9.9 » dans les données (DLL embarquée,
        // chaînes du code…) n'est jamais lu.
        let leurre = versioninfo(&Vi::rustpiz(Version::new(9, 9, 9)));
        assert_eq!(identite_embarquee(&pe(&[], &leurre)), Err(RefusBinaire::VersionAbsente));
        let img = pe(&[versioninfo(&Vi::rustpiz(v080()))], &leurre);
        assert_eq!(identite_embarquee(&img).map(|i| i.version), Ok(v080()));
    }

    #[test]
    fn refus_versioninfo() {
        let base = Vi::rustpiz(v080());
        let deux = [versioninfo(&base), versioninfo(&base)];
        assert_eq!(identite_embarquee(&pe(&deux, b"")), Err(RefusBinaire::VersionMultiple(2)));
        assert_eq!(identite_embarquee(&pe(&[], b"")), Err(RefusBinaire::VersionAbsente));
        let cas: Vec<(Vi, RefusBinaire)> = vec![
            (Vi { signature: 0xFEEF_04BC, ..base.clone() }, RefusBinaire::VersionInvalide("signature 0xFEEF04BD absente")),
            (
                Vi { produit_v: (base.fichier.0, base.fichier.1 + 0x10000), ..base.clone() },
                RefusBinaire::VersionInvalide("FileVersion différente de ProductVersion"),
            ),
            (
                Vi { fichier: (base.fichier.0, 1), produit_v: (base.fichier.0, 1), ..base.clone() },
                RefusBinaire::VersionInvalide("4e champ de version non nul"),
            ),
            (Vi { produit: None, ..base.clone() }, RefusBinaire::ProduitInattendu),
            (Vi { produit: Some("rustpiz"), ..base.clone() }, RefusBinaire::ProduitInattendu),
            (Vi { produit: Some("RustPiz "), ..base.clone() }, RefusBinaire::ProduitInattendu),
            (Vi { produit: Some("Autre"), ..base.clone() }, RefusBinaire::ProduitInattendu),
        ];
        for (vi, attendu) in cas {
            assert_eq!(identite_embarquee(&pe(&[versioninfo(&vi)], b"")), Err(attendu.clone()), "{attendu}");
        }
    }

    #[test]
    fn refus_en_tetes() {
        let bon = pe(&[versioninfo(&Vi::rustpiz(v080()))], b"");
        let modifie = |o: usize, octets: &[u8]| {
            let mut img = bon.clone();
            img[o..o + octets.len()].copy_from_slice(octets);
            verifier_exe_x64(&img)
        };
        assert_eq!(modifie(0, b"ZM"), Err(RefusBinaire::PasMz));
        assert_eq!(modifie(0x3C, &0x10u32.to_le_bytes()), Err(RefusBinaire::EnTetePe));
        assert_eq!(modifie(0x3C, &0x2000u32.to_le_bytes()), Err(RefusBinaire::EnTetePe));
        assert_eq!(modifie(0x3C, &u32::MAX.to_le_bytes()), Err(RefusBinaire::EnTetePe));
        assert_eq!(modifie(0x40, b"PE\0\x01"), Err(RefusBinaire::EnTetePe));
        assert_eq!(modifie(0x44, &0x014Cu16.to_le_bytes()), Err(RefusBinaire::PasX64));
        assert_eq!(modifie(0x44, &0xAA64u16.to_le_bytes()), Err(RefusBinaire::PasX64));
        assert_eq!(modifie(0x56, &0x0020u16.to_le_bytes()), Err(RefusBinaire::PasExecutable));
        assert_eq!(modifie(0x56, &0x2022u16.to_le_bytes()), Err(RefusBinaire::EstDll));
        assert_eq!(modifie(0x58, &0x10Bu16.to_le_bytes()), Err(RefusBinaire::PasPe32Plus));
        assert_eq!(modifie(0x58 + 68, &3u16.to_le_bytes()), Err(RefusBinaire::PasGui));
        assert!(matches!(modifie(0x46, &0u16.to_le_bytes()), Err(RefusBinaire::Malforme(_))));
        assert!(matches!(modifie(0x46, &1000u16.to_le_bytes()), Err(RefusBinaire::Malforme(_))));
        assert!(matches!(modifie(0x54, &0xFFFFu16.to_le_bytes()), Err(RefusBinaire::Malforme(_))));
        assert!(matches!(modifie(0x58 + 108, &17u32.to_le_bytes()), Err(RefusBinaire::Malforme(_))));
        for court in [&b""[..], b"M", b"MZ", &bon[..0x3E], &bon[..0x44]] {
            assert!(verifier_exe_x64(court).is_err());
        }
    }

    /// Entrée hostile : toutes les troncatures et toutes les altérations
    /// d'un octet, sans panique ni débordement.
    #[test]
    fn hostile_sans_panique() {
        let bon = pe(&[versioninfo(&Vi::rustpiz(v080()))], b"");
        let fin_utile = bon.iter().rposition(|&o| o != 0).unwrap_or(0) + 1;
        for n in 0..bon.len() {
            let r = identite_embarquee(&bon[..n]);
            if n < fin_utile {
                assert!(r.is_err(), "troncature {n}");
            }
        }
        for o in 0..fin_utile {
            for valeur in [0x00, 0xFF, 0x7F, 0x80] {
                let mut img = bon.clone();
                img[o] = valeur;
                let _ = identite_embarquee(&img);
            }
        }
        // VERSIONINFO isolé : troncatures et longueurs absurdes.
        let vi = versioninfo(&Vi::rustpiz(v080()));
        for n in 0..vi.len() {
            assert!(analyser_versioninfo(&vi[..n]).is_err(), "{n}");
        }
        for o in 0..vi.len() {
            let mut v = vi.clone();
            v[o] = 0xFF;
            let _ = analyser_versioninfo(&v);
        }
    }

    #[test]
    fn arbre_des_ressources_borne() {
        let bon = pe(&[versioninfo(&Vi::rustpiz(v080()))], b"");
        // Racine (2) + noms (1) + langues (1) = 4 entrées lues.
        let analyse = analyser_pe(&bon).expect("pe");
        assert_eq!(ressources_version_bornee(&analyse, 4).map(|f| f.len()), Ok(1));
        assert_eq!(
            ressources_version_bornee(&analyse, 3),
            Err(RefusBinaire::Malforme("trop d'entrées de ressources"))
        );
        // Deux entrées RT_VERSION vers le MÊME sous-répertoire : refus (sans
        // la garde : deux feuilles, « VersionMultiple »).
        let mut double = bon.clone();
        let racine = 0x200 + 16;
        double[racine..racine + 4].copy_from_slice(&RT_VERSION.to_le_bytes());
        let cible: [u8; 4] = double[racine + 12..racine + 16].try_into().expect("4 octets");
        double[racine + 4..racine + 8].copy_from_slice(&cible);
        assert_eq!(
            identite_embarquee(&double),
            Err(RefusBinaire::Malforme("sous-répertoire de ressources déjà visité"))
        );
        // Cycle : le répertoire des noms pointe vers la racine.
        let mut cycle = bon.clone();
        let noms = 0x200 + (u32::from_le_bytes(cible) & 0x7FFF_FFFF) as usize;
        cycle[noms + 16 + 4..noms + 16 + 8].copy_from_slice(&0x8000_0000u32.to_le_bytes());
        assert!(matches!(identite_embarquee(&cycle), Err(RefusBinaire::Malforme(_))));
    }

    fn release(taille: u64, sha256: [u8; 32], version: Version) -> Release {
        Release {
            version,
            nom: super::super::github::nom_fichier(version),
            url: UrlHttps::analyser(&super::super::github::adresse_attendue(version), &["github.com"]).expect("url"),
            taille,
            sha256,
        }
    }

    #[test]
    fn telechargement() {
        let img = pe(&[versioninfo(&Vi::rustpiz(v080()))], b"");
        let n = img.len() as u64;
        let sha = [7u8; 32];
        assert_eq!(verifier_telechargement(&img, &release(n, sha, v080()), &sha).map(|i| i.version), Ok(v080()));
        assert_eq!(
            verifier_telechargement(&img, &release(n + 1, sha, v080()), &sha),
            Err(RefusBinaire::TailleDifferente { recue: n, annoncee: n + 1 })
        );
        assert_eq!(
            verifier_telechargement(&img, &release(n, sha, v080()), &[8u8; 32]),
            Err(RefusBinaire::EmpreinteDifferente)
        );
        assert_eq!(
            verifier_telechargement(&img, &release(n, sha, Version::new(0, 8, 1)), &sha),
            Err(RefusBinaire::VersionDifferente { trouvee: v080(), attendue: Version::new(0, 8, 1) })
        );
        let sans = pe(&[], b"");
        assert_eq!(
            verifier_telechargement(&sans, &release(sans.len() as u64, sha, v080()), &sha),
            Err(RefusBinaire::VersionAbsente)
        );
        let mut dll = img.clone();
        dll[0x56..0x58].copy_from_slice(&0x2022u16.to_le_bytes());
        assert_eq!(verifier_telechargement(&dll, &release(n, sha, v080()), &sha), Err(RefusBinaire::EstDll));
    }
}
