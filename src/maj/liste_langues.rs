//! Fichiers de langue publiés sur GitHub : adresses fixes, analyse de la
//! liste de l'API et décision de téléchargement (module PUR : aucun type
//! Windows, testé hors de Windows).
//!
//! De la réponse de l'API ne sont retenus que le code de langue (revalidé),
//! la taille et le SHA : aucune adresse reçue n'est utilisée, l'adresse de
//! téléchargement est construite ici.

use serde_json::Value;

use super::url::UrlHttps;
use crate::traduction;

const HOTE_API: &str = "api.github.com";
const HOTE_BRUT: &str = "raw.githubusercontent.com";
const ADRESSE_LISTE: &str = "https://api.github.com/repos/Amethystedev/RustPiz/contents/langues?ref=main";
const BASE_FICHIER: &str = "https://raw.githubusercontent.com/Amethystedev/RustPiz/main/langues/";

/// Taille maximale de la liste JSON (octets).
pub const TAILLE_MAX_LISTE: usize = 512 * 1024;
/// Taille maximale d'un fichier de langue (octets).
pub const TAILLE_MAX_FICHIER: usize = traduction::TAILLE_MAX as usize;
/// Nombre maximal de fichiers de langue traités par démarrage.
pub const FICHIERS_MAX: usize = 50;

/// Fichier de langue annoncé par GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Distant {
    /// Code de langue validé (le fichier est `<code>.json`).
    pub code: String,
    pub taille: usize,
    /// SHA de blob git (40 chiffres hexadécimaux minuscules).
    pub sha: String,
}

/// Fichier présent dans `%APPDATA%\RustPiz\langues`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Local {
    Absent,
    Contenu(Vec<u8>),
    /// Plus grand que [`TAILLE_MAX_FICHIER`] : jamais égal à GitHub.
    TropGros,
}

/// Adresse de la liste des fichiers.
pub fn adresse_liste() -> Option<UrlHttps> {
    UrlHttps::analyser(ADRESSE_LISTE, &[HOTE_API]).ok()
}

/// Adresse du fichier de la langue `code` (`None` : code non admis).
pub fn adresse_fichier(code: &str) -> Option<UrlHttps> {
    if !traduction::code_valide(code) {
        return None;
    }
    UrlHttps::analyser(&format!("{BASE_FICHIER}{code}.json"), &[HOTE_BRUT]).ok()
}

fn sha_valide(sha: &str) -> bool {
    sha.len() == 40 && sha.bytes().all(|o| matches!(o, b'0'..=b'9' | b'a'..=b'f'))
}

/// Entrée de la liste, si elle désigne un fichier de langue admis.
fn entree(valeur: &Value) -> Option<Distant> {
    if valeur.get("type")?.as_str()? != "file" {
        return None;
    }
    let code = valeur.get("name")?.as_str()?.strip_suffix(".json")?;
    let taille = usize::try_from(valeur.get("size")?.as_u64()?).ok()?;
    let sha = valeur.get("sha")?.as_str()?;
    (traduction::code_valide(code) && taille <= TAILLE_MAX_FICHIER && sha_valide(sha)).then(|| Distant {
        code: code.to_string(),
        taille,
        sha: sha.to_string(),
    })
}

/// Analyse la réponse de l'API : fichiers admis, au plus [`FICHIERS_MAX`],
/// sans doublon à la casse près (NTFS). Les autres entrées sont ignorées.
pub fn analyser_liste(json: &[u8]) -> Result<Vec<Distant>, &'static str> {
    if json.len() > TAILLE_MAX_LISTE {
        return Err("liste trop grande");
    }
    let racine: Value = serde_json::from_slice(json).map_err(|_| "JSON invalide")?;
    let entrees = racine.as_array().ok_or("tableau JSON attendu")?;
    let mut fichiers: Vec<Distant> = Vec::new();
    for fichier in entrees.iter().filter_map(entree) {
        if fichiers.len() >= FICHIERS_MAX {
            break;
        }
        if !fichiers.iter().any(|f| f.code.eq_ignore_ascii_case(&fichier.code)) {
            fichiers.push(fichier);
        }
    }
    Ok(fichiers)
}

/// Octets hachés par git pour un blob : `blob <taille>\0<contenu>`.
pub fn objet_blob(contenu: &[u8]) -> Vec<u8> {
    let mut objet = format!("blob {}\0", contenu.len()).into_bytes();
    objet.extend_from_slice(contenu);
    objet
}

/// Vrai si `contenu` a le SHA de blob annoncé (`sha1` : SHA-1 du système).
pub fn conforme(
    sha: &str,
    contenu: &[u8],
    sha1: impl Fn(&[u8]) -> Result<[u8; 20], String>,
) -> Result<bool, String> {
    let calcule: String = sha1(&objet_blob(contenu))?.iter().map(|o| format!("{o:02x}")).collect();
    Ok(calcule == sha)
}

/// Faut-il télécharger ? Référence locale : le fichier de `%APPDATA%` s'il
/// existe, sinon la copie embarquée.
pub fn a_telecharger(
    distant: &Distant,
    local: &Local,
    sha1: impl Fn(&[u8]) -> Result<[u8; 20], String>,
) -> Result<bool, String> {
    let reference = match local {
        Local::Contenu(contenu) => Some(contenu.as_slice()),
        Local::TropGros => None,
        Local::Absent => traduction::contenu_embarque(&distant.code).map(str::as_bytes),
    };
    match reference {
        Some(contenu) => Ok(!conforme(&distant.sha, contenu, sha1)?),
        None => Ok(true),
    }
}

/// Contrôles d'un contenu reçu, avant écriture : taille, SHA annoncé, UTF-8
/// et fichier de langue non vide.
pub fn verifier_contenu(
    distant: &Distant,
    contenu: &[u8],
    sha1: impl Fn(&[u8]) -> Result<[u8; 20], String>,
) -> Result<(), String> {
    if contenu.len() > TAILLE_MAX_FICHIER {
        return Err("fichier trop grand".to_string());
    }
    if !conforme(&distant.sha, contenu, sha1)? {
        return Err("SHA différent de celui annoncé".to_string());
    }
    std::str::from_utf8(contenu)
        .ok()
        .and_then(traduction::analyser)
        .filter(|table| !table.is_empty())
        .map(|_| ())
        .ok_or_else(|| "fichier de langue invalide".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SHA-1 de test (en production : BCrypt).
    fn sha1(donnees: &[u8]) -> Result<[u8; 20], String> {
        let mut h: [u32; 5] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
        let mut m = donnees.to_vec();
        m.push(0x80);
        while m.len() % 64 != 56 {
            m.push(0);
        }
        m.extend_from_slice(&(donnees.len() as u64 * 8).to_be_bytes());
        for bloc in m.chunks(64) {
            let mut w = [0u32; 80];
            for (i, mot) in bloc.chunks(4).enumerate() {
                w[i] = u32::from_be_bytes([mot[0], mot[1], mot[2], mot[3]]);
            }
            for i in 16..80 {
                w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
            }
            let [mut a, mut b, mut c, mut d, mut e] = h;
            for (i, mot) in w.iter().enumerate() {
                let (f, k) = match i {
                    0..=19 => ((b & c) | (!b & d), 0x5A82_7999),
                    20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                    40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                    _ => (b ^ c ^ d, 0xCA62_C1D6),
                };
                let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*mot);
                (e, d, c, b, a) = (d, c, b.rotate_left(30), a, t);
            }
            for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
                *x = x.wrapping_add(y);
            }
        }
        let mut sortie = [0u8; 20];
        for (i, x) in h.iter().enumerate() {
            sortie[i * 4..i * 4 + 4].copy_from_slice(&x.to_be_bytes());
        }
        Ok(sortie)
    }

    /// `git hash-object` d'un fichier contenant "bonjour\n".
    const SHA_BONJOUR: &str = "1cd909e05d33f0f6bc4ea1caf19b5749b434ceb3";

    fn distant(code: &str, sha: &str) -> Distant {
        Distant { code: code.to_string(), taille: 8, sha: sha.to_string() }
    }

    fn sha_blob(contenu: &[u8]) -> String {
        sha1(&objet_blob(contenu)).expect("sha").iter().map(|o| format!("{o:02x}")).collect()
    }

    #[test]
    fn adresses_fixes() {
        let u = adresse_liste().expect("liste");
        assert_eq!(u.hote(), HOTE_API);
        assert_eq!(u.chemin(), "/repos/Amethystedev/RustPiz/contents/langues?ref=main");
        let u = adresse_fichier("pt-BR").expect("fichier");
        assert_eq!(u.hote(), HOTE_BRUT);
        assert_eq!(u.chemin(), "/Amethystedev/RustPiz/main/langues/pt-BR.json");
        for c in ["", "..", "../fr", "fr?x", "fr/..", "con", "nul"] {
            assert!(adresse_fichier(c).is_none(), "{c}");
        }
    }

    #[test]
    fn liste() {
        let sha = SHA_BONJOUR;
        let e = |nom: &str, genre: &str, taille: u64, sha: &str| {
            serde_json::json!({
                "name": nom, "type": genre, "size": taille, "sha": sha,
                "download_url": "https://evil.tld/x"
            })
        };
        let max = TAILLE_MAX_FICHIER as u64;
        let json = serde_json::json!([
            e("de.json", "file", 8, sha),
            e("pt-BR.json", "file", max, sha),
            e("pt-br.json", "file", 8, sha),
            e("README.md", "file", 8, sha),
            e("es.json", "dir", 8, sha),
            e("it.json", "symlink", 8, sha),
            e("nl.json", "file", max + 1, sha),
            e("pl.json", "file", 8, "abc"),
            e("sv.json", "file", 8, &sha.to_uppercase()),
            e("con.json", "file", 8, sha),
            e("aux.json", "file", 8, sha),
            e("../fr.json", "file", 8, sha),
            e("fr.json.exe", "file", 8, sha),
            { "name": "da.json", "type": "file" },
            42,
        ]);
        let codes: Vec<String> =
            analyser_liste(json.to_string().as_bytes()).expect("liste").into_iter().map(|d| d.code).collect();
        assert_eq!(codes, ["de", "pt-BR"]);
        assert!(analyser_liste(br#"{"message":"Not Found"}"#).is_err());
        assert!(analyser_liste(b"pas du JSON").is_err());
        assert!(analyser_liste(&vec![b' '; TAILLE_MAX_LISTE + 1]).is_err());
        let trop: Vec<Value> = (b'a'..=b'z')
            .flat_map(|a| [b'a', b'b', b'c'].map(|b| e(&format!("q{}{}.json", a as char, b as char), "file", 8, sha)))
            .collect();
        let json = serde_json::to_vec(&trop).expect("json");
        assert_eq!(analyser_liste(&json).expect("liste").len(), FICHIERS_MAX);
    }

    #[test]
    fn sha_git() {
        assert_eq!(sha_blob(b"bonjour\n"), SHA_BONJOUR);
        assert_eq!(sha_blob(b""), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
    }

    #[test]
    fn decision() {
        let d = distant("de", SHA_BONJOUR);
        let decide = |d: &Distant, l: Local| a_telecharger(d, &l, sha1).expect("sha");
        assert!(!decide(&d, Local::Contenu(b"bonjour\n".to_vec())));
        assert!(decide(&d, Local::Contenu(b"bonjour\r\n".to_vec())));
        assert!(decide(&d, Local::TropGros));
        // Ni fichier ni copie embarquée.
        assert!(decide(&d, Local::Absent));
        // Copie embarquée identique, puis différente.
        let embarque = traduction::contenu_embarque("fr").expect("fr").as_bytes();
        let fr = distant("fr", &sha_blob(embarque));
        assert!(!decide(&fr, Local::Absent));
        assert!(decide(&distant("fr", SHA_BONJOUR), Local::Absent));
        // Le fichier de %APPDATA% prime sur la copie embarquée.
        assert!(decide(&fr, Local::Contenu(b"{}".to_vec())));
        assert!(a_telecharger(&fr, &Local::Absent, |_| Err("panne".to_string())).is_err());
    }

    #[test]
    fn contenu_recu() {
        let verifie = |c: &[u8]| verifier_contenu(&distant("de", &sha_blob(c)), c, sha1);
        assert!(verifie(br#"{"tray.quitter":"Beenden"}"#).is_ok());
        assert!(verifie(b"{}").is_err());
        assert!(verifie(b"<html>").is_err());
        assert!(verifie(&[0xFF, 0xFE]).is_err());
        assert!(verifie(&vec![b' '; TAILLE_MAX_FICHIER + 1]).is_err());
        assert!(verifier_contenu(&distant("de", SHA_BONJOUR), br#"{"a":"b"}"#, sha1).is_err());
    }
}
