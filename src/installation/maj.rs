//! Installation d'une mise à jour téléchargée (v0.8.0) : placement dans
//! `C:\scripts`, relance, poignée de main, gardien, nouvelle instance,
//! nettoyage des résidus. Décisions pures : `transaction.rs` ; arguments de
//! relance : `protocole.rs` ; primitives par poignée : `fichiers.rs`.
//!
//! POINT D'ENTRÉE : [`installer`], appelé par `crate::maj` sur le fil
//! principal (boucle de messages, `WM_MAJ_TELECHARGEE`), hors de tout emprunt
//! d'état, sous la garde d'opération (paramètres non ouvrables, « Quitter »
//! différé), avec un exécutable ENTIÈREMENT vérifié en mémoire (taille,
//! SHA-256, PE x64, VERSIONINFO RustPiz de version == étiquette > courante).
//!
//! Machine à états de l'ANCIENNE instance (`transaction::Etape`) :
//! 1. Préalables (rien n'est modifié) : `C:\scripts` vérifié/créé ; mode
//!    « cible » (l'exécutable en cours EST `C:\scripts\RustPiz.exe`, par
//!    identité) ou « ailleurs » ; cible TENUE (`DELETE | GENERIC_READ`,
//!    partage en lecture seule, lien non suivi) ; anti-rétrogradation sur
//!    cette poignée (mode « cible » : un seul nom exigé) ; résidus de noms
//!    fixes supprimés selon la règle, sinon MIS DE CÔTÉ par leur poignée
//!    (`<nom>.<hex>.conserve`, jamais supprimés ni écrasés ; abandon avec la
//!    manipulation exacte si ce renommage est impossible) ; événements E1/E2
//!    (`Local\RustPiz.MAJ.<jeton>.<1|2>`, reset manuel, jeton aléatoire,
//!    refus s'ils existent déjà).
//! 2. `TemporaireEcrit` : `RustPiz.exe.maj.tmp` écrit puis relu conforme SUR
//!    SA POIGNÉE (`fichiers::ecrire_temporaire_maj`).
//! 3. `CibleMiseDeCote` : cible renommée PAR SA POIGNÉE en
//!    `RustPiz.exe.precedent` (y compris l'exécutable en cours : renommer une
//!    image en cours d'exécution est permis, la supprimer ne l'est pas).
//! 4. `NouveauEnPlace` : temporaire renommé par sa poignée en
//!    `RustPiz.exe` ; identité au chemin == celle du nouveau.
//! 5. `EnfantLance` : la poignée du nouveau est REMPLACÉE par une poignée en
//!    lecture seule (sans `DELETE`, voir [`lancer`]) dont le contenu est
//!    revérifié (taille + SHA-256), puis la nouvelle instance est lancée
//!    (`relance::lancer_detache`, arguments du protocole 1). Minuteur 100 ms.
//! 6. Poignée de main : E1 (prioritaire sur la sortie) -> notification
//!    « Redémarrage… », transaction conservée (poignées comprises), garde
//!    conservée, chemin de « Quitter » ; sortie sans E1 ou 30 s sans E1 ->
//!    retour arrière (arrêt, `.echec`, `.precedent` restauré, `.echec`
//!    supprimé) puis boîte d'erreur ; l'application continue. Fermeture de
//!    session (`transaction::issue_poignee`) : confirmée -> rien n'est touché
//!    (la nouvelle instance a pu être arrêtée par Windows) ; annoncée
//!    (`WM_QUERYENDSESSION`, `SM_SHUTTINGDOWN`) -> attente, bornée à 30 s,
//!    de la confirmation ou de l'annulation. Phases SANS fenêtre (boucle de
//!    [`fin_de_main`], gardien) : l'annonce est ignorée, seuls comptent la
//!    confirmation et `SM_SHUTTINGDOWN`, pour décider comme pour exécuter.
//! 7. Gardien ([`fin_de_main`], fin de `main`, après TOUTES les
//!    restaurations : transparence, animations, barre) : mutex rendu, puis
//!    attente de E2 ou de la fin de la nouvelle instance (120 s). E2 : sortie.
//!    Nouvelle instance morte sans E2 (et aucune autre instance) :
//!    restauration de l'ancienne puis relance avec
//!    `--rustpiz-relance-echec-maj`. Délai dépassé, fin de session, autre
//!    instance : rien n'est touché.
//!
//! Retour arrière à chaque étape : `transaction::retour_arriere`
//! (restaurations d'abord, suppressions en dernier, arrêt au premier échec,
//! arrêt à la fermeture de session (`transaction::PhaseRetour` ; échec du
//! placement ou du lancement : confirmée seulement) sauf quand la cible est absente : la
//! restauration de `.precedent` est alors terminée, sans délai ; un seul
//! budget de réessais par transaction, réessais courts garantis à la
//! restauration ; mise en place du nouvel exécutable à réessais brefs ;
//! un échec de SUPPRESSION n'interrompt rien : le résidu est nettoyé au
//! prochain démarrage). Retour arrière en échec : journal + boîte donnant
//! l'état exact et la manipulation manuelle ; rien n'est supprimé.
//!
//! Écart documenté à « temporaire dans %LOCALAPPDATA% » : le seul fichier
//! temporaire est `C:\scripts\RustPiz.exe.maj.tmp` (le tampon en mémoire
//! tient lieu de zone d'attente) : sur le MÊME volume que la cible, chaque
//! étape est un renommage atomique ; un temporaire sur un autre volume
//! imposerait une copie non atomique vers `C:\scripts`.
//!
//! NOUVELLE instance : [`preparer_relance`] AVANT le mutex (ancien processus
//! ouvert et gardé, date de création comparée ; mode « ailleurs » : preuve
//! d'image ; puis E1), [`finaliser_relance`] après la fenêtre et l'icône (E2,
//! fin de l'ancienne attendue, suppressions selon la règle, notification).

use std::cell::{Cell, RefCell};
use std::os::windows::io::AsRawHandle;
use std::process::Child;
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, WAIT_ABANDONED, WAIT_OBJECT_0,
};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, GetCurrentProcessId, OpenEventW, SetEvent, WaitForMultipleObjects,
    WaitForSingleObject, EVENT_MODIFY_STATE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, KillTimer, MessageBoxW, SetTimer, MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MB_TOPMOST,
    SM_SHUTTINGDOWN,
};

use super::decision::{chemin_affichable, chemin_ancien_acceptable, chemin_cible, BudgetReessais, Emplacement};
use super::fichiers::{self, Acces, Destination, ErreurFichier, FichierTenu, Identite};
use super::protocole::{
    arguments_echec_maj, arguments_maj, jeton_depuis_octets, nom_evenement, ArgumentsEchecMaj, ArgumentsMaj, IdFichier,
    Mode, PROTO_EMIS,
};
use super::relance::{self, ProcessusTenu};
use super::transaction::{
    controle_retrogradation, detail_fichier_inattendu, etat_session_de, etat_session_sans_fenetre,
    fin_session_sans_fenetre, session_interrompt_retour, PhaseRetour, SortEchec, detail_mise_de_cote_impossible, executer_retour,
    fin_demarrage_maj, gardien, issue_poignee, message_echec_demarrage, message_echec_installation,
    message_retour_echoue, nettoyage_au_demarrage, nom_mise_de_cote, notification_maj, notification_redemarrage,
    poignee_de_main, raison_poignee, relance_apres_restauration, retour_arriere,
    suppression_ancien_ailleurs, suppression_residu, traitement_residu_prealables, ActionRetour, BilanRetour,
    CibleRelanceEchec, ContexteRelance, ContexteSuppression, DecisionGardien, Etape, EtatSession, EtatTransaction,
    IssuePoignee, ObservationGardien, Origine, PoigneeMain, RefusSuppressionMaj, Residu, TraitementResidu,
    DELAI_GARDIEN_MS, PAS_POIGNEE_MAIN_MS,
};
use super::{fenetre_detruite, interrompre, quitter, GardeOperation, ANNONCE_FIN_SESSION, FIN_SESSION};
use crate::logging;
use crate::maj::version::Version;
use crate::maj::Telecharge;
use crate::tray;

/// Minuteur de la poignée de main (fenêtre principale ; 1 à 3 : tray, 4 et
/// 5 : `crate::maj`).
pub const IDT_POIGNEE_MAIN: usize = 6;
/// Pas d'observation du gardien (ms).
const PAS_GARDIEN_MS: u32 = 250;
/// Attente de la fin de l'ancienne instance par la nouvelle, après E2 (ms).
const ATTENTE_FIN_ANCIEN_MS: u32 = 10_000;
/// Attente du mutex par la nouvelle instance (ms) : celle du gardien.
pub const ATTENTE_MUTEX_RELANCE_MS: u32 = DELAI_GARDIEN_MS as u32;

/// Événement nommé, fermé à la destruction.
struct Evenement(HANDLE);

impl Drop for Evenement {
    fn drop(&mut self) {
        // SÛRETÉ : poignée possédée, fermée une seule fois.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl Evenement {
    fn signale(&self) -> bool {
        // SÛRETÉ : poignée possédée (SYNCHRONIZE) ; attente nulle.
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
    }

    fn signaler(&self) -> Result<(), String> {
        // SÛRETÉ : poignée possédée (EVENT_MODIFY_STATE).
        unsafe { SetEvent(self.0) }.map_err(|e| format!("SetEvent : {e}"))
    }
}

/// Crée l'événement `nom` (reset manuel, non signalé) ; refus s'il existe
/// déjà (objet planté par un tiers ou transaction concurrente).
fn creer_evenement(nom: &str) -> Result<Evenement, String> {
    let large: Vec<u16> = nom.encode_utf16().chain(std::iter::once(0)).collect();
    // SÛRETÉ : nom terminé par NUL vivant pendant l'appel ; attributs par
    // défaut (non héritable) ; GetLastError lu juste après l'appel.
    unsafe {
        let h = CreateEventW(None, true, false, PCWSTR(large.as_ptr())).map_err(|e| format!("CreateEventW : {e}"))?;
        let evenement = Evenement(h);
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Err(format!("l'événement {nom} existe déjà"));
        }
        Ok(evenement)
    }
}

/// Ouvre l'événement `nom` (nouvelle instance).
fn ouvrir_evenement(nom: &str) -> Result<Evenement, String> {
    let large: Vec<u16> = nom.encode_utf16().chain(std::iter::once(0)).collect();
    // SÛRETÉ : nom terminé par NUL vivant pendant l'appel ; non héritable.
    unsafe { OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(large.as_ptr())) }
        .map(Evenement)
        .map_err(|e| format!("OpenEventW({nom}) : {e}"))
}

/// Échec d'une étape du placement.
struct Echec {
    etape: &'static str,
    detail: String,
}

impl Echec {
    fn new(etape: &'static str, detail: impl std::fmt::Display) -> Echec {
        Echec { etape, detail: detail.to_string() }
    }
}

/// Transaction de l'ancienne instance (poignées tenues jusqu'à la fin).
struct Transaction {
    /// Garde d'opération (prise par la proposition, relâchée sur tous les
    /// chemins sauf la relance confirmée).
    garde: Option<GardeOperation>,
    de: Version,
    vers: Version,
    mode: Mode,
    etat: EtatTransaction,
    /// Identité de l'exécutable en cours.
    courant: Identite,
    /// Chemin lisible de l'exécutable en cours (relance après échec en mode
    /// « ailleurs »).
    chemin_courant: String,
    /// Cible tenue (avant l'étape 3), puis `.precedent` (après).
    ancienne_cible: Option<FichierTenu>,
    /// Temporaire (étape 2), puis cible (étape 4) ; en lecture seule après
    /// l'étape 5.
    nouveau: Option<FichierTenu>,
    /// Identité du nouvel exécutable.
    id_nouveau: Option<Identite>,
    taille: usize,
    sha256: [u8; 32],
    enfant: Option<Child>,
    lancement: Option<Instant>,
    /// Jeton des événements (transmis à la nouvelle instance).
    jeton: String,
    e1: Evenement,
    e2: Evenement,
    /// Budget de réessais UNIQUE de la transaction (placement + retour
    /// arrière ; secours garantis aux restaurations).
    budget: BudgetReessais,
    /// Fichiers de `C:\scripts` touchés hors de la tentative elle-même
    /// (résidus supprimés ou mis de côté par les préalables, fichiers de la
    /// tentative non supprimés) : textes des boîtes.
    fichiers_touches: Vec<String>,
    /// Sort de `RustPiz.exe.echec` après le retour arrière.
    sort_echec: SortEchec,
    /// Les préalables ont mis des fichiers de côté (`.conserve`).
    mis_de_cote: bool,
}

thread_local! {
    /// `SM_SHUTTINGDOWN` vu pour la première fois (remis à `None` quand
    /// l'indicateur retombe).
    static SYSTEME_ARRET_VU: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Transaction en attente de l'événement 1.
    static TRANSACTION: RefCell<Option<Transaction>> = const { RefCell::new(None) };
    /// Transaction confirmée, pour le gardien de fin de `main`.
    static CONFIRMEE: RefCell<Option<Transaction>> = const { RefCell::new(None) };
}

/// Affiche une boîte d'erreur (aucun propriétaire, au premier plan).
fn boite_erreur(texte: &str) {
    let large: Vec<u16> = texte.encode_utf16().chain(std::iter::once(0)).collect();
    // SÛRETÉ : texte terminé par NUL vivant pendant l'appel, titre constant ;
    // aucun emprunt d'état n'est tenu pendant la boucle modale (les
    // appelants ont tout extrait avant).
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(large.as_ptr()),
            w!("RustPiz — Mise à jour"),
            MB_OK | MB_ICONERROR | MB_TOPMOST | MB_SETFOREGROUND,
        );
    }
}

/// Indicateur système de fermeture de session.
fn systeme_en_arret() -> bool {
    // SÛRETÉ : simple lecture d'une métrique système.
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

/// Fin de session en cours vue par les phases sans fenêtre
/// (`transaction::fin_session_sans_fenetre` : l'annonce est ignorée).
fn fin_session_constatee() -> bool {
    fin_session_sans_fenetre(FIN_SESSION.with(|c| c.get()), systeme_en_arret())
}

/// Âges (ms) de l'annonce de fin de session (`WM_QUERYENDSESSION` non
/// confirmé ni annulé) et du premier constat de `SM_SHUTTINGDOWN`.
fn ages_session() -> (Option<u64>, Option<u64>) {
    let systeme = systeme_en_arret();
    let vu = SYSTEME_ARRET_VU.with(|c| {
        if !systeme {
            c.set(None);
        } else if c.get().is_none() {
            c.set(Some(Instant::now()));
        }
        c.get()
    });
    let age = |i: Instant| u64::try_from(i.elapsed().as_millis()).unwrap_or(u64::MAX);
    (ANNONCE_FIN_SESSION.with(|c| c.get()).map(age), vu.map(age))
}

/// État de la fermeture de session pour la poignée de main avec fenêtre : la
/// fin de la nouvelle instance peut être observée AVANT notre
/// `WM_ENDSESSION`.
fn etat_session() -> EtatSession {
    let (annonce, systeme) = ages_session();
    etat_session_de(FIN_SESSION.with(|c| c.get()), annonce, systeme)
}

/// Vrai si la session interdit de poursuivre le retour arrière de `phase`
/// (là où l'arrêt est permis).
fn fin_session_interrompt(phase: PhaseRetour) -> bool {
    let (annonce, systeme) = ages_session();
    session_interrompt_retour(phase, FIN_SESSION.with(|c| c.get()), annonce, systeme)
}

/// Relâche la garde : rejoue « Quitter » sauf fin de session / arrêt.
fn relacher_garde(garde: Option<GardeOperation>, hwnd: HWND) {
    let Some(g) = garde else { return };
    if FIN_SESSION.with(|c| c.get()) || fenetre_detruite(hwnd) {
        drop(g);
    } else {
        g.terminer();
    }
}

/// Installe la mise à jour `telecharge` (voir l'en-tête du module). Relâche
/// `garde` sur tous les chemins sauf la relance confirmée.
pub fn installer(telecharge: Telecharge, garde: GardeOperation, hwnd: HWND) {
    let vers = telecharge.release.version;
    if interrompre(hwnd) {
        drop(garde);
        return;
    }
    let Some(de) = crate::maj::version_courante() else {
        logging::erreur("Mise à jour : version courante non conforme, installation abandonnée.");
        relacher_garde(Some(garde), hwnd);
        return;
    };
    logging::info(&format!(
        "Mise à jour : installation de v{vers} ({} octets, VERSIONINFO {} {}) dans C:\\scripts.",
        telecharge.octets.len(),
        telecharge.identite.produit,
        telecharge.identite.version
    ));
    let mut touches = Vec::new();
    let mut t = match prealables(de, vers, &telecharge, &mut touches) {
        Ok(t) => t,
        Err(e) => {
            logging::erreur(&format!(
                "Mise à jour : préalables en échec ({}) : {} ; version en place non modifiée (résidus traités : {}).",
                e.etape,
                e.detail,
                touches.len()
            ));
            if !FIN_SESSION.with(|c| c.get()) && !fenetre_detruite(hwnd) {
                boite_erreur(&message_echec_installation(de, vers, e.etape, &e.detail, &touches));
            }
            relacher_garde(Some(garde), hwnd);
            return;
        }
    };
    t.fichiers_touches = touches;
    t.garde = Some(garde);
    if let Err(e) = placer(&mut t, &telecharge.octets) {
        logging::erreur(&format!(
            "Mise à jour : placement en échec ({}) à l'état {:?} : {} ; retour arrière.",
            e.etape, t.etat.etape, e.detail
        ));
        echouer(t, hwnd, PhaseRetour::HorsPoignee, |t| {
            message_echec_installation(t.de, t.vers, e.etape, &e.detail, &t.fichiers_touches)
        });
        return;
    }
    match lancer(&mut t, hwnd) {
        // Attente de l'événement 1 (minuteur) ; garde conservée par la
        // transaction.
        Ok(()) => TRANSACTION.with(|c| *c.borrow_mut() = Some(t)),
        Err(e) => {
            logging::erreur(&format!("Mise à jour : lancement en échec ({}) : {} ; retour arrière.", e.etape, e.detail));
            echouer(t, hwnd, PhaseRetour::HorsPoignee, |t| {
                message_echec_installation(t.de, t.vers, e.etape, &e.detail, &t.fichiers_touches)
            });
        }
    }
}

/// Retour arrière puis boîte (`message` si le retour arrière a réussi ;
/// aucune boîte s'il a été interrompu par la fermeture de session) ; garde
/// relâchée.
fn echouer(mut t: Transaction, hwnd: HWND, phase: PhaseRetour, message: impl FnOnce(&Transaction) -> String) {
    let bilan = executer_retour_transaction(&mut t, phase);
    let texte = texte_apres_retour(&bilan, || message(&t));
    let garde = t.garde.take();
    drop(t);
    if let Some(texte) = texte {
        if !FIN_SESSION.with(|c| c.get()) && !fenetre_detruite(hwnd) {
            boite_erreur(&texte);
        }
    }
    relacher_garde(garde, hwnd);
}

/// Texte de la boîte selon le bilan du retour arrière (`None` : interrompu
/// par la fermeture de session, rien à afficher).
fn texte_apres_retour(bilan: &BilanRetour<String>, reussi: impl FnOnce() -> String) -> Option<String> {
    match (&bilan.echec, bilan.interrompu) {
        (Some((action, detail)), _) => Some(message_retour_echoue(*action, detail, &bilan.abandonnees)),
        (None, Some(_)) => None,
        (None, None) => Some(reussi()),
    }
}

/// Étape 1 : préalables (rien n'est modifié, sauf les résidus supprimés
/// selon la règle ou mis de côté, inscrits dans `touches`).
fn prealables(
    de: Version,
    vers: Version,
    telecharge: &Telecharge,
    touches: &mut Vec<String>,
) -> Result<Transaction, Echec> {
    const E: &str = "préalables";
    let mut budget = BudgetReessais::default();
    fichiers::verifier_dossier_cible(true).map_err(|e| Echec::new("dossier C:\\scripts", e))?;
    let courant_chemin = std::env::current_exe().map_err(|e| Echec::new(E, format!("exécutable en cours : {e}")))?;
    let constat = fichiers::emplacement_courant(&courant_chemin, true).map_err(|e| Echec::new(E, e))?;
    if constat.cible_invalide {
        return Err(Echec::new(E, ErreurFichier::CibleInvalide));
    }
    let courant = constat.courant;
    let mode = if constat.emplacement == Emplacement::Cible { Mode::Cible } else { Mode::Ailleurs };
    let chemin_courant = chemin_affichable(&courant_chemin.to_string_lossy()).into_owned();
    // Mode « ailleurs » : le chemin transmis doit être accepté par la
    // nouvelle instance (sinon elle refuserait ses arguments).
    if mode == Mode::Ailleurs && !chemin_ancien_acceptable(&chemin_courant) {
        return Err(Echec::new(E, format!("chemin de l'exécutable en cours non pris en charge : {chemin_courant}")));
    }
    // Cible TENUE jusqu'à sa mise de côté.
    let cible = chemin_cible();
    let ancienne_cible = fichiers::ouvrir_tenu(&cible, Acces::Modification, &mut budget).map_err(|e| Echec::new(E, e))?;
    match (&ancienne_cible, mode) {
        (Some(f), Mode::Cible) if f.identite.meme_fichier(&courant) && f.identite.ordinaire() => {
            // Refusé AVANT toute mise de côté : un .precedent à plusieurs
            // noms ne serait jamais supprimé par la règle.
            if f.identite.liens() != 1 {
                return Err(Echec::new(
                    E,
                    format!(
                        "{cible} a d'autres noms (liens durs) : il n'est pas remplacé. Supprimez ses autres noms \
                         (RustPiz fermé), puis relancez RustPiz"
                    ),
                ));
            }
        }
        (_, Mode::Cible) => return Err(Echec::new(E, format!("{cible} a changé pendant la préparation"))),
        (None, Mode::Ailleurs) => {}
        (Some(f), Mode::Ailleurs) => {
            if f.identite.meme_fichier(&courant) {
                return Err(Echec::new(E, format!("{cible} a changé pendant la préparation")));
            }
            if !f.identite.ordinaire() {
                return Err(Echec::new(E, ErreurFichier::CibleInvalide));
            }
            if f.identite.liens() != 1 {
                return Err(Echec::new(E, format!("{cible} a d'autres noms (liens durs) : il n'est pas remplacé")));
            }
            // Anti-rétrogradation, sur la poignée tenue.
            let version = f.version().map_err(|e| Echec::new(E, e))?;
            logging::info(&format!(
                "Mise à jour : {cible} existant, version {} (mis de côté).",
                version.map_or("inconnue (sans VERSIONINFO RustPiz)".to_string(), |v| format!("v{v}"))
            ));
            controle_retrogradation(version, vers).map_err(|r| Echec::new("contrôle de version de la cible", r))?;
        }
    }
    // Résidus de noms fixes : supprimés selon la règle, sinon MIS DE CÔTÉ
    // (jamais supprimés ni écrasés) ; abandon seulement si la mise de côté
    // est impossible ou s'il s'agit du fichier en cours.
    let contexte = ContexteSuppression { origine: Origine::Prealables, courante: de, courant_est_cible: mode == Mode::Cible };
    let mut mis_de_cote = false;
    for residu in Residu::TOUS {
        mis_de_cote |= traiter_residu(residu, &courant, &contexte, &mut budget, touches)?;
    }
    // Événements de la poignée de main.
    let mut alea = [0u8; 16];
    crate::maj::empreinte::aleatoire(&mut alea).map_err(|e| Echec::new(E, e))?;
    let jeton = jeton_depuis_octets(&alea);
    let e1 = creer_evenement(&nom_evenement(&jeton, 1)).map_err(|e| Echec::new(E, e))?;
    let e2 = creer_evenement(&nom_evenement(&jeton, 2)).map_err(|e| Echec::new(E, e))?;
    logging::info(&format!(
        "Mise à jour : préalables faits (mode {mode:?}, cible {}).",
        if ancienne_cible.is_some() { "présente" } else { "absente" }
    ));
    let cible_existait = ancienne_cible.is_some();
    Ok(Transaction {
        garde: None,
        de,
        vers,
        mode,
        etat: EtatTransaction { etape: Etape::Prealables, cible_existait },
        courant,
        chemin_courant,
        ancienne_cible,
        nouveau: None,
        id_nouveau: None,
        taille: telecharge.octets.len(),
        sha256: telecharge.sha256,
        enfant: None,
        lancement: None,
        jeton,
        e1,
        e2,
        budget,
        fichiers_touches: Vec::new(),
        sort_echec: SortEchec::default(),
        mis_de_cote,
    })
}

/// Préalables : un résidu de nom fixe (voir [`prealables`]) ; vrai s'il a
/// été mis de côté.
fn traiter_residu(
    residu: Residu,
    courant: &Identite,
    contexte: &ContexteSuppression,
    budget: &mut BudgetReessais,
    touches: &mut Vec<String>,
) -> Result<bool, Echec> {
    const E: &str = "préalables";
    let chemin = residu.chemin();
    let mut f = match fichiers::ouvrir_tenu(&chemin, Acces::Modification, budget) {
        Ok(None) => return Ok(false),
        Ok(Some(f)) => f,
        Err(e) => {
            return Err(Echec::new(E, detail_mise_de_cote_impossible(residu, "il n'a pas pu être ouvert", &e.to_string())))
        }
    };
    let (traitement, mut raison) = match f.faits(courant) {
        Ok(faits) => {
            let t = traitement_residu_prealables(residu, &faits, contexte);
            let raison = match t {
                TraitementResidu::Supprimer => String::new(),
                TraitementResidu::MettreDeCote(r) | TraitementResidu::Abandonner(r) => r.to_string(),
            };
            (Some(t), raison)
        }
        Err(_) if f.identite.meme_fichier(courant) => (
            Some(TraitementResidu::Abandonner(RefusSuppressionMaj::FichierCourant)),
            RefusSuppressionMaj::FichierCourant.to_string(),
        ),
        // Contenu illisible : mis de côté.
        Err(e) => (None, format!("contenu illisible : {e}")),
    };
    match traitement {
        Some(TraitementResidu::Abandonner(_)) => return Err(Echec::new(E, detail_fichier_inattendu(&chemin, &raison))),
        Some(TraitementResidu::Supprimer) => match fichiers::marquer_tenu(&f, budget) {
            Ok(()) => {
                drop(f);
                logging::info(&format!("Mise à jour : résidu {chemin} supprimé (préalables)."));
                touches.push(format!("{chemin} supprimé (résidu d'une mise à jour précédente)"));
                return Ok(false);
            }
            Err(e) => raison = format!("suppression impossible : {e}"),
        },
        Some(TraitementResidu::MettreDeCote(_)) | None => {}
    }
    let nouveau = mettre_de_cote(&mut f, residu, budget)
        .map_err(|e| Echec::new(E, detail_mise_de_cote_impossible(residu, &raison, &e)))?;
    logging::avertir(&format!(
        "Mise à jour : résidu {chemin} conservé ({raison}) et mis de côté sous le nom {nouveau} (préalables ; \
         jamais supprimé par RustPiz)."
    ));
    touches.push(format!("{chemin} renommé en {nouveau} ({raison}) : conservé, à supprimer vous-même s'il est inutile"));
    Ok(true)
}

/// Renomme le résidu tenu `f` PAR SA POIGNÉE (lien ou dossier renommé
/// lui-même, sans être suivi) sous un nom unique de `C:\scripts`, sans
/// jamais écraser (nom déjà pris : nouvel aléa, 3 essais). Renvoie le
/// nouveau nom.
fn mettre_de_cote(f: &mut FichierTenu, residu: Residu, budget: &mut BudgetReessais) -> Result<String, String> {
    let mut derniere = String::from("aucun essai");
    for _ in 0..3 {
        let mut alea = [0u8; 8];
        crate::maj::empreinte::aleatoire(&mut alea)?;
        let destination = Destination::new(&nom_mise_de_cote(residu, &alea)).map_err(|e| e.to_string())?;
        match fichiers::renommer_tenu(f, &destination, budget) {
            Ok(()) => return Ok(destination.texte),
            Err(e) if e.destination_existe() => derniere = e.to_string(),
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(derniere)
}

/// Étapes 2 à 4.
fn placer(t: &mut Transaction, octets: &[u8]) -> Result<(), Echec> {
    // 2. Temporaire écrit et relu conforme sur sa poignée.
    let nouveau = fichiers::ecrire_temporaire_maj(octets, &t.sha256, &t.courant, &mut t.budget)
        .map_err(|e| Echec::new("écriture de RustPiz.exe.maj.tmp", e))?;
    t.id_nouveau = Some(nouveau.identite);
    t.nouveau = Some(nouveau);
    t.etat.etape = Etape::TemporaireEcrit;
    // Tout ce qui peut échouer est préparé AVANT de retirer la cible : entre
    // les étapes 3 et 4, plus rien que les deux renommages.
    let cible = chemin_cible();
    let vers_precedent = Destination::new(&Residu::Precedent.chemin()).map_err(|e| Echec::new("mise de côté de la cible", e))?;
    let vers_cible = Destination::new(&cible).map_err(|e| Echec::new("mise en place", e))?;
    if t.nouveau.is_none() {
        return Err(Echec::new("mise en place", "poignée du nouvel exécutable absente"));
    }
    // 3. Cible mise de côté (par sa poignée tenue depuis les préalables ;
    // cible encore en place tant que ce renommage n'a pas réussi).
    if let Some(f) = t.ancienne_cible.as_mut() {
        fichiers::renommer_tenu(f, &vers_precedent, &mut t.budget).map_err(|e| Echec::new("mise de côté de la cible", e))?;
    }
    t.etat.etape = Etape::CibleMiseDeCote;
    // 4. Nouveau en place, identité vérifiée au chemin. Cible absente depuis
    // l'étape 3 : réessais BREFS seulement (quelques dizaines de ms), puis
    // retour arrière immédiat (restauration de .precedent).
    let Some(n) = t.nouveau.as_mut() else {
        return Err(Echec::new("mise en place", "poignée du nouvel exécutable absente"));
    };
    fichiers::renommer_tenu(n, &vers_cible, &mut BudgetReessais::bref()).map_err(|e| Echec::new("mise en place", e))?;
    t.etat.etape = Etape::NouveauEnPlace;
    let au_chemin = fichiers::identite_chemin(&cible).map_err(|e| Echec::new("mise en place", e))?;
    if !au_chemin.is_some_and(|id| t.id_nouveau.is_some_and(|n| id.meme_fichier(&n))) {
        return Err(Echec::new("mise en place", format!("{cible} n'est pas le nouvel exécutable après le renommage")));
    }
    logging::info(&format!("Mise à jour : v{} en place dans {cible}.", t.vers));
    Ok(())
}

/// Étape 5 : lancement et minuteur de la poignée de main. En cas de succès,
/// la transaction est rangée dans [`TRANSACTION`].
///
/// Poignée du nouvel exécutable pendant le lancement : la poignée
/// `DELETE | GENERIC_READ` est fermée et remplacée par une poignée
/// `GENERIC_READ` seule (partage en lecture seule). Le chargeur de
/// `CreateProcessW` ouvre l'image en lecture/exécution en partageant la
/// lecture (et, d'après le comportement connu, la suppression) : une poignée
/// tenue avec `DELETE` l'obligerait à partager la suppression, ce qui n'est
/// pas garanti ; une poignée de lecture seule est compatible quel que soit
/// son mode de partage, et notre partage en lecture lui laisse
/// lecture/exécution tout en interdisant à quiconque d'écrire, renommer ou
/// supprimer le fichier. La fenêtre entre la fermeture et la réouverture est
/// couverte par l'identité et le SHA-256 relus sur la nouvelle poignée.
fn lancer(t: &mut Transaction, hwnd: HWND) -> Result<(), Echec> {
    const E: &str = "lancement de la nouvelle version";
    if FIN_SESSION.with(|c| c.get()) || fenetre_detruite(hwnd) {
        return Err(Echec::new(E, "arrêt de RustPiz ou fin de session"));
    }
    let Some(n) = t.nouveau.take() else {
        return Err(Echec::new(E, "poignée du nouvel exécutable absente"));
    };
    let lecture = fichiers::rouvrir(n, Acces::Lecture, &mut t.budget).map_err(|e| Echec::new(E, e))?;
    let conforme = fichiers::contenu_conforme(&lecture, t.taille, &t.sha256);
    t.nouveau = Some(lecture);
    if !conforme.map_err(|e| Echec::new(E, e))? {
        return Err(Echec::new(E, "le nouvel exécutable a changé avant son lancement (taille ou SHA-256)"));
    }
    let creation = relance::creation_processus_courant()
        .ok_or_else(|| Echec::new(E, "date de création du processus illisible"))?;
    let ancien_id = t.courant.id_fichier();
    let precedent_id = t.ancienne_cible.as_ref().map(|f| f.identite.id_fichier());
    let arguments = ArgumentsMaj {
        proto: PROTO_EMIS,
        // SÛRETÉ : appel sans paramètre.
        pid: unsafe { GetCurrentProcessId() },
        creation,
        jeton: t.jeton.clone(),
        de: t.de,
        vers: t.vers,
        mode: t.mode,
        ancien_id,
        precedent_id,
        ancien: (t.mode == Mode::Ailleurs).then(|| t.chemin_courant.clone()),
    };
    let enfant = relance::lancer_detache(&chemin_cible(), &arguments_maj(&arguments)).map_err(|e| Echec::new(E, e))?;
    logging::info(&format!(
        "Mise à jour : v{} lancée (pid {}, protocole {PROTO_EMIS}, mode {:?}) ; attente de sa confirmation ({} s au plus).",
        t.vers,
        enfant.id(),
        t.mode,
        super::transaction::DELAI_E1_MS / 1000
    ));
    t.enfant = Some(enfant);
    t.lancement = Some(Instant::now());
    t.etat.etape = Etape::EnfantLance;
    // SÛRETÉ : fenêtre principale du fil courant.
    if unsafe { SetTimer(Some(hwnd), IDT_POIGNEE_MAIN, PAS_POIGNEE_MAIN_MS, None) } == 0 {
        return Err(Echec::new(E, "minuteur de surveillance impossible (SetTimer)"));
    }
    Ok(())
}

// --- Retour arrière -------------------------------------------------------

/// Exécute le retour arrière de `t` depuis son état (journalisé).
fn executer_retour_transaction(t: &mut Transaction, phase: PhaseRetour) -> BilanRetour<String> {
    let actions = retour_arriere(t.etat);
    logging::info(&format!("Mise à jour : retour arrière depuis l'état {:?} : {actions:?}.", t.etat.etape));
    // Budget unique de la transaction : quelques réessais courts restent
    // garantis au retour arrière même si le placement l'a épuisé.
    t.budget.garantir_essais();
    let bilan = executer_retour(&actions, || fin_session_interrompt(phase), |a| executer_action(t, a, phase));
    match (&bilan.echec, bilan.interrompu) {
        (None, None) => logging::info("Mise à jour : retour arrière terminé, ancienne version en place."),
        (None, Some(avant)) => logging::avertir(&format!(
            "Mise à jour : retour arrière INTERROMPU par la fermeture de session avant « {} » (C:\\scripts\\RustPiz.exe \
             est en place : jamais d'arrêt quand il est absent) ; non tentées : {:?}.",
            avant.description(),
            bilan.abandonnees
        )),
        (Some((action, detail)), _) => logging::erreur(&format!(
            "Mise à jour : RETOUR ARRIÈRE EN ÉCHEC à « {} » : {detail} ; non tentées : {:?}. Aucun fichier \
             supprimé sur ce chemin.",
            action.description(),
            bilan.abandonnees
        )),
    }
    bilan
}

/// Une action du retour arrière. Restaurations : toute erreur arrête le
/// retour arrière. Suppressions (toujours en dernier) : décidées par la
/// règle sur la poignée ; un échec est journalisé sans interrompre (résidu
/// nettoyé au prochain démarrage).
fn executer_action(t: &mut Transaction, a: ActionRetour, phase: PhaseRetour) -> Result<(), String> {
    match a {
        ActionRetour::TuerEnfant => match t.enfant.as_mut() {
            None => Ok(()),
            Some(enfant) => {
                if relance::tuer(enfant) {
                    Ok(())
                } else {
                    Err(format!("la nouvelle instance (pid {}) est toujours en cours", enfant.id()))
                }
            }
        },
        ActionRetour::RenommerCibleEnEchec => {
            // Poignée perdue (réouverture en échec) : le nom de la cible est
            // rouvert, l'identité est contrôlée ci-dessous.
            let n = match t.nouveau.take() {
                Some(n) => n,
                None => fichiers::ouvrir_tenu(&chemin_cible(), Acces::Modification, &mut t.budget)
                    .map_err(|e| e.to_string())?
                    .ok_or_else(|| format!("{} est absent", chemin_cible()))?,
            };
            // Poignée de lecture (lancement) : rouverte avec DELETE, même
            // fichier exigé (le processus arrêté peut retenir son image un
            // instant : réessais bornés).
            let mut n = match n.acces {
                Acces::Modification => n,
                Acces::Lecture => fichiers::rouvrir(n, Acces::Modification, &mut t.budget).map_err(|e| e.to_string())?,
            };
            if !t.id_nouveau.is_some_and(|id| id.meme_fichier(&n.identite)) {
                return Err(format!("« {} » n'est plus le nouvel exécutable", n.chemin));
            }
            let r = Destination::new(&Residu::Echec.chemin())
                .and_then(|d| fichiers::renommer_tenu(&mut n, &d, &mut t.budget))
                .map_err(|e| e.to_string());
            t.nouveau = Some(n);
            r
        }
        ActionRetour::RestaurerPrecedent => {
            // Cible absente : restauration terminée quoi qu'il arrive, avec
            // des réessais courts garantis ; fermeture de session : SANS
            // délai (réessais courts seulement).
            t.budget.garantir_essais();
            // Avec fenêtre, tout signal récent (annonce comprise) suffit à
            // supprimer les délais ; sans fenêtre, même prédicat que
            // l'interruption.
            let sans_delai = match phase {
                PhaseRetour::SansFenetre => PhaseRetour::SansFenetre,
                PhaseRetour::Poignee | PhaseRetour::HorsPoignee => PhaseRetour::Poignee,
            };
            if fin_session_interrompt(sans_delai) {
                t.budget.reserver_au_secours();
            }
            let destination = Destination::new(&chemin_cible()).map_err(|e| e.to_string())?;
            let f = t.ancienne_cible.as_mut().ok_or("poignée de RustPiz.exe.precedent absente")?;
            fichiers::renommer_tenu(f, &destination, &mut t.budget).map_err(|e| e.to_string())
        }
        ActionRetour::SupprimerEchec | ActionRetour::SupprimerTemporaire => {
            let residu = if a == ActionRetour::SupprimerEchec { Residu::Echec } else { Residu::Temporaire };
            // Poignée perdue : le nom du résidu est rouvert (identité
            // contrôlée par `supprimer_notre_fichier`).
            let n = t
                .nouveau
                .take()
                .or_else(|| fichiers::ouvrir_tenu(&residu.chemin(), Acces::Modification, &mut t.budget).ok().flatten());
            match n {
                Some(n) => {
                    let supprime = supprimer_notre_fichier(n, residu, t);
                    if residu == Residu::Echec {
                        t.sort_echec = if supprime { SortEchec::Supprime } else { SortEchec::Conserve };
                    }
                }
                None => {
                    if residu == Residu::Echec {
                        t.sort_echec = SortEchec::NonRetrouve;
                    }
                    logging::avertir(&format!("Mise à jour : {} non retrouvé pour suppression.", residu.chemin()));
                }
            }
            Ok(())
        }
    }
}

/// Suppression, selon la règle, de NOTRE nouvel exécutable (`.maj.tmp` ou
/// `.echec`) par sa poignée. Jamais bloquant ; vrai si supprimé (sinon
/// inscrit dans `t.fichiers_touches`).
fn supprimer_notre_fichier(n: FichierTenu, residu: Residu, t: &mut Transaction) -> bool {
    let contexte =
        ContexteSuppression { origine: Origine::Prealables, courante: t.de, courant_est_cible: t.mode == Mode::Cible };
    let n = match n.acces {
        Acces::Modification => n,
        Acces::Lecture => match fichiers::rouvrir(n, Acces::Modification, &mut t.budget) {
            Ok(n) => n,
            Err(e) => {
                logging::avertir(&format!("Mise à jour : {} conservé ({e}) ; nettoyé au prochain démarrage.", residu.chemin()));
                t.fichiers_touches.push(format!("{} non supprimé ({e})", residu.chemin()));
                return false;
            }
        },
    };
    let decision = if n.chemin != residu.chemin() || !t.id_nouveau.is_some_and(|id| id.meme_fichier(&n.identite)) {
        Err("ce n'est pas le fichier attendu".to_string())
    } else {
        match n.faits(&t.courant) {
            Ok(faits) => suppression_residu(residu, &faits, &contexte).map_err(|r| r.to_string()),
            Err(e) => Err(e.to_string()),
        }
    };
    let chemin = n.chemin.clone();
    let resultat = decision.and_then(|()| fichiers::supprimer_tenu(n, &mut t.budget).map_err(|e| e.to_string()));
    match resultat {
        Ok(()) => true,
        Err(raison) => {
            logging::avertir(&format!("Mise à jour : {chemin} conservé ({raison}) ; nettoyé au prochain démarrage."));
            t.fichiers_touches.push(format!("{chemin} non supprimé ({raison})"));
            false
        }
    }
}

// --- Poignée de main (ancienne instance) -----------------------------------

/// Observe la poignée de main de `t` (E1 prioritaire sur la sortie).
fn observer_poignee(t: &mut Transaction) -> PoigneeMain {
    let e1 = t.e1.signale();
    // État illisible : traité comme une sortie (le retour arrière arrête le
    // processus s'il vit encore).
    let sorti = t.enfant.as_mut().is_none_or(|c| !matches!(c.try_wait(), Ok(None)));
    let ecoule = t.lancement.map_or(u64::MAX, |i| u64::try_from(i.elapsed().as_millis()).unwrap_or(u64::MAX));
    poignee_de_main(e1, sorti, ecoule)
}

/// Minuteur [`IDT_POIGNEE_MAIN`] (fenêtre principale `hwnd`).
pub fn traiter_minuteur(hwnd: HWND) {
    let session = etat_session();
    let decision = TRANSACTION.with(|c| c.borrow_mut().as_mut().map(|t| issue_poignee(observer_poignee(t), session)));
    match decision {
        Some(IssuePoignee::Attendre) => {}
        autre => {
            // SÛRETÉ : minuteur de la fenêtre principale (absent : sans effet).
            let _ = unsafe { KillTimer(Some(hwnd), IDT_POIGNEE_MAIN) };
            // Transaction extraite AVANT toute boîte : aucun emprunt pendant
            // une boucle modale.
            let transaction = TRANSACTION.with(|c| c.borrow_mut().take());
            if let (Some(d), Some(t)) = (autre, transaction) {
                conclure_poignee(t, d, hwnd);
            }
        }
    }
}

/// Échec de la poignée de main pendant une fermeture de session confirmée :
/// la nouvelle instance a pu être arrêtée par Windows. Aucun retour arrière
/// (l'ancienne instance pourrait être arrêtée entre deux renommages) : le
/// nouvel exécutable vérifié reste en place.
fn abstention_fin_session(t: &Transaction, d: PoigneeMain) {
    logging::avertir(&format!(
        "Mise à jour : la nouvelle version v{} n'a pas confirmé son démarrage ({}) pendant la fermeture de \
         session (probablement arrêtée par Windows) : aucun retour arrière ; v{} vérifiée reste dans {}{}.",
        t.vers,
        raison_poignee(d),
        t.vers,
        chemin_cible(),
        if t.etat.cible_existait { ", l'ancienne version dans RustPiz.exe.precedent" } else { "" }
    ));
}

/// Issue de la poignée de main, dans la boucle de messages.
fn conclure_poignee(mut t: Transaction, issue: IssuePoignee, hwnd: HWND) {
    let d = match issue {
        IssuePoignee::Attendre => return,
        IssuePoignee::Confirmee => PoigneeMain::Confirmee,
        IssuePoignee::Abstention(d) => {
            abstention_fin_session(&t, d);
            let garde = t.garde.take();
            drop(t);
            relacher_garde(garde, hwnd);
            return;
        }
        IssuePoignee::RetourArriere(d) => d,
    };
    if d == PoigneeMain::Confirmee {
        logging::info(&format!(
            "Mise à jour : v{} a confirmé son démarrage (E1) ; arrêt de cette instance par le chemin de « Quitter », \
             gardien en fin d'exécution.",
            t.vers
        ));
        // EN_COURS reste vrai jusqu'à la fin : plus rien ne doit rouvrir les
        // paramètres ni relancer une opération.
        if let Some(g) = t.garde.take() {
            g.conserver();
        }
        let (vers, mis_de_cote) = (t.vers, t.mis_de_cote);
        CONFIRMEE.with(|c| *c.borrow_mut() = Some(t));
        if !FIN_SESSION.with(|c| c.get()) && !fenetre_detruite(hwnd) {
            tray::notifier(&notification_redemarrage(vers, mis_de_cote));
            quitter(hwnd);
        }
        return;
    }
    logging::erreur(&format!("Mise à jour : v{} n'a pas démarré : {}.", t.vers, raison_poignee(d)));
    echouer(t, hwnd, PhaseRetour::Poignee, |t| message_echec_demarrage(t.de, t.vers, raison_poignee(d), t.sort_echec));
}

// --- Fin de main : poignée de main restante, gardien -----------------------

/// Fin de `main`, APRÈS toutes les restaurations (transparence, animations,
/// barre des tâches ; raccourcis et icône retirés à `WM_DESTROY`) :
/// - poignée de main encore en attente (fenêtre détruite pendant l'attente) :
///   terminée ici (30 s au plus) ; échec = retour arrière, sans relance
///   (l'arrêt était demandé) ;
/// - transaction confirmée : gardien (mutex rendu, attente de E2 ou de la
///   fin de la nouvelle instance, 120 s au plus ; processus sans fenêtre).
pub fn fin_de_main() {
    if let Some(mut t) = TRANSACTION.with(|c| c.borrow_mut().take()) {
        logging::info("Mise à jour : arrêt pendant l'attente de la confirmation de la nouvelle version.");
        loop {
            // Sans fenêtre : l'annonce (jamais annulée désormais) est ignorée.
            let session = etat_session_sans_fenetre(FIN_SESSION.with(|c| c.get()), systeme_en_arret());
            match issue_poignee(observer_poignee(&mut t), session) {
                IssuePoignee::Attendre => std::thread::sleep(Duration::from_millis(u64::from(PAS_POIGNEE_MAIN_MS))),
                IssuePoignee::Abstention(d) => {
                    abstention_fin_session(&t, d);
                    drop(t);
                    break;
                }
                IssuePoignee::Confirmee => {
                    logging::info(&format!("Mise à jour : v{} a confirmé son démarrage (E1).", t.vers));
                    if let Some(g) = t.garde.take() {
                        g.conserver();
                    }
                    CONFIRMEE.with(|c| *c.borrow_mut() = Some(t));
                    break;
                }
                IssuePoignee::RetourArriere(d) => {
                    logging::erreur(&format!("Mise à jour : v{} n'a pas démarré : {}.", t.vers, raison_poignee(d)));
                    let bilan = executer_retour_transaction(&mut t, PhaseRetour::SansFenetre);
                    drop(t);
                    if let Some((action, detail)) = &bilan.echec {
                        if !fin_session_constatee() {
                            boite_erreur(&message_retour_echoue(*action, detail, &bilan.abandonnees));
                        }
                    }
                    break;
                }
            }
        }
    }
    if let Some(t) = CONFIRMEE.with(|c| c.borrow_mut().take()) {
        garder(t);
    }
}

/// Mutex d'instance unique pris par le gardien (sonde) : relâché et fermé à
/// la destruction.
struct MutexTenu(HANDLE);

impl Drop for MutexTenu {
    fn drop(&mut self) {
        // SÛRETÉ : mutex possédé par ce fil (attente réussie), poignée
        // possédée, fermée une seule fois.
        unsafe {
            let _ = windows::Win32::System::Threading::ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

/// Prend le mutex d'instance unique sans attendre : `Some` si personne ne le
/// tient (abandonné compris), `None` si une AUTRE instance le tient (ou s'il
/// ne peut pas être sondé : dans le doute, rien n'est touché).
fn sonder_mutex() -> Option<MutexTenu> {
    // SÛRETÉ : nom constant ; poignée confiée à `MutexTenu` seulement si le
    // mutex est possédé, fermée sinon.
    unsafe {
        let h = match CreateMutexW(None, false, crate::MUTEX_INSTANCE) {
            Ok(h) => h,
            Err(e) => {
                logging::avertir(&format!("Mise à jour (gardien) : mutex d'instance non sondé ({e})."));
                return None;
            }
        };
        let attente = WaitForSingleObject(h, 0);
        if attente == WAIT_OBJECT_0 || attente == WAIT_ABANDONED {
            Some(MutexTenu(h))
        } else {
            let _ = CloseHandle(h);
            None
        }
    }
}

/// Gardien (voir [`fin_de_main`]).
fn garder(mut t: Transaction) {
    if super::liberer_mutex() {
        logging::info(&format!(
            "Mise à jour (gardien) : mutex d'instance rendu ; attente du démarrage complet de v{} ({} s au plus).",
            t.vers,
            DELAI_GARDIEN_MS / 1000
        ));
    } else {
        logging::avertir("Mise à jour (gardien) : mutex d'instance non rendu (poignée absente) ; attente quand même.");
    }
    let debut = Instant::now();
    loop {
        let mut poignees = vec![t.e2.0];
        if let Some(enfant) = t.enfant.as_ref() {
            poignees.push(HANDLE(enfant.as_raw_handle()));
        }
        // SÛRETÉ : poignées possédées par `t`, vivantes pendant l'attente
        // (bornée) ; le résultat est relu ci-dessous objet par objet.
        let _ = unsafe { WaitForMultipleObjects(&poignees, false, PAS_GARDIEN_MS) };
        let e2 = t.e2.signale();
        let enfant_mort = t.enfant.as_mut().is_none_or(relance::enfant_termine);
        let fin_session = fin_session_constatee();
        let mut sonde = None;
        let mut autre_instance = false;
        if enfant_mort && !e2 && !fin_session {
            match sonder_mutex() {
                Some(m) => sonde = Some(m),
                None => autre_instance = true,
            }
        }
        let observation = ObservationGardien {
            e2,
            enfant_mort,
            autre_instance,
            fin_session,
            ecoule_ms: u64::try_from(debut.elapsed().as_millis()).unwrap_or(u64::MAX),
        };
        match gardien(observation) {
            DecisionGardien::Attendre => {}
            DecisionGardien::Sortir => {
                logging::info(&format!("Mise à jour (gardien) : v{} a démarré complètement (E2) ; fin.", t.vers));
                return;
            }
            DecisionGardien::Abstention(raison) => {
                logging::avertir(&format!(
                    "Mise à jour (gardien) : rien n'est touché ({raison:?}) ; v{} reste en place dans C:\\scripts.",
                    t.vers
                ));
                return;
            }
            DecisionGardien::Restaurer => {
                restaurer_et_relancer(t, sonde);
                return;
            }
        }
    }
}

/// Nouvelle instance morte sans E2 : restauration de l'ancienne version
/// (par poignées, identités contrôlées) puis relance avec
/// `--rustpiz-relance-echec-maj`. Le mutex (sonde) est tenu pendant la
/// restauration ; toutes les poignées sont fermées avant la relance.
fn restaurer_et_relancer(mut t: Transaction, sonde: Option<MutexTenu>) {
    logging::erreur(&format!(
        "Mise à jour (gardien) : v{} s'est arrêtée sans confirmer son démarrage complet (E2) ; restauration de v{}.",
        t.vers, t.de
    ));
    let bilan = executer_retour_transaction(&mut t, PhaseRetour::SansFenetre);
    let (de, vers, mode) = (t.de, t.vers, t.mode);
    let chemin_courant = t.chemin_courant.clone();
    drop(t);
    drop(sonde);
    // Retour arrière interrompu par la fermeture de session : aucune relance.
    let relance = if bilan.interrompu.is_some() { None } else { relance_apres_restauration(mode, bilan.reussi()) };
    if let Some(c) = relance {
        let chemin = match c {
            CibleRelanceEchec::Cible => chemin_cible(),
            CibleRelanceEchec::ExeCourant => chemin_courant,
        };
        match relance::lancer(&chemin, &arguments_echec_maj(&ArgumentsEchecMaj { de, vers })) {
            Ok(pid) => logging::info(&format!("Mise à jour (gardien) : v{de} relancée depuis {chemin} (pid {pid}).")),
            Err(e) => {
                logging::erreur(&format!("Mise à jour (gardien) : relance de {chemin} impossible ({e})."));
                if bilan.reussi() && !fin_session_constatee() {
                    boite_erreur(&format!(
                        "La mise à jour vers RustPiz v{vers} n'a pas démarré ; v{de} a été restaurée mais n'a pas pu \
                         être relancée ({e}).\n\nLancez-la vous-même : {chemin}\n\nDétails dans journal.log."
                    ));
                }
            }
        }
    }
    if let Some((action, detail)) = &bilan.echec {
        if !fin_session_constatee() {
            boite_erreur(&message_retour_echoue(*action, detail, &bilan.abandonnees));
        }
    }
}

// --- Nouvelle instance -------------------------------------------------------

/// Relance après mise à jour reconnue par la nouvelle instance (E1 signalé).
pub struct RelanceMajRecue {
    arguments: ArgumentsMaj,
    /// Ancien processus, gardé ouvert depuis avant le mutex.
    ancien: ProcessusTenu,
    /// Mode « ailleurs » : l'image de l'ancien processus était l'ancien
    /// exécutable (identités contrôlées).
    preuve_image: bool,
    e2: Evenement,
}

/// AVANT le mutex : ancien processus ouvert (date de création comparée,
/// poignée gardée), preuve d'image en mode « ailleurs », puis E1. `None` :
/// relance non confirmée (journalisé) -> démarrage normal (l'ancienne
/// instance tient le mutex : celle-ci s'arrêtera, l'ancienne reviendra en
/// arrière faute de E1).
pub fn preparer_relance(a: ArgumentsMaj) -> Option<RelanceMajRecue> {
    logging::info(&format!(
        "Relance après mise à jour v{} -> v{} (protocole {}, mode {:?}, ancienne instance pid {}).",
        a.de, a.vers, a.proto, a.mode, a.pid
    ));
    let ancien = match relance::ouvrir_ancien(a.pid, a.creation) {
        Ok(p) => p,
        Err(fin) => {
            logging::avertir(&format!(
                "Relance après mise à jour : ancienne instance {} ; arguments ignorés (démarrage normal).",
                fin.description()
            ));
            return None;
        }
    };
    let preuve_image = a.mode == Mode::Ailleurs && prouver_image(&ancien, &a);
    let evenements = ouvrir_evenement(&nom_evenement(&a.jeton, 2))
        .and_then(|e2| ouvrir_evenement(&nom_evenement(&a.jeton, 1)).map(|e1| (e1, e2)));
    let (e1, e2) = match evenements {
        Ok(e) => e,
        Err(e) => {
            logging::avertir(&format!("Relance après mise à jour : {e} ; arguments ignorés (démarrage normal)."));
            return None;
        }
    };
    if let Err(e) = e1.signaler() {
        logging::avertir(&format!("Relance après mise à jour : {e} ; arguments ignorés (démarrage normal)."));
        return None;
    }
    logging::info(&format!(
        "Relance après mise à jour : arguments reconnus, E1 signalé ; attente du mutex ({} s au plus).",
        ATTENTE_MUTEX_RELANCE_MS / 1000
    ));
    Some(RelanceMajRecue { arguments: a, ancien, preuve_image, e2 })
}

/// Preuve d'image (mode « ailleurs ») : le fichier de l'image de l'ancien
/// processus (`QueryFullProcessImageNameW`) ET le fichier `ancien` ont tous
/// deux l'identité `vol`/`idx` transmise (comparaison par identité : les
/// textes peuvent différer par la casse ou un nom court sans désigner un
/// autre fichier).
fn prouver_image(ancien: &ProcessusTenu, a: &ArgumentsMaj) -> bool {
    let Some(chemin) = a.ancien.as_deref() else { return false };
    let Some(image) = ancien.image() else {
        logging::avertir("Relance après mise à jour : image de l'ancien processus illisible (ancien exécutable conservé).");
        return false;
    };
    let id = |r: Result<Option<Identite>, ErreurFichier>| r.ok().flatten().map(|i| i.id_fichier());
    let id_image: Option<IdFichier> = id(fichiers::identite_chemin_suivi(&image));
    let id_ancien: Option<IdFichier> = id(fichiers::identite_chemin(chemin));
    let preuve = id_image == Some(a.ancien_id) && id_ancien == Some(a.ancien_id);
    logging::info(&format!(
        "Relance après mise à jour : preuve d'image {} (image « {} », ancien « {chemin} »).",
        if preuve { "conforme" } else { "NON conforme (ancien exécutable conservé)" },
        chemin_affichable(&image)
    ));
    preuve
}

/// Issue d'une suppression selon la règle.
enum IssueSuppression {
    Absent,
    Supprime,
    Conserve(String),
}

/// Supprime `chemin` si `regle` l'accepte sur les faits relevés sur la
/// poignée même de la suppression (lien non suivi, partage en lecture
/// seule). Fichier utilisé (violation de partage) : conservé.
fn supprimer_selon(
    chemin: &str,
    courant: &Identite,
    reessais: bool,
    regle: impl FnOnce(&FichierTenu, &fichiers::Identite) -> Result<(), String>,
) -> IssueSuppression {
    let mut budget = if reessais { BudgetReessais::default() } else { BudgetReessais::epuise() };
    let f = match fichiers::ouvrir_tenu(chemin, Acces::Modification, &mut budget) {
        Ok(None) => return IssueSuppression::Absent,
        Ok(Some(f)) => f,
        Err(e) if e.fichier_utilise() => return IssueSuppression::Conserve(format!("utilisé : {e}")),
        Err(e) => return IssueSuppression::Conserve(e.to_string()),
    };
    if let Err(raison) = regle(&f, courant) {
        return IssueSuppression::Conserve(raison);
    }
    // Suppression : réessais bornés propres (image d'un processus qui vient
    // de finir), comme avant la v0.8.0.
    match fichiers::supprimer_tenu(f, &mut BudgetReessais::default()) {
        Ok(()) => IssueSuppression::Supprime,
        Err(e) => IssueSuppression::Conserve(e.to_string()),
    }
}

/// Règle `regle` appliquée aux faits de `f`.
fn selon_faits(
    regle: impl FnOnce(&super::transaction::FaitsFichier) -> Result<(), super::transaction::RefusSuppressionMaj>,
) -> impl FnOnce(&FichierTenu, &Identite) -> Result<(), String> {
    move |f, courant| {
        let faits = f.faits(courant).map_err(|e| e.to_string())?;
        regle(&faits).map_err(|r| r.to_string())
    }
}

/// Après la prise du mutex, la création de la fenêtre et le premier essai
/// de l'icône (`icone_premier_essai`) : E2 (démarrage réel, même si
/// l'icône a échoué), puis — seulement si l'icône est là — fin de
/// l'ancienne instance attendue (10 s au plus) et suppressions selon les
/// règles (`.precedent`, ancien exécutable en mode « ailleurs »). Renvoie
/// le texte de la notification de démarrage.
pub fn finaliser_relance(r: RelanceMajRecue, icone_premier_essai: bool) -> String {
    let a = &r.arguments;
    let (signaler, supprimer) = fin_demarrage_maj(true, icone_premier_essai);
    if signaler {
        match r.e2.signaler() {
            Ok(()) => logging::info("Relance après mise à jour : démarrage complet signalé (E2)."),
            Err(e) => logging::erreur(&format!("Relance après mise à jour : E2 non signalé ({e}).")),
        }
    }
    let mut conserves = Vec::new();
    if !supprimer {
        logging::avertir("Relance après mise à jour : icône absente au premier essai, anciens fichiers conservés.");
        conserves.push("anciens fichiers (icône absente au premier essai ; nettoyés à un prochain démarrage)".to_string());
        return notification_maj(a.de, a.vers, &conserves);
    }
    let ancien_termine = r.ancien.attendre_fin(ATTENTE_FIN_ANCIEN_MS);
    logging::info(&format!(
        "Relance après mise à jour : ancienne instance {}.",
        if ancien_termine { "terminée" } else { "toujours en cours après 10 s (anciens fichiers conservés)" }
    ));
    let courant = std::env::current_exe()
        .map_err(|e| e.to_string())
        .and_then(|p| fichiers::emplacement_courant(&p, true).map_err(|e| e.to_string()));
    let constat = match courant {
        Ok(c) => c,
        Err(e) => {
            logging::avertir(&format!("Relance après mise à jour : exécutable en cours indéterminé ({e})."));
            conserves.push(format!("anciens fichiers (exécutable en cours indéterminé : {e})"));
            return notification_maj(a.de, a.vers, &conserves);
        }
    };
    let contexte = ContexteSuppression {
        origine: Origine::Relance(ContexteRelance {
            ancien_termine,
            de: a.de,
            ancien_attendu: a.ancien_id,
            precedent_attendu: a.precedent_id,
            preuve_image: r.preuve_image,
        }),
        courante: a.vers,
        courant_est_cible: constat.emplacement == Emplacement::Cible,
    };
    let mut cibles: Vec<(String, bool)> = vec![(Residu::Precedent.chemin(), false)];
    if let (Mode::Ailleurs, Some(ancien)) = (a.mode, a.ancien.as_ref()) {
        cibles.push((ancien.clone(), true));
    }
    for (chemin, est_ancien) in cibles {
        let regle = selon_faits(move |f| {
            if est_ancien {
                suppression_ancien_ailleurs(f, &contexte)
            } else {
                suppression_residu(Residu::Precedent, f, &contexte)
            }
        });
        match supprimer_selon(&chemin, &constat.courant, true, regle) {
            IssueSuppression::Absent => {}
            IssueSuppression::Supprime => logging::info(&format!("Relance après mise à jour : {chemin} supprimé.")),
            IssueSuppression::Conserve(raison) => {
                logging::avertir(&format!("Relance après mise à jour : {chemin} conservé ({raison})."));
                conserves.push(format!("{chemin} ({raison})"));
            }
        }
    }
    notification_maj(a.de, a.vers, &conserves)
}

// --- Démarrage normal -----------------------------------------------------

/// Nettoyage des résidus au démarrage (exécutable à la cible, instance
/// unique, hors relance après mise à jour) : chaque résidu de nom fixe est
/// supprimé selon la règle ; utilisé par un autre programme (ou tenu par le
/// gardien d'une ancienne instance) : ignoré ; `.precedent` de version
/// supérieure ou fichier inconnu : conservé.
pub fn nettoyer_residus(instance_unique: bool, relance_maj: bool) {
    let Some(courante) = crate::maj::version_courante() else { return };
    let constat = match fichiers::verifier_dossier_cible(false) {
        Ok(false) => return,
        Ok(true) => std::env::current_exe()
            .map_err(|e| e.to_string())
            .and_then(|p| fichiers::emplacement_courant(&p, true).map_err(|e| e.to_string())),
        Err(e) => Err(e.to_string()),
    };
    let constat = match constat {
        Ok(c) => c,
        Err(e) => {
            logging::avertir(&format!("Nettoyage des résidus de mise à jour : emplacement indéterminé ({e})."));
            return;
        }
    };
    if !nettoyage_au_demarrage(constat.emplacement == Emplacement::Cible, instance_unique, relance_maj) {
        return;
    }
    let contexte = ContexteSuppression { origine: Origine::DemarrageNormal, courante, courant_est_cible: true };
    for residu in Residu::TOUS {
        let chemin = residu.chemin();
        let regle = selon_faits(|f| suppression_residu(residu, f, &contexte));
        match supprimer_selon(&chemin, &constat.courant, false, regle) {
            IssueSuppression::Absent => {}
            IssueSuppression::Supprime => logging::info(&format!("Nettoyage : résidu de mise à jour {chemin} supprimé.")),
            IssueSuppression::Conserve(raison) => {
                logging::info(&format!("Nettoyage : résidu de mise à jour {chemin} conservé ({raison})."));
            }
        }
    }
}
