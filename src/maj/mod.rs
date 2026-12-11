//! Mise à jour depuis les releases GitHub (v0.8.0).
//!
//! Au démarrage (conditions dans `main.rs` : option `verifier_mises_a_jour`,
//! instance unique confirmée, aucune relance prévue, instance non relancée
//! par une mise à jour ni après son échec), le fil détaché
//! `rustpiz-maj-verif` consulte la dernière release (`http.rs`, toujours
//! silencieux côté interface, journalisé) et la valide (`github.rs`). Une
//! version STRICTEMENT plus récente est déposée dans un `Mutex` statique,
//! puis [`WM_MAJ_VERIFIEE`] est posté à la fenêtre principale (message sans
//! pointeur).
//!
//! Fil principal : proposition Oui / Non (boîte sans propriétaire, au
//! premier plan, « Non » par défaut), reportée toutes les 5 s tant que la
//! fenêtre de paramètres est ouverte, qu'une opération d'installation est
//! en cours, que la boîte d'erreur de l'icône est affichée ou qu'une
//! proposition est déjà affichée ; abandonnée après 30 min, en fin de
//! session ou si la fenêtre principale est détruite. La boîte est affichée
//! sous la garde d'opération de `installation` (paramètres non ouvrables,
//! « Quitter » différé puis rejoué) ; après la boîte, fin de session,
//! destruction ou « Quitter » interrompent tout.
//!
//! « Oui » : la garde est conservée, notification « Téléchargement… », fil
//! détaché `rustpiz-maj-telech` (échéance totale 5 min, 2 tentatives au
//! plus) : redirections contrôlées saut par saut, corps borné, puis TOUS les
//! contrôles en mémoire (taille, SHA-256 par BCrypt, PE x64 graphique,
//! VERSIONINFO RustPiz de version == étiquette). Résultat déposé dans un
//! `Mutex` statique, puis [`WM_MAJ_TELECHARGEE`]. Aucun fil n'écrit sur le
//! disque. Pendant le téléchargement, « Quitter » quitte immédiatement (la
//! mise à jour est abandonnée) et « Paramètres » affiche une notification
//! explicative. Échec : boîte d'erreur, l'application continue, garde
//! relâchée, « Quitter » demandé pendant la boîte rejoué. Succès :
//! `installation::maj::installer` (placement dans `C:\scripts`, lot B).
//!
//! La garde ne reste jamais bloquée : chaque chemin la relâche, et un
//! garde-fou ([`politique::GARDE_FOU_TELECHARGEMENT`]) abandonne un
//! téléchargement resté sans résultat.

pub mod binaire;
pub mod empreinte;
pub mod github;
mod http;
pub mod langues;
pub mod liste_langues;
pub mod politique;
pub mod url;
pub mod version;

use crate::traduction::{t, tv};
use std::cell::{Cell, RefCell};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, MessageBoxW, PostMessageW, SetTimer, IDYES, MB_DEFBUTTON2, MB_ICONERROR, MB_ICONQUESTION, MB_OK,
    MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MESSAGEBOX_STYLE, WM_APP,
};

use self::binaire::IdentiteBinaire;
use self::github::Release;
use self::politique::{Classe, EtatProposition, Proposition};
use self::version::Version;
use crate::installation::{self, GardeOperation};
use crate::logging;
use crate::parametres;
use crate::tray;

/// Vérification terminée : une version plus récente attend d'être proposée
/// (`WM_APP + 1` à `+ 4` : tray, réactivité, installation).
pub const WM_MAJ_VERIFIEE: u32 = WM_APP + 5;
/// Téléchargement terminé (succès ou échec).
pub const WM_MAJ_TELECHARGEE: u32 = WM_APP + 6;
/// Minuteur des nouveaux essais de la proposition (fenêtre principale ;
/// 1 à 3 : tray).
pub const IDT_PROPOSITION: usize = 4;
/// Minuteur du garde-fou du téléchargement.
pub const IDT_GARDE_FOU: usize = 5;
/// Période du garde-fou (ms).
const PERIODE_GARDE_FOU_MS: u32 = 30_000;
/// Échéance d'une tentative de vérification (requête de l'API).
const ECHEANCE_VERIFICATION: Duration = Duration::from_secs(60);
/// Pas du sommeil interruptible des fils.
const PAS_SOMMEIL: Duration = Duration::from_millis(200);

/// Exécutable téléchargé, entièrement vérifié en mémoire.
#[derive(Debug)]
pub struct Telecharge {
    pub release: Release,
    /// Image complète (taille == `release.taille`).
    pub octets: Vec<u8>,
    /// SHA-256 calculé par BCrypt (== `release.sha256`).
    pub sha256: [u8; 32],
    /// VERSIONINFO lu (version == `release.version`, produit RustPiz).
    pub identite: IdentiteBinaire,
}

/// Arrêt demandé (`WM_DESTROY`, fin de session) : les fils s'arrêtent au
/// prochain contrôle et ne postent plus rien.
static ARRET: AtomicBool = AtomicBool::new(false);
/// Release à proposer (fil de vérification -> fil principal).
static VERIFIEE: Mutex<Option<Release>> = Mutex::new(None);
/// Résultat du téléchargement n° (génération) (fil -> fil principal).
static TELECHARGEE: Mutex<Option<(u64, Result<Telecharge, String>)>> = Mutex::new(None);
/// Numéro du dernier téléchargement lancé (un résultat d'un autre numéro
/// est ignoré).
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Téléchargement en cours (fil principal).
struct EnCours {
    generation: u64,
    version: Version,
    garde: GardeOperation,
    debut: Instant,
}

/// Proposition en attente (fil principal).
struct Attente {
    release: Release,
    depuis: Instant,
    blocage: Option<politique::Blocage>,
}

thread_local! {
    static VERIFICATION_LANCEE: Cell<bool> = const { Cell::new(false) };
    static ATTENTE: RefCell<Option<Attente>> = const { RefCell::new(None) };
    static PROPOSITION_AFFICHEE: Cell<bool> = const { Cell::new(false) };
    static EN_COURS: RefCell<Option<EnCours>> = const { RefCell::new(None) };
}

/// Verrou sans panique (un verrou empoisonné reste utilisable : les données
/// sont de simples valeurs).
fn verrou<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(empoisonne) => empoisonne.into_inner(),
    }
}

/// Version de cet exécutable (`None` : version de Cargo.toml non conforme,
/// la mise à jour est alors désactivée).
pub fn version_courante() -> Option<Version> {
    Version::analyser(env!("CARGO_PKG_VERSION"))
}

/// Arrêt (`WM_DESTROY`, `WM_ENDSESSION` confirmé) : plus aucun message des
/// fils.
pub fn arreter() {
    ARRET.store(true, Ordering::SeqCst);
}

/// Vrai pendant le téléchargement (après « Oui », avant son résultat).
pub fn telechargement_en_cours() -> bool {
    EN_COURS.with(|e| e.borrow().is_some())
}

/// « Quitter » pendant le téléchargement : abandon immédiat (garde
/// relâchée, résultat futur ignoré) ; l'appelant détruit ensuite la fenêtre.
pub fn abandonner_pour_quitter() {
    arreter();
    if let Some(e) = EN_COURS.with(|c| c.borrow_mut().take()) {
        logging::info(&format!(
            "Mise à jour : « Quitter » pendant le téléchargement de v{} : mise à jour abandonnée.",
            e.version
        ));
        drop(e.garde);
    }
}

/// « Paramètres » demandé pendant le téléchargement : notification.
pub fn signaler_parametres_indisponibles() {
    let version = EN_COURS.with(|c| c.borrow().as_ref().map(|e| e.version));
    if let Some(v) = version {
        logging::info("Paramètres : ouverture impossible pendant le téléchargement de la mise à jour.");
        tray::notifier(&installation::tronquer_utf16(
            &politique::notification_parametres_pendant_telechargement(v),
            255,
        ));
    }
}

/// Sommeil interruptible ; faux si l'arrêt est demandé.
fn dormir(duree: Duration) -> bool {
    let fin = Instant::now() + duree;
    loop {
        if ARRET.load(Ordering::SeqCst) {
            return false;
        }
        let maintenant = Instant::now();
        if maintenant >= fin {
            return true;
        }
        std::thread::sleep(PAS_SOMMEIL.min(fin - maintenant));
    }
}

/// Poste `message` à la fenêtre `hwnd` (handle transmis en entier).
fn poster(hwnd: isize, message: u32) -> bool {
    // SÛRETÉ : PostMessageW accepte n'importe quel handle (une fenêtre
    // détruite fait échouer l'appel, sans effet) ; aucun pointeur transmis.
    unsafe { PostMessageW(Some(HWND(hwnd as *mut core::ffi::c_void)), message, WPARAM(0), LPARAM(0)) }.is_ok()
}

/// Lance la vérification (une fois par exécution) dans un fil détaché.
pub fn demarrer_verification(hwnd: HWND) {
    if VERIFICATION_LANCEE.with(|c| c.replace(true)) {
        return;
    }
    let Some(courante) = version_courante() else {
        logging::avertir(&format!(
            "Mise à jour : version « {} » non conforme (X.Y.Z), vérification désactivée.",
            env!("CARGO_PKG_VERSION")
        ));
        return;
    };
    let brut = hwnd.0 as isize;
    let fil = std::thread::Builder::new().name("rustpiz-maj-verif".into()).spawn(move || {
        if catch_unwind(AssertUnwindSafe(|| verifier(brut, courante))).is_err() {
            logging::erreur("Mise à jour : erreur interne pendant la vérification (voir PANIQUE ci-dessus).");
        }
    });
    match fil {
        Ok(_) => logging::info(&format!("Mise à jour : vérification lancée (version actuelle v{courante}).")),
        Err(e) => logging::erreur(&format!("Mise à jour : fil de vérification non créé ({e}).")),
    }
}

/// Corps du fil de vérification (silencieux, journalisé).
fn verifier(hwnd: isize, courante: Version) {
    let mut echecs = 0u32;
    loop {
        if ARRET.load(Ordering::SeqCst) {
            return;
        }
        let echeance = Instant::now() + ECHEANCE_VERIFICATION;
        let reponse = http::Session::ouvrir().and_then(|s| s.obtenir_api(&ARRET, echeance));
        let erreur = match reponse {
            Ok(json) => {
                match github::analyser_release(&json) {
                    Ok(r) if github::a_proposer(&r, courante) => {
                        logging::info(&format!(
                            "Mise à jour : v{} disponible ({} octets, SHA-256 {}).",
                            r.version,
                            r.taille,
                            github::hex(&r.sha256)
                        ));
                        *verrou(&VERIFIEE) = Some(r);
                        if ARRET.load(Ordering::SeqCst) || !poster(hwnd, WM_MAJ_VERIFIEE) {
                            logging::avertir("Mise à jour : proposition non transmise (arrêt en cours).");
                        }
                    }
                    Ok(r) => logging::info(&format!(
                        "Mise à jour : RustPiz est à jour (dernière version publiée : v{}).",
                        r.version
                    )),
                    Err(refus) => logging::avertir(&format!("Mise à jour : release ignorée ({refus}).")),
                }
                return;
            }
            Err(e) => e,
        };
        echecs += 1;
        let classe = erreur.classe();
        let attente = politique::attente_verification(echecs, classe);
        let suite = match attente {
            Some(d) => format!("nouvel essai dans {} s", d.as_secs()),
            None => "abandon jusqu'au prochain démarrage".to_string(),
        };
        let texte = format!("Mise à jour : vérification impossible ({erreur}) ; {suite}.");
        match classe {
            Classe::Tls | Classe::LimiteDebit => logging::avertir(&texte),
            _ => logging::info(&texte),
        }
        match attente {
            Some(d) if dormir(d) => {}
            _ => return,
        }
    }
}

/// `WM_MAJ_VERIFIEE` : mémorise la release puis tente la proposition.
pub fn traiter_verification(hwnd: HWND) {
    let Some(release) = verrou(&VERIFIEE).take() else {
        return;
    };
    if ATTENTE.with(|a| a.borrow().is_some()) || telechargement_en_cours() || PROPOSITION_AFFICHEE.with(|p| p.get()) {
        logging::avertir("Mise à jour : proposition déjà en cours (message ignoré).");
        return;
    }
    ATTENTE.with(|a| *a.borrow_mut() = Some(Attente { release, depuis: Instant::now(), blocage: None }));
    essayer_proposer(hwnd);
}

/// Minuteurs [`IDT_PROPOSITION`] et [`IDT_GARDE_FOU`].
pub fn traiter_minuteur(hwnd: HWND, id: usize) {
    match id {
        IDT_PROPOSITION => essayer_proposer(hwnd),
        IDT_GARDE_FOU => verifier_garde_fou(hwnd),
        _ => {}
    }
}

/// État observé pour la proposition.
fn etat_proposition(hwnd: HWND) -> EtatProposition {
    EtatProposition {
        fin_session: installation::fin_session(),
        fenetre_detruite: installation::fenetre_principale_detruite(hwnd),
        operation_en_cours: installation::operation_en_cours(),
        parametres_ouverts: parametres::est_ouverte(),
        boite_icone: tray::boite_icone_affichee(),
        proposition_affichee: PROPOSITION_AFFICHEE.with(|p| p.get()),
    }
}

/// Propose si rien ne bloque ; sinon reporte (minuteur 5 s) ou abandonne.
fn essayer_proposer(hwnd: HWND) {
    let Some(depuis) = ATTENTE.with(|a| a.borrow().as_ref().map(|x| x.depuis)) else {
        // SÛRETÉ : minuteur de la fenêtre principale (absent : sans effet).
        let _ = unsafe { KillTimer(Some(hwnd), IDT_PROPOSITION) };
        return;
    };
    match politique::decider_proposition(etat_proposition(hwnd), depuis.elapsed()) {
        Proposition::Afficher => {
            // SÛRETÉ : comme ci-dessus.
            let _ = unsafe { KillTimer(Some(hwnd), IDT_PROPOSITION) };
            if let Some(a) = ATTENTE.with(|a| a.borrow_mut().take()) {
                proposer(hwnd, a.release);
            }
        }
        Proposition::Reporter(blocage) => {
            let nouveau = ATTENTE.with(|a| {
                a.borrow_mut().as_mut().is_some_and(|x| x.blocage.replace(blocage) != Some(blocage))
            });
            if nouveau {
                logging::info(&format!("Mise à jour : proposition reportée ({blocage:?}), nouvel essai toutes les 5 s."));
            }
            // SÛRETÉ : fenêtre principale du fil courant ; un minuteur de
            // même identifiant est remplacé.
            if unsafe { SetTimer(Some(hwnd), IDT_PROPOSITION, politique::PERIODE_PROPOSITION_MS, None) } == 0 {
                ATTENTE.with(|a| a.borrow_mut().take());
                logging::erreur("Mise à jour : SetTimer impossible, proposition abandonnée (reproposée au prochain démarrage).");
            }
        }
        Proposition::Abandonner(raison) => {
            // SÛRETÉ : comme ci-dessus.
            let _ = unsafe { KillTimer(Some(hwnd), IDT_PROPOSITION) };
            ATTENTE.with(|a| a.borrow_mut().take());
            logging::info(&format!(
                "Mise à jour : proposition abandonnée ({raison:?}) ; reproposée au prochain démarrage."
            ));
        }
    }
}

/// Affiche une boîte de message (texte converti).
fn boite(texte: &str, titre: PCWSTR, style: MESSAGEBOX_STYLE) -> windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_RESULT {
    let large: Vec<u16> = texte.encode_utf16().chain(std::iter::once(0)).collect();
    // SÛRETÉ : texte terminé par NUL vivant pendant l'appel, titre constant ;
    // aucun propriétaire. Aucun emprunt d'état n'est tenu pendant la boucle
    // modale (les appelants ont tout extrait avant).
    unsafe { MessageBoxW(None, PCWSTR(large.as_ptr()), titre, style) }
}

/// Proposition Oui / Non (sous garde d'opération).
fn proposer(hwnd: HWND, release: Release) {
    let Some(courante) = version_courante() else { return };
    let Some(garde) = GardeOperation::prendre() else {
        // Impossible ici (contrôlé juste avant) : nouvel essai plus tard.
        ATTENTE.with(|a| *a.borrow_mut() = Some(Attente { release, depuis: Instant::now(), blocage: None }));
        // SÛRETÉ : fenêtre principale du fil courant.
        let _ = unsafe { SetTimer(Some(hwnd), IDT_PROPOSITION, politique::PERIODE_PROPOSITION_MS, None) };
        return;
    };
    let ancien = installation::chemin_ancien_pour_maj();
    let texte = politique::message_proposition(courante, release.version, ancien.as_deref());
    logging::info(&format!("Mise à jour : proposition de v{} affichée.", release.version));
    PROPOSITION_AFFICHEE.with(|p| p.set(true));
    // Sans MB_SETFOREGROUND : la boîte ne s'arroge pas le premier plan, une
    // frappe destinée à une autre fenêtre (accélérateur « O » de « Oui ») ne
    // peut pas y tomber. MB_TOPMOST la garde visible ; « Non » par défaut.
    let reponse = boite(&texte, PCWSTR(crate::langue::large("titre.maj_dispo").as_ptr()), MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_TOPMOST);
    PROPOSITION_AFFICHEE.with(|p| p.set(false));
    if installation::interrompre_operation(hwnd) {
        logging::info("Mise à jour : interrompue après la proposition (arrêt, fin de session ou « Quitter »).");
        drop(garde);
        return;
    }
    if reponse != IDYES {
        logging::info(&format!(
            "Mise à jour : v{} refusée (« Non ») ; reproposée au prochain démarrage.",
            release.version
        ));
        garde.terminer();
        return;
    }
    if ARRET.load(Ordering::SeqCst) {
        drop(garde);
        return;
    }
    lancer_telechargement(hwnd, release, garde);
}

/// « Oui » : notification puis fil de téléchargement (garde conservée).
fn lancer_telechargement(hwnd: HWND, release: Release, garde: GardeOperation) {
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let version = release.version;
    let brut = hwnd.0 as isize;
    let fil = std::thread::Builder::new().name("rustpiz-maj-telech".into()).spawn(move || {
        let resultat = catch_unwind(AssertUnwindSafe(|| telecharger(&release)))
            .unwrap_or_else(|_| Err("erreur interne pendant le téléchargement (voir PANIQUE dans journal.log)".into()));
        if ARRET.load(Ordering::SeqCst) {
            return;
        }
        *verrou(&TELECHARGEE) = Some((generation, resultat));
        if !poster(brut, WM_MAJ_TELECHARGEE) {
            logging::avertir("Mise à jour : résultat du téléchargement non transmis (fenêtre absente).");
        }
    });
    if let Err(e) = fil {
        logging::erreur(&format!("Mise à jour : fil de téléchargement non créé ({e})."));
        afficher_echec(hwnd, version, &tv("maj.demarrage_impossible", &[("erreur", &e.to_string())]), garde);
        return;
    }
    logging::info(&format!("Mise à jour : v{version} acceptée, téléchargement lancé."));
    EN_COURS.with(|c| *c.borrow_mut() = Some(EnCours { generation, version, garde, debut: Instant::now() }));
    tray::notifier(&politique::notification_telechargement(version));
    // SÛRETÉ : fenêtre principale du fil courant.
    if unsafe { SetTimer(Some(hwnd), IDT_GARDE_FOU, PERIODE_GARDE_FOU_MS, None) } == 0 {
        logging::avertir("Mise à jour : garde-fou du téléchargement non armé (SetTimer).");
    }
}

/// Corps du fil de téléchargement : tentatives, puis contrôles en mémoire.
fn telecharger(release: &Release) -> Result<Telecharge, String> {
    let echeance = Instant::now() + politique::ECHEANCE_TELECHARGEMENT;
    let mut tentatives = 0u32;
    let octets = loop {
        tentatives += 1;
        let r = http::Session::ouvrir().and_then(|s| s.telecharger(&release.url, release.taille, &ARRET, echeance));
        match r {
            Ok(octets) => break octets,
            Err(e) => {
                let restant = echeance.saturating_duration_since(Instant::now());
                match politique::attente_telechargement(tentatives, e.classe(), restant) {
                    Some(d) => {
                        logging::avertir(&format!(
                            "Mise à jour : téléchargement en échec ({e}) ; nouvel essai dans {} s.",
                            d.as_secs()
                        ));
                        if !dormir(d) {
                            return Err("arrêt de RustPiz demandé".into());
                        }
                    }
                    None => return Err(e.to_string()),
                }
            }
        }
    };
    let sha256 = empreinte::sha256(&octets)?;
    logging::info(&format!(
        "Mise à jour : {} octets reçus, SHA-256 {}.",
        octets.len(),
        github::hex(&sha256)
    ));
    let identite = binaire::verifier_telechargement(&octets, release, &sha256).map_err(|e| e.to_string())?;
    Ok(Telecharge { release: release.clone(), octets, sha256, identite })
}

/// `WM_MAJ_TELECHARGEE` : résultat du téléchargement.
pub fn traiter_telechargement(hwnd: HWND) {
    let Some((generation, resultat)) = verrou(&TELECHARGEE).take() else {
        return;
    };
    let en_cours = EN_COURS.with(|c| {
        let mut c = c.borrow_mut();
        if c.as_ref().is_some_and(|e| e.generation == generation) {
            c.take()
        } else {
            None
        }
    });
    let Some(en_cours) = en_cours else {
        logging::avertir("Mise à jour : résultat d'un téléchargement abandonné, ignoré.");
        return;
    };
    // SÛRETÉ : minuteur de la fenêtre principale (absent : sans effet).
    let _ = unsafe { KillTimer(Some(hwnd), IDT_GARDE_FOU) };
    if installation::fin_session() || installation::fenetre_principale_detruite(hwnd) {
        drop(en_cours.garde);
        return;
    }
    match resultat {
        Ok(t) => {
            logging::info(&format!(
                "Mise à jour : v{} téléchargée et vérifiée en {} s (taille, SHA-256, PE x64, VERSIONINFO {} {}).",
                t.release.version,
                en_cours.debut.elapsed().as_secs(),
                t.identite.produit,
                t.identite.version
            ));
            installation::maj::installer(t, en_cours.garde, hwnd);
        }
        Err(detail) => {
            logging::erreur(&format!("Mise à jour : v{} non installée ({detail}).", en_cours.version));
            afficher_echec(hwnd, en_cours.version, &detail, en_cours.garde);
        }
    }
}

/// Garde-fou : téléchargement sans résultat au-delà du délai maximal.
fn verifier_garde_fou(hwnd: HWND) {
    let expire = EN_COURS.with(|c| {
        let mut c = c.borrow_mut();
        if c.as_ref().is_some_and(|e| e.debut.elapsed() >= politique::GARDE_FOU_TELECHARGEMENT) {
            c.take()
        } else {
            None
        }
    });
    let actif = telechargement_en_cours();
    if !actif {
        // SÛRETÉ : minuteur de la fenêtre principale.
        let _ = unsafe { KillTimer(Some(hwnd), IDT_GARDE_FOU) };
    }
    if let Some(e) = expire {
        // Tout résultat tardif de ce numéro sera ignoré.
        GENERATION.fetch_add(1, Ordering::SeqCst);
        logging::erreur(&format!("Mise à jour : téléchargement de v{} sans résultat, abandonné.", e.version));
        afficher_echec(hwnd, e.version, &t("maj.delai"), e.garde);
    }
}

/// Boîte d'erreur après « Oui » (sous garde) ; l'application continue, la
/// garde est relâchée et un « Quitter » demandé pendant la boîte est rejoué.
fn afficher_echec(hwnd: HWND, version: Version, detail: &str, garde: GardeOperation) {
    if installation::fin_session() || installation::fenetre_principale_detruite(hwnd) {
        drop(garde);
        return;
    }
    boite(
        &politique::message_echec_telechargement(version, detail),
        PCWSTR(crate::langue::large("titre.maj").as_ptr()),
        MB_OK | MB_ICONERROR | MB_TOPMOST | MB_SETFOREGROUND,
    );
    if installation::fin_session() || installation::fenetre_principale_detruite(hwnd) {
        drop(garde);
    } else {
        garde.terminer();
    }
}
