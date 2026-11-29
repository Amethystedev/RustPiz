//! « Lancer au démarrage » (v0.7.1) : installation dans `C:\scripts` et
//! entrée de démarrage de Windows, appliquées par « Valider » (« Tester » et
//! « Fermer » n'y touchent pas) et, depuis la v0.7.2, par la vérification au
//! lancement ([`verifier_au_lancement`], seulement si `config.toml` contient
//! `lancer_au_demarrage = true`).
//!
//! Case cochée :
//! - l'exécutable en cours EST `C:\scripts\RustPiz.exe` (même fichier,
//!   comparaison par identité) : seule l'entrée de démarrage est créée ou
//!   corrigée (et réactivée si l'utilisateur l'avait désactivée) ;
//! - sinon : la cible est remplacée par une copie vérifiée de l'exécutable
//!   en cours (dossier créé si besoin), l'entrée de démarrage est écrite,
//!   puis — sur un message posté, hors de la fenêtre de paramètres — une
//!   boîte annonce la relance ; la nouvelle instance est lancée AVANT
//!   l'arrêt de celle-ci (chemin de « Quitter ») ; elle attend sa fin réelle
//!   puis supprime l'ancien exécutable s'il est sûr de le faire.
//!
//! Case décochée : seule l'entrée de démarrage est retirée (absente = pas
//! une erreur). Exception (v0.7.2, [`conserver_intention_au_valider`]) :
//! case non touchée, `config.toml` à vrai et entrée `Run` absente (nouvel
//! essai en attente) : « Valider » ne touche ni au registre ni à l'option.
//!
//! Au lancement, tests dans cet ordre : option de `config.toml` (sinon rien),
//! emplacement (ailleurs : même installation que « Valider »), entrée `Run`
//! (ajoutée ou corrigée). Différences avec « Valider » : `StartupApproved`
//! n'est jamais modifié ; une instance dont la ligne de commande contient le
//! drapeau de relance n'installe JAMAIS (anti-boucle) ; en cas d'échec,
//! `config.toml` reste inchangé (nouvel essai au lancement suivant). Pas de
//! vérification si l'instance unique n'a pas pu être contrôlée. La
//! copie se fait pendant l'initialisation ; les boîtes (relance ou échec)
//! sont affichées depuis la boucle de messages (messages postés).
//!
//! Robustesse : en cas d'échec (dossier, copie, remplacement, registre,
//! lancement), message clair, journal, l'application continue et l'ancien
//! exécutable est conservé ; on ne quitte jamais sans qu'une instance
//! tourne. Aucun script (cmd/PowerShell), aucune suppression de
//! `Zone.Identifier`.
//!
//! État (fil principal) : `EN_COURS` bloque l'ouverture des paramètres et
//! diffère « Quitter » pendant une opération (boîtes modales comprises) ;
//! il est remis à faux sur tous les chemins, sauf la relance réussie (qui
//! quitte). Aucun emprunt n'est tenu pendant une boucle modale.
//!
//! Mise à jour (v0.8.0, module `crate::maj`) : la proposition et le
//! téléchargement prennent la même garde ([`GardeOperation`]) ; le
//! placement de l'exécutable téléchargé, la relance, le gardien et la
//! nouvelle instance sont dans [`maj`] (décisions pures : `transaction.rs`).
//! Formes de ligne de commande de la mise à jour : `protocole.rs`.

mod decision;
mod fichiers;
pub mod maj;
mod protocole;
mod registre;
mod relance;
mod transaction;

use std::cell::{Cell, RefCell};
use std::fmt;
use std::path::PathBuf;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{GetCurrentProcessId, ReleaseMutex};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, IsWindow, MessageBoxW, PostMessageW, MB_ICONERROR, MB_ICONINFORMATION, MB_OK,
    MB_SETFOREGROUND, MB_TOPMOST, MESSAGEBOX_STYLE,
};

pub use decision::tronquer_utf16;
pub use decision::{notification_demarrage, IssueLancement};
use decision::{
    analyser_arguments, arguments_relance, attente_mutex_ms, chemin_affichable, chemin_ancien_acceptable,
    chemin_cible, contient_drapeau_relance, decider, demarrage_effectif, etat_run, message_echec,
    message_echec_lancement, message_relance, poursuite, run_pointe_vers, valeur_run,
    verification_lancement, ActionLancement, AnalyseArguments, Approbation, ArgumentsRelance,
    Declencheur, Emplacement, EtatDemarrage, EtatRun, Etape, Plan, Poursuite, ATTENTE_ANCIEN_MS,
    DOSSIER_CIBLE, REVERIFICATION_ANCIEN_MS,
};
use fichiers::{Constat, ErreurFichier, IssueSuppression};
use relance::FinAncien;

use crate::config;
use crate::logging;
use crate::maj::version::Version;
use crate::tray;

/// Relance prête (installation réussie), exécutée sur message posté.
struct RelancePrete {
    cible: String,
    arguments: ArgumentsRelance,
    demarrage: EtatDemarrage,
}

thread_local! {
    /// Opération d'installation en cours (boîtes modales comprises).
    static EN_COURS: Cell<bool> = const { Cell::new(false) };
    /// « Quitter » demandé pendant l'opération (honoré à sa fin).
    static QUITTER_DEMANDE: Cell<bool> = const { Cell::new(false) };
    /// Fin de session Windows confirmée : ne plus rien lancer.
    static FIN_SESSION: Cell<bool> = const { Cell::new(false) };
    /// Fin de session ANNONCÉE (`WM_QUERYENDSESSION`), ni confirmée ni
    /// annulée : instant de l'annonce (mise à jour : la fin de la nouvelle
    /// instance peut être observée avant notre `WM_ENDSESSION`).
    static ANNONCE_FIN_SESSION: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
    /// Fenêtre principale détruite (`WM_DESTROY`) : l'application s'arrête.
    static FENETRE_DETRUITE: Cell<bool> = const { Cell::new(false) };
    /// Relance préparée (« Valider » ou vérification au lancement).
    static RELANCE: RefCell<Option<RelancePrete>> = const { RefCell::new(None) };
    /// Échec de la vérification au lancement, à afficher par message posté.
    static ECHEC_LANCEMENT: RefCell<Option<Echec>> = const { RefCell::new(None) };
    /// Forme de la ligne de commande de ce lancement (v0.8.0).
    static ORIGINE: Cell<Origine> = const { Cell::new(Origine::Normale) };
    /// Poignée du mutex d'instance unique possédé (0 : aucune), rendue par
    /// le gardien de la mise à jour (v0.8.0).
    static MUTEX: Cell<isize> = const { Cell::new(0) };
}

/// Mémorise la poignée du mutex d'instance unique possédé par ce fil
/// (`main`), pour que le gardien de la mise à jour le rende.
pub fn memoriser_mutex(h: HANDLE) {
    MUTEX.with(|c| c.set(h.0 as isize));
}

/// Rend le mutex d'instance unique (`ReleaseMutex` puis `CloseHandle`, fil
/// de `main`) ; faux si aucune poignée n'est mémorisée ou si la libération
/// échoue (la poignée est fermée quand même).
fn liberer_mutex() -> bool {
    let brut = MUTEX.with(|c| c.replace(0));
    if brut == 0 {
        return false;
    }
    let h = HANDLE(brut as *mut core::ffi::c_void);
    // SÛRETÉ : poignée du mutex possédé par ce fil (prise dans `main`, même
    // fil), fermée une seule fois (valeur remise à 0).
    unsafe {
        let libere = ReleaseMutex(h).is_ok();
        let _ = CloseHandle(h);
        libere
    }
}

/// Forme de la ligne de commande de ce lancement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origine {
    /// Aucun argument, ou arguments invalides (démarrage normal).
    Normale,
    /// Relance après installation (forme v0.7.1) : vérifie les mises à jour
    /// normalement.
    RelanceInstallation,
    /// Relance après mise à jour (forme reconnue).
    RelanceMaj,
    /// Instance restaurée après l'échec d'une mise à jour.
    EchecMaj { de: Version, vers: Version },
}

/// Vrai si une opération d'installation est en cours.
pub fn operation_en_cours() -> bool {
    EN_COURS.with(|c| c.get())
}

/// « Quitter » demandé pendant une opération : honoré à sa fin.
pub fn noter_quitter() {
    QUITTER_DEMANDE.with(|c| c.set(true));
    logging::info("Installation en cours : « Quitter » sera exécuté à la fin de l'opération.");
}

/// Fin de session Windows confirmée (`WM_ENDSESSION`).
pub fn noter_fin_session() {
    FIN_SESSION.with(|c| c.set(true));
}

/// Fin de session annoncée (`WM_QUERYENDSESSION`) : le premier instant est
/// gardé jusqu'à confirmation ou annulation.
pub fn noter_fin_session_annoncee() {
    ANNONCE_FIN_SESSION.with(|c| {
        if c.get().is_none() {
            c.set(Some(std::time::Instant::now()));
        }
    });
}

/// Fin de session annulée (`WM_ENDSESSION`, wParam nul).
pub fn noter_fin_session_annulee() {
    ANNONCE_FIN_SESSION.with(|c| c.set(None));
}

/// Destruction de la fenêtre principale (`WM_DESTROY`), y compris pendant
/// une boîte (fermeture externe) : plus rien ne doit être lancé.
pub fn noter_destruction() {
    FENETRE_DETRUITE.with(|c| c.set(true));
}

/// Vrai si la fenêtre principale `hwnd` est détruite.
fn fenetre_detruite(hwnd: HWND) -> bool {
    FENETRE_DETRUITE.with(|c| c.get()) || !unsafe { IsWindow(Some(hwnd)) }.as_bool()
}

/// Fin de session Windows confirmée (mise à jour : plus rien à proposer).
pub fn fin_session() -> bool {
    FIN_SESSION.with(|c| c.get())
}

/// Vrai si la fenêtre principale `hwnd` est détruite (ou en cours de
/// destruction).
pub fn fenetre_principale_detruite(hwnd: HWND) -> bool {
    fenetre_detruite(hwnd)
}

/// Nouvel essai à la vérification au lancement : vrai si `config.toml`
/// contient `lancer_au_demarrage = true` (texte des messages d'échec).
fn nouvel_essai_prevu() -> bool {
    config::charger().lancer_au_demarrage
}

/// Rejoue un « Quitter » demandé pendant l'opération (par message posté).
fn rejouer_quitter() {
    if QUITTER_DEMANDE.with(|c| c.replace(false)) {
        tray::demander_quitter();
    }
}

/// Garde d'opération : `EN_COURS` vrai pendant sa vie, remis à faux à sa
/// destruction (sauf [`GardeOperation::conserver`]). Partagée avec la mise
/// à jour (`crate::maj`, v0.8.0) : proposition, téléchargement, placement.
pub(crate) struct GardeOperation {
    conservee: bool,
}

impl GardeOperation {
    /// Prend la garde (`None` si une opération est déjà en cours).
    pub(crate) fn prendre() -> Option<GardeOperation> {
        if EN_COURS.with(|c| c.replace(true)) {
            return None;
        }
        Some(GardeOperation { conservee: false })
    }

    /// Laisse `EN_COURS` vrai après la destruction (relance préparée).
    fn conserver(mut self) {
        self.conservee = true;
    }

    /// Relâche la garde puis rejoue un « Quitter » demandé pendant
    /// l'opération.
    pub(crate) fn terminer(self) {
        drop(self);
        rejouer_quitter();
    }
}

impl Drop for GardeOperation {
    fn drop(&mut self) {
        if !self.conservee {
            EN_COURS.with(|c| c.set(false));
        }
    }
}

/// Issue de [`appliquer_choix`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Issue {
    /// Entrée de démarrage retirée (ou déjà absente).
    Retiree,
    /// Entrée de démarrage créée ou corrigée (exécutable déjà à la cible).
    Inscrite,
    /// Copie installée et entrée écrite ; relance à exécuter
    /// ([`poster_relance`]).
    RelancePreparee,
    /// Nouvel essai en attente conservé : registre non touché
    /// ([`conserver_intention_au_valider`]).
    Inchangee,
}

/// Échec de [`appliquer_choix`].
#[derive(Debug, Clone)]
pub struct Echec {
    pub etape: Etape,
    pub detail: String,
}

impl Echec {
    fn new(etape: Etape, detail: impl fmt::Display) -> Echec {
        Echec { etape, detail: detail.to_string() }
    }

    /// Message complet pour la boîte de dialogue.
    fn message(&self) -> String {
        message_echec(self.etape, &self.detail, nouvel_essai_prevu())
    }
}

impl fmt::Display for Echec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} : {}", self.etape, self.detail)
    }
}

/// Étape d'échec d'une erreur de fichier.
fn echec_fichier(e: ErreurFichier) -> Echec {
    let etape = match &e {
        ErreurFichier::ExeIntrouvable(_) => Etape::ExeCourant,
        ErreurFichier::DossierLien => Etape::DossierLien,
        ErreurFichier::CreationDossier(_) => Etape::CreationDossier,
        ErreurFichier::CibleInvalide => Etape::CibleInvalide,
        ErreurFichier::TemporaireRefuse(_) => Etape::Copie,
        ErreurFichier::CopieDifferente(_) => Etape::CopieDifferente,
        ErreurFichier::CibleNonConforme | ErreurFichier::CibleLectureSeule(_) => Etape::Remplacement,
        ErreurFichier::Windows { operation, .. } if operation.starts_with("remplacement") => {
            Etape::Remplacement
        }
        _ => Etape::Copie,
    };
    let mut detail = e.to_string();
    if etape == Etape::Remplacement && e.fichier_utilise() {
        detail.push_str(&format!(
            "\n{} est peut-être utilisé par un autre programme ou par RustPiz lancé dans une \
             autre session : fermez-le puis réessayez.",
            chemin_cible()
        ));
    }
    Echec::new(etape, detail)
}

/// État RÉEL du démarrage automatique (registre) : `None` si illisible.
pub fn etat_reel() -> Option<bool> {
    let run = match registre::lire_run() {
        Ok(r) => r,
        Err(e) => {
            logging::avertir(&format!("Installation : état du démarrage illisible ({e})."));
            return None;
        }
    };
    let approbation = match registre::lire_approbation() {
        Ok(a) => a,
        Err(e) => {
            logging::avertir(&format!("Installation : état du démarrage illisible ({e})."));
            return None;
        }
    };
    Some(demarrage_effectif(run.as_deref(), approbation, &chemin_cible()))
}

/// « Valider » : vrai s'il faut laisser le registre tel quel et garder
/// `lancer_au_demarrage = true` ([`decision::conserver_intention`]).
/// `config_avant` : valeur de `config.toml` AVANT l'enregistrement. Registre
/// illisible : faux (comportement habituel).
pub fn conserver_intention_au_valider(case_touchee: bool, case_cochee: bool, config_avant: bool) -> bool {
    decision::conserver_intention(case_touchee, case_cochee, config_avant, || match registre::lire_run() {
        Ok(valeur) => etat_run(valeur.as_deref(), &chemin_cible()),
        Err(e) => {
            logging::avertir(&format!("Installation : entrée Run illisible ({e})."));
            EtatRun::Illisible
        }
    })
}

/// Applique l'état voulu de « Lancer au démarrage » (bouton « Valider »).
/// `EN_COURS` est remis à faux sur tous les chemins sauf
/// [`Issue::RelancePreparee`] (la relance le prend en charge).
pub fn appliquer_choix(voulu: bool) -> Result<Issue, Echec> {
    let Some(garde) = GardeOperation::prendre() else {
        return Err(Echec::new(Etape::OperationEnCours, "une installation est déjà en cours"));
    };
    let resultat = appliquer_interne(voulu);
    match &resultat {
        Ok(Issue::RelancePreparee) => garde.conserver(),
        _ => drop(garde),
    }
    match &resultat {
        Ok(issue) => logging::info(&format!("Installation : « Lancer au démarrage » = {voulu} -> {issue:?}.")),
        Err(e) => logging::erreur(&format!("Installation : « Lancer au démarrage » = {voulu} : échec ({e}).")),
    }
    resultat
}

fn echec_registre(e: registre::ErreurRegistre) -> Echec {
    Echec::new(Etape::Registre, e)
}

fn appliquer_interne(voulu: bool) -> Result<Issue, Echec> {
    let cible = chemin_cible();
    if !voulu {
        registre::supprimer_run().map_err(echec_registre)?;
        registre::supprimer_approbation().map_err(echec_registre)?;
        return Ok(Issue::Retiree);
    }
    let constatation = constater()?;
    match decider(voulu, constatation.constat.emplacement) {
        Plan::Retirer => Ok(Issue::Retiree),
        Plan::InscrireSeulement => {
            let run = registre::lire_run().map_err(echec_registre)?;
            if !run.as_deref().is_some_and(|v| run_pointe_vers(v, &cible)) {
                ecrire_entree_run()?;
            }
            traiter_approbation(Declencheur::Validation)?;
            Ok(Issue::Inscrite)
        }
        Plan::Installer => {
            preparer_installation(&constatation, Declencheur::Validation)?;
            Ok(Issue::RelancePreparee)
        }
    }
}

/// Faits sur l'exécutable en cours, nécessaires à l'installation.
struct Constatation {
    courant: PathBuf,
    dossier_existe: bool,
    constat: Constat,
}

/// Détermine l'emplacement de l'exécutable en cours (aucune écriture).
fn constater() -> Result<Constatation, Echec> {
    let courant = std::env::current_exe().map_err(|e| Echec::new(Etape::ExeCourant, e))?;
    let dossier_existe = fichiers::verifier_dossier_cible(false).map_err(echec_fichier)?;
    let constat = fichiers::emplacement_courant(&courant, dossier_existe).map_err(echec_fichier)?;
    Ok(Constatation { courant, dossier_existe, constat })
}

/// Écrit l'entrée de démarrage vers la cible.
fn ecrire_entree_run() -> Result<(), Echec> {
    registre::ecrire_run(&valeur_run(&chemin_cible())).map_err(echec_registre)?;
    logging::info("Installation : entrée de démarrage écrite (Run\\RustPiz).");
    Ok(())
}

/// `StartupApproved` : « Valider » réactive un démarrage désactivé ; au
/// lancement, la valeur est seulement LUE (journal, texte de l'annonce) et
/// une lecture impossible n'est pas un échec.
fn traiter_approbation(declencheur: Declencheur) -> Result<EtatDemarrage, Echec> {
    if declencheur.reactive_approbation() {
        if registre::activer_approbation_si_desactivee().map_err(echec_registre)? {
            logging::info("Installation : démarrage réactivé (StartupApproved).");
        }
        return Ok(EtatDemarrage::Actif);
    }
    Ok(match registre::lire_approbation() {
        Ok(Approbation::Desactivee) => {
            logging::info(
                "Vérification au lancement : StartupApproved = démarrage désactivé par \
                 l'utilisateur (choix respecté, valeur non modifiée).",
            );
            EtatDemarrage::Desactive
        }
        Ok(a) => {
            logging::info(&format!("Vérification au lancement : StartupApproved = {a:?} (non modifié)."));
            EtatDemarrage::Actif
        }
        Err(e) => {
            logging::avertir(&format!("Vérification au lancement : StartupApproved illisible ({e})."));
            EtatDemarrage::Inconnu
        }
    })
}

/// Installation depuis un autre emplacement (commune à « Valider » et à la
/// vérification au lancement) : copie vérifiée, entrée de démarrage, puis
/// relance mémorisée (exécutée sur message posté).
fn preparer_installation(c: &Constatation, declencheur: Declencheur) -> Result<(), Echec> {
    if c.constat.cible_invalide {
        return Err(echec_fichier(ErreurFichier::CibleInvalide));
    }
    if !c.dossier_existe {
        fichiers::verifier_dossier_cible(true).map_err(echec_fichier)?;
    }
    // Chemin transmis à la nouvelle instance : il doit être accepté par son
    // analyse des arguments, sinon elle démarrerait en mode normal et
    // s'arrêterait aussitôt (instance unique) pendant que celle-ci quitte.
    // Vérifié AVANT toute copie.
    let ancien = c
        .courant
        .to_str()
        .map(|c| chemin_affichable(c).into_owned())
        .ok_or_else(|| Echec::new(Etape::ExeCourant, "chemin de l'exécutable non Unicode"))?;
    if !chemin_ancien_acceptable(&ancien) {
        return Err(Echec::new(
            Etape::ExeCourant,
            format!("chemin non pris en charge pour la relance : {ancien}"),
        ));
    }
    let creation = relance::creation_processus_courant()
        .ok_or_else(|| Echec::new(Etape::ExeCourant, "date de création du processus illisible"))?;
    fichiers::installer_fichier(&c.courant, &c.constat.courant).map_err(echec_fichier)?;
    ecrire_entree_run()?;
    let demarrage = traiter_approbation(declencheur)?;
    let arguments = ArgumentsRelance { pid: unsafe { GetCurrentProcessId() }, creation, ancien };
    let prete = RelancePrete { cible: chemin_cible(), arguments, demarrage };
    RELANCE.with(|r| *r.borrow_mut() = Some(prete));
    Ok(())
}

/// Lit l'état de l'entrée `Run` (vérification au lancement). Lecture
/// impossible : la raison est rangée dans `erreur`.
fn lire_etat_run(erreur: &mut Option<String>) -> EtatRun {
    match registre::lire_run() {
        Ok(valeur) => {
            let etat = etat_run(valeur.as_deref(), &chemin_cible());
            logging::info(&format!("Vérification au lancement : entrée Run = {etat:?}."));
            etat
        }
        Err(e) => {
            logging::avertir(&format!("Vérification au lancement : entrée Run illisible ({e})."));
            *erreur = Some(e.to_string());
            EtatRun::Illisible
        }
    }
}

/// Vérification au lancement (v0.7.2), à appeler une fois, avant la boucle
/// de messages, une fois la fenêtre principale créée (instance unique
/// confirmée, relance reçue finalisée). `intention` : `lancer_au_demarrage`
/// de `config.toml` (faux aussi si le fichier est absent ou invalide).
/// N'affiche aucune boîte et n'écrit jamais `config.toml`. Pour
/// [`IssueLancement::RelancePrevue`] et un échec signalé par boîte,
/// `EN_COURS` reste vrai jusqu'au traitement du message posté.
pub fn verifier_au_lancement(intention: bool) -> IssueLancement {
    let Some(garde) = GardeOperation::prendre() else {
        logging::avertir("Vérification au lancement ignorée : une installation est déjà en cours.");
        return IssueLancement::Normale;
    };
    let relance = contient_drapeau_relance(
        std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()),
    );
    logging::info(&format!(
        "Vérification au lancement : lancer_au_demarrage = {intention}, drapeau de relance = {relance}."
    ));
    let mut erreur_run = None;
    let action = verification_lancement(
        intention,
        relance,
        || {
            let c = constater()?;
            logging::info(&format!(
                "Vérification au lancement : emplacement = {:?}.",
                c.constat.emplacement
            ));
            Ok::<_, Echec>((c.constat.emplacement, c))
        },
        || lire_etat_run(&mut erreur_run),
    );
    match action {
        ActionLancement::Desactive => {
            logging::info("Vérification au lancement : option désactivée, aucune action.");
        }
        ActionLancement::RelanceHorsCible => logging::avertir(
            "Vérification au lancement : instance relancée hors de C:\\scripts, aucune installation \
             (protection contre les boucles).",
        ),
        ActionLancement::EmplacementIndetermine(e) => {
            logging::erreur(&format!(
                "Vérification au lancement : emplacement indéterminé, aucune action ({e})."
            ));
            return signaler_echec_lancement(garde, e);
        }
        ActionLancement::Installer(c) => {
            logging::info("Vérification au lancement : installation dans C:\\scripts.");
            return match preparer_installation(&c, Declencheur::Lancement) {
                Ok(()) => poster_relance_lancement(garde),
                Err(e) => {
                    logging::erreur(&format!("Vérification au lancement : installation en échec ({e})."));
                    signaler_echec_lancement(garde, e)
                }
            };
        }
        action @ (ActionLancement::AjouterRun | ActionLancement::CorrigerRun) => {
            logging::info(if matches!(action, ActionLancement::AjouterRun) {
                "Vérification au lancement : ajout de l'entrée de démarrage."
            } else {
                "Vérification au lancement : correction de l'entrée de démarrage."
            });
            if let Err(e) = ecrire_entree_run() {
                logging::erreur(&format!("Vérification au lancement : échec ({e})."));
                return signaler_echec_lancement(garde, e);
            }
            // Lecture seule, pour le journal (jamais d'erreur au lancement).
            let _ = traiter_approbation(Declencheur::Lancement);
            logging::info("Vérification au lancement : terminée.");
        }
        ActionLancement::RunCorrect => {
            let _ = traiter_approbation(Declencheur::Lancement);
            logging::info("Vérification au lancement : entrée de démarrage correcte, rien n'est écrit.");
        }
        ActionLancement::RunIllisible => {
            logging::avertir("Vérification au lancement : registre illisible, rien n'est écrit.");
            let raison = erreur_run.unwrap_or_default();
            return signaler_echec_lancement(
                garde,
                Echec::new(
                    Etape::Registre,
                    format!("entrée de démarrage illisible, rien n'a été écrit. {raison}"),
                ),
            );
        }
    }
    garde.terminer();
    IssueLancement::Normale
}

/// Poste la relance préparée au lancement. Échec : abandon, `EN_COURS`
/// relâché ; l'appelant poursuit le démarrage normal (barre comprise).
fn poster_relance_lancement(garde: GardeOperation) -> IssueLancement {
    match poster(tray::WM_RELANCE_INSTALLATION) {
        Ok(()) => {
            garde.conserver();
            logging::info("Vérification au lancement : relance préparée.");
            IssueLancement::RelancePrevue
        }
        Err(raison) => {
            RELANCE.with(|r| r.borrow_mut().take());
            logging::erreur(&format!(
                "Vérification au lancement : relance abandonnée ({raison}) ; RustPiz continue."
            ));
            garde.terminer();
            IssueLancement::RelanceImpossible
        }
    }
}

/// Mémorise l'échec `e` et poste son affichage. Message impossible à
/// poster : seulement le journal et la notification de démarrage.
fn signaler_echec_lancement(garde: GardeOperation, e: Echec) -> IssueLancement {
    ECHEC_LANCEMENT.with(|c| *c.borrow_mut() = Some(e));
    match poster(tray::WM_ECHEC_LANCEMENT) {
        Ok(()) => garde.conserver(),
        Err(raison) => {
            ECHEC_LANCEMENT.with(|c| c.borrow_mut().take());
            logging::erreur(&format!("Vérification au lancement : message d'échec non affiché ({raison})."));
            garde.terminer();
        }
    }
    IssueLancement::Echec
}

/// [`interrompre`] pour la mise à jour (après sa boîte de proposition).
pub(crate) fn interrompre_operation(hwnd: HWND) -> bool {
    interrompre(hwnd)
}

/// Mise à jour : chemin lisible de l'exécutable en cours s'il n'est PAS
/// `C:\scripts\RustPiz.exe` (il sera supprimé après la mise à jour) ;
/// `None` s'il y est, ou si l'emplacement est indéterminé (journalisé).
pub fn chemin_ancien_pour_maj() -> Option<String> {
    match constater() {
        Ok(c) if c.constat.emplacement == Emplacement::Ailleurs => Some(chemin_exe_affichable()),
        Ok(_) => None,
        Err(e) => {
            logging::avertir(&format!("Mise à jour : emplacement de l'exécutable indéterminé ({e})."));
            None
        }
    }
}

/// Vrai si ce lancement peut vérifier les mises à jour : ni relance après
/// mise à jour, ni instance restaurée après son échec (une relance après
/// installation v0.7.1/v0.7.2 vérifie normalement).
pub fn verification_maj_permise() -> bool {
    matches!(ORIGINE.with(|o| o.get()), Origine::Normale | Origine::RelanceInstallation)
}

/// Texte de la notification de démarrage d'une instance restaurée après
/// l'échec d'une mise à jour.
pub fn texte_echec_maj() -> Option<String> {
    match ORIGINE.with(|o| o.get()) {
        Origine::EchecMaj { de, vers } => Some(format!(
            "La mise à jour vers v{vers} n'a pas démarré ; v{de} restaurée. Voir journal.log."
        )),
        _ => None,
    }
}

/// Vrai si l'opération en attente doit s'arrêter là (fin de session,
/// fenêtre principale détruite, ou « Quitter » demandé, alors exécuté) ;
/// `EN_COURS` est alors relâché.
fn interrompre(hwnd: HWND) -> bool {
    match poursuite(
        FIN_SESSION.with(|c| c.get()),
        fenetre_detruite(hwnd),
        QUITTER_DEMANDE.with(|c| c.get()),
    ) {
        Poursuite::Continuer => false,
        Poursuite::FinSession => {
            logging::info("Installation : fin de session, ni message ni relance.");
            EN_COURS.with(|c| c.set(false));
            true
        }
        Poursuite::Arret => {
            logging::info(
                "Installation : fenêtre principale détruite (arrêt en cours), ni message ni relance.",
            );
            QUITTER_DEMANDE.with(|c| c.set(false));
            EN_COURS.with(|c| c.set(false));
            true
        }
        Poursuite::Quitter => {
            logging::info("Installation : « Quitter » demandé, aucune relance (exécutable actuel conservé).");
            QUITTER_DEMANDE.with(|c| c.set(false));
            EN_COURS.with(|c| c.set(false));
            quitter(hwnd);
            true
        }
    }
}

/// Affiche l'échec de la vérification au lancement (message
/// `WM_ECHEC_LANCEMENT` de la fenêtre principale `hwnd`).
pub fn executer_echec_lancement(hwnd: HWND) {
    // Pris AVANT la boîte : aucun emprunt pendant la boucle modale.
    let Some(e) = ECHEC_LANCEMENT.with(|c| c.borrow_mut().take()) else {
        logging::avertir("Installation : message d'échec sans échec mémorisé (ignoré).");
        return;
    };
    if interrompre(hwnd) {
        return;
    }
    unsafe {
        boite(
            None,
            &e.message(),
            w!("RustPiz — Lancer au démarrage"),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST,
        );
    }
    EN_COURS.with(|c| c.set(false));
    if !FIN_SESSION.with(|c| c.get()) && !fenetre_detruite(hwnd) {
        rejouer_quitter();
    }
}

/// Affiche une boîte de message (texte et titre convertis).
unsafe fn boite(parent: Option<HWND>, texte: &str, titre: PCWSTR, style: MESSAGEBOX_STYLE) {
    let large: Vec<u16> = texte.encode_utf16().chain(std::iter::once(0)).collect();
    MessageBoxW(parent, PCWSTR(large.as_ptr()), titre, style);
}

/// Affiche l'échec `e` (fenêtre `parent`, sous garde d'opération : les
/// paramètres ne peuvent pas être rouverts et « Quitter » est différé
/// pendant la boîte, puis rejoué).
pub fn afficher_echec(parent: HWND, e: &Echec) {
    let garde = GardeOperation::prendre();
    unsafe {
        let parent = IsWindow(Some(parent)).as_bool().then_some(parent);
        boite(
            parent,
            &e.message(),
            w!("RustPiz — Lancer au démarrage"),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
    if let Some(g) = garde {
        g.terminer();
    }
}

/// Poste `message` à la fenêtre principale.
fn poster(message: u32) -> Result<(), String> {
    let hwnd = tray::fenetre_principale().ok_or("fenêtre principale absente")?;
    unsafe { PostMessageW(Some(hwnd), message, WPARAM(0), LPARAM(0)) }
        .map_err(|e| format!("PostMessageW : {e}"))
}

/// Abandonne une relance préparée (message impossible à poster).
fn abandonner_relance(raison: &str) {
    RELANCE.with(|r| r.borrow_mut().take());
    EN_COURS.with(|c| c.set(false));
    logging::erreur(&format!("Installation : relance abandonnée ({raison}) ; RustPiz continue."));
    // Fenêtre principale détruite : l'application s'arrête, rien d'autre.
    let Some(hwnd) = tray::fenetre_principale() else { return };
    if fenetre_detruite(hwnd) {
        return;
    }
    let essai = if nouvel_essai_prevu() { " Nouvel essai au prochain lancement." } else { "" };
    tray::notifier(&tronquer_utf16(
        &format!(
            "Relance impossible : RustPiz continue ici. Copie dans C:\\scripts et entrée de \
             démarrage en place.{essai} Voir journal.log."
        ),
        255,
    ));
    tray::appliquer_barre_differee();
    rejouer_quitter();
}

/// Poste la relance préparée par « Valider » à la fenêtre principale
/// (exécutée hors de la fenêtre de paramètres). Échec : relance abandonnée,
/// application intacte.
pub fn poster_relance() {
    if let Err(raison) = poster(tray::WM_RELANCE_INSTALLATION) {
        abandonner_relance(&raison);
    }
}

/// Exécute la relance préparée (message `WM_RELANCE_INSTALLATION` de la
/// fenêtre principale `hwnd`) : boîte d'annonce, puis lancement de la
/// nouvelle instance et arrêt par le chemin de « Quitter ». Fin de session,
/// fenêtre principale détruite ou « Quitter », avant ou pendant la boîte :
/// aucun lancement.
pub fn executer_relance(hwnd: HWND) {
    // Pris AVANT toute boîte : aucun emprunt pendant la boucle modale.
    let Some(r) = RELANCE.with(|c| c.borrow_mut().take()) else {
        logging::avertir("Installation : message de relance sans relance préparée (ignoré).");
        return;
    };
    if interrompre(hwnd) {
        return;
    }
    unsafe {
        boite(
            None,
            &message_relance(&r.arguments.ancien, r.demarrage),
            w!("RustPiz — Installation dans C:\\scripts"),
            MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST,
        );
    }
    if interrompre(hwnd) {
        return;
    }
    // Lancement puis surveillance bornée (1,5 s) : une nouvelle instance
    // déjà sortie est un échec de lancement (cette instance continue).
    match relance::lancer(&r.cible, &arguments_relance(&r.arguments)) {
        Ok(pid) => {
            logging::info(&format!(
                "Installation : RustPiz relancé depuis {} (pid {pid}) ; arrêt de cette instance.",
                r.cible
            ));
            // EN_COURS reste vrai : plus rien ne doit rouvrir les paramètres.
            quitter(hwnd);
        }
        Err(e) => {
            logging::erreur(&format!("Installation : lancement de {} impossible ({e}).", r.cible));
            // Avant la boîte : fin de session ou destruction = rien de plus.
            // (« Quitter » ne peut pas être demandé pendant le lancement,
            // sans boucle de messages.)
            if interrompre(hwnd) {
                return;
            }
            unsafe {
                boite(
                    None,
                    &message_echec_lancement(&e.to_string(), nouvel_essai_prevu()),
                    w!("RustPiz — Lancer au démarrage"),
                    MB_OK | MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST,
                );
            }
            EN_COURS.with(|c| c.set(false));
            if FIN_SESSION.with(|c| c.get()) || fenetre_detruite(hwnd) {
                return;
            }
            // Barre des tâches différée pendant la relance : appliquée ici
            // (sauf « Quitter » demandé pendant la boîte).
            if !QUITTER_DEMANDE.with(|c| c.get()) {
                tray::appliquer_barre_differee();
            }
            rejouer_quitter();
        }
    }
}

/// Arrêt par le chemin de « Quitter » (destruction de la fenêtre
/// principale) ; secours si la destruction échoue.
fn quitter(hwnd: HWND) {
    unsafe {
        if IsWindow(Some(hwnd)).as_bool() && DestroyWindow(hwnd).is_ok() {
            return;
        }
        logging::avertir("Installation : destruction de la fenêtre principale impossible, arrêt de secours.");
        tray::quitter_secours(hwnd);
    }
}

/// Chemin lisible de l'exécutable en cours (sans préfixe `\\?\`).
pub fn chemin_exe_affichable() -> String {
    match std::env::current_exe() {
        Ok(p) => chemin_affichable(&p.to_string_lossy()).into_owned(),
        Err(e) => format!("(inconnu : {e})"),
    }
}

/// Relance reçue avant la prise du mutex (v0.8.0 : installation ou mise à
/// jour).
pub enum Recue {
    /// Relance après installation (v0.7.1/v0.7.2, inchangée).
    Installation(RelanceRecue),
    /// Relance après mise à jour (E1 déjà signalé).
    Maj(maj::RelanceMajRecue),
}

impl Recue {
    /// Attente du mutex d'instance unique à appliquer.
    pub fn attente_mutex_ms(&self) -> u32 {
        match self {
            Recue::Installation(r) => r.attente_mutex_ms(),
            Recue::Maj(_) => maj::ATTENTE_MUTEX_RELANCE_MS,
        }
    }
}

/// Après la prise du mutex et le démarrage (fenêtre principale créée, icône
/// au premier essai : `demarrage_complet`) : texte de la notification.
pub fn finaliser(recue: Recue, demarrage_complet: bool) -> String {
    match recue {
        Recue::Installation(r) => finaliser_relance(r, demarrage_complet),
        Recue::Maj(r) => maj::finaliser_relance(r, demarrage_complet),
    }
}

/// Nettoyage des résidus de mise à jour au démarrage (v0.8.0) : exécutable à
/// la cible et instance unique, hors relance après mise à jour.
pub fn nettoyer_residus_au_demarrage(instance_unique: bool) {
    maj::nettoyer_residus(instance_unique, ORIGINE.with(|o| o.get()) == Origine::RelanceMaj);
}

/// Relance reçue par la nouvelle instance.
pub struct RelanceRecue {
    arguments: ArgumentsRelance,
    fin: FinAncien,
}

impl RelanceRecue {
    /// Attente du mutex d'instance unique à appliquer : prolongée (10 min)
    /// si l'ancienne instance était encore en cours au bout de son attente
    /// (sortir au bout de 30 s pourrait ne laisser aucune instance).
    pub fn attente_mutex_ms(&self) -> u32 {
        attente_mutex_ms(self.fin == FinAncien::DelaiDepasse)
    }
}

/// Analyse la ligne de commande AVANT la prise du mutex. Relance après
/// installation : attend la fin réelle de l'ancienne instance (60 s au
/// plus). Relance après mise à jour : ancienne instance ouverte, E1 signalé
/// (`maj::preparer_relance`). Arguments invalides : journalisés, démarrage
/// normal.
pub fn preparer_demarrage() -> Option<Recue> {
    let mut args = Vec::new();
    for a in std::env::args_os().skip(1) {
        match a.into_string() {
            Ok(s) => args.push(s),
            Err(_) => {
                logging::avertir("Arguments de la ligne de commande ignorés : argument non Unicode.");
                return None;
            }
        }
    }
    // Version non conforme (impossible : contrôlée par build.rs) : aucune
    // forme de mise à jour n'est alors reconnue.
    let courante = crate::maj::version_courante().unwrap_or(Version::new(0, 0, 0));
    match analyser_arguments(&args, courante) {
        AnalyseArguments::Normal => None,
        AnalyseArguments::Invalide(raison) => {
            logging::avertir(&format!("Arguments de la ligne de commande ignorés : {raison}."));
            None
        }
        AnalyseArguments::RelanceMaj(a) => {
            // Lancement par une mise à jour, même non confirmée : ni
            // vérification des mises à jour ni nettoyage des résidus pendant
            // cette exécution. Non confirmée : démarrage normal (l'ancienne
            // instance tient le mutex : celle-ci s'arrête et l'ancienne
            // revient en arrière faute de E1).
            ORIGINE.with(|o| o.set(Origine::RelanceMaj));
            maj::preparer_relance(a).map(Recue::Maj)
        }
        AnalyseArguments::EchecMaj(a) => {
            ORIGINE.with(|o| o.set(Origine::EchecMaj { de: a.de, vers: a.vers }));
            logging::avertir(&format!(
                "Démarrage après l'échec de la mise à jour vers v{} : v{} restaurée (pas de vérification \
                 des mises à jour pendant cette exécution).",
                a.vers, a.de
            ));
            None
        }
        AnalyseArguments::Relance(arguments) => {
            ORIGINE.with(|o| o.set(Origine::RelanceInstallation));
            logging::info(&format!(
                "Relance après installation : attente de la fin de l'ancienne instance (pid {}, {} s au plus).",
                arguments.pid,
                ATTENTE_ANCIEN_MS / 1000
            ));
            let fin = relance::attendre_fin(arguments.pid, arguments.creation, ATTENTE_ANCIEN_MS);
            logging::info(&format!("Relance : ancienne instance {}.", fin.description()));
            Some(Recue::Installation(RelanceRecue { arguments, fin }))
        }
    }
}

/// Après la prise du mutex ET le démarrage complet de cette instance
/// (fenêtre principale et icône créées au premier essai :
/// `demarrage_complet`) : supprime
/// l'ancien exécutable si l'ancienne instance est terminée et s'il est sûr
/// de le faire. Démarrage incomplet : rien n'est supprimé. Renvoie le texte
/// de la notification de démarrage.
pub fn finaliser_relance(recue: RelanceRecue, demarrage_complet: bool) -> String {
    let ancien = recue.arguments.ancien;
    let affichage = chemin_affichable(&ancien).into_owned();
    let conserve = |raison: &str| {
        logging::avertir(&format!("Relance : ancien exécutable conservé ({affichage}) : {raison}."));
        format!("Installé dans {DOSSIER_CIBLE}. Ancien exécutable conservé : {affichage} ({raison}).")
    };
    if !demarrage_complet {
        return conserve("démarrage incomplet : icône de notification absente au premier essai");
    }
    // Ancienne instance encore en cours au bout de son attente : le mutex a
    // été obtenu depuis, mais la suppression exige de constater la fin du
    // processus lui-même.
    let fin = if recue.fin == FinAncien::DelaiDepasse {
        let nouvelle =
            relance::attendre_fin(recue.arguments.pid, recue.arguments.creation, REVERIFICATION_ANCIEN_MS);
        logging::info(&format!("Relance : nouvelle vérification, ancienne instance {}.", nouvelle.description()));
        nouvelle
    } else {
        recue.fin
    };
    if !fin.terminee() {
        return conserve(&format!("ancienne instance {}", fin.description()));
    }
    let courant: PathBuf = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => return conserve(&format!("exécutable en cours introuvable : {e}")),
    };
    match fichiers::supprimer_ancien_si_sur(&ancien, &courant) {
        Ok(IssueSuppression::Supprime) => {
            logging::info(&format!("Relance : ancien exécutable supprimé ({affichage})."));
            format!("Installé dans {DOSSIER_CIBLE}, ancien exécutable supprimé.")
        }
        Ok(IssueSuppression::DejaAbsent) => {
            logging::info(&format!("Relance : ancien exécutable déjà absent ({affichage})."));
            format!("Installé dans {DOSSIER_CIBLE} (ancien exécutable déjà absent).")
        }
        Err(e) => conserve(&e.to_string()),
    }
}

/// Emplacement courant (journal de démarrage) : dans la cible ou ailleurs.
pub fn journaliser_emplacement() {
    let chemin = chemin_exe_affichable();
    let dans_cible = std::env::current_exe()
        .ok()
        .and_then(|p| fichiers::emplacement_courant(&p, true).ok())
        .is_some_and(|c| c.emplacement == Emplacement::Cible);
    logging::info(&format!(
        "Exécutable : {chemin}{}",
        if dans_cible { " (installé dans C:\\scripts)." } else { "." }
    ));
}
