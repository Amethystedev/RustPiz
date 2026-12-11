//! Traduction des textes affichés (logique pure : aucun type Win32).
//!
//! L'anglais est la référence. Les fichiers `langues/<code>.json` du dépôt
//! (objets JSON « clé : texte ») sont embarqués dans l'exécutable ; un
//! fichier de même nom dans `%APPDATA%\RustPiz\langues\` les complète ou les
//! remplace. Une clé absente de la langue choisie prend le texte anglais.
//!
//! Un texte traduit n'est jamais une chaîne de format, un chemin ni une URL :
//! les variables `{nom}` sont remplacées en une seule passe par [`tv`].
//! Un texte d'un fichier externe dont les variables diffèrent de la
//! référence anglaise embarquée est ignoré.

use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::Path;
use std::sync::{OnceLock, RwLock};

/// Valeur de `langue` (config.toml) : suivre la langue de Windows.
pub const AUTO: &str = "auto";
/// Langue de référence et de repli.
const REFERENCE: &str = "en";
/// Fichiers embarqués.
const EMBARQUEES: [(&str, &str); 2] = [
    ("en", include_str!("../langues/en.json")),
    ("fr", include_str!("../langues/fr.json")),
];
/// Clé du nom d'une langue, écrit dans cette langue.
const CLE_NOM: &str = "langue.nom";
/// Taille maximale d'un fichier externe (octets).
pub const TAILLE_MAX: u64 = 256 * 1024;
/// Nombre maximal de fichiers externes examinés.
const FICHIERS_MAX: usize = 100;

type Table = HashMap<String, String>;

/// Textes d'une langue, repli anglais déjà fusionné.
pub struct Catalogue {
    code: String,
    textes: Table,
}

impl Catalogue {
    /// Texte de `cle` ; clé inconnue : la clé elle-même (jamais vide).
    pub fn texte(&self, cle: &str) -> String {
        self.textes.get(cle).cloned().unwrap_or_else(|| cle.to_string())
    }
}

/// Noms de périphériques de Windows qui ont la forme d'un code de langue
/// (`con.json` désigne la console, pas un fichier).
const NOMS_RESERVES: [&str; 4] = ["con", "prn", "aux", "nul"];

/// Code de langue admis : `fr`, `ast`, `pt-BR`… (jamais un chemin).
pub fn code_valide(code: &str) -> bool {
    let mut parties = code.split('-');
    let base = parties.next().unwrap_or("");
    let region = parties.next();
    parties.next().is_none()
        && !NOMS_RESERVES.contains(&code)
        && (2..=3).contains(&base.len())
        && base.bytes().all(|b| b.is_ascii_lowercase())
        && region.is_none_or(|r| (2..=4).contains(&r.len()) && r.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// Lit un fichier de langue : objet JSON ; les valeurs qui ne sont pas des
/// textes, ou qui contiennent un caractère de contrôle autre qu'un saut de
/// ligne, sont ignorées. `None` : JSON invalide.
pub fn analyser(contenu: &str) -> Option<BTreeMap<String, String>> {
    let contenu = contenu.strip_prefix('\u{feff}').unwrap_or(contenu);
    let objet: serde_json::Map<String, serde_json::Value> = serde_json::from_str(contenu).ok()?;
    Some(
        objet
            .into_iter()
            .filter_map(|(cle, valeur)| match valeur {
                serde_json::Value::String(s) if !s.chars().any(|c| c.is_control() && c != '\n') => Some((cle, s)),
                _ => None,
            })
            .collect(),
    )
}

/// Variables `{nom}` d'un texte, triées.
pub fn variables(texte: &str) -> Vec<&str> {
    let mut v = Vec::new();
    let mut reste = texte;
    while let Some(debut) = reste.find('{') {
        reste = &reste[debut + 1..];
        let Some(fin) = reste.find('}') else { break };
        let nom = &reste[..fin];
        if !nom.is_empty() && nom.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') {
            v.push(nom);
            reste = &reste[fin + 1..];
        }
    }
    v.sort_unstable();
    v
}

/// Remplace les variables en une seule passe : une valeur contenant `{x}`
/// n'est pas développée ; une variable non fournie reste telle quelle.
pub fn remplacer(modele: &str, valeurs: &[(&str, &str)]) -> String {
    let mut sortie = String::with_capacity(modele.len());
    let mut reste = modele;
    while let Some(debut) = reste.find('{') {
        sortie.push_str(&reste[..debut]);
        reste = &reste[debut..];
        let trouve = valeurs
            .iter()
            .find(|(nom, _)| reste[1..].starts_with(nom) && reste[1 + nom.len()..].starts_with('}'));
        match trouve {
            Some((nom, valeur)) => {
                sortie.push_str(valeur);
                reste = &reste[nom.len() + 2..];
            }
            None => {
                sortie.push('{');
                reste = &reste[1..];
            }
        }
    }
    sortie.push_str(reste);
    sortie
}

/// Texte du fichier embarqué de `code`.
pub fn contenu_embarque(code: &str) -> Option<&'static str> {
    EMBARQUEES.iter().find(|(c, _)| *c == code).map(|(_, contenu)| *contenu)
}

fn embarquee(code: &str) -> Option<BTreeMap<String, String>> {
    contenu_embarque(code).and_then(analyser)
}

/// Fichier externe `<dossier>/<code>.json` (absent, trop gros ou invalide :
/// `None`).
fn externe(dossier: Option<&Path>, code: &str) -> Option<BTreeMap<String, String>> {
    if !code_valide(code) {
        return None;
    }
    let fichier = std::fs::File::open(dossier?.join(format!("{code}.json"))).ok()?;
    let mut contenu = String::new();
    fichier.take(TAILLE_MAX + 1).read_to_string(&mut contenu).ok()?;
    if contenu.len() as u64 > TAILLE_MAX {
        return None;
    }
    analyser(&contenu)
}

/// Langues proposées (code, nom dans la langue), triées par code : les
/// langues embarquées et les fichiers externes valides.
pub fn disponibles(dossier: Option<&Path>) -> Vec<(String, String)> {
    let mut codes: Vec<String> = EMBARQUEES.iter().map(|(c, _)| c.to_string()).collect();
    if let Some(entrees) = dossier.and_then(|d| std::fs::read_dir(d).ok()) {
        for entree in entrees.flatten().take(FICHIERS_MAX) {
            let nom = entree.file_name().to_string_lossy().into_owned();
            if let Some(code) = nom.strip_suffix(".json").filter(|c| code_valide(c)) {
                codes.push(code.to_string());
            }
        }
    }
    codes.sort_unstable();
    codes.dedup();
    codes
        .into_iter()
        .filter_map(|code| {
            let nom = externe(dossier, &code)
                .and_then(|mut t| t.remove(CLE_NOM))
                .or_else(|| embarquee(&code).and_then(|mut t| t.remove(CLE_NOM)))?;
            Some((code, nom))
        })
        .collect()
}

/// Code retenu pour la préférence `preference` (config.toml) et la langue de
/// Windows `systeme` (`fr-FR`…) : la préférence si elle est disponible,
/// sinon la langue de Windows (exacte, puis même langue de base), sinon
/// l'anglais.
pub fn resoudre(preference: &str, systeme: &str, disponibles: &[(String, String)]) -> String {
    let exacte = |voulu: &str| {
        disponibles.iter().map(|(c, _)| c).find(|c| c.eq_ignore_ascii_case(voulu)).cloned()
    };
    let base = systeme.split('-').next().unwrap_or("");
    exacte(preference.trim())
        .or_else(|| exacte(systeme))
        .or_else(|| exacte(base))
        .unwrap_or_else(|| REFERENCE.to_string())
}

/// Ajoute à `textes` les entrées de `couche` dont les variables sont celles
/// de la référence (clé inconnue de la référence : ignorée).
fn superposer(textes: &mut Table, reference: &BTreeMap<String, String>, couche: BTreeMap<String, String>) {
    for (cle, texte) in couche {
        if reference.get(&cle).is_some_and(|r| variables(r) == variables(&texte)) {
            textes.insert(cle, texte);
        }
    }
}

/// Construit le catalogue de `code` : anglais embarqué, anglais externe,
/// langue embarquée, langue externe (le dernier l'emporte).
pub fn charger(code: &str, dossier: Option<&Path>) -> Catalogue {
    let reference = embarquee(REFERENCE).unwrap_or_default();
    let mut textes: Table = reference.clone().into_iter().collect();
    let couches = [
        externe(dossier, REFERENCE),
        (code != REFERENCE).then(|| embarquee(code)).flatten(),
        (code != REFERENCE).then(|| externe(dossier, code)).flatten(),
    ];
    for couche in couches.into_iter().flatten() {
        superposer(&mut textes, &reference, couche);
    }
    Catalogue { code: code.to_string(), textes }
}

fn actif() -> &'static RwLock<Catalogue> {
    static ACTIF: OnceLock<RwLock<Catalogue>> = OnceLock::new();
    ACTIF.get_or_init(|| RwLock::new(charger(REFERENCE, None)))
}

/// Rend `catalogue` actif pour tout le programme ; renvoie vrai si le code de
/// langue a changé.
pub fn activer(catalogue: Catalogue) -> bool {
    let mut courant = actif().write().unwrap_or_else(|e| e.into_inner());
    let change = courant.code != catalogue.code;
    *courant = catalogue;
    change
}

/// Texte traduit de `cle`.
pub fn t(cle: &str) -> String {
    #[cfg(test)]
    {
        test::texte(cle)
    }
    #[cfg(not(test))]
    {
        actif().read().unwrap_or_else(|e| e.into_inner()).texte(cle)
    }
}

/// Texte traduit de `cle`, variables remplacées.
pub fn tv(cle: &str, valeurs: &[(&str, &str)]) -> String {
    remplacer(&t(cle), valeurs)
}

/// Texte affiché ET journalisé : français pour journal.log (c'est ce que
/// donnent `Display` et le déréférencement), langue de l'interface pour
/// l'utilisateur ([`Message::local`]). Les deux sont composés à la création.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    francais: String,
    local: String,
}

impl Message {
    /// Message de la clé `cle`, variables non traduites.
    pub fn nouveau(cle: &str, valeurs: &[(&str, &str)]) -> Self {
        Self { francais: remplacer(&francais(cle), valeurs), local: tv(cle, valeurs) }
    }

    /// Message dont des variables sont elles-mêmes des messages.
    pub fn compose(cle: &str, valeurs: &[(&str, &Message)]) -> Self {
        let fr: Vec<(&str, &str)> = valeurs.iter().map(|(n, m)| (*n, m.francais.as_str())).collect();
        let local: Vec<(&str, &str)> = valeurs.iter().map(|(n, m)| (*n, m.local.as_str())).collect();
        Self { francais: remplacer(&francais(cle), &fr), local: tv(cle, &local) }
    }

    /// Détail technique, identique dans toutes les langues.
    pub fn brut(texte: impl Into<String>) -> Self {
        let francais = texte.into();
        Self { local: francais.clone(), francais }
    }

    /// Texte dans la langue de l'interface.
    pub fn local(&self) -> &str {
        &self.local
    }

    /// Messages mis bout à bout, séparés par `separateur`.
    pub fn joindre(messages: &[Message], separateur: &str) -> Self {
        let coller = |f: fn(&Message) -> &str| messages.iter().map(f).collect::<Vec<_>>().join(separateur);
        Self { francais: coller(|m| &m.francais), local: coller(|m| &m.local) }
    }
}

impl std::ops::Deref for Message {
    type Target = str;

    fn deref(&self) -> &str {
        &self.francais
    }
}

impl std::fmt::Display for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.francais)
    }
}

fn francais(cle: &str) -> String {
    static FRANCAIS: OnceLock<Catalogue> = OnceLock::new();
    FRANCAIS.get_or_init(|| charger("fr", None)).texte(cle)
}

/// Dans les tests, la langue est propre à chaque fil (français par défaut).
#[cfg(test)]
pub mod test {
    use std::cell::RefCell;

    thread_local! {
        static LANGUE: RefCell<&'static str> = const { RefCell::new("fr") };
    }

    pub fn texte(cle: &str) -> String {
        LANGUE.with(|l| super::charger(&l.borrow(), None).texte(cle))
    }

    /// Exécute `f` dans la langue `code`.
    pub fn avec_langue<R>(code: &'static str, f: impl FnOnce() -> R) -> R {
        let avant = LANGUE.with(|l| l.replace(code));
        let r = f();
        LANGUE.with(|l| *l.borrow_mut() = avant);
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tables() -> Vec<(&'static str, BTreeMap<String, String>)> {
        EMBARQUEES.iter().map(|(c, j)| (*c, analyser(j).expect("JSON valide"))).collect()
    }

    #[test]
    fn memes_cles_et_memes_variables() {
        let reference = embarquee("en").expect("en");
        for (code, table) in tables() {
            let a: Vec<&String> = reference.keys().collect();
            let b: Vec<&String> = table.keys().collect();
            assert_eq!(a, b, "{code}");
            for (cle, texte) in &table {
                assert!(!texte.is_empty(), "{code} {cle}");
                assert_eq!(variables(texte), variables(&reference[cle]), "{code} {cle}");
            }
        }
    }

    /// Aucune clé en double (serde_json garderait la dernière en silence).
    #[test]
    fn pas_de_doublon() {
        for ((code, json), (_, table)) in EMBARQUEES.iter().zip(tables()) {
            let lignes = json.lines().filter(|l| l.trim_start().starts_with('"')).count();
            assert_eq!(lignes, table.len(), "{code}");
        }
    }

    #[test]
    fn codes() {
        for c in ["en", "fr", "ast", "pt-BR", "zh-Hans"] {
            assert!(code_valide(c), "{c}");
        }
        for c in ["", "e", "EN", "..", "en/..", "en\\x", "fr-", "fr-FR-x", "con.", "french", "con", "prn", "aux", "nul"] {
            assert!(!code_valide(c), "{c}");
        }
    }

    #[test]
    fn resolution() {
        let d: Vec<(String, String)> = ["en", "fr"].iter().map(|c| (c.to_string(), c.to_string())).collect();
        assert_eq!(resoudre("auto", "fr-FR", &d), "fr");
        assert_eq!(resoudre("auto", "fr-CA", &d), "fr");
        assert_eq!(resoudre("auto", "de-DE", &d), "en");
        assert_eq!(resoudre("auto", "", &d), "en");
        assert_eq!(resoudre("en", "fr-FR", &d), "en");
        assert_eq!(resoudre(" FR ", "en-US", &d), "fr");
        assert_eq!(resoudre("xx", "fr-FR", &d), "fr");
    }

    #[test]
    fn remplacement() {
        assert_eq!(remplacer("a {x} b {y}", &[("x", "{y}"), ("y", "2")]), "a {y} b 2");
        assert_eq!(remplacer("{inconnu} { {x}", &[("x", "1")]), "{inconnu} { 1");
        assert_eq!(variables("{b} {a} { } {Non} {"), ["a", "b"]);
    }

    /// Fichier externe incomplet (plus ancien que l'exe) : externe, puis
    /// embarqué de la même langue.
    #[test]
    fn fichier_externe_partiel() {
        let dossier = std::env::temp_dir().join(format!("rustpiz-langues-partiel-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).expect("dossier");
        std::fs::write(dossier.join("fr.json"), r#"{"tray.quitter":"Sortir"}"#).expect("fr");
        std::fs::write(dossier.join("en.json"), r#"{"tray.parametres":"Prefs","commun.annuler":"Abort"}"#)
            .expect("en");
        let fr = charger("fr", Some(dossier.as_path()));
        let embarque = charger("fr", None);
        assert_eq!(fr.texte("tray.quitter"), "Sortir");
        assert_eq!(fr.texte("tray.parametres"), embarque.texte("tray.parametres"));
        assert_eq!(fr.texte("commun.annuler"), embarque.texte("commun.annuler"));
        assert_eq!(charger("en", Some(dossier.as_path())).texte("tray.parametres"), "Prefs");
        let _ = std::fs::remove_dir_all(&dossier);
    }

    #[test]
    fn fichiers_externes() {
        let dossier = std::env::temp_dir().join(format!("rustpiz-langues-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).expect("dossier");
        std::fs::write(
            dossier.join("de.json"),
            r#"{"langue.nom":"Deutsch","tray.quitter":"Beenden","tray.parametres":"{x}","autre":1,"inconnue":"?"}"#,
        )
        .expect("de");
        std::fs::write(dossier.join("fr.json"), "pas du JSON").expect("fr");
        std::fs::write(dossier.join("it.json"), "{}").expect("it");
        let d = Some(dossier.as_path());
        let codes: Vec<String> = disponibles(d).into_iter().map(|(c, _)| c).collect();
        assert_eq!(codes, ["de", "en", "fr"]);
        let de = charger("de", d);
        assert_eq!(de.texte("tray.quitter"), "Beenden");
        // Variables différentes : anglais. Clé absente : anglais.
        let en = charger("en", None);
        assert_eq!(de.texte("tray.parametres"), en.texte("tray.parametres"));
        assert_eq!(de.texte("commun.annuler"), en.texte("commun.annuler"));
        assert_eq!(de.texte("inconnue"), "inconnue");
        // Fichier externe invalide : copie embarquée.
        assert_eq!(charger("fr", d).texte("tray.quitter"), "Quitter");
        let _ = std::fs::remove_dir_all(&dossier);
    }
}
