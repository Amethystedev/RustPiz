//! Protocole de relance après mise à jour (v0.8.0, module PUR : aucun type
//! Windows, testé hors de Windows).
//!
//! CONTRAT : l'ANCIENNE instance lance la NOUVELLE avec
//!
//! ```text
//! --rustpiz-relance-maj proto=1 pid=N creation=N jeton=<32 hex> de=X.Y.Z vers=X.Y.Z
//!     mode=cible|ailleurs vol=<hex> idx=<hex> [pvol=<hex> pidx=<hex>] [ancien=<chemin>]
//! ```
//!
//! (un argument par paire `clé=valeur`, coupée au PREMIER `=` : un chemin
//! peut contenir `=` et des espaces). Le drapeau contient
//! « --rustpiz-relance » : l'anti-boucle de la v0.7.2 (aucune installation
//! par la vérification au lancement) s'applique sans autre code.
//!
//! Règles d'analyse : clé unique, clé inconnue ou manquante = refus,
//! `proto` absent, nul ou > [`PROTO_MAX`] = refus ; `vers` == version
//! courante et `de` < `vers` ; `ancien` présent SI ET SEULEMENT SI
//! `mode=ailleurs` (et accepté par `chemin_ancien_acceptable`) ; `pvol` et
//! `pidx` ensemble ou pas du tout. Refus = arguments invalides = démarrage
//! normal (l'ancienne instance tient le mutex : la nouvelle s'arrête et
//! l'ancienne revient en arrière).
//!
//! Contrat futur : une version N accepte TOUS les protocoles 1..=N ; toute
//! nouvelle clé incrémente `proto` ; aucun protocole n'est jamais retiré.
//! La 0.8.0 émet toujours `proto=1` ([`PROTO_EMIS`]).
//!
//! Échec : l'ancienne instance restaurée est lancée avec
//! `--rustpiz-relance-echec-maj de=X.Y.Z vers=X.Y.Z` (`de` == version
//! courante, `de` < `vers`).

use std::fmt;

use super::decision::chemin_ancien_acceptable;
use crate::maj::version::Version;

/// Drapeau de la relance après mise à jour.
pub const DRAPEAU_RELANCE_MAJ: &str = "--rustpiz-relance-maj";
/// Drapeau de l'instance restaurée après l'échec d'une mise à jour.
pub const DRAPEAU_ECHEC_MAJ: &str = "--rustpiz-relance-echec-maj";
/// Protocole émis par cette version.
pub const PROTO_EMIS: u32 = 1;
/// Protocole le plus récent compris par cette version.
pub const PROTO_MAX: u32 = 1;
/// Longueur du jeton (chiffres hexadécimaux minuscules).
pub const LONGUEUR_JETON: usize = 32;

/// Emplacement de l'ancienne instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// L'ancienne tournait depuis `C:\scripts\RustPiz.exe`.
    Cible,
    /// L'ancienne tournait ailleurs (son exécutable est dans `ancien`).
    Ailleurs,
}

impl Mode {
    fn texte(self) -> &'static str {
        match self {
            Mode::Cible => "cible",
            Mode::Ailleurs => "ailleurs",
        }
    }
}

/// Identité de fichier transmise (volume, index 128 bits).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdFichier {
    pub volume: u64,
    pub index: u128,
}

impl IdFichier {
    /// Depuis l'identité relevée par `fichiers.rs` : identifiant 128 bits
    /// (`FileIdInfo` : numéro de série 64 bits, `FILE_ID_128` lu en petit
    /// boutiste) s'il existe, sinon volume 32 bits et index 64 bits. Les deux
    /// instances relèvent l'identité de la même façon (même système de
    /// fichiers) : les valeurs sont comparables.
    pub fn depuis_parties(volume: u32, index: u64, etendue: Option<(u64, [u8; 16])>) -> IdFichier {
        match etendue {
            Some((serie, id)) => IdFichier { volume: serie, index: u128::from_le_bytes(id) },
            None => IdFichier { volume: u64::from(volume), index: u128::from(index) },
        }
    }
}

/// Arguments de la relance après mise à jour (protocole 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgumentsMaj {
    /// Protocole reçu (1..=[`PROTO_MAX`]).
    pub proto: u32,
    /// Ancien processus.
    pub pid: u32,
    /// Date de création de l'ancien processus (FILETIME).
    pub creation: u64,
    /// Jeton des événements `Local\RustPiz.MAJ.<jeton>.<1|2>`.
    pub jeton: String,
    pub de: Version,
    pub vers: Version,
    pub mode: Mode,
    /// Identité de l'ancien exécutable (`vol`, `idx`).
    pub ancien_id: IdFichier,
    /// Identité de `RustPiz.exe.precedent` (`pvol`, `pidx`), si une cible a
    /// été mise de côté.
    pub precedent_id: Option<IdFichier>,
    /// Chemin de l'ancien exécutable (mode « ailleurs » seulement).
    pub ancien: Option<String>,
}

/// Arguments de l'instance restaurée après l'échec d'une mise à jour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArgumentsEchecMaj {
    pub de: Version,
    pub vers: Version,
}

/// Raison du refus des arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefusProtocole {
    SansSeparateur(usize),
    CleEnDouble(String),
    CleInconnue(String),
    CleManquante(&'static str),
    Proto,
    Valeur(&'static str),
    Versions,
    AncienIncoherent,
}

impl fmt::Display for RefusProtocole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RefusProtocole::SansSeparateur(i) => write!(f, "argument n° {i} sans « = »"),
            RefusProtocole::CleEnDouble(c) => write!(f, "clé « {c} » en double"),
            RefusProtocole::CleInconnue(c) => write!(f, "clé « {c} » inconnue"),
            RefusProtocole::CleManquante(c) => write!(f, "clé « {c} » manquante"),
            RefusProtocole::Proto => write!(f, "protocole absent ou non pris en charge (1 à {PROTO_MAX})"),
            RefusProtocole::Valeur(c) => write!(f, "valeur de « {c} » invalide"),
            RefusProtocole::Versions => f.write_str("versions incohérentes avec cet exécutable"),
            RefusProtocole::AncienIncoherent => {
                f.write_str("chemin de l'ancien exécutable absent, en trop ou refusé")
            }
        }
    }
}

/// Clés du protocole 1.
const CLES_PROTO_1: [&str; 12] =
    ["proto", "pid", "creation", "jeton", "de", "vers", "mode", "vol", "idx", "pvol", "pidx", "ancien"];

/// Paires `clé=valeur` (coupure au premier `=`, clés uniques).
fn paires(args: &[String]) -> Result<Vec<(&str, &str)>, RefusProtocole> {
    let mut resultat: Vec<(&str, &str)> = Vec::with_capacity(args.len());
    for (i, a) in args.iter().enumerate() {
        let (cle, valeur) = a.split_once('=').ok_or(RefusProtocole::SansSeparateur(i + 1))?;
        if resultat.iter().any(|(c, _)| *c == cle) {
            return Err(RefusProtocole::CleEnDouble(cle.chars().take(32).collect()));
        }
        resultat.push((cle, valeur));
    }
    Ok(resultat)
}

/// Entier décimal strict (chiffres ASCII, sans zéro de tête).
fn decimal<T: std::str::FromStr>(t: &str) -> Option<T> {
    let o = t.as_bytes();
    if o.is_empty() || !o.iter().all(u8::is_ascii_digit) || (o.len() > 1 && o[0] == b'0') {
        return None;
    }
    t.parse().ok()
}

/// Hexadécimal minuscule canonique (sans zéro de tête, au plus `max`
/// chiffres).
fn hex_canonique(t: &str, max: usize) -> Option<u128> {
    let o = t.as_bytes();
    if o.is_empty() || o.len() > max || !o.iter().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    if o.len() > 1 && o[0] == b'0' {
        return None;
    }
    u128::from_str_radix(t, 16).ok()
}

/// Vrai si `jeton` est formé de 32 chiffres hexadécimaux minuscules.
pub fn jeton_valide(jeton: &str) -> bool {
    jeton.len() == LONGUEUR_JETON && jeton.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

/// Jeton (32 chiffres hexadécimaux minuscules) formé de 16 octets aléatoires.
pub fn jeton_depuis_octets(octets: &[u8; 16]) -> String {
    octets.iter().map(|o| format!("{o:02x}")).collect()
}

/// Nom de l'événement n° `n` (1 : « arguments reconnus, je t'attends » ;
/// 2 : « démarrage complet »).
pub fn nom_evenement(jeton: &str, n: u8) -> String {
    format!(r"Local\RustPiz.MAJ.{jeton}.{n}")
}

/// Analyse les arguments qui SUIVENT [`DRAPEAU_RELANCE_MAJ`] ; `courante` :
/// version de cet exécutable.
pub fn analyser_maj(args: &[String], courante: Version) -> Result<ArgumentsMaj, RefusProtocole> {
    let paires = paires(args)?;
    let valeur = |cle: &'static str| paires.iter().find(|(c, _)| *c == cle).map(|(_, v)| *v);
    // Protocole d'abord : il détermine l'ensemble des clés admises.
    let proto = valeur("proto").and_then(decimal::<u32>).ok_or(RefusProtocole::Proto)?;
    if proto == 0 || proto > PROTO_MAX {
        return Err(RefusProtocole::Proto);
    }
    // proto == 1 : seul ensemble connu (les suivants l'étendront).
    if let Some((c, _)) = paires.iter().find(|(c, _)| !CLES_PROTO_1.contains(c)) {
        return Err(RefusProtocole::CleInconnue(c.chars().take(32).collect()));
    }
    let requise = |cle: &'static str| valeur(cle).ok_or(RefusProtocole::CleManquante(cle));
    let pid = decimal::<u32>(requise("pid")?).filter(|&p| p > 0).ok_or(RefusProtocole::Valeur("pid"))?;
    let creation = decimal::<u64>(requise("creation")?).ok_or(RefusProtocole::Valeur("creation"))?;
    let jeton = requise("jeton")?;
    if !jeton_valide(jeton) {
        return Err(RefusProtocole::Valeur("jeton"));
    }
    let de = Version::analyser(requise("de")?).ok_or(RefusProtocole::Valeur("de"))?;
    let vers = Version::analyser(requise("vers")?).ok_or(RefusProtocole::Valeur("vers"))?;
    let mode = match requise("mode")? {
        "cible" => Mode::Cible,
        "ailleurs" => Mode::Ailleurs,
        _ => return Err(RefusProtocole::Valeur("mode")),
    };
    let volume = |cle: &'static str, t: &str| {
        hex_canonique(t, 16).map(|v| v as u64).ok_or(RefusProtocole::Valeur(cle))
    };
    let index = |cle: &'static str, t: &str| hex_canonique(t, 32).ok_or(RefusProtocole::Valeur(cle));
    let ancien_id = IdFichier { volume: volume("vol", requise("vol")?)?, index: index("idx", requise("idx")?)? };
    let precedent_id = match (valeur("pvol"), valeur("pidx")) {
        (None, None) => None,
        (Some(v), Some(i)) => Some(IdFichier { volume: volume("pvol", v)?, index: index("pidx", i)? }),
        (None, Some(_)) => return Err(RefusProtocole::CleManquante("pvol")),
        (Some(_), None) => return Err(RefusProtocole::CleManquante("pidx")),
    };
    if vers != courante || de >= vers {
        return Err(RefusProtocole::Versions);
    }
    let ancien = match (mode, valeur("ancien")) {
        (Mode::Ailleurs, Some(chemin)) if chemin_ancien_acceptable(chemin) => Some(chemin.to_string()),
        (Mode::Cible, None) => None,
        _ => return Err(RefusProtocole::AncienIncoherent),
    };
    Ok(ArgumentsMaj { proto, pid, creation, jeton: jeton.to_string(), de, vers, mode, ancien_id, precedent_id, ancien })
}

/// Ligne de commande complète (drapeau compris) de la relance ; émet
/// toujours [`PROTO_EMIS`] (le champ `proto` de `a` est ignoré).
pub fn arguments_maj(a: &ArgumentsMaj) -> Vec<String> {
    let mut v = vec![
        DRAPEAU_RELANCE_MAJ.to_string(),
        format!("proto={PROTO_EMIS}"),
        format!("pid={}", a.pid),
        format!("creation={}", a.creation),
        format!("jeton={}", a.jeton),
        format!("de={}", a.de),
        format!("vers={}", a.vers),
        format!("mode={}", a.mode.texte()),
        format!("vol={:x}", a.ancien_id.volume),
        format!("idx={:x}", a.ancien_id.index),
    ];
    if let Some(p) = a.precedent_id {
        v.push(format!("pvol={:x}", p.volume));
        v.push(format!("pidx={:x}", p.index));
    }
    if let Some(chemin) = &a.ancien {
        v.push(format!("ancien={chemin}"));
    }
    v
}

/// Analyse les arguments qui SUIVENT [`DRAPEAU_ECHEC_MAJ`].
pub fn analyser_echec_maj(args: &[String], courante: Version) -> Result<ArgumentsEchecMaj, RefusProtocole> {
    let paires = paires(args)?;
    if let Some((c, _)) = paires.iter().find(|(c, _)| *c != "de" && *c != "vers") {
        return Err(RefusProtocole::CleInconnue(c.chars().take(32).collect()));
    }
    let valeur = |cle: &'static str| {
        paires.iter().find(|(c, _)| *c == cle).map(|(_, v)| *v).ok_or(RefusProtocole::CleManquante(cle))
    };
    let de = Version::analyser(valeur("de")?).ok_or(RefusProtocole::Valeur("de"))?;
    let vers = Version::analyser(valeur("vers")?).ok_or(RefusProtocole::Valeur("vers"))?;
    if de != courante || de >= vers {
        return Err(RefusProtocole::Versions);
    }
    Ok(ArgumentsEchecMaj { de, vers })
}

/// Ligne de commande complète (drapeau compris) de l'instance restaurée.
pub fn arguments_echec_maj(a: &ArgumentsEchecMaj) -> Vec<String> {
    vec![DRAPEAU_ECHEC_MAJ.to_string(), format!("de={}", a.de), format!("vers={}", a.vers)]
}

#[cfg(test)]
mod tests {
    use super::super::decision::{
        analyser_arguments, arguments_relance, contient_drapeau_relance, AnalyseArguments, ArgumentsRelance,
    };
    use super::*;

    const V080: Version = Version::new(0, 8, 0);
    const V081: Version = Version::new(0, 8, 1);

    fn exemple(mode: Mode) -> ArgumentsMaj {
        ArgumentsMaj {
            proto: 1,
            pid: 4242,
            creation: 133_000_000_000_000_000,
            jeton: "0123456789abcdef0123456789abcdef".to_string(),
            de: V080,
            vers: V081,
            mode,
            ancien_id: IdFichier { volume: 0xC0FF_EE00, index: 0x1234_5678_9abc_def0_0011_2233_4455_6677 },
            precedent_id: (mode == Mode::Cible)
                .then_some(IdFichier { volume: 0xC0FF_EE00, index: 0x1234_5678_9abc_def0_0011_2233_4455_6677 }),
            ancien: (mode == Mode::Ailleurs)
                .then(|| r"D:\Mes Téléchargements\rustpiz v0.8.0 a=b.exe".to_string()),
        }
    }

    fn sans_drapeau(v: &[String]) -> &[String] {
        &v[1..]
    }

    #[test]
    fn aller_retour() {
        for mode in [Mode::Cible, Mode::Ailleurs] {
            let a = exemple(mode);
            let ligne = arguments_maj(&a);
            assert_eq!(ligne[0], DRAPEAU_RELANCE_MAJ);
            assert_eq!(analyser_maj(sans_drapeau(&ligne), V081), Ok(a.clone()));
            assert_eq!(analyser_arguments(&ligne, V081), AnalyseArguments::RelanceMaj(a.clone()));
            assert!(contient_drapeau_relance(&ligne));
        }
        // Chemin avec espaces et « = » : coupure au premier « = ».
        let a = exemple(Mode::Ailleurs);
        let ligne = arguments_maj(&a);
        assert!(ligne.iter().any(|x| x == r"ancien=D:\Mes Téléchargements\rustpiz v0.8.0 a=b.exe"));
        // Sans pvol/pidx, identités nulles.
        let mut b = exemple(Mode::Ailleurs);
        b.precedent_id = None;
        b.ancien_id = IdFichier { volume: 0, index: 0 };
        let ligne = arguments_maj(&b);
        assert!(ligne.contains(&"vol=0".to_string()) && ligne.contains(&"idx=0".to_string()));
        assert_eq!(analyser_maj(sans_drapeau(&ligne), V081), Ok(b));
        // Maximums.
        let mut c = exemple(Mode::Cible);
        c.ancien_id = IdFichier { volume: u64::MAX, index: u128::MAX };
        assert_eq!(analyser_maj(sans_drapeau(&arguments_maj(&c)), V081), Ok(c));
    }

    fn remplacer(ligne: &[String], cle: &str, nouvelle: Option<&str>) -> Vec<String> {
        let mut v: Vec<String> = ligne[1..].iter().filter(|a| !a.starts_with(&format!("{cle}="))).cloned().collect();
        if let Some(n) = nouvelle {
            v.push(n.to_string());
        }
        v
    }

    #[test]
    fn refus() {
        let cible = arguments_maj(&exemple(Mode::Cible));
        let ailleurs = arguments_maj(&exemple(Mode::Ailleurs));
        let r = |args: Vec<String>| analyser_maj(&args, V081);
        assert_eq!(r(remplacer(&cible, "proto", None)), Err(RefusProtocole::Proto));
        for p in ["proto=0", "proto=2", "proto=01", "proto=", "proto=x", "proto=-1"] {
            assert_eq!(r(remplacer(&cible, "proto", Some(p))), Err(RefusProtocole::Proto), "{p}");
        }
        assert_eq!(r(remplacer(&cible, "zzz", Some("zzz=1"))), Err(RefusProtocole::CleInconnue("zzz".into())));
        assert_eq!(r(remplacer(&cible, "x", Some("PID=1"))), Err(RefusProtocole::CleInconnue("PID".into())));
        assert_eq!(r(remplacer(&cible, "x", Some("pid=4242"))), Err(RefusProtocole::CleEnDouble("pid".into())));
        assert_eq!(r(remplacer(&cible, "x", Some("sans_egal"))), Err(RefusProtocole::SansSeparateur(cible.len())));
        for cle in ["pid", "creation", "jeton", "de", "vers", "mode", "vol", "idx"] {
            assert_eq!(r(remplacer(&cible, cle, None)), Err(RefusProtocole::CleManquante(cle_statique(cle))), "{cle}");
        }
        assert_eq!(r(remplacer(&cible, "pvol", None)), Err(RefusProtocole::CleManquante("pvol")));
        assert_eq!(r(remplacer(&cible, "pidx", None)), Err(RefusProtocole::CleManquante("pidx")));
        let valeurs: &[(&str, &str)] = &[
            ("pid", "pid=0"),
            ("pid", "pid=-1"),
            ("pid", "pid=4294967296"),
            ("pid", "pid=042"),
            ("creation", "creation=x"),
            ("creation", "creation=18446744073709551616"),
            ("jeton", "jeton=0123456789ABCDEF0123456789abcdef"),
            ("jeton", "jeton=0123456789abcdef0123456789abcde"),
            ("jeton", "jeton=0123456789abcdef0123456789abcdef0"),
            ("jeton", "jeton=g123456789abcdef0123456789abcdef"),
            ("de", "de=0.8"),
            ("vers", "vers=v0.8.1"),
            ("mode", "mode=Cible"),
            ("mode", "mode="),
            ("vol", "vol=0x1"),
            ("vol", "vol=00"),
            ("vol", "vol=ABC"),
            ("vol", "vol=11112222333344445"),
            ("idx", "idx="),
            ("idx", "idx=111122223333444455556666777788889"),
            ("pvol", "pvol=-1"),
            ("pidx", "pidx=z"),
        ];
        for (cle, valeur) in valeurs {
            assert_eq!(r(remplacer(&cible, cle, Some(valeur))), Err(RefusProtocole::Valeur(cle_statique(cle))), "{valeur}");
        }
        // Versions : vers == courante, de < vers.
        assert_eq!(analyser_maj(&cible[1..], V080), Err(RefusProtocole::Versions));
        assert_eq!(analyser_maj(&cible[1..], Version::new(0, 8, 2)), Err(RefusProtocole::Versions));
        assert_eq!(r(remplacer(&cible, "de", Some("de=0.8.1"))), Err(RefusProtocole::Versions));
        assert_eq!(r(remplacer(&cible, "de", Some("de=0.9.0"))), Err(RefusProtocole::Versions));
        // ancien présent ssi mode=ailleurs, chemin acceptable.
        assert_eq!(r(remplacer(&cible, "ancien", Some(r"ancien=C:\a.exe"))), Err(RefusProtocole::AncienIncoherent));
        assert_eq!(r(remplacer(&ailleurs, "ancien", None)), Err(RefusProtocole::AncienIncoherent));
        for mauvais in [r"ancien=relatif.exe", r"ancien=C:\a\..\b.exe", r"ancien=\\?\C:\a.exe", "ancien=", r"ancien=C:\a.txt"] {
            assert_eq!(r(remplacer(&ailleurs, "ancien", Some(mauvais))), Err(RefusProtocole::AncienIncoherent), "{mauvais}");
        }
        // Vus par l'analyse générale : invalides (démarrage normal), drapeau présent.
        let mut ligne = cible.clone();
        ligne.push("zzz=1".into());
        assert!(matches!(analyser_arguments(&ligne, V081), AnalyseArguments::Invalide(_)));
        assert!(contient_drapeau_relance(&ligne));
        assert!(matches!(analyser_arguments(&cible, V080), AnalyseArguments::Invalide(_)));
        let seul = vec![DRAPEAU_RELANCE_MAJ.to_string()];
        assert!(matches!(analyser_arguments(&seul, V081), AnalyseArguments::Invalide(_)));
        for r in [RefusProtocole::Proto, RefusProtocole::Versions, RefusProtocole::AncienIncoherent] {
            assert!(!r.to_string().is_empty());
        }
    }

    fn cle_statique(c: &str) -> &'static str {
        CLES_PROTO_1.iter().find(|k| **k == c).copied().expect("clé connue")
    }

    #[test]
    fn echec_maj() {
        let e = ArgumentsEchecMaj { de: V080, vers: V081 };
        let ligne = arguments_echec_maj(&e);
        assert_eq!(ligne, vec![DRAPEAU_ECHEC_MAJ.to_string(), "de=0.8.0".into(), "vers=0.8.1".into()]);
        assert_eq!(analyser_echec_maj(&ligne[1..], V080), Ok(e));
        assert_eq!(analyser_arguments(&ligne, V080), AnalyseArguments::EchecMaj(e));
        assert!(contient_drapeau_relance(&ligne));
        let r = |args: &[&str], courante| {
            analyser_echec_maj(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>(), courante)
        };
        assert_eq!(analyser_echec_maj(&ligne[1..], V081), Err(RefusProtocole::Versions));
        assert_eq!(r(&["de=0.8.0", "vers=0.8.0"], V080), Err(RefusProtocole::Versions));
        assert_eq!(r(&["de=0.8.0", "vers=0.7.9"], V080), Err(RefusProtocole::Versions));
        assert_eq!(r(&["de=0.8.0"], V080), Err(RefusProtocole::CleManquante("vers")));
        assert_eq!(r(&["vers=0.8.1"], V080), Err(RefusProtocole::CleManquante("de")));
        assert_eq!(r(&["de=0.8.0", "vers=0.8.1", "x=1"], V080), Err(RefusProtocole::CleInconnue("x".into())));
        assert_eq!(r(&["de=0.8.0", "de=0.8.0", "vers=0.8.1"], V080), Err(RefusProtocole::CleEnDouble("de".into())));
        assert_eq!(r(&["de=0.8", "vers=0.8.1"], V080), Err(RefusProtocole::Valeur("de")));
        assert!(matches!(analyser_arguments(&ligne, V081), AnalyseArguments::Invalide(_)));
    }

    #[test]
    fn formes_0_7_1_toujours_reconnues() {
        let a = ArgumentsRelance { pid: 7, creation: 8, ancien: r"C:\Users\x\rustpiz.exe".to_string() };
        let ligne = arguments_relance(&a);
        assert_eq!(analyser_arguments(&ligne, V080), AnalyseArguments::Relance(a));
        // Les nouveaux drapeaux ne sont pas pris pour l'ancien, ni l'inverse.
        let mut faux = ligne.to_vec();
        faux[0] = DRAPEAU_RELANCE_MAJ.to_string();
        assert!(matches!(analyser_arguments(&faux, V080), AnalyseArguments::Invalide(_)));
        assert!(contient_drapeau_relance(&faux));
    }

    #[test]
    fn identite_depuis_ses_parties() {
        assert_eq!(IdFichier::depuis_parties(7, 9, None), IdFichier { volume: 7, index: 9 });
        let mut id = [0u8; 16];
        id[0] = 0x34;
        id[1] = 0x12;
        id[15] = 0x80;
        let e = IdFichier::depuis_parties(7, 9, Some((0xAABB_CCDD_EEFF_0011, id)));
        assert_eq!(e.volume, 0xAABB_CCDD_EEFF_0011);
        assert_eq!(e.index, 0x8000_0000_0000_0000_0000_0000_0000_1234);
        // Aller-retour par le protocole.
        let mut a = exemple(Mode::Cible);
        a.ancien_id = e;
        assert_eq!(analyser_maj(sans_drapeau(&arguments_maj(&a)), V081).map(|x| x.ancien_id), Ok(e));
    }

    #[test]
    fn jetons_et_evenements() {
        let j = jeton_depuis_octets(&[0xAB; 16]);
        assert_eq!(j, "ab".repeat(16));
        assert!(jeton_valide(&j));
        assert!(!jeton_valide(&j.to_uppercase()));
        assert!(!jeton_valide(&j[1..]));
        assert_eq!(nom_evenement(&j, 1), format!(r"Local\RustPiz.MAJ.{j}.1"));
        assert_eq!(nom_evenement(&j, 2), format!(r"Local\RustPiz.MAJ.{j}.2"));
    }
}
