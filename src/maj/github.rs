//! Release GitHub de RustPiz (v0.8.0, module PUR : aucun type Windows, testé
//! hors de Windows sur le JSON RÉEL de l'API).
//!
//! La réponse de l'API est une donnée NON FIABLE. Validation, dans cet
//! ordre (le premier échec est rendu) :
//! 1. taille <= [`TAILLE_MAX_JSON`], JSON valide ;
//! 2. ni brouillon (`draft`) ni préversion (`prerelease`) ;
//! 3. étiquette `vX.Y.Z` stricte (`version.rs`) ;
//! 4. EXACTEMENT un fichier joint nommé `rustpiz-vX.Y.Z-windows-x64.exe` ;
//! 5. son `state` vaut `uploaded` ;
//! 6. son `browser_download_url` est égal, octet pour octet, à
//!    `https://github.com/Amethystedev/RustPiz/releases/download/vX.Y.Z/<nom>` ;
//! 7. sa taille est dans [[`TAILLE_MIN_EXE`], [`TAILLE_MAX_EXE`]] ;
//! 8. son `digest` vaut `sha256:` + 64 chiffres hexadécimaux minuscules
//!    (absent ou invalide : refus).
//!
//! Aucun dépôt, hôte ni adresse n'est configurable.

use std::fmt;

use serde_json::Value;

use super::url::UrlHttps;
use super::version::{proposable, Version};

/// Propriétaire du dépôt GitHub.
pub const PROPRIETAIRE: &str = "Amethystedev";
/// Nom du dépôt GitHub.
pub const DEPOT: &str = "RustPiz";
/// Hôte de l'API.
pub const HOTE_API: &str = "api.github.com";
/// Chemin de la dernière release publiée.
pub const CHEMIN_API: &str = "/repos/Amethystedev/RustPiz/releases/latest";
/// Hôte de départ du téléchargement.
pub const HOTE_TELECHARGEMENT: &str = "github.com";
/// Hôtes autorisés pour les redirections du téléchargement (et eux seuls).
pub const HOTES_REDIRECTION: [&str; 2] =
    ["release-assets.githubusercontent.com", "objects.githubusercontent.com"];
/// Taille maximale de la réponse de l'API (octets).
pub const TAILLE_MAX_JSON: usize = 1024 * 1024;
/// Taille minimale admise de l'exécutable (octets).
pub const TAILLE_MIN_EXE: u64 = 512 * 1024;
/// Taille maximale admise de l'exécutable (octets).
pub const TAILLE_MAX_EXE: u64 = 64 * 1024 * 1024;

/// Nom du fichier joint attendu pour `version`.
pub fn nom_fichier(version: Version) -> String {
    format!("rustpiz-{}-windows-x64.exe", version.tag())
}

/// Adresse de téléchargement attendue pour `version` (texte exact).
pub fn adresse_attendue(version: Version) -> String {
    format!(
        "https://{HOTE_TELECHARGEMENT}/{PROPRIETAIRE}/{DEPOT}/releases/download/{}/{}",
        version.tag(),
        nom_fichier(version)
    )
}

/// Release validée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// Nom du fichier joint.
    pub nom: String,
    /// Adresse de départ (hôte [`HOTE_TELECHARGEMENT`]).
    pub url: UrlHttps,
    /// Taille annoncée (octets).
    pub taille: u64,
    /// SHA-256 annoncé.
    pub sha256: [u8; 32],
}

/// Raison du refus d'une release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefusRelease {
    JsonTropGrand(usize),
    JsonInvalide(String),
    Brouillon,
    Preversion,
    EtiquetteInvalide(String),
    FichierAbsent(String),
    FichierEnDouble(String),
    EtatFichier(String),
    AdresseInattendue,
    Taille(u64),
    Empreinte,
}

impl fmt::Display for RefusRelease {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RefusRelease::JsonTropGrand(n) => write!(f, "réponse de l'API trop grande ({n} octets)"),
            RefusRelease::JsonInvalide(e) => write!(f, "réponse de l'API invalide ({e})"),
            RefusRelease::Brouillon => f.write_str("la release est un brouillon"),
            RefusRelease::Preversion => f.write_str("la release est une préversion"),
            RefusRelease::EtiquetteInvalide(t) => write!(f, "étiquette de release non conforme ({t:?})"),
            RefusRelease::FichierAbsent(n) => write!(f, "fichier {n} absent de la release"),
            RefusRelease::FichierEnDouble(n) => write!(f, "fichier {n} présent plusieurs fois"),
            RefusRelease::EtatFichier(e) => write!(f, "fichier joint dans l'état {e:?} (attendu : uploaded)"),
            RefusRelease::AdresseInattendue => f.write_str("adresse de téléchargement inattendue"),
            RefusRelease::Taille(t) => write!(
                f,
                "taille annoncée {t} octets hors des bornes ({TAILLE_MIN_EXE} à {TAILLE_MAX_EXE})"
            ),
            RefusRelease::Empreinte => f.write_str("empreinte SHA-256 absente ou invalide"),
        }
    }
}

/// `sha256:` + 64 chiffres hexadécimaux MINUSCULES -> octets.
pub fn analyser_empreinte(digest: &str) -> Option<[u8; 32]> {
    let hex = digest.strip_prefix("sha256:")?.as_bytes();
    if hex.len() != 64 {
        return None;
    }
    let chiffre = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    let mut sortie = [0u8; 32];
    for (i, octet) in sortie.iter_mut().enumerate() {
        *octet = (chiffre(hex[2 * i])? << 4) | chiffre(hex[2 * i + 1])?;
    }
    Some(sortie)
}

/// Empreinte en hexadécimal minuscule (journal).
pub fn hex(octets: &[u8]) -> String {
    octets.iter().map(|o| format!("{o:02x}")).collect()
}

/// Booléen obligatoire du JSON (absent ou d'un autre type : invalide).
fn booleen(objet: &Value, cle: &str) -> Result<bool, RefusRelease> {
    objet
        .get(cle)
        .and_then(Value::as_bool)
        .ok_or_else(|| RefusRelease::JsonInvalide(format!("champ {cle} absent ou non booléen")))
}

/// Valide la réponse de l'API (voir l'en-tête pour l'ordre des contrôles).
pub fn analyser_release(json: &[u8]) -> Result<Release, RefusRelease> {
    if json.len() > TAILLE_MAX_JSON {
        return Err(RefusRelease::JsonTropGrand(json.len()));
    }
    let racine: Value = serde_json::from_slice(json).map_err(|e| RefusRelease::JsonInvalide(e.to_string()))?;
    if !racine.is_object() {
        return Err(RefusRelease::JsonInvalide("objet attendu".to_string()));
    }
    // Lus avant tout autre contrôle : un JSON sans ces champs est invalide.
    let draft = booleen(&racine, "draft")?;
    let prerelease = booleen(&racine, "prerelease")?;
    let tag = racine
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or_else(|| RefusRelease::JsonInvalide("champ tag_name absent".to_string()))?;
    let fichiers = racine
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(|| RefusRelease::JsonInvalide("champ assets absent".to_string()))?;
    if draft {
        return Err(RefusRelease::Brouillon);
    }
    if prerelease {
        return Err(RefusRelease::Preversion);
    }
    let version = Version::depuis_tag(tag).ok_or_else(|| RefusRelease::EtiquetteInvalide(tag.to_string()))?;
    let nom = nom_fichier(version);
    let mut candidats = fichiers
        .iter()
        .filter(|f| f.get("name").and_then(Value::as_str) == Some(nom.as_str()));
    let fichier = candidats.next().ok_or_else(|| RefusRelease::FichierAbsent(nom.clone()))?;
    if candidats.next().is_some() {
        return Err(RefusRelease::FichierEnDouble(nom));
    }
    let etat = fichier.get("state").and_then(Value::as_str).unwrap_or("");
    if etat != "uploaded" {
        return Err(RefusRelease::EtatFichier(etat.chars().take(40).collect()));
    }
    let adresse = fichier.get("browser_download_url").and_then(Value::as_str).unwrap_or("");
    if adresse.as_bytes() != adresse_attendue(version).as_bytes() {
        return Err(RefusRelease::AdresseInattendue);
    }
    let url = UrlHttps::analyser(adresse, &[HOTE_TELECHARGEMENT]).map_err(|_| RefusRelease::AdresseInattendue)?;
    let taille = fichier.get("size").and_then(Value::as_u64).ok_or(RefusRelease::Taille(0))?;
    if !(TAILLE_MIN_EXE..=TAILLE_MAX_EXE).contains(&taille) {
        return Err(RefusRelease::Taille(taille));
    }
    let sha256 = fichier
        .get("digest")
        .and_then(Value::as_str)
        .and_then(analyser_empreinte)
        .ok_or(RefusRelease::Empreinte)?;
    Ok(Release { version, nom, url, taille, sha256 })
}

/// Vrai si la release doit être proposée à la version `courante`.
pub fn a_proposer(release: &Release, courante: Version) -> bool {
    proposable(release.version, courante)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Copie du JSON réel de l'API (release v0.6.2), sans les objets
    /// `author`/`uploader` (inutiles).
    const REEL: &str = include_str!("donnees_test/latest-v0.6.2.json");

    fn reel() -> Value {
        serde_json::from_str(REEL).expect("fixture")
    }

    fn analyser_valeur(v: &Value) -> Result<Release, RefusRelease> {
        analyser_release(v.to_string().as_bytes())
    }

    /// Fichier joint de la fixture (modifiable).
    fn fichier(v: &mut Value) -> &mut Value {
        &mut v["assets"][0]
    }

    #[test]
    fn json_reel() {
        let r = analyser_release(REEL.as_bytes()).expect("release valide");
        assert_eq!(r.version, Version::new(0, 6, 2));
        assert_eq!(r.nom, "rustpiz-v0.6.2-windows-x64.exe");
        assert_eq!(r.taille, 3_918_848);
        assert_eq!(hex(&r.sha256), "8eb8a61d4523021ffc7af1ece1a69f9b57c888ec9768cbd45f5c270cb8097dd6");
        assert_eq!(r.url.hote(), "github.com");
        assert_eq!(r.url.chemin(), "/Amethystedev/RustPiz/releases/download/v0.6.2/rustpiz-v0.6.2-windows-x64.exe");
        // Proposée seulement à une version plus ancienne.
        assert!(a_proposer(&r, Version::new(0, 6, 1)));
        assert!(!a_proposer(&r, Version::new(0, 6, 2)));
        assert!(!a_proposer(&r, Version::new(0, 7, 9)));
        assert!(!a_proposer(&r, Version::new(0, 8, 0)));
    }

    #[test]
    fn chaque_refus() {
        let modifie = |f: &dyn Fn(&mut Value)| {
            let mut v = reel();
            f(&mut v);
            analyser_valeur(&v)
        };
        assert!(matches!(analyser_release(b"{"), Err(RefusRelease::JsonInvalide(_))));
        assert!(matches!(analyser_release(b"[]"), Err(RefusRelease::JsonInvalide(_))));
        assert!(matches!(analyser_release(b""), Err(RefusRelease::JsonInvalide(_))));
        let enorme = vec![b' '; TAILLE_MAX_JSON + 1];
        assert_eq!(analyser_release(&enorme), Err(RefusRelease::JsonTropGrand(TAILLE_MAX_JSON + 1)));
        for cle in ["draft", "prerelease", "tag_name", "assets"] {
            let r = modifie(&|v| {
                v.as_object_mut().expect("objet").remove(cle);
            });
            assert!(matches!(r, Err(RefusRelease::JsonInvalide(_))), "{cle}");
        }
        assert!(matches!(modifie(&|v| v["draft"] = Value::from("false")), Err(RefusRelease::JsonInvalide(_))));
        assert_eq!(modifie(&|v| v["draft"] = Value::from(true)), Err(RefusRelease::Brouillon));
        assert_eq!(modifie(&|v| v["prerelease"] = Value::from(true)), Err(RefusRelease::Preversion));
        // Brouillon contrôlé avant l'étiquette.
        assert_eq!(
            modifie(&|v| {
                v["draft"] = Value::from(true);
                v["tag_name"] = Value::from("n'importe quoi");
            }),
            Err(RefusRelease::Brouillon)
        );
        for tag in ["0.6.2", "V0.6.2", "v0.6.2-rc1", "v0.06.2", "v0.6", ""] {
            assert_eq!(
                modifie(&|v| v["tag_name"] = Value::from(tag)),
                Err(RefusRelease::EtiquetteInvalide(tag.to_string())),
                "{tag}"
            );
        }
        // Étiquette plus récente sans le fichier correspondant.
        assert_eq!(
            modifie(&|v| v["tag_name"] = Value::from("v0.8.1")),
            Err(RefusRelease::FichierAbsent("rustpiz-v0.8.1-windows-x64.exe".into()))
        );
        assert!(matches!(modifie(&|v| v["assets"] = Value::Array(vec![])), Err(RefusRelease::FichierAbsent(_))));
        assert!(matches!(
            modifie(&|v| fichier(v)["name"] = Value::from("RustPiz-v0.6.2-windows-x64.exe")),
            Err(RefusRelease::FichierAbsent(_))
        ));
        assert!(matches!(
            modifie(&|v| {
                let copie = v["assets"][0].clone();
                v["assets"].as_array_mut().expect("tableau").push(copie);
            }),
            Err(RefusRelease::FichierEnDouble(_))
        ));
        // Un autre fichier joint ne gêne pas.
        let r = modifie(&|v| {
            let mut autre = v["assets"][0].clone();
            autre["name"] = Value::from("LISEZMOI.txt");
            autre["size"] = Value::from(3);
            v["assets"].as_array_mut().expect("tableau").insert(0, autre);
        });
        assert!(r.is_ok(), "{r:?}");
        for etat in ["open", "", "Uploaded"] {
            assert_eq!(modifie(&|v| fichier(v)["state"] = Value::from(etat)), Err(RefusRelease::EtatFichier(etat.into())));
        }
        assert!(matches!(
            modifie(&|v| {
                fichier(v).as_object_mut().expect("objet").remove("state");
            }),
            Err(RefusRelease::EtatFichier(_))
        ));
        let adresse = adresse_attendue(Version::new(0, 6, 2));
        for mauvaise in [
            adresse.replace("https://", "http://"),
            adresse.replace("github.com", "github.com:443"),
            adresse.replace("Amethystedev", "amethystedev"),
            adresse.replace("/v0.6.2/", "/v0.6.1/"),
            format!("{adresse}?x=1"),
            format!("{adresse}#x"),
            format!(" {adresse}"),
            "https://evil.tld/rustpiz-v0.6.2-windows-x64.exe".to_string(),
            String::new(),
        ] {
            assert_eq!(
                modifie(&|v| fichier(v)["browser_download_url"] = Value::from(mauvaise.clone())),
                Err(RefusRelease::AdresseInattendue),
                "{mauvaise}"
            );
        }
        for taille in [0u64, TAILLE_MIN_EXE - 1, TAILLE_MAX_EXE + 1, u64::MAX] {
            assert_eq!(modifie(&|v| fichier(v)["size"] = Value::from(taille)), Err(RefusRelease::Taille(taille)));
        }
        assert!(modifie(&|v| fichier(v)["size"] = Value::from(TAILLE_MIN_EXE)).is_ok());
        assert!(modifie(&|v| fichier(v)["size"] = Value::from(TAILLE_MAX_EXE)).is_ok());
        assert!(matches!(modifie(&|v| fichier(v)["size"] = Value::from(-1)), Err(RefusRelease::Taille(_))));
        assert!(matches!(modifie(&|v| fichier(v)["size"] = Value::from("3918848")), Err(RefusRelease::Taille(_))));
        let bon = "8eb8a61d4523021ffc7af1ece1a69f9b57c888ec9768cbd45f5c270cb8097dd6";
        for digest in [
            Value::Null,
            Value::from(bon),
            Value::from(format!("sha256:{}", bon.to_uppercase())),
            Value::from(format!("sha512:{bon}")),
            Value::from(format!("sha256:{}", &bon[..63])),
            Value::from(format!("sha256:{bon}0")),
            Value::from(format!("sha256:{}g", &bon[..63])),
            Value::from(format!("sha256: {}", &bon[..63])),
            Value::from(42),
        ] {
            assert_eq!(modifie(&|v| fichier(v)["digest"] = digest.clone()), Err(RefusRelease::Empreinte), "{digest}");
        }
        assert_eq!(
            modifie(&|v| {
                fichier(v).as_object_mut().expect("objet").remove("digest");
            }),
            Err(RefusRelease::Empreinte)
        );
        for r in [RefusRelease::Brouillon, RefusRelease::Taille(1), RefusRelease::Empreinte] {
            assert!(!r.to_string().is_empty());
        }
    }

    #[test]
    fn noms_et_adresses() {
        let v = Version::new(0, 8, 0);
        assert_eq!(nom_fichier(v), "rustpiz-v0.8.0-windows-x64.exe");
        assert_eq!(
            adresse_attendue(v),
            "https://github.com/Amethystedev/RustPiz/releases/download/v0.8.0/rustpiz-v0.8.0-windows-x64.exe"
        );
        assert!(UrlHttps::analyser(&adresse_attendue(v), &[HOTE_TELECHARGEMENT]).is_ok());
        assert_eq!(analyser_empreinte(&format!("sha256:{}", "0".repeat(64))), Some([0; 32]));
        assert_eq!(analyser_empreinte(&format!("sha256:{}", "f".repeat(64))), Some([0xFF; 32]));
    }
}
