//! Décisions PURES de l'installation dans `C:\scripts` et du démarrage
//! automatique (v0.7.1, vérification au lancement v0.7.2) : aucun type
//! Windows, testées hors de Windows.
//!
//! Comparaisons de chemins : les fichiers eux-mêmes sont comparés par leur
//! IDENTITÉ (volume + index, voir `fichiers.rs`) ; ce module ne compare que
//! des TEXTES (valeur de la clé `Run`), sans jamais en déduire qu'un fichier
//! peut être écrasé ou supprimé.

use std::borrow::Cow;
use std::fmt;
use std::io::{self, Read};

use super::protocole::{
    analyser_echec_maj, analyser_maj, ArgumentsEchecMaj, ArgumentsMaj, DRAPEAU_ECHEC_MAJ, DRAPEAU_RELANCE_MAJ,
};
use crate::maj::version::Version;

/// Dossier d'installation imposé.
pub const DOSSIER_CIBLE: &str = r"C:\scripts";
/// Nom de l'exécutable installé.
pub const NOM_CIBLE: &str = "RustPiz.exe";
/// Nom du fichier temporaire de la copie (dans [`DOSSIER_CIBLE`]).
pub const NOM_TEMPORAIRE: &str = "RustPiz.exe.nouveau.tmp";
/// Nom de la valeur des clés `Run` et `StartupApproved\Run`.
pub const NOM_VALEUR_RUN: &str = "RustPiz";
/// Premier argument de l'instance relancée depuis la cible.
pub const DRAPEAU_RELANCE: &str = "--rustpiz-relance";
/// Attente maximale de la fin de l'ancienne instance (nouvelle instance).
pub const ATTENTE_ANCIEN_MS: u32 = 60_000;
/// Attente maximale du mutex d'instance unique (nouvelle instance).
pub const ATTENTE_MUTEX_MS: u32 = 30_000;
/// Attente du mutex quand l'ancienne instance était encore en cours au bout
/// de [`ATTENTE_ANCIEN_MS`] (arrêt très lent, application tierce figée
/// pendant la restauration des fenêtres) : sortir au bout de 30 s pourrait
/// ne plus laisser aucune instance en cours.
pub const ATTENTE_MUTEX_PROLONGEE_MS: u32 = 600_000;
/// Nouvelle vérification de la fin de l'ancienne instance après la prise du
/// mutex (le mutex est abandonné pendant la fin du processus, juste avant
/// que le processus soit signalé).
pub const REVERIFICATION_ANCIEN_MS: u32 = 2_000;
/// Surveillance de la nouvelle instance juste après son lancement : elle
/// attend la fin de l'ancienne et ne doit pas sortir pendant ce délai.
pub const SURVIE_LANCEMENT_MS: u32 = 1_500;
/// Pas de la surveillance de la nouvelle instance.
pub const PAS_SURVIE_MS: u32 = 50;
/// Au-delà (unités UTF-16), un chemin absolu reçoit le préfixe `\\?\` pour
/// les appels Win32 directs (manifeste sans `longPathAware` ; même seuil que
/// la bibliothèque standard de Rust).
pub const SEUIL_CHEMIN_LONG: usize = 248;
/// `ERROR_ACCESS_DENIED`.
pub const CODE_ACCES_REFUSE: u32 = 5;
/// `ERROR_SHARING_VIOLATION`.
pub const CODE_VIOLATION_PARTAGE: u32 = 32;
/// `FILE_ATTRIBUTE_READONLY`.
pub const ATTRIBUT_LECTURE_SEULE: u32 = 0x1;
/// `FILE_ATTRIBUTE_NORMAL` (seul attribut à poser quand il n'en reste aucun :
/// 0 signifie « inchangé » pour `FILE_BASIC_INFO`).
pub const ATTRIBUT_NORMAL: u32 = 0x80;
/// Longueur maximale d'un chemin Windows (unités UTF-16).
pub const LONGUEUR_MAX_CHEMIN: usize = 32_767;
/// Valeur `StartupApproved\Run` « activée » (12 octets, 1er octet pair).
pub const OCTETS_APPROBATION_ACTIVE: [u8; 12] = [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
/// Taille des blocs de comparaison de contenu.
const TAILLE_BLOC: usize = 64 * 1024;
/// Délais des réessais d'E/S (ms), puis abandon.
const DELAIS_REESSAI_MS: [u32; 5] = [100, 200, 400, 800, 1000];
/// Réessais de SECOURS garantis à une restauration (mise à jour v0.8.0),
/// même budget partagé épuisé (ms).
const DELAIS_SECOURS_MS: [u32; 4] = [50, 100, 200, 400];
/// Réessais BREFS (mise en place du nouvel exécutable, cible absente : pas
/// de longue attente avant la restauration) (ms).
const DELAIS_BREFS_MS: [u32; 2] = [20, 50];

/// Chemin complet de l'exécutable installé (`C:\scripts\RustPiz.exe`).
pub fn chemin_cible() -> String {
    format!(r"{DOSSIER_CIBLE}\{NOM_CIBLE}")
}

/// Chemin complet du fichier temporaire de la copie.
pub fn chemin_temporaire() -> String {
    format!(r"{DOSSIER_CIBLE}\{NOM_TEMPORAIRE}")
}

/// Vrai si `texte` commence par `prefixe` (casse ASCII ignorée).
fn commence_par_sans_casse(texte: &str, prefixe: &str) -> bool {
    texte
        .get(..prefixe.len())
        .is_some_and(|debut| debut.eq_ignore_ascii_case(prefixe))
}

/// Chemin lisible : `\\?\UNC\serveur\partage\x` -> `\\serveur\partage\x`,
/// `\\?\C:\x` -> `C:\x` ; un chemin de volume (`\\?\Volume{…}\x`) ou tout
/// autre chemin est rendu tel quel.
pub fn chemin_affichable(chemin: &str) -> Cow<'_, str> {
    if commence_par_sans_casse(chemin, r"\\?\UNC\") {
        // La longueur du préfixe est ASCII : la découpe tombe sur une
        // frontière de caractère.
        return Cow::Owned(format!(r"\\{}", &chemin[8..]));
    }
    if let Some(reste) = chemin.strip_prefix(r"\\?\") {
        let b = reste.as_bytes();
        let lecteur = b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':';
        if lecteur && (b.len() == 2 || b[2] == b'\\') {
            return Cow::Borrowed(reste);
        }
    }
    Cow::Borrowed(chemin)
}

/// Valeur de la clé `Run` pour `cible` (entre guillemets, sans argument).
pub fn valeur_run(cible: &str) -> String {
    format!("\"{cible}\"")
}

/// Forme comparable d'un chemin texte (préfixe `\\?\` retiré, `/` -> `\`,
/// minuscules).
fn forme_comparable(chemin: &str) -> String {
    chemin_affichable(chemin).replace('/', "\\").to_lowercase()
}

/// Vrai si la valeur `Run` lance exactement `cible` sans argument :
/// espaces de bord ignorés, guillemets optionnels (appariés), casse ignorée,
/// préfixe `\\?\` toléré.
pub fn run_pointe_vers(valeur: &str, cible: &str) -> bool {
    let v = valeur.trim();
    let v = match v.strip_prefix('"') {
        Some(reste) => match reste.strip_suffix('"') {
            Some(interieur) => interieur,
            None => return false,
        },
        None => v,
    };
    if v.is_empty() || v.contains('"') {
        return false;
    }
    forme_comparable(v) == forme_comparable(cible)
}

/// État de la valeur `StartupApproved\Run` (désactivation par le
/// Gestionnaire des tâches ou les Paramètres de Windows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Approbation {
    /// Aucune valeur : démarrage non bloqué.
    Absente,
    /// Valeur présente, 1er octet pair.
    Activee,
    /// Valeur présente, 1er octet impair : démarrage désactivé.
    Desactivee,
    /// Valeur vide ou d'un type inattendu : laissée telle quelle.
    Illisible,
}

impl Approbation {
    /// État d'après les octets lus (`None` : valeur absente).
    pub fn depuis_octets(octets: Option<&[u8]>) -> Approbation {
        match octets {
            None => Approbation::Absente,
            Some([]) => Approbation::Illisible,
            Some([premier, ..]) if premier & 1 == 1 => Approbation::Desactivee,
            Some(_) => Approbation::Activee,
        }
    }
}

/// Vrai si Windows lancera `cible` à l'ouverture de session : la valeur
/// `Run` y pointe et le démarrage n'est pas désactivé.
pub fn demarrage_effectif(run: Option<&str>, approbation: Approbation, cible: &str) -> bool {
    run.is_some_and(|v| run_pointe_vers(v, cible)) && approbation != Approbation::Desactivee
}

/// Emplacement de l'exécutable courant par rapport à la cible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Emplacement {
    /// L'exécutable courant EST la cible (même fichier).
    Cible,
    /// Ailleurs (y compris cible absente, bon dossier / mauvais nom…).
    Ailleurs,
}

/// Action à mener à la validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    /// Case décochée : retirer seulement l'entrée de démarrage.
    Retirer,
    /// Case cochée, exécutable déjà à la cible : entrée de démarrage seule.
    InscrireSeulement,
    /// Case cochée, exécutable ailleurs : copie, entrée, relance.
    Installer,
}

/// Plan pour l'état voulu de la case et l'emplacement courant.
pub fn decider(voulu: bool, emplacement: Emplacement) -> Plan {
    match (voulu, emplacement) {
        (false, _) => Plan::Retirer,
        (true, Emplacement::Cible) => Plan::InscrireSeulement,
        (true, Emplacement::Ailleurs) => Plan::Installer,
    }
}

/// État de la valeur `Run\RustPiz` pour la vérification au lancement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EtatRun {
    /// Aucune valeur.
    Absent,
    /// Lance exactement la cible, sans argument.
    Correct,
    /// Pointe ailleurs, avec des arguments, ou valeur inexploitable.
    Ailleurs,
    /// Registre illisible : rien ne doit être écrit.
    Illisible,
}

/// État de la valeur `Run` lue (`None` : absente) par rapport à `cible`.
pub fn etat_run(valeur: Option<&str>, cible: &str) -> EtatRun {
    match valeur {
        None => EtatRun::Absent,
        Some(v) if run_pointe_vers(v, cible) => EtatRun::Correct,
        Some(_) => EtatRun::Ailleurs,
    }
}

/// Vrai si un argument (SANS le nom du programme) contient le drapeau de
/// relance, que la forme soit valide ou non (casse ignorée) : une telle
/// instance ne doit JAMAIS installer au lancement (anti-boucle).
pub fn contient_drapeau_relance<S: AsRef<str>>(args: impl IntoIterator<Item = S>) -> bool {
    args.into_iter()
        .any(|a| a.as_ref().to_ascii_lowercase().contains(DRAPEAU_RELANCE))
}

/// Action décidée par la vérification au lancement. `C` : constat transmis à
/// l'installation ; `E` : erreur de détermination de l'emplacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionLancement<C, E> {
    /// « Lancer au démarrage » désactivé : rien n'est examiné.
    Desactive,
    /// Instance relancée hors de la cible : aucune action (anti-boucle).
    RelanceHorsCible,
    /// Emplacement impossible à déterminer : aucune action, échec signalé.
    EmplacementIndetermine(E),
    /// Exécutable hors de la cible : installation et relance.
    Installer(C),
    /// À la cible, aucune entrée de démarrage : à ajouter.
    AjouterRun,
    /// À la cible, entrée incorrecte : à corriger.
    CorrigerRun,
    /// À la cible, entrée correcte : rien n'est écrit.
    RunCorrect,
    /// À la cible, registre illisible : rien n'est écrit.
    RunIllisible,
}

/// Vérification au lancement, tests DANS CET ORDRE : intention
/// (`config.toml`), emplacement, entrée `Run`. `emplacement` n'est appelée
/// que si `intention` est vrai ; `run` seulement si l'exécutable est à la
/// cible. `relance` : la ligne de commande contient le drapeau de relance
/// (jamais d'installation).
pub fn verification_lancement<C, E>(
    intention: bool,
    relance: bool,
    emplacement: impl FnOnce() -> Result<(Emplacement, C), E>,
    run: impl FnOnce() -> EtatRun,
) -> ActionLancement<C, E> {
    if !intention {
        return ActionLancement::Desactive;
    }
    match emplacement() {
        Err(e) => ActionLancement::EmplacementIndetermine(e),
        Ok((Emplacement::Ailleurs, _)) if relance => ActionLancement::RelanceHorsCible,
        Ok((Emplacement::Ailleurs, constat)) => ActionLancement::Installer(constat),
        Ok((Emplacement::Cible, _)) => match run() {
            EtatRun::Absent => ActionLancement::AjouterRun,
            EtatRun::Ailleurs => ActionLancement::CorrigerRun,
            EtatRun::Correct => ActionLancement::RunCorrect,
            EtatRun::Illisible => ActionLancement::RunIllisible,
        },
    }
}

/// Origine d'une installation : « Valider » (paramètres) ou vérification au
/// lancement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Declencheur {
    Validation,
    Lancement,
}

impl Declencheur {
    /// Seul « Valider » (case cochée) réactive un démarrage désactivé : au
    /// lancement, `StartupApproved` n'est ni modifié ni supprimé.
    pub fn reactive_approbation(self) -> bool {
        self == Declencheur::Validation
    }
}

/// Phrase ajoutée aux messages d'échec. `nouvel_essai` : `config.toml`
/// contient `lancer_au_demarrage = true` au moment du message, la
/// vérification au lancement réessaiera donc. C'est toujours le cas après un
/// échec au lancement (fichier inchangé), et possible après « Valider » :
/// lancement impossible (le fichier vient d'être enregistré à vrai), ou
/// échec laissant le fichier à vrai (état réel actif, ou illisible alors que
/// la valeur précédente était vraie).
fn suite_echec(nouvel_essai: bool) -> &'static str {
    if nouvel_essai {
        " Tant que « Lancer au démarrage » reste enregistré, RustPiz réessaiera à son \
         prochain lancement."
    } else {
        ""
    }
}

/// « Valider » ne doit pas annuler un nouvel essai en attente (installation
/// au lancement en échec avant l'écriture de `Run` : `config.toml` à vrai,
/// case pré-remplie décochée d'après le registre). Vrai seulement si la case
/// n'a PAS été touchée, est décochée, `config.toml` (lu avant
/// enregistrement) vaut vrai et l'entrée `Run` est lisible et ABSENTE : le
/// registre n'est alors pas touché et l'option reste enregistrée. `run`
/// n'est appelée que si les trois premières conditions sont réunies.
pub fn conserver_intention(
    case_touchee: bool,
    case_cochee: bool,
    config_avant: bool,
    run: impl FnOnce() -> EtatRun,
) -> bool {
    !case_touchee && !case_cochee && config_avant && run() == EtatRun::Absent
}

/// État du démarrage automatique après écriture de l'entrée `Run`
/// (annonce de la relance).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EtatDemarrage {
    /// Entrée écrite et démarrage non désactivé.
    Actif,
    /// Entrée écrite mais démarrage désactivé dans Windows (laissé tel quel).
    Desactive,
    /// Entrée écrite, `StartupApproved` illisible.
    Inconnu,
}

/// Poursuite d'une opération en attente (message posté, retour d'une boîte).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Poursuite {
    Continuer,
    /// Fin de session confirmée : ni boîte ni lancement.
    FinSession,
    /// Fenêtre principale détruite (fermeture externe) : l'application
    /// s'arrête déjà ; ni boîte, ni lancement, ni barre différée.
    Arret,
    /// « Quitter » demandé : ni boîte ni lancement, quitter normalement.
    Quitter,
}

/// La fin de session prime sur la destruction de la fenêtre principale, qui
/// prime sur « Quitter ».
pub fn poursuite(fin_session: bool, fenetre_detruite: bool, quitter_demande: bool) -> Poursuite {
    if fin_session {
        Poursuite::FinSession
    } else if fenetre_detruite {
        Poursuite::Arret
    } else if quitter_demande {
        Poursuite::Quitter
    } else {
        Poursuite::Continuer
    }
}

/// Issue de la vérification au lancement, pour la suite du démarrage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueLancement {
    /// Rien de particulier : le démarrage continue normalement.
    Normale,
    /// Installation réussie, relance postée : barre des tâches différée.
    RelancePrevue,
    /// Échec (boîte postée) : l'application continue, barre appliquée.
    Echec,
    /// Installation réussie mais relance impossible à poster : l'application
    /// continue, barre appliquée (aucune boîte : la notification l'annonce).
    RelanceImpossible,
}

impl IssueLancement {
    /// Faux : l'intégration de la barre n'est pas lancée au démarrage.
    pub fn barre_immediate(self) -> bool {
        self != IssueLancement::RelancePrevue
    }
}

/// Texte de la notification de démarrage ; `None` : aucune (relance prévue,
/// annoncée par sa boîte ; un texte « en cours d'exécution » serait trompeur
/// et pourrait n'apparaître qu'après coup si l'icône tarde). `issue_relance` :
/// compte rendu d'une instance relancée.
pub fn notification_demarrage(version: &str, issue_relance: Option<&str>, issue: IssueLancement) -> Option<String> {
    let suite = match issue {
        IssueLancement::RelancePrevue => return None,
        IssueLancement::Echec => {
            Some("« Lancer au démarrage » : échec, nouvel essai au prochain lancement (voir journal.log).")
        }
        IssueLancement::RelanceImpossible => Some(
            "Installé dans C:\\scripts mais relance impossible : RustPiz continue ici (voir journal.log).",
        ),
        IssueLancement::Normale => None,
    };
    // L'échec passe en premier : la fin du texte peut être tronquée.
    let detail = match (suite, issue_relance) {
        (Some(s), Some(r)) => format!("{s}\n{r}"),
        (Some(s), None) => s.to_string(),
        (None, Some(r)) => r.to_string(),
        (None, None) => "Clic droit sur l'icône puis « Paramètres » pour tout régler, \
                         Ctrl+Alt+T sur une fenêtre pour la rendre transparente."
            .to_string(),
    };
    Some(format!("v{version} en cours d'exécution.\n{detail}"))
}

/// Arguments transmis à l'instance relancée depuis la cible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgumentsRelance {
    /// Identifiant de l'ancien processus.
    pub pid: u32,
    /// Date de création de l'ancien processus (FILETIME, 100 ns) : protège
    /// contre un identifiant recyclé.
    pub creation: u64,
    /// Chemin de l'ancien exécutable (à supprimer s'il est sûr de le faire).
    pub ancien: String,
}

/// Résultat de l'analyse de la ligne de commande.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalyseArguments {
    /// Aucun argument : démarrage normal.
    Normal,
    /// Relance après installation (forme v0.7.1, inchangée).
    Relance(ArgumentsRelance),
    /// Relance après mise à jour (v0.8.0, `protocole.rs`).
    RelanceMaj(ArgumentsMaj),
    /// Instance restaurée après l'échec d'une mise à jour (v0.8.0).
    EchecMaj(ArgumentsEchecMaj),
    /// Arguments inattendus (journalisés ; démarrage normal).
    Invalide(String),
}

/// Analyse les arguments (SANS le nom du programme) ; `courante` : version
/// de cet exécutable (contrôlée par les formes de mise à jour). Formes
/// reconnues, d'après le PREMIER argument (exact, casse comprise) :
/// - [`DRAPEAU_RELANCE_MAJ`] puis paires `clé=valeur` (`protocole.rs`) ;
/// - [`DRAPEAU_ECHEC_MAJ`] puis `de=` et `vers=` ;
/// - forme v0.7.1 exacte `[DRAPEAU_RELANCE, pid > 0, création, chemin
///   acceptable]`.
///
/// Tout autre contenu non vide est invalide (démarrage normal).
pub fn analyser_arguments(args: &[String], courante: Version) -> AnalyseArguments {
    if args.is_empty() {
        return AnalyseArguments::Normal;
    }
    if args[0] == DRAPEAU_RELANCE_MAJ {
        return match analyser_maj(&args[1..], courante) {
            Ok(a) => AnalyseArguments::RelanceMaj(a),
            Err(e) => AnalyseArguments::Invalide(format!("relance après mise à jour refusée : {e}")),
        };
    }
    if args[0] == DRAPEAU_ECHEC_MAJ {
        return match analyser_echec_maj(&args[1..], courante) {
            Ok(a) => AnalyseArguments::EchecMaj(a),
            Err(e) => AnalyseArguments::Invalide(format!("relance après échec de mise à jour refusée : {e}")),
        };
    }
    if args.len() != 4 || args[0] != DRAPEAU_RELANCE {
        return AnalyseArguments::Invalide(format!(
            "{} argument(s) inattendu(s) (seule la forme de relance est reconnue)",
            args.len()
        ));
    }
    let pid = match args[1].parse::<u32>() {
        Ok(p) if p > 0 => p,
        _ => return AnalyseArguments::Invalide("identifiant de processus invalide".to_string()),
    };
    let Ok(creation) = args[2].parse::<u64>() else {
        return AnalyseArguments::Invalide("date de création invalide".to_string());
    };
    if !chemin_ancien_acceptable(&args[3]) {
        return AnalyseArguments::Invalide("chemin de l'ancien exécutable refusé".to_string());
    }
    AnalyseArguments::Relance(ArgumentsRelance { pid, creation, ancien: args[3].clone() })
}

/// Arguments de relance (inverse de [`analyser_arguments`]).
pub fn arguments_relance(a: &ArgumentsRelance) -> [String; 4] {
    [
        DRAPEAU_RELANCE.to_string(),
        a.pid.to_string(),
        a.creation.to_string(),
        a.ancien.clone(),
    ]
}

/// Vrai si `chemin` peut désigner l'ancien exécutable : absolu (`X:\…` ou
/// `\\serveur\partage\…`, pas de préfixe `\\?\` ni `\\.\`), extension
/// `.exe` (casse ignorée), sans NUL, au plus 32 767 unités UTF-16, sans
/// composant `.` ou `..`.
pub fn chemin_ancien_acceptable(chemin: &str) -> bool {
    if chemin.is_empty() || chemin.contains('\0') || chemin.encode_utf16().count() > LONGUEUR_MAX_CHEMIN {
        return false;
    }
    let b = chemin.as_bytes();
    let reste = if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' {
        &chemin[3..]
    } else if let Some(unc) = chemin.strip_prefix(r"\\") {
        let mut parties = unc.splitn(3, '\\');
        let serveur = parties.next().unwrap_or("");
        let partage = parties.next().unwrap_or("");
        let Some(suite) = parties.next() else { return false };
        if serveur.is_empty() || partage.is_empty() || serveur == "?" || serveur == "." {
            return false;
        }
        suite
    } else {
        return false;
    };
    if reste.split(['\\', '/']).any(|c| c == "." || c == "..") {
        return false;
    }
    let n = chemin.len();
    n > 4 && chemin.get(n - 4..).is_some_and(|ext| ext.eq_ignore_ascii_case(".exe"))
}

/// Faits constatés avant de supprimer l'ancien exécutable (sur la poignée
/// qui servira à la suppression).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FaitsSuppression {
    /// L'exécutable courant est bien la cible installée.
    pub courant_est_cible: bool,
    /// L'ancien chemin désigne le même fichier que l'exécutable courant.
    pub meme_fichier_que_courant: bool,
    /// L'ancien chemin est un point de reparse (lien symbolique, jonction…).
    pub point_de_reparse: bool,
    /// L'ancien chemin est un répertoire.
    pub repertoire: bool,
    /// Contenu identique à l'exécutable courant.
    pub contenu_identique: bool,
}

/// Raison de ne PAS supprimer l'ancien exécutable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusSuppression {
    CheminInvalide,
    CourantPasCible,
    MemeFichier,
    PointDeReparse,
    Repertoire,
    ContenuDifferent,
}

impl fmt::Display for RefusSuppression {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            RefusSuppression::CheminInvalide => "chemin refusé",
            RefusSuppression::CourantPasCible => {
                "l'exécutable en cours n'est pas celui de C:\\scripts"
            }
            RefusSuppression::MemeFichier => "c'est le fichier de l'exécutable en cours",
            RefusSuppression::PointDeReparse => "c'est un lien ou un point de reparse",
            RefusSuppression::Repertoire => "c'est un dossier",
            RefusSuppression::ContenuDifferent => "son contenu a changé depuis la copie",
        })
    }
}

/// Décision de suppression, priorité fixe : exécutable courant hors cible,
/// chemin invalide, même fichier, point de reparse, répertoire, contenu
/// différent.
pub fn decision_suppression(chemin_valide: bool, f: &FaitsSuppression) -> Result<(), RefusSuppression> {
    if !f.courant_est_cible {
        Err(RefusSuppression::CourantPasCible)
    } else if !chemin_valide {
        Err(RefusSuppression::CheminInvalide)
    } else if f.meme_fichier_que_courant {
        Err(RefusSuppression::MemeFichier)
    } else if f.point_de_reparse {
        Err(RefusSuppression::PointDeReparse)
    } else if f.repertoire {
        Err(RefusSuppression::Repertoire)
    } else if !f.contenu_identique {
        Err(RefusSuppression::ContenuDifferent)
    } else {
        Ok(())
    }
}

/// Délai avant le réessai n° `essai` (0 = premier réessai) d'une opération
/// d'E/S ; `None` : abandon.
pub fn delai_reessai_ms(essai: u32) -> Option<u32> {
    DELAIS_REESSAI_MS.get(essai as usize).copied()
}

/// Vrai si l'erreur Win32 `code` justifie un réessai borné pendant
/// l'installation (fichier tenu brièvement par un antivirus, l'indexeur…) :
/// violation de partage ou accès refusé. Jamais pour un refus logique (ces
/// refus ne sont pas des codes Win32).
pub fn code_reessayable(code: u32) -> bool {
    code == CODE_VIOLATION_PARTAGE || code == CODE_ACCES_REFUSE
}

/// Budget de réessais PARTAGÉ par toutes les opérations d'une installation
/// (fil de l'interface) : au plus la somme de [`DELAIS_REESSAI_MS`] au total.
/// Mise à jour (v0.8.0) : UN budget par transaction (placement + retour
/// arrière) ; une restauration s'assure en plus quelques réessais courts
/// ([`BudgetReessais::garantir_essais`]), même budget épuisé.
#[derive(Debug, Clone)]
pub struct BudgetReessais {
    delais: &'static [u32],
    essai: usize,
    /// Réessais de secours armés : indice du prochain dans
    /// [`DELAIS_SECOURS_MS`].
    secours: Option<usize>,
}

impl Default for BudgetReessais {
    fn default() -> BudgetReessais {
        BudgetReessais { delais: &DELAIS_REESSAI_MS, essai: 0, secours: None }
    }
}

impl BudgetReessais {
    /// Budget déjà épuisé : aucun réessai (ouverture « une seule fois »).
    pub fn epuise() -> BudgetReessais {
        BudgetReessais { essai: DELAIS_REESSAI_MS.len(), ..BudgetReessais::default() }
    }

    /// Budget bref (quelques dizaines de ms au total) : opération dont
    /// l'échec doit être suivi sans délai d'une restauration.
    pub fn bref() -> BudgetReessais {
        BudgetReessais { delais: &DELAIS_BREFS_MS, essai: 0, secours: None }
    }

    /// Arme (ou réarme) les réessais de secours : une restauration dispose
    /// d'au moins `DELAIS_SECOURS_MS.len()` réessais courts après le budget
    /// partagé.
    pub fn garantir_essais(&mut self) {
        self.secours = Some(0);
    }

    /// Fin de session : le budget partagé n'est plus utilisé, seuls les
    /// réessais de secours (courts) restent.
    pub fn reserver_au_secours(&mut self) {
        self.essai = self.delais.len();
    }

    /// Délai avant le prochain réessai ; `None` : budget épuisé (abandon).
    pub fn prochain(&mut self) -> Option<u32> {
        if let Some(&ms) = self.delais.get(self.essai) {
            self.essai += 1;
            return Some(ms);
        }
        let i = self.secours?;
        let ms = *DELAIS_SECOURS_MS.get(i)?;
        self.secours = Some(i + 1);
        Some(ms)
    }
}

/// Attente du mutex d'instance unique par la nouvelle instance :
/// prolongée si l'ancienne instance était encore en cours au bout de son
/// attente.
pub fn attente_mutex_ms(ancien_toujours_en_cours: bool) -> u32 {
    if ancien_toujours_en_cours {
        ATTENTE_MUTEX_PROLONGEE_MS
    } else {
        ATTENTE_MUTEX_MS
    }
}

/// Surveille un processus pendant `duree_ms` (pas de `pas_ms`) : `sonder`
/// renvoie `Some(statut)` s'il est sorti. Résultat : `Ok(None)` s'il est
/// resté en vie tout le délai, `Ok(Some(statut))` dès sa sortie, ou l'erreur
/// de la sonde. Durée bornée : au plus `duree_ms` de `dormir` au total.
pub fn surveiller_survie<T, E>(
    duree_ms: u32,
    pas_ms: u32,
    mut sonder: impl FnMut() -> Result<Option<T>, E>,
    mut dormir: impl FnMut(u32),
) -> Result<Option<T>, E> {
    let pas = pas_ms.max(1);
    let mut ecoule = 0u32;
    loop {
        if let Some(statut) = sonder()? {
            return Ok(Some(statut));
        }
        if ecoule >= duree_ms {
            return Ok(None);
        }
        let attente = pas.min(duree_ms - ecoule);
        dormir(attente);
        ecoule += attente;
    }
}

/// Retrait de l'attribut « lecture seule » d'un fichier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LectureSeule {
    /// Pas en lecture seule : rien à faire.
    Rien,
    /// À retirer : nouveaux attributs à poser.
    Retirer { nouveaux: u32 },
    /// En lecture seule mais le fichier a d'autres noms (liens durs) :
    /// l'attribut est commun à tous ses noms, il n'est pas modifié.
    AutresNoms,
}

/// Décision de retrait de « lecture seule » d'après les attributs et le
/// nombre de noms (liens durs) du fichier.
pub fn decision_lecture_seule(attributs: u32, liens: u32) -> LectureSeule {
    if attributs & ATTRIBUT_LECTURE_SEULE == 0 {
        return LectureSeule::Rien;
    }
    if liens > 1 {
        return LectureSeule::AutresNoms;
    }
    let reste = attributs & !ATTRIBUT_LECTURE_SEULE;
    LectureSeule::Retirer { nouveaux: if reste == 0 { ATTRIBUT_NORMAL } else { reste } }
}

/// Forme d'un chemin (UTF-16, sans NUL) pour les appels Win32 directs :
/// au-delà de [`SEUIL_CHEMIN_LONG`], un chemin absolu `X:\…` devient
/// `\\?\X:\…` et `\\serveur\partage\…` devient `\\?\UNC\serveur\partage\…`
/// (`/` changés en `\`, séparateurs répétés fusionnés : le préfixe désactive
/// la normalisation de Windows). Chemin court, déjà préfixé (`\\?\`, `\\.\`,
/// `\??\`) ou relatif : inchangé.
pub fn chemin_win32(chemin: &[u16]) -> Vec<u16> {
    const BS: u16 = b'\\' as u16;
    const SL: u16 = b'/' as u16;
    if chemin.len() < SEUIL_CHEMIN_LONG {
        return chemin.to_vec();
    }
    let est = |i: usize, c: u8| chemin.get(i) == Some(&(c as u16));
    let sep = |i: usize| est(i, b'\\') || est(i, b'/');
    let deja = (est(0, b'\\') && est(1, b'\\') && (est(2, b'?') || est(2, b'.')) && est(3, b'\\'))
        || (est(0, b'\\') && est(1, b'?') && est(2, b'?') && est(3, b'\\'));
    if deja {
        return chemin.to_vec();
    }
    let lecteur = chemin.first().is_some_and(|&c| c < 128 && (c as u8).is_ascii_alphabetic())
        && est(1, b':')
        && sep(2);
    let (mut sortie, debut): (Vec<u16>, usize) = if lecteur {
        let mut s: Vec<u16> = r"\\?\".encode_utf16().collect();
        s.extend_from_slice(&chemin[..2]);
        (s, 2)
    } else if sep(0) && sep(1) {
        (r"\\?\UNC".encode_utf16().collect(), 1)
    } else {
        return chemin.to_vec();
    };
    for &c in &chemin[debut..] {
        let c = if c == SL { BS } else { c };
        if c == BS && sortie.last() == Some(&BS) {
            continue;
        }
        sortie.push(c);
    }
    sortie
}

/// Étape de l'installation (messages d'échec).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etape {
    ExeCourant,
    DossierLien,
    CreationDossier,
    CibleInvalide,
    Copie,
    CopieDifferente,
    Remplacement,
    Registre,
    Lancement,
    /// Une opération d'installation est déjà en cours (aucune action).
    OperationEnCours,
}

impl Etape {
    /// Description de l'étape en échec.
    fn description(self) -> &'static str {
        match self {
            Etape::ExeCourant => "Impossible d'identifier l'exécutable en cours.",
            Etape::DossierLien => {
                "C:\\scripts est un lien (ou une jonction) ou n'est pas un dossier : \
                 par sécurité, RustPiz n'y installe rien."
            }
            Etape::CreationDossier => "Impossible de créer le dossier C:\\scripts.",
            Etape::CibleInvalide => {
                "C:\\scripts\\RustPiz.exe est un dossier ou un lien : par sécurité, il n'est \
                 pas remplacé."
            }
            Etape::Copie => "La copie de RustPiz dans C:\\scripts a échoué.",
            Etape::CopieDifferente => {
                "La copie dans C:\\scripts ne correspond pas à l'exécutable en cours : elle a \
                 été abandonnée."
            }
            Etape::Remplacement => "Impossible de remplacer C:\\scripts\\RustPiz.exe.",
            Etape::Registre => "Impossible de modifier l'entrée de démarrage de Windows.",
            Etape::Lancement => "Impossible de lancer RustPiz depuis C:\\scripts.",
            Etape::OperationEnCours => "Une installation est déjà en cours.",
        }
    }
}

/// Message d'échec complet (boîte de dialogue).
pub fn message_echec(etape: Etape, detail: &str, nouvel_essai: bool) -> String {
    let mut texte = etape.description().to_string();
    if !detail.trim().is_empty() {
        texte.push_str("\n\nDétail : ");
        texte.push_str(detail.trim());
    }
    texte.push_str(
        "\n\nRustPiz continue de fonctionner normalement ; l'exécutable actuel est conservé. \
         Détails dans journal.log.",
    );
    texte.push_str(suite_echec(nouvel_essai));
    texte
}

/// Message annonçant la relance depuis la cible (étape 1.2.6).
pub fn message_relance(ancien: &str, demarrage: EtatDemarrage) -> String {
    let inscription = match demarrage {
        EtatDemarrage::Actif => " et inscrit au démarrage de Windows.",
        EtatDemarrage::Desactive => {
            " et son entrée de démarrage est enregistrée, mais le démarrage automatique reste \
             désactivé dans Windows (Gestionnaire des tâches ou Paramètres)."
        }
        EtatDemarrage::Inconnu => " et son entrée de démarrage est enregistrée.",
    };
    format!(
        "RustPiz a été copié dans {}{inscription}\n\n\
         Il va se fermer puis se relancer depuis ce dossier ; l'exécutable actuel sera \
         ensuite supprimé :\n{}",
        chemin_cible(),
        chemin_affichable(ancien)
    )
}

/// Message d'échec du lancement depuis la cible (l'application continue).
pub fn message_echec_lancement(detail: &str, nouvel_essai: bool) -> String {
    format!(
        "{}\n\nDétail : {}\n\nRustPiz continue depuis son emplacement actuel, dont l'exécutable est \
         conservé. L'entrée de démarrage de Windows pointe vers {} : si le lancement reste bloqué \
         (antivirus, Smart App Control, stratégie de sécurité), un démarrage depuis ce dossier \
         échouera aussi.{}",
        Etape::Lancement.description(),
        detail.trim(),
        chemin_cible(),
        suite_echec(nouvel_essai)
    )
}

/// Tronque `texte` à `max` unités UTF-16 au plus (notification : 255),
/// sans couper un caractère, avec « … » si le texte est raccourci.
pub fn tronquer_utf16(texte: &str, max: usize) -> String {
    if texte.encode_utf16().count() <= max {
        return texte.to_string();
    }
    let budget = max.saturating_sub(1);
    let mut n = 0;
    let mut resultat = String::new();
    for c in texte.chars() {
        if n + c.len_utf16() > budget {
            break;
        }
        n += c.len_utf16();
        resultat.push(c);
    }
    if max > 0 {
        resultat.push('…');
    }
    resultat
}

/// Lit jusqu'à remplir `tampon` ou atteindre la fin (lectures partielles et
/// interruptions gérées) ; renvoie le nombre d'octets lus.
fn lire_plein<R: Read>(lecteur: &mut R, tampon: &mut [u8]) -> io::Result<usize> {
    let mut lu = 0;
    while lu < tampon.len() {
        match lecteur.read(&mut tampon[lu..]) {
            Ok(0) => break,
            Ok(n) => lu += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(lu)
}

/// Vrai si les deux flux ont exactement le même contenu (blocs de 64 Kio).
pub fn contenus_identiques<A: Read, B: Read>(mut a: A, mut b: B) -> io::Result<bool> {
    let mut ta = vec![0u8; TAILLE_BLOC];
    let mut tb = vec![0u8; TAILLE_BLOC];
    loop {
        let na = lire_plein(&mut a, &mut ta)?;
        let nb = lire_plein(&mut b, &mut tb)?;
        if na != nb || ta[..na] != tb[..nb] {
            return Ok(false);
        }
        if na < TAILLE_BLOC {
            return Ok(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn chemins_affichables() {
        assert_eq!(chemin_affichable(r"\\?\C:\scripts\RustPiz.exe"), r"C:\scripts\RustPiz.exe");
        assert_eq!(chemin_affichable(r"\\?\UNC\serveur\partage\a.exe"), r"\\serveur\partage\a.exe");
        assert_eq!(chemin_affichable(r"\\?\unc\serveur\p\a.exe"), r"\\serveur\p\a.exe");
        let volume = r"\\?\Volume{0123-4567}\a.exe";
        assert_eq!(chemin_affichable(volume), volume);
        assert_eq!(chemin_affichable(r"D:\Téléchargements\a b.exe"), r"D:\Téléchargements\a b.exe");
        assert_eq!(chemin_affichable(r"\\serveur\p\a.exe"), r"\\serveur\p\a.exe");
        assert_eq!(chemin_affichable(""), "");
        assert_eq!(chemin_cible(), r"C:\scripts\RustPiz.exe");
        assert_eq!(chemin_temporaire(), r"C:\scripts\RustPiz.exe.nouveau.tmp");
    }

    #[test]
    fn valeur_et_pointage_run() {
        let cible = chemin_cible();
        assert_eq!(valeur_run(&cible), "\"C:\\scripts\\RustPiz.exe\"");
        for v in [
            valeur_run(&cible),
            r"C:\scripts\RustPiz.exe".to_string(),
            "  \"c:\\SCRIPTS\\rustpiz.EXE\"  ".to_string(),
            r"\\?\C:\scripts\RustPiz.exe".to_string(),
            "C:/scripts/RustPiz.exe".to_string(),
        ] {
            assert!(run_pointe_vers(&v, &cible), "{v}");
        }
        for v in [
            "",
            "\"\"",
            "\"C:\\scripts\\RustPiz.exe",
            "\"C:\\scripts\\RustPiz.exe\" --x",
            "C:\\scripts\\RustPiz.exe --x",
            "C:\\scripts\\Autre.exe",
            "D:\\scripts\\RustPiz.exe",
            "C:\\scripts\\RustPiz.exe.tmp",
            "\"C:\\scripts\\Rust\"Piz.exe\"",
        ] {
            assert!(!run_pointe_vers(v, &cible), "{v}");
        }
    }

    #[test]
    fn approbation_et_demarrage() {
        assert_eq!(Approbation::depuis_octets(None), Approbation::Absente);
        assert_eq!(Approbation::depuis_octets(Some(&[])), Approbation::Illisible);
        assert_eq!(Approbation::depuis_octets(Some(&OCTETS_APPROBATION_ACTIVE)), Approbation::Activee);
        assert_eq!(Approbation::depuis_octets(Some(&[6, 0])), Approbation::Activee);
        assert_eq!(Approbation::depuis_octets(Some(&[3, 0, 0])), Approbation::Desactivee);
        assert_eq!(Approbation::depuis_octets(Some(&[1])), Approbation::Desactivee);
        assert_eq!(OCTETS_APPROBATION_ACTIVE.len(), 12);
        let cible = chemin_cible();
        let run = valeur_run(&cible);
        assert!(demarrage_effectif(Some(&run), Approbation::Absente, &cible));
        assert!(demarrage_effectif(Some(&run), Approbation::Activee, &cible));
        assert!(demarrage_effectif(Some(&run), Approbation::Illisible, &cible));
        assert!(!demarrage_effectif(Some(&run), Approbation::Desactivee, &cible));
        assert!(!demarrage_effectif(None, Approbation::Activee, &cible));
        assert!(!demarrage_effectif(Some("\"D:\\x.exe\""), Approbation::Activee, &cible));
    }

    #[test]
    fn plans() {
        assert_eq!(decider(false, Emplacement::Cible), Plan::Retirer);
        assert_eq!(decider(false, Emplacement::Ailleurs), Plan::Retirer);
        assert_eq!(decider(true, Emplacement::Cible), Plan::InscrireSeulement);
        assert_eq!(decider(true, Emplacement::Ailleurs), Plan::Installer);
    }

    /// Version courante simulée.
    const V: Version = Version::new(0, 8, 0);

    fn v(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn arguments() {
        let a = ArgumentsRelance {
            pid: 4242,
            creation: 133_000_000_000_000_000,
            ancien: r"C:\Users\Moi\Téléchargements\rustpiz v0.7.1.exe".to_string(),
        };
        let args = arguments_relance(&a);
        assert_eq!(args[0], DRAPEAU_RELANCE);
        assert_eq!(analyser_arguments(&args, V), AnalyseArguments::Relance(a.clone()));
        assert_eq!(analyser_arguments(&[], V), AnalyseArguments::Normal);
        let ancien = a.ancien.as_str();
        for invalide in [
            v(&[""]),
            v(&["--autre"]),
            v(&[DRAPEAU_RELANCE]),
            v(&[DRAPEAU_RELANCE, "1", "2"]),
            v(&[DRAPEAU_RELANCE, "0", "2", ancien]),
            v(&[DRAPEAU_RELANCE, "-1", "2", ancien]),
            v(&[DRAPEAU_RELANCE, "x", "2", ancien]),
            v(&[DRAPEAU_RELANCE, "1", "-2", ancien]),
            v(&[DRAPEAU_RELANCE, "1", "2", "relatif.exe"]),
            v(&[DRAPEAU_RELANCE, "1", "2", ancien, "en trop"]),
            v(&["--RUSTPIZ-RELANCE", "1", "2", ancien]),
        ] {
            assert!(matches!(analyser_arguments(&invalide, V), AnalyseArguments::Invalide(_)), "{invalide:?}");
        }
    }

    #[test]
    fn chemins_anciens() {
        for ok in [
            r"C:\a\b.exe",
            r"c:\a\B.EXE",
            r"D:\Téléchargements\rustpiz 😀.Exe",
            r"\\serveur\partage\dossier\a.exe",
            r"\\serveur\partage\a.exe",
        ] {
            assert!(chemin_ancien_acceptable(ok), "{ok}");
        }
        let long = format!(r"C:\{}.exe", "a".repeat(LONGUEUR_MAX_CHEMIN));
        for refus in [
            "",
            "a.exe",
            r"\a.exe",
            r"C:a.exe",
            r"C:\a\b.txt",
            r"C:\a\b.exe.txt",
            r"C:\",
            r"C:\a\..\b.exe",
            r"C:\a\.\b.exe",
            r"C:\a/../b.exe",
            "C:\\a\0b.exe",
            r"\\?\C:\a.exe",
            r"\\.\C:\a.exe",
            r"\\serveur\a.exe",
            r"\\\partage\a.exe",
            r"\\serveur\\a.exe",
            long.as_str(),
        ] {
            assert!(!chemin_ancien_acceptable(refus), "{refus}");
        }
    }

    #[test]
    fn decision_de_suppression() {
        let sur = FaitsSuppression { courant_est_cible: true, contenu_identique: true, ..Default::default() };
        assert_eq!(decision_suppression(true, &sur), Ok(()));
        let cas = [
            (FaitsSuppression { courant_est_cible: false, ..sur }, true, RefusSuppression::CourantPasCible),
            (sur, false, RefusSuppression::CheminInvalide),
            (FaitsSuppression { meme_fichier_que_courant: true, ..sur }, true, RefusSuppression::MemeFichier),
            (FaitsSuppression { point_de_reparse: true, ..sur }, true, RefusSuppression::PointDeReparse),
            (FaitsSuppression { repertoire: true, ..sur }, true, RefusSuppression::Repertoire),
            (FaitsSuppression { contenu_identique: false, ..sur }, true, RefusSuppression::ContenuDifferent),
        ];
        for (f, valide, attendu) in cas {
            assert_eq!(decision_suppression(valide, &f), Err(attendu), "{f:?}");
        }
        // Priorité : tout est faux, l'exécutable courant hors cible passe en premier.
        let pire = FaitsSuppression {
            courant_est_cible: false,
            meme_fichier_que_courant: true,
            point_de_reparse: true,
            repertoire: true,
            contenu_identique: false,
        };
        assert_eq!(decision_suppression(false, &pire), Err(RefusSuppression::CourantPasCible));
        let pire = FaitsSuppression { courant_est_cible: true, ..pire };
        assert_eq!(decision_suppression(false, &pire), Err(RefusSuppression::CheminInvalide));
        assert_eq!(decision_suppression(true, &pire), Err(RefusSuppression::MemeFichier));
        let pire = FaitsSuppression { meme_fichier_que_courant: false, ..pire };
        assert_eq!(decision_suppression(true, &pire), Err(RefusSuppression::PointDeReparse));
        let pire = FaitsSuppression { point_de_reparse: false, ..pire };
        assert_eq!(decision_suppression(true, &pire), Err(RefusSuppression::Repertoire));
        for r in [RefusSuppression::CheminInvalide, RefusSuppression::ContenuDifferent] {
            assert!(!r.to_string().is_empty());
        }
    }

    #[test]
    fn reessais_bornes() {
        let delais: Vec<u32> = (0..10).map_while(delai_reessai_ms).collect();
        assert_eq!(delais, vec![100, 200, 400, 800, 1000]);
        assert_eq!(delai_reessai_ms(5), None);
        assert_eq!(delai_reessai_ms(u32::MAX), None);
        assert!(delais.iter().sum::<u32>() <= 3000);
    }

    #[test]
    fn budget_epuise() {
        assert_eq!(BudgetReessais::epuise().prochain(), None);
    }

    #[test]
    fn codes_et_budget_de_reessais() {
        assert!(code_reessayable(CODE_VIOLATION_PARTAGE));
        assert!(code_reessayable(CODE_ACCES_REFUSE));
        for code in [0, 2, 3, 33, 87, 123, 183, 0x8000_4005] {
            assert!(!code_reessayable(code), "{code}");
        }
        // Budget partagé : total borné, quel que soit le nombre d'opérations.
        let mut budget = BudgetReessais::default();
        let delais: Vec<u32> = std::iter::from_fn(|| budget.prochain()).collect();
        assert_eq!(delais, vec![100, 200, 400, 800, 1000]);
        assert_eq!(budget.prochain(), None);
        assert!(delais.iter().sum::<u32>() <= 3000);
    }

    #[test]
    fn budget_de_transaction_et_secours() {
        let vider = |b: &mut BudgetReessais| std::iter::from_fn(|| b.prochain()).collect::<Vec<u32>>();
        // Budget partagé épuisé par le placement : la restauration garde des
        // réessais courts, et les retrouve si elle les réarme.
        let mut b = BudgetReessais::default();
        assert_eq!(vider(&mut b).len(), 5);
        b.garantir_essais();
        assert_eq!(vider(&mut b), vec![50, 100, 200, 400]);
        assert_eq!(b.prochain(), None);
        b.garantir_essais();
        assert_eq!(vider(&mut b).len(), 4);
        // Secours armé avant épuisement : budget partagé d'abord.
        let mut b = BudgetReessais::default();
        assert_eq!(b.prochain(), Some(100));
        b.garantir_essais();
        assert_eq!(vider(&mut b), vec![200, 400, 800, 1000, 50, 100, 200, 400]);
        // Fin de session : seulement les réessais courts.
        let mut b = BudgetReessais::default();
        b.garantir_essais();
        b.reserver_au_secours();
        assert_eq!(vider(&mut b).iter().sum::<u32>(), 750);
        // Bref : quelques dizaines de ms, sans secours.
        let mut b = BudgetReessais::bref();
        assert!(vider(&mut b).iter().sum::<u32>() <= 100);
        let mut b = BudgetReessais::epuise();
        b.garantir_essais();
        assert_eq!(vider(&mut b).len(), 4);
    }

    #[test]
    fn attente_du_mutex() {
        assert_eq!(attente_mutex_ms(false), ATTENTE_MUTEX_MS);
        assert_eq!(attente_mutex_ms(true), ATTENTE_MUTEX_PROLONGEE_MS);
        assert!(ATTENTE_MUTEX_PROLONGEE_MS > ATTENTE_MUTEX_MS && ATTENTE_MUTEX_PROLONGEE_MS <= 600_000);
    }

    #[test]
    fn survie_du_lancement() {
        // Toujours en vie : durée totale exactement bornée.
        let mut dormi = 0;
        let r: Result<Option<i32>, ()> = surveiller_survie(1500, 50, || Ok(None), |ms| dormi += ms);
        assert_eq!(r, Ok(None));
        assert_eq!(dormi, 1500);
        // Sort au 4e sondage.
        let (mut n, mut dormi) = (0, 0);
        let r: Result<Option<i32>, ()> = surveiller_survie(
            1500,
            50,
            || {
                n += 1;
                Ok((n == 4).then_some(7))
            },
            |ms| dormi += ms,
        );
        assert_eq!(r, Ok(Some(7)));
        assert_eq!(dormi, 150);
        // Déjà sorti : aucun sommeil.
        let mut dormi = 0;
        let r: Result<Option<i32>, ()> = surveiller_survie(1500, 50, || Ok(Some(1)), |ms| dormi += ms);
        assert_eq!((r, dormi), (Ok(Some(1)), 0));
        // Erreur de la sonde : propagée.
        let r: Result<Option<i32>, &str> = surveiller_survie(1500, 50, || Err("x"), |_| {});
        assert_eq!(r, Err("x"));
        // Pas non diviseur et pas nul : borne respectée, pas de boucle infinie.
        let mut dormi = 0;
        let _: Result<Option<i32>, ()> = surveiller_survie(100, 30, || Ok(None), |ms| dormi += ms);
        assert_eq!(dormi, 100);
        let mut dormi = 0;
        let _: Result<Option<i32>, ()> = surveiller_survie(5, 0, || Ok(None), |ms| dormi += ms);
        assert_eq!(dormi, 5);
        // Dernier sondage APRÈS le dernier sommeil.
        let (mut n, mut dormi) = (0, 0);
        let r: Result<Option<i32>, ()> = surveiller_survie(
            100,
            50,
            || {
                n += 1;
                Ok((n == 3).then_some(2))
            },
            |ms| dormi += ms,
        );
        assert_eq!((r, dormi), (Ok(Some(2)), 100));
    }

    #[test]
    fn lecture_seule() {
        assert_eq!(decision_lecture_seule(0x20, 1), LectureSeule::Rien);
        assert_eq!(decision_lecture_seule(0x20, 3), LectureSeule::Rien);
        assert_eq!(decision_lecture_seule(0x21, 1), LectureSeule::Retirer { nouveaux: 0x20 });
        assert_eq!(decision_lecture_seule(0x1, 1), LectureSeule::Retirer { nouveaux: ATTRIBUT_NORMAL });
        assert_eq!(decision_lecture_seule(0x21, 0), LectureSeule::Retirer { nouveaux: 0x20 });
        assert_eq!(decision_lecture_seule(0x21, 2), LectureSeule::AutresNoms);
    }

    fn w32(t: &str) -> String {
        String::from_utf16(&chemin_win32(&t.encode_utf16().collect::<Vec<u16>>())).expect("utf16")
    }

    #[test]
    fn chemins_win32_longs() {
        // Courts : inchangés (normalisation de Windows conservée).
        for court in [r"C:\a\b.exe", "C:/a/b.exe", r"\\serveur\p\a.exe", "relatif.exe", ""] {
            assert_eq!(w32(court), court);
        }
        let d = "d".repeat(300);
        assert_eq!(w32(&format!(r"C:\{d}\a.exe")), format!(r"\\?\C:\{d}\a.exe"));
        assert_eq!(w32(&format!(r"c:/{d}//é.exe")), format!(r"\\?\c:\{d}\é.exe"));
        assert_eq!(w32(&format!(r"\\serveur\partage\{d}\a.exe")), format!(r"\\?\UNC\serveur\partage\{d}\a.exe"));
        assert_eq!(w32(&format!(r"//serveur/partage/{d}/a.exe")), format!(r"\\?\UNC\serveur\partage\{d}\a.exe"));
        // Déjà préfixés ou relatifs : inchangés.
        for tel_quel in [
            format!(r"\\?\C:\{d}\a.exe"),
            format!(r"\\?\UNC\s\p\{d}\a.exe"),
            format!(r"\\.\C:\{d}\a.exe"),
            format!(r"\??\C:\{d}\a.exe"),
            format!(r"{d}\a.exe"),
            format!(r"C:{d}\a.exe"),
        ] {
            assert_eq!(w32(&tel_quel), tel_quel);
        }
        // Seuil : 247 unités inchangé, 248 préfixé.
        let n247 = format!(r"C:\{}", "a".repeat(244));
        assert_eq!(n247.len(), 247);
        assert_eq!(w32(&n247), n247);
        let n248 = format!(r"C:\{}", "a".repeat(245));
        assert_eq!(w32(&n248), format!(r"\\?\{n248}"));
        // Unités non appariées (chemin non Unicode) conservées.
        let mut brut: Vec<u16> = format!(r"C:\{d}\").encode_utf16().collect();
        brut.push(0xD800);
        let sortie = chemin_win32(&brut);
        assert_eq!(sortie.last(), Some(&0xD800));
        assert_eq!(sortie.len(), brut.len() + 4);
    }

    #[test]
    fn messages() {
        for etape in [
            Etape::ExeCourant,
            Etape::DossierLien,
            Etape::CreationDossier,
            Etape::CibleInvalide,
            Etape::Copie,
            Etape::CopieDifferente,
            Etape::Remplacement,
            Etape::Registre,
            Etape::Lancement,
            Etape::OperationEnCours,
        ] {
            for d in [false, true] {
                let m = message_echec(etape, "accès refusé", d);
                assert!(m.contains("accès refusé") && m.contains("conservé"), "{m}");
                assert!(!message_echec(etape, "  ", d).contains("Détail :"));
                verifier_neutre(&m, d);
            }
        }
        let ancien = r"\\?\D:\Téléchargements\rustpiz.exe";
        for d in [EtatDemarrage::Actif, EtatDemarrage::Desactive, EtatDemarrage::Inconnu] {
            let m = message_relance(ancien, d);
            assert!(m.contains(r"C:\scripts\RustPiz.exe") && m.contains(r"D:\Téléchargements\rustpiz.exe"));
            assert!(!m.contains(r"\\?\"));
            assert!(!m.contains("Valider") && !m.contains("case"), "{m}");
            assert_eq!(m.contains("inscrit au démarrage"), d == EtatDemarrage::Actif, "{m}");
            assert_eq!(m.contains("désactivé"), d == EtatDemarrage::Desactive, "{m}");
        }
        for d in [false, true] {
            let m = message_echec_lancement("fichier introuvable", d);
            assert!(m.contains("fichier introuvable") && m.contains(r"C:\scripts\RustPiz.exe"));
            assert!(m.contains("si le lancement reste bloqué") && m.contains("échouera aussi"));
            assert!(!m.contains("prochaine session") && !m.contains("démarrera"));
            verifier_neutre(&m, d);
        }
    }

    /// Aucun texte ne renvoie à « Valider » ni à la case ; le nouvel essai
    /// n'est annoncé que s'il aura lieu.
    fn verifier_neutre(m: &str, nouvel_essai: bool) {
        assert!(!m.contains("Valider") && !m.contains("validez") && !m.contains("case"), "{m}");
        assert_eq!(m.contains("réessaiera à son prochain lancement"), nouvel_essai, "{m}");
    }

    #[test]
    fn etats_run() {
        let cible = chemin_cible();
        assert_eq!(etat_run(None, &cible), EtatRun::Absent);
        assert_eq!(etat_run(Some(&valeur_run(&cible)), &cible), EtatRun::Correct);
        for v in ["", "\"D:\\x.exe\"", "\"C:\\scripts\\RustPiz.exe\" --x", "C:\\scripts\\RustPiz.exe /min"] {
            assert_eq!(etat_run(Some(v), &cible), EtatRun::Ailleurs, "{v}");
        }
    }

    #[test]
    fn drapeau_de_relance() {
        let rien: [&str; 0] = [];
        assert!(!contient_drapeau_relance(rien));
        assert!(!contient_drapeau_relance(["--autre", "rustpiz-relance", r"C:\a.exe"]));
        // Valide ou non : la présence du drapeau suffit.
        for args in [
            vec![DRAPEAU_RELANCE],
            vec![DRAPEAU_RELANCE, "x"],
            vec![DRAPEAU_RELANCE, "1", "2", r"C:\a.exe"],
            vec!["x", DRAPEAU_RELANCE],
            vec!["--rustpiz-relance=12"],
            vec!["--RUSTPIZ-RELANCE"],
            vec!["\u{FFFD}--rustpiz-relance\u{FFFD}"],
        ] {
            assert!(contient_drapeau_relance(&args), "{args:?}");
        }
        // Toute forme reconnue par l'analyse porte le drapeau.
        let a = ArgumentsRelance { pid: 1, creation: 2, ancien: r"C:\a.exe".to_string() };
        assert!(contient_drapeau_relance(arguments_relance(&a)));
    }

    /// Emplacement simulé (`None` : indéterminé).
    const EMPLACEMENTS: [Option<Emplacement>; 3] = [Some(Emplacement::Cible), Some(Emplacement::Ailleurs), None];
    const ETATS_RUN: [EtatRun; 4] = [EtatRun::Absent, EtatRun::Correct, EtatRun::Ailleurs, EtatRun::Illisible];

    #[test]
    fn matrice_du_lancement() {
        use ActionLancement as A;
        let mut cas = 0;
        for intention in [false, true] {
            for relance in [false, true] {
                for emplacement in EMPLACEMENTS {
                    for run in ETATS_RUN {
                        cas += 1;
                        let journal = std::cell::RefCell::new(Vec::new());
                        let action = verification_lancement(
                            intention,
                            relance,
                            || {
                                journal.borrow_mut().push("emplacement");
                                emplacement.map(|e| (e, 42u8)).ok_or("illisible")
                            },
                            || {
                                journal.borrow_mut().push("run");
                                run
                            },
                        );
                        let (attendu, appels): (A<u8, &str>, &[&str]) = match (intention, emplacement) {
                            (false, _) => (A::Desactive, &[]),
                            (true, None) => (A::EmplacementIndetermine("illisible"), &["emplacement"]),
                            (true, Some(Emplacement::Ailleurs)) if relance => {
                                (A::RelanceHorsCible, &["emplacement"])
                            }
                            (true, Some(Emplacement::Ailleurs)) => (A::Installer(42), &["emplacement"]),
                            (true, Some(Emplacement::Cible)) => (
                                match run {
                                    EtatRun::Absent => A::AjouterRun,
                                    EtatRun::Correct => A::RunCorrect,
                                    EtatRun::Ailleurs => A::CorrigerRun,
                                    EtatRun::Illisible => A::RunIllisible,
                                },
                                &["emplacement", "run"],
                            ),
                        };
                        let contexte = (intention, relance, emplacement, run);
                        assert_eq!(action, attendu, "{contexte:?}");
                        assert_eq!(journal.borrow().as_slice(), appels, "{contexte:?}");
                        // Anti-boucle : jamais d'installation après une relance.
                        assert!(!(relance && matches!(action, A::Installer(_))), "{contexte:?}");
                    }
                }
            }
        }
        assert_eq!(cas, 48);
    }

    #[test]
    fn intention_fausse_sans_aucun_acces() {
        let action: ActionLancement<(), ()> = verification_lancement(
            false,
            false,
            || panic!("emplacement examiné alors que l'option est désactivée"),
            || panic!("registre lu alors que l'option est désactivée"),
        );
        assert_eq!(action, ActionLancement::Desactive);
    }

    #[test]
    fn approbation_selon_le_declencheur() {
        assert!(Declencheur::Validation.reactive_approbation());
        assert!(!Declencheur::Lancement.reactive_approbation());
    }

    #[test]
    fn poursuite_d_une_operation() {
        assert_eq!(poursuite(false, false, false), Poursuite::Continuer);
        assert_eq!(poursuite(false, false, true), Poursuite::Quitter);
        for quitter in [false, true] {
            assert_eq!(poursuite(false, true, quitter), Poursuite::Arret);
            for detruite in [false, true] {
                assert_eq!(poursuite(true, detruite, quitter), Poursuite::FinSession);
            }
        }
    }

    #[test]
    fn intention_conservee_au_valider() {
        let mut conserves = 0;
        for touchee in [false, true] {
            for cochee in [false, true] {
                for config_avant in [false, true] {
                    for run in ETATS_RUN {
                        let lu = std::cell::Cell::new(false);
                        let r = conserver_intention(touchee, cochee, config_avant, || {
                            lu.set(true);
                            run
                        });
                        let prealable = !touchee && !cochee && config_avant;
                        let contexte = (touchee, cochee, config_avant, run);
                        assert_eq!(r, prealable && run == EtatRun::Absent, "{contexte:?}");
                        assert_eq!(lu.get(), prealable, "{contexte:?}");
                        conserves += u32::from(r);
                    }
                }
            }
        }
        // Un seul cas sur les 32 : tous les autres gardent le comportement
        // habituel de « Valider ».
        assert_eq!(conserves, 1);
    }

    #[test]
    fn notification_de_demarrage() {
        use IssueLancement as I;
        for r in [None, Some("Installé.")] {
            assert_eq!(notification_demarrage("0.7.2", r, I::RelancePrevue), None);
        }
        for i in [I::Normale, I::Echec, I::RelanceImpossible] {
            assert!(i.barre_immediate());
            for r in [None, Some("Installé.")] {
                let t = notification_demarrage("0.7.2", r, i).expect("texte");
                assert!(t.starts_with("v0.7.2 en cours d'exécution.\n"), "{t}");
                assert_eq!(r.is_some(), t.ends_with("Installé."), "{t}");
                assert_eq!(t.contains("nouvel essai au prochain lancement"), i == I::Echec, "{t}");
                assert_eq!(t.contains("relance impossible"), i == I::RelanceImpossible, "{t}");
                if r.is_none() {
                    assert!(t.encode_utf16().count() <= 255, "{t}");
                }
            }
        }
        assert!(!I::RelancePrevue.barre_immediate());
    }

    #[test]
    fn troncature_utf16() {
        assert_eq!(tronquer_utf16("abc", 3), "abc");
        assert_eq!(tronquer_utf16("abcd", 3), "ab…");
        // Un emoji (2 unités) n'est jamais coupé en deux.
        let t = tronquer_utf16("a😀b", 3);
        assert_eq!(t, "a…");
        assert!(t.encode_utf16().count() <= 3);
        let long = "é".repeat(400);
        let t = tronquer_utf16(&long, 255);
        assert_eq!(t.encode_utf16().count(), 255);
        assert!(t.ends_with('…'));
        assert_eq!(tronquer_utf16("abc", 0), "");
    }

    /// Lecteur qui ne rend que quelques octets à la fois (lectures partielles).
    struct Goutte<'a> {
        donnees: &'a [u8],
        pas: usize,
    }

    impl Read for Goutte<'_> {
        fn read(&mut self, tampon: &mut [u8]) -> io::Result<usize> {
            let n = self.pas.min(tampon.len()).min(self.donnees.len());
            tampon[..n].copy_from_slice(&self.donnees[..n]);
            self.donnees = &self.donnees[n..];
            Ok(n)
        }
    }

    #[test]
    fn comparaison_de_contenus() {
        let a: Vec<u8> = (0..(3 * TAILLE_BLOC + 17)).map(|i| (i * 7 % 251) as u8).collect();
        assert!(contenus_identiques(Cursor::new(&a), Cursor::new(&a)).expect("lecture"));
        assert!(contenus_identiques(Goutte { donnees: &a, pas: 1000 }, Cursor::new(&a)).expect("lecture"));
        let mut b = a.clone();
        let dernier = b.len() - 1;
        b[dernier] ^= 1;
        assert!(!contenus_identiques(Cursor::new(&a), Cursor::new(&b)).expect("lecture"));
        assert!(!contenus_identiques(Cursor::new(&a), Cursor::new(&a[..a.len() - 1])).expect("lecture"));
        assert!(!contenus_identiques(Cursor::new(&a[..TAILLE_BLOC]), Cursor::new(&a)).expect("lecture"));
        let vide: &[u8] = &[];
        assert!(contenus_identiques(Cursor::new(vide), Cursor::new(vide)).expect("lecture"));
        assert!(!contenus_identiques(Cursor::new(vide), Cursor::new(&a)).expect("lecture"));
        // Taille multiple exacte d'un bloc.
        let c = &a[..2 * TAILLE_BLOC];
        assert!(contenus_identiques(Cursor::new(c), Goutte { donnees: c, pas: 4096 }).expect("lecture"));
    }
}
