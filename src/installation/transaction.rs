//! Décisions PURES de la transaction de mise à jour (v0.8.0, aucun type
//! Windows, testées hors de Windows). Exécutées par `installation/maj.rs`
//! (placement, poignée de main, gardien, nouvelle instance, nettoyage).
//!
//! Noms fixes dans `C:\scripts` : [`NOM_TEMPORAIRE_MAJ`], [`NOM_PRECEDENT`],
//! [`NOM_ECHEC`] (même volume que la cible : renommages atomiques ; aucun
//! fichier temporaire ailleurs, le tampon en mémoire tient lieu de zone
//! d'attente).
//!
//! Principes :
//! - retour arrière : restaurations D'ABORD, suppressions EN DERNIER ; au
//!   premier échec, plus rien n'est fait (aucune suppression sur ce chemin) ;
//! - suppressions décidées sur des faits relevés SUR LA POIGNÉE de
//!   suppression ([`FaitsFichier`]) ; aucun argument de ligne de commande ne
//!   suffit à lui seul à faire supprimer un fichier : les arguments ne font
//!   qu'AJOUTER des conditions (identité attendue, ancien processus terminé,
//!   preuve d'image) ; seule exception, bornée au chemin fixe `.precedent` :
//!   identité égale à celle transmise par l'ancienne instance (vérifiée et
//!   terminée), qui dispense du contrôle de version ;
//! - un résidu que la règle refuse est MIS DE CÔTÉ par les préalables
//!   (renommé sous un nom unique, jamais supprimé) au lieu de bloquer
//!   définitivement les mises à jour ;
//! - fin de session : aucun retour arrière n'est lancé, ni poursuivi là où
//!   l'arrêt ne laisse pas la cible absente ;
//! - jamais de rétrogradation : une cible portant un VERSIONINFO RustPiz plus
//!   récent que la release n'est pas remplacée.

use std::fmt;

use super::decision::tronquer_utf16;
use super::protocole::{IdFichier, Mode};
use crate::maj::version::Version;

/// Fichier temporaire du nouvel exécutable (dans `C:\scripts`).
pub const NOM_TEMPORAIRE_MAJ: &str = "RustPiz.exe.maj.tmp";
/// Ancienne cible mise de côté.
pub const NOM_PRECEDENT: &str = "RustPiz.exe.precedent";
/// Nouvel exécutable écarté après un échec.
pub const NOM_ECHEC: &str = "RustPiz.exe.echec";
/// Attente maximale de l'événement 1 (nouvelle instance : « arguments
/// reconnus, je t'attends »).
pub const DELAI_E1_MS: u64 = 30_000;
/// Attente maximale du gardien (événement 2 ou fin de la nouvelle instance).
pub const DELAI_GARDIEN_MS: u64 = 120_000;
/// Pas de la surveillance de la poignée de main (minuteur).
pub const PAS_POIGNEE_MAIN_MS: u32 = 100;

/// Étape franchie du placement (la dernière RÉUSSIE).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etape {
    /// Préalables faits (événements créés), rien n'est modifié sur disque.
    Prealables,
    /// `RustPiz.exe.maj.tmp` écrit et vérifié.
    TemporaireEcrit,
    /// Cible renommée en `.precedent` (rien si elle n'existait pas).
    CibleMiseDeCote,
    /// Temporaire renommé en cible.
    NouveauEnPlace,
    /// Nouvelle instance lancée (avant l'événement 1).
    EnfantLance,
}

/// État de la transaction à retourner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EtatTransaction {
    pub etape: Etape,
    /// Une cible existait (elle a été, ou sera, mise de côté).
    pub cible_existait: bool,
}

/// Action du retour arrière.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionRetour {
    /// Arrêter la nouvelle instance et attendre sa fin.
    TuerEnfant,
    /// Renommer la cible (le nouvel exécutable) en `.echec`.
    RenommerCibleEnEchec,
    /// Renommer `.precedent` en cible.
    RestaurerPrecedent,
    /// Supprimer `.echec`.
    SupprimerEchec,
    /// Supprimer `.maj.tmp`.
    SupprimerTemporaire,
}

impl ActionRetour {
    pub fn est_suppression(self) -> bool {
        matches!(self, ActionRetour::SupprimerEchec | ActionRetour::SupprimerTemporaire)
    }

    pub fn description(self) -> &'static str {
        match self {
            ActionRetour::TuerEnfant => "arrêt de la nouvelle instance",
            ActionRetour::RenommerCibleEnEchec => r"renommage de C:\scripts\RustPiz.exe en RustPiz.exe.echec",
            ActionRetour::RestaurerPrecedent => r"renommage de C:\scripts\RustPiz.exe.precedent en RustPiz.exe",
            ActionRetour::SupprimerEchec => r"suppression de C:\scripts\RustPiz.exe.echec",
            ActionRetour::SupprimerTemporaire => r"suppression de C:\scripts\RustPiz.exe.maj.tmp",
        }
    }
}

/// Actions ordonnées du retour arrière depuis `e` : restaurations d'abord,
/// suppressions en dernier.
pub fn retour_arriere(e: EtatTransaction) -> Vec<ActionRetour> {
    use ActionRetour as A;
    let restaurer = e.cible_existait.then_some(A::RestaurerPrecedent);
    match e.etape {
        Etape::Prealables => Vec::new(),
        Etape::TemporaireEcrit => vec![A::SupprimerTemporaire],
        Etape::CibleMiseDeCote => restaurer.into_iter().chain([A::SupprimerTemporaire]).collect(),
        Etape::NouveauEnPlace => [A::RenommerCibleEnEchec].into_iter().chain(restaurer).chain([A::SupprimerEchec]).collect(),
        Etape::EnfantLance => [A::TuerEnfant, A::RenommerCibleEnEchec]
            .into_iter()
            .chain(restaurer)
            .chain([A::SupprimerEchec])
            .collect(),
    }
}

/// Bilan de l'exécution d'un retour arrière.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BilanRetour<E> {
    pub faites: Vec<ActionRetour>,
    /// Première action en échec (rien n'est tenté ensuite).
    pub echec: Option<(ActionRetour, E)>,
    /// Retour arrière interrompu par la fin de session AVANT cette action
    /// (jamais avant [`ActionRetour::RestaurerPrecedent`]).
    pub interrompu: Option<ActionRetour>,
    /// Actions non tentées (après l'échec ; dès l'action d'interruption).
    pub abandonnees: Vec<ActionRetour>,
}

impl<E> BilanRetour<E> {
    pub fn reussi(&self) -> bool {
        self.echec.is_none() && self.interrompu.is_none()
    }
}

/// Vrai si le retour arrière peut s'arrêter (fin de session) AVANT `a` sans
/// laisser `C:\scripts\RustPiz.exe` absent : avant l'arrêt de la nouvelle
/// instance ou le renommage en `.echec`, la cible est le nouvel exécutable
/// vérifié ; avant une suppression, la cible est restaurée (ou n'existait
/// pas). Avant [`ActionRetour::RestaurerPrecedent`], la cible a été retirée :
/// la restauration est TERMINÉE.
pub fn arret_permis_fin_session(a: ActionRetour) -> bool {
    a != ActionRetour::RestaurerPrecedent
}

/// Exécute `actions` dans l'ordre avec `executer` ; s'arrête au premier
/// échec (les suppressions, placées en dernier, ne sont alors jamais
/// tentées). `fin_session` est consulté avant chaque action où l'arrêt est
/// permis ([`arret_permis_fin_session`]) : vrai = interruption.
pub fn executer_retour<E>(
    actions: &[ActionRetour],
    mut fin_session: impl FnMut() -> bool,
    mut executer: impl FnMut(ActionRetour) -> Result<(), E>,
) -> BilanRetour<E> {
    let mut faites = Vec::new();
    for (i, &a) in actions.iter().enumerate() {
        if arret_permis_fin_session(a) && fin_session() {
            return BilanRetour { faites, echec: None, interrompu: Some(a), abandonnees: actions[i..].to_vec() };
        }
        if let Err(e) = executer(a) {
            return BilanRetour { faites, echec: Some((a, e)), interrompu: None, abandonnees: actions[i + 1..].to_vec() };
        }
        faites.push(a);
    }
    BilanRetour { faites, echec: None, interrompu: None, abandonnees: Vec::new() }
}

/// Fermeture de session vue par l'ancienne instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EtatSession {
    Normale,
    /// `WM_QUERYENDSESSION` reçu (ou `SM_SHUTTINGDOWN` vu) sans confirmation
    /// ni annulation, depuis `depuis_ms`.
    Annoncee { depuis_ms: u64 },
    /// `WM_ENDSESSION` (wParam non nul) reçu.
    Confirmee,
}

/// Attente maximale d'une fin de session annoncée mais ni confirmée ni
/// annulée : au-delà, elle est tenue pour annulée (jamais bloqué).
pub const DELAI_FIN_SESSION_ANNONCEE_MS: u64 = 30_000;

/// Vrai si la session se ferme (confirmée, ou annoncée depuis moins de
/// [`DELAI_FIN_SESSION_ANNONCEE_MS`]) : aucun retour arrière n'est lancé ni
/// poursuivi là où l'arrêt est permis.
pub fn session_bloque_retour(s: EtatSession) -> bool {
    match s {
        EtatSession::Normale => false,
        EtatSession::Annoncee { depuis_ms } => depuis_ms < DELAI_FIN_SESSION_ANNONCEE_MS,
        EtatSession::Confirmee => true,
    }
}

/// État de la session pour les phases AVEC fenêtre. `annonce_ms` /
/// `systeme_ms` : âge de l'annonce (`WM_QUERYENDSESSION`) et du premier
/// constat de `SM_SHUTTINGDOWN`. Chaque source est bornée séparément (le plus
/// petit âge l'emporte) : une annonce périmée ne masque pas un signal récent.
pub fn etat_session_de(confirmee: bool, annonce_ms: Option<u64>, systeme_ms: Option<u64>) -> EtatSession {
    if confirmee {
        return EtatSession::Confirmee;
    }
    match [annonce_ms, systeme_ms].into_iter().flatten().min() {
        Some(depuis_ms) => EtatSession::Annoncee { depuis_ms },
        None => EtatSession::Normale,
    }
}

/// Fin de session vue par les phases SANS fenêtre (boucle de fin de `main`,
/// gardien) : confirmée ou `SM_SHUTTINGDOWN` levé, sans limite de durée.
/// L'annonce est ignorée : fenêtre détruite, son annulation n'est plus reçue.
pub fn fin_session_sans_fenetre(confirmee: bool, systeme: bool) -> bool {
    confirmee || systeme
}

/// [`EtatSession`] des phases sans fenêtre (même prédicat que
/// [`fin_session_sans_fenetre`], pour [`issue_poignee`]).
pub fn etat_session_sans_fenetre(confirmee: bool, systeme: bool) -> EtatSession {
    if fin_session_sans_fenetre(confirmee, systeme) {
        EtatSession::Confirmee
    } else {
        EtatSession::Normale
    }
}

/// Phase dans laquelle un retour arrière est exécuté.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhaseRetour {
    /// Échec de la poignée de main, dans la boucle de messages.
    Poignee,
    /// Échec du placement ou du lancement. La nouvelle version n'a pas
    /// démarré : seule une fin de session CONFIRMÉE interrompt (sinon, arrêt
    /// annulé, la cible resterait un exécutable jamais démarré).
    HorsPoignee,
    /// Boucle de fin de `main` et gardien.
    SansFenetre,
}

/// Vrai si la session interdit de poursuivre le retour arrière (là où
/// l'arrêt est permis, [`arret_permis_fin_session`]).
pub fn session_interrompt_retour(
    phase: PhaseRetour,
    confirmee: bool,
    annonce_ms: Option<u64>,
    systeme_ms: Option<u64>,
) -> bool {
    match phase {
        PhaseRetour::Poignee => session_bloque_retour(etat_session_de(confirmee, annonce_ms, systeme_ms)),
        PhaseRetour::HorsPoignee => confirmee,
        PhaseRetour::SansFenetre => fin_session_sans_fenetre(confirmee, systeme_ms.is_some()),
    }
}

/// Issue de la poignée de main compte tenu de la session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssuePoignee {
    Attendre,
    Confirmee,
    /// Échec hors fermeture de session : retour arrière.
    RetourArriere(PoigneeMain),
    /// Échec pendant une fermeture de session CONFIRMÉE : la nouvelle
    /// instance a pu être arrêtée par Windows ; rien n'est touché (le nouvel
    /// exécutable vérifié reste en place).
    Abstention(PoigneeMain),
}

/// Fin de la nouvelle instance observée pendant une fermeture de session
/// (elle peut précéder notre `WM_ENDSESSION`) : annoncée -> on attend la
/// confirmation (abstention) ou l'annulation (retour arrière), au plus
/// [`DELAI_FIN_SESSION_ANNONCEE_MS`].
pub fn issue_poignee(p: PoigneeMain, s: EtatSession) -> IssuePoignee {
    match p {
        PoigneeMain::Attendre => IssuePoignee::Attendre,
        PoigneeMain::Confirmee => IssuePoignee::Confirmee,
        echec => match s {
            EtatSession::Confirmee => IssuePoignee::Abstention(echec),
            s if session_bloque_retour(s) => IssuePoignee::Attendre,
            _ => IssuePoignee::RetourArriere(echec),
        },
    }
}

/// Texte de la boîte affichée quand le retour arrière a échoué : état exact
/// et manipulation manuelle (rien n'a été supprimé sur ce chemin).
pub fn message_retour_echoue(echec: ActionRetour, detail: &str, abandonnees: &[ActionRetour]) -> String {
    let mut texte = format!(
        "La mise à jour a échoué et son annulation n'a pas pu être terminée.\n\n\
         Étape en échec : {}.\nDétail : {}\n\n\
         Par sécurité, aucun fichier n'a été supprimé.",
        echec.description(),
        detail.trim()
    );
    let restantes: Vec<&ActionRetour> = std::iter::once(&echec).chain(abandonnees).filter(|a| !a.est_suppression()).collect();
    if !restantes.is_empty() {
        texte.push_str("\n\nÀ faire à la main, RustPiz fermé, dans C:\\scripts :");
        for a in restantes {
            texte.push_str(&format!("\n• {}", a.description()));
        }
    }
    texte.push_str("\n\nRustPiz continue de fonctionner. Détails dans journal.log.");
    texte
}

/// Poignée de main (ancienne instance, après le lancement).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoigneeMain {
    Attendre,
    /// Événement 1 reçu : la nouvelle instance a reconnu ses arguments.
    Confirmee,
    /// Nouvelle instance sortie sans l'événement 1.
    EchecSortie,
    /// Délai de [`DELAI_E1_MS`] dépassé sans l'événement 1.
    EchecDelai,
}

/// L'événement 1 est PRIORITAIRE sur la sortie de la nouvelle instance.
pub fn poignee_de_main(e1: bool, enfant_sorti: bool, ecoule_ms: u64) -> PoigneeMain {
    if e1 {
        PoigneeMain::Confirmee
    } else if enfant_sorti {
        PoigneeMain::EchecSortie
    } else if ecoule_ms >= DELAI_E1_MS {
        PoigneeMain::EchecDelai
    } else {
        PoigneeMain::Attendre
    }
}

/// Observation du gardien (ancienne instance, après la libération du
/// mutex, transaction confirmée).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ObservationGardien {
    /// Événement 2 reçu (démarrage complet de la nouvelle instance).
    pub e2: bool,
    /// Nouvelle instance terminée.
    pub enfant_mort: bool,
    /// Une AUTRE instance de RustPiz tient le mutex (lancée entre-temps).
    pub autre_instance: bool,
    /// Fin de session Windows.
    pub fin_session: bool,
    pub ecoule_ms: u64,
}

/// Raison de ne rien toucher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Abstention {
    FinSession,
    AutreInstance,
    /// Délai dépassé, nouvelle instance toujours vivante.
    Delai,
}

/// Décision du gardien.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionGardien {
    Attendre,
    /// Événement 2 : la mise à jour a réussi, sortir.
    Sortir,
    /// Nouvelle instance morte sans l'événement 2 : restaurer l'ancienne et
    /// la lancer avec `--rustpiz-relance-echec-maj`.
    Restaurer,
    /// Ne rien toucher.
    Abstention(Abstention),
}

/// Priorité : événement 2, fin de session, mort de la nouvelle instance
/// (sauf autre instance présente), délai.
pub fn gardien(o: ObservationGardien) -> DecisionGardien {
    if o.e2 {
        DecisionGardien::Sortir
    } else if o.fin_session {
        DecisionGardien::Abstention(Abstention::FinSession)
    } else if o.enfant_mort {
        if o.autre_instance {
            DecisionGardien::Abstention(Abstention::AutreInstance)
        } else {
            DecisionGardien::Restaurer
        }
    } else if o.ecoule_ms >= DELAI_GARDIEN_MS {
        DecisionGardien::Abstention(Abstention::Delai)
    } else {
        DecisionGardien::Attendre
    }
}

/// Exécutable à relancer après une restauration par le gardien.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CibleRelanceEchec {
    /// `C:\scripts\RustPiz.exe` (mode « cible »).
    Cible,
    /// L'exécutable de l'ancienne instance (mode « ailleurs »).
    ExeCourant,
}

pub fn cible_relance_echec(mode: Mode) -> CibleRelanceEchec {
    match mode {
        Mode::Cible => CibleRelanceEchec::Cible,
        Mode::Ailleurs => CibleRelanceEchec::ExeCourant,
    }
}

/// Fin du démarrage de la nouvelle instance : (signaler l'événement 2,
/// supprimer les anciens fichiers). L'événement 2 est signalé dès que la
/// fenêtre principale existe (démarrage réel), même si l'icône a échoué au
/// premier essai (fréquent à l'ouverture de session) ; les anciens fichiers
/// ne sont alors PAS supprimés.
pub fn fin_demarrage_maj(fenetre_creee: bool, icone_premier_essai: bool) -> (bool, bool) {
    (fenetre_creee, fenetre_creee && icone_premier_essai)
}

/// Nettoyage des résidus au démarrage normal : exécutable à la cible et
/// instance unique confirmée, hors relance après mise à jour (qui a ses
/// propres règles).
pub fn nettoyage_au_demarrage(exe_a_la_cible: bool, instance_unique: bool, relance_maj: bool) -> bool {
    exe_a_la_cible && instance_unique && !relance_maj
}

/// Refus de rétrogradation (mode « ailleurs ») : la cible existante porte un
/// VERSIONINFO RustPiz plus récent que la release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Retrogradation {
    pub cible: Version,
    pub release: Version,
}

impl fmt::Display for Retrogradation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "C:\\scripts\\RustPiz.exe est déjà en version {}, plus récente que la mise à jour proposée \
             ({}) : rien n'a été modifié",
            self.cible, self.release
        )
    }
}

/// Cible sans VERSIONINFO RustPiz (`None`) : plus ancienne, remplaçable (mise
/// de côté). Version égale : remplaçable.
pub fn controle_retrogradation(version_cible: Option<Version>, release: Version) -> Result<(), Retrogradation> {
    match version_cible {
        Some(cible) if cible > release => Err(Retrogradation { cible, release }),
        _ => Ok(()),
    }
}

/// Faits relevés SUR LA POIGNÉE de suppression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaitsFichier {
    /// Ni dossier ni point de reparse.
    pub ordinaire: bool,
    pub point_de_reparse: bool,
    /// Nombre de noms (liens durs).
    pub liens: u32,
    /// Même fichier que l'exécutable en cours.
    pub est_courant: bool,
    pub identite: IdFichier,
    /// Version du VERSIONINFO RustPiz (`None` : absent ou autre produit).
    pub version: Option<Version>,
}

/// Résidu de nom fixe dans `C:\scripts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Residu {
    Temporaire,
    Precedent,
    Echec,
}

/// Faits issus d'une relance après mise à jour (arguments reçus et
/// constatations de la nouvelle instance).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContexteRelance {
    /// Fin de l'ancien processus constatée.
    pub ancien_termine: bool,
    /// `de` des arguments.
    pub de: Version,
    /// `vol`/`idx` des arguments.
    pub ancien_attendu: IdFichier,
    /// `pvol`/`pidx` des arguments.
    pub precedent_attendu: Option<IdFichier>,
    /// Mode « ailleurs » : l'image de l'ancien processus
    /// (`QueryFullProcessImageNameW`) était bien l'ancien exécutable ET son
    /// identité valait `vol`/`idx`.
    pub preuve_image: bool,
}

/// Origine d'une demande de suppression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origine {
    /// Préalables du placement (ancienne instance, avant toute modification).
    Prealables,
    /// Démarrage normal (exécutable à la cible, instance unique).
    DemarrageNormal,
    /// Nouvelle instance après une relance de mise à jour.
    Relance(ContexteRelance),
}

/// Contexte d'une décision de suppression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContexteSuppression {
    pub origine: Origine,
    pub courante: Version,
    /// L'exécutable en cours est `C:\scripts\RustPiz.exe`.
    pub courant_est_cible: bool,
}

/// Raison de ne PAS supprimer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusSuppressionMaj {
    PasOrdinaire,
    PointDeReparse,
    PlusieursNoms,
    FichierCourant,
    CourantPasCible,
    AncienNonTermine,
    IdentiteDifferente,
    VersionInconnue,
    VersionNonInferieure,
    PreuveImage,
    VersionDifferenteDeLaRelance,
    /// L'ancien exécutable ailleurs n'est supprimé que par une relance.
    HorsRelance,
}

impl fmt::Display for RefusSuppressionMaj {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            RefusSuppressionMaj::PasOrdinaire => "ce n'est pas un fichier ordinaire",
            RefusSuppressionMaj::PointDeReparse => "c'est un lien ou un point de reparse",
            RefusSuppressionMaj::PlusieursNoms => "le fichier a d'autres noms (liens durs)",
            RefusSuppressionMaj::FichierCourant => "c'est le fichier de l'exécutable en cours",
            RefusSuppressionMaj::CourantPasCible => "l'exécutable en cours n'est pas celui de C:\\scripts",
            RefusSuppressionMaj::AncienNonTermine => "l'ancienne instance n'est pas terminée",
            RefusSuppressionMaj::IdentiteDifferente => "ce n'est pas le fichier attendu",
            RefusSuppressionMaj::VersionInconnue => "fichier sans information de version RustPiz",
            RefusSuppressionMaj::VersionNonInferieure => "version égale ou plus récente que la version en cours",
            RefusSuppressionMaj::PreuveImage => "l'ancien processus ne prouve pas qu'il exécutait ce fichier",
            RefusSuppressionMaj::VersionDifferenteDeLaRelance => "version différente de l'ancienne version annoncée",
            RefusSuppressionMaj::HorsRelance => "suppression réservée à la relance après mise à jour",
        })
    }
}

/// Règle commune : fichier ordinaire, un seul nom, pas de point de reparse,
/// jamais le fichier en cours.
fn regle_commune(f: &FaitsFichier) -> Result<(), RefusSuppressionMaj> {
    if f.point_de_reparse {
        Err(RefusSuppressionMaj::PointDeReparse)
    } else if !f.ordinaire {
        Err(RefusSuppressionMaj::PasOrdinaire)
    } else if f.liens != 1 {
        Err(RefusSuppressionMaj::PlusieursNoms)
    } else if f.est_courant {
        Err(RefusSuppressionMaj::FichierCourant)
    } else {
        Ok(())
    }
}

/// Version RustPiz strictement inférieure à `courante` (sinon : conserver).
fn version_inferieure(f: &FaitsFichier, courante: Version) -> Result<(), RefusSuppressionMaj> {
    match f.version {
        None => Err(RefusSuppressionMaj::VersionInconnue),
        Some(v) if v >= courante => Err(RefusSuppressionMaj::VersionNonInferieure),
        Some(_) => Ok(()),
    }
}

/// Décision de suppression d'un résidu de nom fixe.
/// - `.maj.tmp` / `.echec` : règle commune ; hors préalables, l'exécutable
///   en cours doit être la cible.
/// - `.precedent` : règle commune, version RustPiz < courante ; hors
///   préalables, l'exécutable en cours doit être la cible ; après une
///   relance : ancien processus terminé et, si `pvol`/`pidx` ont été
///   transmis, identité égale — et alors supprimé QUELLE QUE SOIT sa version
///   (cible 0.7.x sans VERSIONINFO mise de côté, version égale…) : chemin
///   fixe, identité transmise par l'ancienne instance qui tenait ce fichier
///   et l'a elle-même renommé, processus ancien vérifié (pid + date de
///   création, événements du jeton) et terminé.
pub fn suppression_residu(r: Residu, f: &FaitsFichier, c: &ContexteSuppression) -> Result<(), RefusSuppressionMaj> {
    regle_commune(f)?;
    if c.origine != Origine::Prealables && !c.courant_est_cible {
        return Err(RefusSuppressionMaj::CourantPasCible);
    }
    if r != Residu::Precedent {
        return Ok(());
    }
    if let Origine::Relance(rel) = c.origine {
        if !rel.ancien_termine {
            return Err(RefusSuppressionMaj::AncienNonTermine);
        }
        match rel.precedent_attendu {
            Some(attendu) if attendu != f.identite => return Err(RefusSuppressionMaj::IdentiteDifferente),
            Some(_) => return Ok(()),
            None => {}
        }
    }
    version_inferieure(f, c.courante)
}

/// Traitement d'un résidu de nom fixe par les préalables du placement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraitementResidu {
    /// La règle de suppression l'accepte.
    Supprimer,
    /// La règle le refuse : il est MIS DE CÔTÉ (renommé par sa poignée sous
    /// un nom unique, [`nom_mise_de_cote`]), jamais supprimé ni écrasé, pour
    /// ne pas bloquer définitivement les mises à jour.
    MettreDeCote(RefusSuppressionMaj),
    /// Le fichier de l'exécutable en cours : on n'y touche pas (abandon).
    Abandonner(RefusSuppressionMaj),
}

pub fn traitement_residu_prealables(r: Residu, f: &FaitsFichier, c: &ContexteSuppression) -> TraitementResidu {
    if f.est_courant {
        return TraitementResidu::Abandonner(RefusSuppressionMaj::FichierCourant);
    }
    match suppression_residu(r, f, c) {
        Ok(()) => TraitementResidu::Supprimer,
        Err(refus) => TraitementResidu::MettreDeCote(refus),
    }
}

/// Nom unique (chemin complet dans `C:\scripts`) d'un résidu mis de côté :
/// `<nom>.<16 hex aléatoires>.conserve` (n'est plus un nom de résidu : il
/// n'est ni supprimé ni renommé par RustPiz ensuite).
pub fn nom_mise_de_cote(r: Residu, alea: &[u8; 8]) -> String {
    let hex: String = alea.iter().map(|o| format!("{o:02x}")).collect();
    format!(r"{}\{}.{hex}.conserve", super::decision::DOSSIER_CIBLE, r.nom())
}

/// Détail d'abandon : résidu impossible à mettre de côté, avec la
/// manipulation exacte.
pub fn detail_mise_de_cote_impossible(r: Residu, raison: &str, erreur: &str) -> String {
    format!(
        "fichier inattendu « {} » ({raison}) : il n'a pas pu être mis de côté ({}). Pour débloquer la mise à \
         jour : quittez RustPiz, puis dans C:\\scripts renommez « {} » (par exemple en « {}.ancien ») ou \
         déplacez-le hors de C:\\scripts (ne le supprimez que si vous n'en avez plus besoin), et relancez RustPiz",
        r.chemin(),
        erreur.trim(),
        r.nom(),
        r.nom()
    )
}

/// Décision de suppression de l'ancien exécutable en mode « ailleurs »
/// (nouvelle instance seulement) : règle commune, exécutable en cours = la
/// cible, ancien processus terminé, identité == `vol`/`idx`, preuve d'image,
/// VERSIONINFO RustPiz de version == `de` < courante.
pub fn suppression_ancien_ailleurs(f: &FaitsFichier, c: &ContexteSuppression) -> Result<(), RefusSuppressionMaj> {
    regle_commune(f)?;
    if !c.courant_est_cible {
        return Err(RefusSuppressionMaj::CourantPasCible);
    }
    let Origine::Relance(rel) = c.origine else {
        return Err(RefusSuppressionMaj::HorsRelance);
    };
    if !rel.ancien_termine {
        return Err(RefusSuppressionMaj::AncienNonTermine);
    }
    if f.identite != rel.ancien_attendu {
        return Err(RefusSuppressionMaj::IdentiteDifferente);
    }
    if !rel.preuve_image {
        return Err(RefusSuppressionMaj::PreuveImage);
    }
    version_inferieure(f, c.courante)?;
    if f.version != Some(rel.de) {
        return Err(RefusSuppressionMaj::VersionDifferenteDeLaRelance);
    }
    Ok(())
}

impl Residu {
    /// Tous les résidus, dans l'ordre de nettoyage.
    pub const TOUS: [Residu; 3] = [Residu::Temporaire, Residu::Echec, Residu::Precedent];

    pub fn nom(self) -> &'static str {
        match self {
            Residu::Temporaire => NOM_TEMPORAIRE_MAJ,
            Residu::Precedent => NOM_PRECEDENT,
            Residu::Echec => NOM_ECHEC,
        }
    }

    /// Chemin complet dans `C:\scripts`.
    pub fn chemin(self) -> String {
        format!(r"{}\{}", super::decision::DOSSIER_CIBLE, self.nom())
    }
}

/// Après une restauration par le gardien : exécutable à relancer avec
/// `--rustpiz-relance-echec-maj`, ou `None`. Mode « cible » : seulement si
/// le retour arrière a réussi (sinon l'ancienne version n'est plus à son
/// nom). Mode « ailleurs » : l'exécutable de l'ancienne instance n'a jamais
/// été déplacé, il est relancé même si la restauration de la cible a échoué.
pub fn relance_apres_restauration(mode: Mode, retour_reussi: bool) -> Option<CibleRelanceEchec> {
    match (cible_relance_echec(mode), retour_reussi) {
        (CibleRelanceEchec::Cible, false) => None,
        (c, _) => Some(c),
    }
}

/// Raison lisible d'un échec de la poignée de main.
pub fn raison_poignee(p: PoigneeMain) -> &'static str {
    match p {
        PoigneeMain::EchecSortie => "elle s'est arrêtée sans confirmer son démarrage",
        PoigneeMain::EchecDelai => "elle n'a pas confirmé son démarrage dans les 30 secondes",
        PoigneeMain::Attendre | PoigneeMain::Confirmee => "aucune",
    }
}

/// Boîte : échec du placement AVANT le lancement (retour arrière réussi).
/// `fichiers_touches` : résidus supprimés ou mis de côté par les préalables,
/// fichiers de la tentative non supprimés (une ligne chacun).
pub fn message_echec_installation(
    de: Version,
    vers: Version,
    etape: &str,
    detail: &str,
    fichiers_touches: &[String],
) -> String {
    let etat = if fichiers_touches.is_empty() {
        format!("Rien n'a été modifié : RustPiz v{de} continue de fonctionner normalement.")
    } else {
        let mut t = format!(
            "RustPiz v{de} est resté en place et continue de fonctionner normalement. Fichiers de \
             C:\\scripts concernés :"
        );
        for f in fichiers_touches {
            t.push_str(&format!("\n• {f}"));
        }
        t
    };
    format!(
        "La mise à jour vers RustPiz v{vers} n'a pas pu être installée.\n\n\
         Étape : {etape}.\nDétail : {}\n\n{etat}\n\nLa mise à jour sera reproposée au prochain démarrage. \
         Détails dans journal.log.",
        detail.trim()
    )
}

/// Sort de `RustPiz.exe.echec` à la fin du retour arrière.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SortEchec {
    Supprime,
    /// Présent mais non supprimé (ou suppression non atteinte).
    #[default]
    Conserve,
    /// Non retrouvé au moment de le supprimer : son emplacement est inconnu.
    NonRetrouve,
}

/// Boîte : la nouvelle instance n'a pas démarré (retour arrière réussi).
pub fn message_echec_demarrage(de: Version, vers: Version, raison: &str, echec: SortEchec) -> String {
    let sort = match echec {
        SortEchec::Supprime => "Elle a été retirée".to_string(),
        SortEchec::Conserve => format!(
            "Elle a été écartée sous le nom {} (non supprimé : nettoyé à un prochain démarrage si possible)",
            Residu::Echec.chemin()
        ),
        SortEchec::NonRetrouve => format!(
            "Elle a été écartée, mais {} n'a pas été retrouvé au moment de le supprimer",
            Residu::Echec.chemin()
        ),
    };
    format!(
        "La nouvelle version RustPiz v{vers} n'a pas démarré correctement : {raison}.\n\n\
         {sort} et RustPiz v{de} est conservé : il continue de fonctionner normalement. \
         Détails dans journal.log."
    )
}

/// Notification de l'ancienne instance après l'événement 1.
/// `mis_de_cote` : les préalables ont mis des fichiers de côté (`.conserve`).
pub fn notification_redemarrage(vers: Version, mis_de_cote: bool) -> String {
    let mut texte = format!("Redémarrage sur RustPiz v{vers}…");
    if mis_de_cote {
        texte.push_str("\nFichiers mis de côté (.conserve) dans C:\\scripts : voir journal.log.");
    }
    tronquer_utf16(&texte, LIMITE_NOTIFICATION)
}

/// Longueur maximale d'une notification (unités UTF-16).
const LIMITE_NOTIFICATION: usize = 255;

/// Compte rendu de la nouvelle instance (notification de démarrage).
/// `conserves` : fichiers anciens non supprimés (avec leur raison).
pub fn notification_maj(de: Version, vers: Version, conserves: &[String]) -> String {
    let mut texte = format!("RustPiz mis à jour : v{de} -> v{vers}.");
    for c in conserves {
        texte.push_str(&format!("\nConservé : {c}"));
    }
    tronquer_utf16(&texte, LIMITE_NOTIFICATION)
}

/// Boîte : résidu de nom fixe impossible à nettoyer avant le placement.
pub fn detail_fichier_inattendu(chemin: &str, raison: &str) -> String {
    format!(
        "fichier inattendu « {chemin} » ({raison}). Déplacez-le ou supprimez-le vous-même, puis \
         redémarrez RustPiz"
    )
}

// Tampon de `FILE_RENAME_INFO` (x64) pour `SetFileInformationByHandle`.
// Disposition C : union { BOOLEAN ReplaceIfExists; DWORD Flags; } (4 octets),
// remplissage, HANDLE RootDirectory (8), DWORD FileNameLength (octets, SANS
// le NUL), WCHAR FileName[] (terminé par NUL, comme la bibliothèque standard
// de Rust). `fichiers.rs` vérifie ces décalages à la compilation contre la
// définition de la crate `windows`.

/// Décalage de `ReplaceIfExists`.
pub const RENOMMAGE_DECALAGE_REMPLACER: usize = 0;
/// Décalage de `RootDirectory`.
pub const RENOMMAGE_DECALAGE_RACINE: usize = 8;
/// Décalage de `FileNameLength`.
pub const RENOMMAGE_DECALAGE_LONGUEUR: usize = 16;
/// Décalage de `FileName`.
pub const RENOMMAGE_DECALAGE_NOM: usize = 20;
/// `sizeof(FILE_RENAME_INFO)` (x64).
pub const RENOMMAGE_TAILLE_STRUCTURE: usize = 24;

/// Tampon aligné sur 8 octets (`Vec<u64>`) et taille utile en octets, pour
/// renommer vers `nom` (UTF-16 sans NUL ; chemin complet, `RootDirectory`
/// nul). `None` : nom vide, contenant NUL, ou trop long.
pub fn tampon_renommage(nom: &[u16], remplacer: bool) -> Option<(Vec<u64>, u32)> {
    if nom.is_empty() || nom.contains(&0) || nom.len() > super::decision::LONGUEUR_MAX_CHEMIN {
        return None;
    }
    let longueur = u32::try_from(nom.len() * 2).ok()?;
    let taille = (RENOMMAGE_DECALAGE_NOM + nom.len() * 2 + 2).max(RENOMMAGE_TAILLE_STRUCTURE);
    let mut octets = vec![0u8; taille.div_ceil(8) * 8];
    octets[RENOMMAGE_DECALAGE_REMPLACER..RENOMMAGE_DECALAGE_REMPLACER + 4]
        .copy_from_slice(&u32::from(remplacer).to_le_bytes());
    // RootDirectory : nul (déjà à zéro).
    octets[RENOMMAGE_DECALAGE_LONGUEUR..RENOMMAGE_DECALAGE_LONGUEUR + 4].copy_from_slice(&longueur.to_le_bytes());
    for (i, u) in nom.iter().enumerate() {
        let d = RENOMMAGE_DECALAGE_NOM + 2 * i;
        octets[d..d + 2].copy_from_slice(&u.to_le_bytes());
    }
    // NUL final : déjà à zéro.
    // Longueur multiple de 8 : aucun reste.
    let mots = octets.as_chunks::<8>().0.iter().map(|c| u64::from_ne_bytes(*c)).collect();
    Some((mots, u32::try_from(taille).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ActionRetour as A;

    const V080: Version = Version::new(0, 8, 0);
    const V081: Version = Version::new(0, 8, 1);
    const ID1: IdFichier = IdFichier { volume: 1, index: 10 };
    const ID2: IdFichier = IdFichier { volume: 1, index: 20 };

    fn e(etape: Etape, cible_existait: bool) -> EtatTransaction {
        EtatTransaction { etape, cible_existait }
    }

    #[test]
    fn retour_arriere_par_etat() {
        assert_eq!(retour_arriere(e(Etape::Prealables, true)), vec![]);
        assert_eq!(retour_arriere(e(Etape::TemporaireEcrit, true)), vec![A::SupprimerTemporaire]);
        assert_eq!(retour_arriere(e(Etape::CibleMiseDeCote, true)), vec![A::RestaurerPrecedent, A::SupprimerTemporaire]);
        assert_eq!(retour_arriere(e(Etape::CibleMiseDeCote, false)), vec![A::SupprimerTemporaire]);
        assert_eq!(
            retour_arriere(e(Etape::NouveauEnPlace, true)),
            vec![A::RenommerCibleEnEchec, A::RestaurerPrecedent, A::SupprimerEchec]
        );
        assert_eq!(retour_arriere(e(Etape::NouveauEnPlace, false)), vec![A::RenommerCibleEnEchec, A::SupprimerEchec]);
        assert_eq!(
            retour_arriere(e(Etape::EnfantLance, true)),
            vec![A::TuerEnfant, A::RenommerCibleEnEchec, A::RestaurerPrecedent, A::SupprimerEchec]
        );
        // Invariant : aucune restauration après une suppression.
        for etape in [Etape::Prealables, Etape::TemporaireEcrit, Etape::CibleMiseDeCote, Etape::NouveauEnPlace, Etape::EnfantLance] {
            for existait in [false, true] {
                let actions = retour_arriere(e(etape, existait));
                if let Some(premiere) = actions.iter().position(|a| a.est_suppression()) {
                    assert!(actions[premiere..].iter().all(|a| a.est_suppression()), "{etape:?}");
                }
                assert_eq!(actions.contains(&A::RestaurerPrecedent), existait && !matches!(etape, Etape::Prealables | Etape::TemporaireEcrit));
            }
        }
    }

    #[test]
    fn execution_du_retour() {
        let actions = retour_arriere(e(Etape::EnfantLance, true));
        let mut vues = Vec::new();
        let b: BilanRetour<&str> = executer_retour(&actions, || false, |a| {
            vues.push(a);
            Ok(())
        });
        assert!(b.reussi());
        assert_eq!(b.faites, actions);
        assert_eq!(vues, actions);
        // Échec du renommage en .echec : rien d'autre n'est tenté, aucune
        // suppression.
        let mut vues = Vec::new();
        let b = executer_retour(&actions, || false, |a| {
            vues.push(a);
            if a == A::RenommerCibleEnEchec {
                Err("accès refusé")
            } else {
                Ok(())
            }
        });
        assert_eq!(b.faites, vec![A::TuerEnfant]);
        assert_eq!(b.echec, Some((A::RenommerCibleEnEchec, "accès refusé")));
        assert_eq!(b.abandonnees, vec![A::RestaurerPrecedent, A::SupprimerEchec]);
        assert!(!vues.iter().any(|a| a.est_suppression()));
        let m = message_retour_echoue(A::RenommerCibleEnEchec, "accès refusé", &b.abandonnees);
        assert!(m.contains("aucun fichier n'a été supprimé") && m.contains("RustPiz.exe.echec"));
        assert!(m.contains("RustPiz.exe.precedent en RustPiz.exe"));
        assert!(!m.contains("suppression de"));
    }

    #[test]
    fn poignee_de_main_et_priorite_e1() {
        assert_eq!(poignee_de_main(false, false, 0), PoigneeMain::Attendre);
        assert_eq!(poignee_de_main(false, false, DELAI_E1_MS - 1), PoigneeMain::Attendre);
        assert_eq!(poignee_de_main(false, false, DELAI_E1_MS), PoigneeMain::EchecDelai);
        assert_eq!(poignee_de_main(false, true, 5), PoigneeMain::EchecSortie);
        // E1 prioritaire sur la sortie et sur le délai.
        for sorti in [false, true] {
            for t in [0, DELAI_E1_MS, u64::MAX] {
                assert_eq!(poignee_de_main(true, sorti, t), PoigneeMain::Confirmee);
            }
        }
    }

    #[test]
    fn decisions_du_gardien() {
        let o = ObservationGardien::default();
        assert_eq!(gardien(o), DecisionGardien::Attendre);
        assert_eq!(gardien(ObservationGardien { e2: true, enfant_mort: true, fin_session: true, ..o }), DecisionGardien::Sortir);
        assert_eq!(
            gardien(ObservationGardien { fin_session: true, enfant_mort: true, ..o }),
            DecisionGardien::Abstention(Abstention::FinSession)
        );
        assert_eq!(gardien(ObservationGardien { enfant_mort: true, ..o }), DecisionGardien::Restaurer);
        assert_eq!(
            gardien(ObservationGardien { enfant_mort: true, autre_instance: true, ..o }),
            DecisionGardien::Abstention(Abstention::AutreInstance)
        );
        assert_eq!(
            gardien(ObservationGardien { ecoule_ms: DELAI_GARDIEN_MS, ..o }),
            DecisionGardien::Abstention(Abstention::Delai)
        );
        assert_eq!(gardien(ObservationGardien { ecoule_ms: DELAI_GARDIEN_MS - 1, ..o }), DecisionGardien::Attendre);
        assert_eq!(cible_relance_echec(Mode::Cible), CibleRelanceEchec::Cible);
        assert_eq!(cible_relance_echec(Mode::Ailleurs), CibleRelanceEchec::ExeCourant);
    }

    #[test]
    fn fin_du_demarrage_et_nettoyage() {
        assert_eq!(fin_demarrage_maj(true, true), (true, true));
        assert_eq!(fin_demarrage_maj(true, false), (true, false));
        assert_eq!(fin_demarrage_maj(false, true), (false, false));
        assert_eq!(fin_demarrage_maj(false, false), (false, false));
        assert!(nettoyage_au_demarrage(true, true, false));
        for (a, b, c) in [(false, true, false), (true, false, false), (true, true, true)] {
            assert!(!nettoyage_au_demarrage(a, b, c));
        }
    }

    #[test]
    fn anti_retrogradation() {
        assert_eq!(controle_retrogradation(None, V081), Ok(()));
        assert_eq!(controle_retrogradation(Some(V080), V081), Ok(()));
        assert_eq!(controle_retrogradation(Some(V081), V081), Ok(()));
        let r = controle_retrogradation(Some(Version::new(0, 9, 0)), V081);
        assert_eq!(r, Err(Retrogradation { cible: Version::new(0, 9, 0), release: V081 }));
        assert!(r.err().map(|e| e.to_string()).is_some_and(|t| t.contains("0.9.0") && t.contains("rien n'a été modifié")));
    }

    fn sain(identite: IdFichier, version: Option<Version>) -> FaitsFichier {
        FaitsFichier { ordinaire: true, point_de_reparse: false, liens: 1, est_courant: false, identite, version }
    }

    fn relance(precedent: Option<IdFichier>) -> ContexteRelance {
        ContexteRelance { ancien_termine: true, de: V080, ancien_attendu: ID1, precedent_attendu: precedent, preuve_image: true }
    }

    fn ctx(origine: Origine) -> ContexteSuppression {
        ContexteSuppression { origine, courante: V081, courant_est_cible: true }
    }

    #[test]
    fn regles_de_suppression_communes() {
        type R = RefusSuppressionMaj;
        let bon = sain(ID1, Some(V080));
        let c = ctx(Origine::DemarrageNormal);
        for residu in [Residu::Temporaire, Residu::Precedent, Residu::Echec] {
            assert_eq!(suppression_residu(residu, &bon, &c), Ok(()), "{residu:?}");
            for (f, refus) in [
                (FaitsFichier { ordinaire: false, ..bon }, R::PasOrdinaire),
                (FaitsFichier { point_de_reparse: true, ordinaire: false, ..bon }, R::PointDeReparse),
                (FaitsFichier { liens: 2, ..bon }, R::PlusieursNoms),
                (FaitsFichier { liens: 0, ..bon }, R::PlusieursNoms),
                (FaitsFichier { est_courant: true, ..bon }, R::FichierCourant),
            ] {
                assert_eq!(suppression_residu(residu, &f, &c), Err(refus), "{residu:?}");
                assert_eq!(suppression_ancien_ailleurs(&f, &ctx(Origine::Relance(relance(None)))), Err(refus));
            }
            // Hors préalables : l'exécutable en cours doit être la cible.
            let pas_cible = ContexteSuppression { courant_est_cible: false, ..c };
            assert_eq!(suppression_residu(residu, &bon, &pas_cible), Err(R::CourantPasCible));
            let prealables = ContexteSuppression { origine: Origine::Prealables, courant_est_cible: false, ..c };
            assert_eq!(suppression_residu(residu, &bon, &prealables), Ok(()));
        }
    }

    #[test]
    fn regles_du_precedent() {
        type R = RefusSuppressionMaj;
        let c = ctx(Origine::DemarrageNormal);
        // Version supérieure ou égale, ou fichier inconnu : conservé.
        assert_eq!(suppression_residu(Residu::Precedent, &sain(ID2, Some(V081)), &c), Err(R::VersionNonInferieure));
        assert_eq!(suppression_residu(Residu::Precedent, &sain(ID2, Some(Version::new(1, 0, 0))), &c), Err(R::VersionNonInferieure));
        assert_eq!(suppression_residu(Residu::Precedent, &sain(ID2, None), &c), Err(R::VersionInconnue));
        // .maj.tmp / .echec : la version n'importe pas.
        assert_eq!(suppression_residu(Residu::Echec, &sain(ID2, Some(Version::new(9, 0, 0))), &c), Ok(()));
        assert_eq!(suppression_residu(Residu::Temporaire, &sain(ID2, None), &c), Ok(()));
        // Relance : ancien terminé, identité attendue si transmise.
        let r = ctx(Origine::Relance(relance(Some(ID2))));
        assert_eq!(suppression_residu(Residu::Precedent, &sain(ID2, Some(V080)), &r), Ok(()));
        assert_eq!(suppression_residu(Residu::Precedent, &sain(ID1, Some(V080)), &r), Err(R::IdentiteDifferente));
        let non_termine = ctx(Origine::Relance(ContexteRelance { ancien_termine: false, ..relance(Some(ID2)) }));
        assert_eq!(suppression_residu(Residu::Precedent, &sain(ID2, Some(V080)), &non_termine), Err(R::AncienNonTermine));
        // Identité transmise par l'ancienne instance et égale : supprimé
        // quelle que soit la version (0.7.x sans VERSIONINFO, version égale)…
        assert_eq!(suppression_residu(Residu::Precedent, &sain(ID2, None), &r), Ok(()));
        assert_eq!(suppression_residu(Residu::Precedent, &sain(ID2, Some(V081)), &r), Ok(()));
        // … mais jamais sans la règle commune, l'ancien terminé, ni hors de
        // la cible.
        assert_eq!(suppression_residu(Residu::Precedent, &FaitsFichier { liens: 2, ..sain(ID2, None) }, &r), Err(R::PlusieursNoms));
        assert_eq!(
            suppression_residu(Residu::Precedent, &FaitsFichier { point_de_reparse: true, ..sain(ID2, None) }, &r),
            Err(R::PointDeReparse)
        );
        assert_eq!(suppression_residu(Residu::Precedent, &FaitsFichier { est_courant: true, ..sain(ID2, None) }, &r), Err(R::FichierCourant));
        assert_eq!(suppression_residu(Residu::Precedent, &sain(ID2, None), &non_termine), Err(R::AncienNonTermine));
        assert_eq!(
            suppression_residu(Residu::Precedent, &sain(ID2, None), &ContexteSuppression { courant_est_cible: false, ..r }),
            Err(R::CourantPasCible)
        );
        assert_eq!(suppression_residu(Residu::Precedent, &sain(ID1, None), &r), Err(R::IdentiteDifferente));
        // Sans identité transmise : contrôle de version.
        let sans = ctx(Origine::Relance(relance(None)));
        assert_eq!(suppression_residu(Residu::Precedent, &sain(ID2, None), &sans), Err(R::VersionInconnue));
        assert_eq!(suppression_residu(Residu::Precedent, &sain(ID2, Some(V081)), &sans), Err(R::VersionNonInferieure));
        assert_eq!(suppression_residu(Residu::Precedent, &sain(ID2, Some(V080)), &sans), Ok(()));
    }

    #[test]
    fn residus_refuses_mis_de_cote() {
        type T = TraitementResidu;
        type R = RefusSuppressionMaj;
        let p = ContexteSuppression { origine: Origine::Prealables, courante: V081, courant_est_cible: true };
        // .precedent sans VERSIONINFO ou de version égale : mis de côté (et
        // non plus « fichier inattendu » bloquant).
        assert_eq!(traitement_residu_prealables(Residu::Precedent, &sain(ID2, None), &p), T::MettreDeCote(R::VersionInconnue));
        assert_eq!(traitement_residu_prealables(Residu::Precedent, &sain(ID2, Some(V081)), &p), T::MettreDeCote(R::VersionNonInferieure));
        assert_eq!(traitement_residu_prealables(Residu::Precedent, &sain(ID2, Some(V080)), &p), T::Supprimer);
        // Liens durs, lien, dossier : mis de côté (renommés sans être suivis).
        for (f, refus) in [
            (FaitsFichier { liens: 2, ..sain(ID2, None) }, R::PlusieursNoms),
            (FaitsFichier { point_de_reparse: true, ordinaire: false, ..sain(ID2, None) }, R::PointDeReparse),
            (FaitsFichier { ordinaire: false, ..sain(ID2, None) }, R::PasOrdinaire),
        ] {
            for residu in Residu::TOUS {
                assert_eq!(traitement_residu_prealables(residu, &f, &p), T::MettreDeCote(refus));
            }
        }
        // Le fichier en cours : jamais touché, même avec d'autres noms.
        assert_eq!(
            traitement_residu_prealables(Residu::Precedent, &FaitsFichier { est_courant: true, liens: 2, ..sain(ID1, None) }, &p),
            T::Abandonner(R::FichierCourant)
        );
        let nom = nom_mise_de_cote(Residu::Precedent, &[0xab, 0, 1, 2, 3, 4, 5, 0xff]);
        assert_eq!(nom, r"C:\scripts\RustPiz.exe.precedent.ab000102030405ff.conserve");
        assert!(Residu::TOUS.iter().all(|r| r.chemin() != nom));
        assert!(nom_mise_de_cote(Residu::Echec, &[0; 8]).starts_with(r"C:\scripts\RustPiz.exe.echec."));
        let d = detail_mise_de_cote_impossible(Residu::Precedent, "x", " accès refusé ");
        assert!(d.contains("(accès refusé)") && d.contains("quittez RustPiz") && d.contains("« RustPiz.exe.precedent »"));
    }

    #[test]
    fn fin_de_session_et_poignee_de_main() {
        use EtatSession as S;
        let annoncee = |ms| S::Annoncee { depuis_ms: ms };
        for p in [PoigneeMain::EchecSortie, PoigneeMain::EchecDelai] {
            assert_eq!(issue_poignee(p, S::Normale), IssuePoignee::RetourArriere(p));
            // Confirmée : rien n'est touché.
            assert_eq!(issue_poignee(p, S::Confirmee), IssuePoignee::Abstention(p));
            // Annoncée (la fin de la nouvelle instance précède notre
            // WM_ENDSESSION) : on attend, borné.
            assert_eq!(issue_poignee(p, annoncee(0)), IssuePoignee::Attendre);
            assert_eq!(issue_poignee(p, annoncee(DELAI_FIN_SESSION_ANNONCEE_MS - 1)), IssuePoignee::Attendre);
            assert_eq!(issue_poignee(p, annoncee(DELAI_FIN_SESSION_ANNONCEE_MS)), IssuePoignee::RetourArriere(p));
        }
        for s in [S::Normale, S::Confirmee, annoncee(0)] {
            assert_eq!(issue_poignee(PoigneeMain::Confirmee, s), IssuePoignee::Confirmee);
            assert_eq!(issue_poignee(PoigneeMain::Attendre, s), IssuePoignee::Attendre);
        }
        assert!(!session_bloque_retour(S::Normale));
        assert!(session_bloque_retour(S::Confirmee));
        assert!(!session_bloque_retour(annoncee(u64::MAX)));
    }

    #[test]
    fn predicats_de_session_par_phase() {
        use PhaseRetour as P;
        let vieux = Some(DELAI_FIN_SESSION_ANNONCEE_MS);
        // Une annonce périmée ne masque pas un SM_SHUTTINGDOWN récent, et
        // inversement.
        for (a, s) in [(vieux, Some(0)), (Some(0), vieux)] {
            assert_eq!(etat_session_de(false, a, s), EtatSession::Annoncee { depuis_ms: 0 });
            assert!(session_interrompt_retour(P::Poignee, false, a, s));
        }
        assert!(!session_interrompt_retour(P::Poignee, false, vieux, vieux));
        assert!(!session_interrompt_retour(P::Poignee, false, None, None));
        assert_eq!(etat_session_de(false, None, None), EtatSession::Normale);
        assert_eq!(etat_session_de(true, None, None), EtatSession::Confirmee);
        // Hors poignée de main : confirmation seule.
        assert!(!session_interrompt_retour(P::HorsPoignee, false, Some(0), Some(0)));
        assert!(session_interrompt_retour(P::HorsPoignee, true, None, None));
        // Sans fenêtre : annonce ignorée ; SM_SHUTTINGDOWN sans limite.
        assert!(!session_interrompt_retour(P::SansFenetre, false, Some(0), None));
        assert!(session_interrompt_retour(P::SansFenetre, false, None, Some(u64::MAX)));
        assert!(session_interrompt_retour(P::SansFenetre, true, None, None));
        for (c, s) in [(false, false), (false, true), (true, false)] {
            let attendu = fin_session_sans_fenetre(c, s);
            assert_eq!(session_bloque_retour(etat_session_sans_fenetre(c, s)), attendu);
            assert_eq!(session_interrompt_retour(P::SansFenetre, c, Some(0), s.then_some(0)), attendu);
            let p = PoigneeMain::EchecSortie;
            let issue = if attendu { IssuePoignee::Abstention(p) } else { IssuePoignee::RetourArriere(p) };
            assert_eq!(issue_poignee(p, etat_session_sans_fenetre(c, s)), issue);
        }
    }

    #[test]
    fn retour_arriere_interrompu_par_la_fin_de_session() {
        // Jamais d'arrêt avant la restauration de .precedent (cible absente).
        assert!(!arret_permis_fin_session(A::RestaurerPrecedent));
        for etape in [Etape::Prealables, Etape::TemporaireEcrit, Etape::CibleMiseDeCote, Etape::NouveauEnPlace, Etape::EnfantLance] {
            for existait in [false, true] {
                let actions = retour_arriere(e(etape, existait));
                // Fin de session dès le début : on s'arrête au premier point
                // permis, ou on termine la restauration.
                let b: BilanRetour<&str> = executer_retour(&actions, || true, |_| Ok(()));
                assert!(b.faites.iter().all(|&a| !arret_permis_fin_session(a)), "{etape:?}");
                if let Some(a) = b.interrompu {
                    assert!(arret_permis_fin_session(a));
                    assert_eq!(b.abandonnees.first(), Some(&a));
                    assert!(!b.reussi());
                }
            }
        }
        // Fin de session survenue APRÈS le renommage en .echec : la
        // restauration est terminée, l'arrêt a lieu avant la suppression.
        let actions = retour_arriere(e(Etape::EnfantLance, true));
        let mut vues = Vec::new();
        let fin = std::cell::Cell::new(false);
        let b: BilanRetour<&str> = executer_retour(
            &actions,
            || fin.get(),
            |a| {
                vues.push(a);
                if a == A::RenommerCibleEnEchec {
                    fin.set(true);
                }
                Ok(())
            },
        );
        assert_eq!(vues, vec![A::TuerEnfant, A::RenommerCibleEnEchec, A::RestaurerPrecedent]);
        assert_eq!(b.interrompu, Some(A::SupprimerEchec));
        assert_eq!(b.echec, None);
    }

    /// Modèle de `C:\scripts` : nom -> fichier.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct Fic {
        id: IdFichier,
        version: Option<Version>,
        liens: u32,
    }

    fn id(n: u128) -> IdFichier {
        IdFichier { volume: 7, index: n }
    }

    fn faits_modele(f: &Fic, courant: IdFichier) -> FaitsFichier {
        FaitsFichier { ordinaire: true, point_de_reparse: false, liens: f.liens, est_courant: f.id == courant, identite: f.id, version: f.version }
    }

    const CIBLE: &str = "RustPiz.exe";

    /// Une mise à jour complète dans le modèle (préalables, placement,
    /// nettoyage de la nouvelle instance) : `courant` = identité de
    /// l'exécutable en cours (à la cible en mode « cible »). Renvoie les
    /// résidus mis de côté, ou l'abandon.
    fn maj_modele(
        d: &mut std::collections::BTreeMap<String, Fic>,
        courant: IdFichier,
        de: Version,
        nouveau: Fic,
        alea: u8,
    ) -> Result<Vec<String>, RefusSuppressionMaj> {
        let mode_cible = d.get(CIBLE).is_some_and(|f| f.id == courant);
        // Préalables.
        if let Some(c) = d.get(CIBLE) {
            if mode_cible && c.liens != 1 {
                return Err(RefusSuppressionMaj::PlusieursNoms);
            }
            controle_retrogradation(c.version, nouveau.version.unwrap_or(de)).map_err(|_| RefusSuppressionMaj::VersionNonInferieure)?;
        }
        let p = ContexteSuppression { origine: Origine::Prealables, courante: de, courant_est_cible: mode_cible };
        let mut de_cote = Vec::new();
        for r in Residu::TOUS {
            let Some(f) = d.get(r.nom()).copied() else { continue };
            match traitement_residu_prealables(r, &faits_modele(&f, courant), &p) {
                TraitementResidu::Supprimer => {
                    d.remove(r.nom());
                }
                TraitementResidu::MettreDeCote(_) => {
                    let nom = nom_mise_de_cote(r, &[alea; 8]);
                    assert!(!d.contains_key(&nom), "jamais d'écrasement");
                    d.remove(r.nom());
                    d.insert(nom.clone(), f);
                    de_cote.push(nom);
                }
                TraitementResidu::Abandonner(refus) => return Err(refus),
            }
        }
        // Placement : la cible ne doit jamais rester absente plus d'un pas.
        let precedent = d.remove(CIBLE);
        if let Some(f) = precedent {
            assert!(d.insert(NOM_PRECEDENT.to_string(), f).is_none());
        }
        d.insert(CIBLE.to_string(), nouveau);
        // Nouvelle instance : nettoyage après la fin de l'ancienne.
        let rel = ContexteRelance {
            ancien_termine: true,
            de,
            ancien_attendu: courant,
            precedent_attendu: precedent.map(|f| f.id),
            preuve_image: true,
        };
        let c = ContexteSuppression {
            origine: Origine::Relance(rel),
            courante: nouveau.version.unwrap_or(de),
            courant_est_cible: true,
        };
        if let Some(f) = d.get(NOM_PRECEDENT).copied() {
            if suppression_residu(Residu::Precedent, &faits_modele(&f, nouveau.id), &c).is_ok() {
                d.remove(NOM_PRECEDENT);
            }
        }
        Ok(de_cote)
    }

    #[test]
    fn deux_mises_a_jour_successives_dans_le_modele() {
        use std::collections::BTreeMap;
        let v = |p| Version::new(0, 8, p);
        // 1) Mode « cible », résidu .precedent SANS VERSIONINFO (0.7.x) et
        // .echec : avant la correction, « fichier inattendu » à chaque fois.
        let mut d = BTreeMap::new();
        d.insert(CIBLE.to_string(), Fic { id: id(1), version: Some(v(0)), liens: 1 });
        d.insert(NOM_PRECEDENT.to_string(), Fic { id: id(90), version: None, liens: 1 });
        let de_cote = maj_modele(&mut d, id(1), v(0), Fic { id: id(2), version: Some(v(1)), liens: 1 }, 1).expect("1re");
        assert_eq!(de_cote, vec![nom_mise_de_cote(Residu::Precedent, &[1; 8])]);
        assert_eq!(d.get(CIBLE).map(|f| f.id), Some(id(2)));
        assert!(!d.contains_key(NOM_PRECEDENT), "ancien v0.8.0 supprimé par la nouvelle instance");
        // 2) Deuxième mise à jour : plus rien ne bloque.
        let de_cote = maj_modele(&mut d, id(2), v(1), Fic { id: id(3), version: Some(v(2)), liens: 1 }, 2).expect("2e");
        assert!(de_cote.is_empty());
        assert_eq!(d.get(CIBLE).map(|f| f.id), Some(id(3)));
        assert!(!d.contains_key(NOM_PRECEDENT));
        // Le résidu d'origine est conservé (jamais supprimé).
        assert_eq!(d.get(&nom_mise_de_cote(Residu::Precedent, &[1; 8])).map(|f| f.id), Some(id(90)));

        // 3) Mode « ailleurs », cible 0.7.x sans VERSIONINFO : mise de côté
        // en .precedent, puis supprimée par la nouvelle instance grâce à
        // l'identité transmise (sinon : résidu bloquant la mise à jour
        // suivante).
        let mut d = BTreeMap::new();
        d.insert(CIBLE.to_string(), Fic { id: id(50), version: None, liens: 1 });
        maj_modele(&mut d, id(40), v(0), Fic { id: id(4), version: Some(v(1)), liens: 1 }, 3).expect("ailleurs");
        assert!(!d.contains_key(NOM_PRECEDENT));
        let de_cote = maj_modele(&mut d, id(4), v(1), Fic { id: id(5), version: Some(v(2)), liens: 1 }, 4).expect("suivante");
        assert!(de_cote.is_empty());
        assert_eq!(d.len(), 1);

        // 4) .precedent de version ÉGALE à la courante : mis de côté, puis
        // deux mises à jour.
        let mut d = BTreeMap::new();
        d.insert(CIBLE.to_string(), Fic { id: id(6), version: Some(v(1)), liens: 1 });
        d.insert(NOM_PRECEDENT.to_string(), Fic { id: id(91), version: Some(v(1)), liens: 1 });
        assert_eq!(maj_modele(&mut d, id(6), v(1), Fic { id: id(7), version: Some(v(2)), liens: 1 }, 5).expect("égale").len(), 1);
        assert!(maj_modele(&mut d, id(7), v(2), Fic { id: id(8), version: Some(v(3)), liens: 1 }, 6).expect("après").is_empty());
        assert_eq!(d.get(CIBLE).map(|f| f.id), Some(id(8)));
        assert!(!d.contains_key(NOM_PRECEDENT));

        // 5) Cible à plusieurs liens durs en mode « cible » : refus AVANT
        // toute mise de côté (aucun résidu créé).
        let mut d = BTreeMap::new();
        d.insert(CIBLE.to_string(), Fic { id: id(9), version: Some(v(1)), liens: 2 });
        let avant = d.clone();
        assert_eq!(
            maj_modele(&mut d, id(9), v(1), Fic { id: id(10), version: Some(v(2)), liens: 1 }, 7),
            Err(RefusSuppressionMaj::PlusieursNoms)
        );
        assert_eq!(d, avant);
    }

    #[test]
    fn regles_de_l_ancien_ailleurs() {
        type R = RefusSuppressionMaj;
        let r = ctx(Origine::Relance(relance(None)));
        let bon = sain(ID1, Some(V080));
        assert_eq!(suppression_ancien_ailleurs(&bon, &r), Ok(()));
        assert_eq!(suppression_ancien_ailleurs(&bon, &ctx(Origine::DemarrageNormal)), Err(R::HorsRelance));
        assert_eq!(suppression_ancien_ailleurs(&bon, &ctx(Origine::Prealables)), Err(R::HorsRelance));
        assert_eq!(
            suppression_ancien_ailleurs(&bon, &ContexteSuppression { courant_est_cible: false, ..r }),
            Err(R::CourantPasCible)
        );
        let avec = |rel: ContexteRelance| ctx(Origine::Relance(rel));
        assert_eq!(
            suppression_ancien_ailleurs(&bon, &avec(ContexteRelance { ancien_termine: false, ..relance(None) })),
            Err(R::AncienNonTermine)
        );
        assert_eq!(suppression_ancien_ailleurs(&sain(ID2, Some(V080)), &r), Err(R::IdentiteDifferente));
        assert_eq!(
            suppression_ancien_ailleurs(&bon, &avec(ContexteRelance { preuve_image: false, ..relance(None) })),
            Err(R::PreuveImage)
        );
        assert_eq!(suppression_ancien_ailleurs(&sain(ID1, None), &r), Err(R::VersionInconnue));
        assert_eq!(suppression_ancien_ailleurs(&sain(ID1, Some(V081)), &r), Err(R::VersionNonInferieure));
        assert_eq!(
            suppression_ancien_ailleurs(&sain(ID1, Some(Version::new(0, 7, 9))), &r),
            Err(R::VersionDifferenteDeLaRelance)
        );
        for refus in [R::HorsRelance, R::PreuveImage, R::VersionInconnue] {
            assert!(!refus.to_string().is_empty());
        }
    }

    #[test]
    fn residus_et_relance_apres_restauration() {
        assert_eq!(Residu::Precedent.chemin(), r"C:\scripts\RustPiz.exe.precedent");
        assert_eq!(Residu::Temporaire.chemin(), r"C:\scripts\RustPiz.exe.maj.tmp");
        assert_eq!(Residu::Echec.chemin(), r"C:\scripts\RustPiz.exe.echec");
        assert_eq!(Residu::TOUS.len(), 3);
        assert_eq!(relance_apres_restauration(Mode::Cible, true), Some(CibleRelanceEchec::Cible));
        assert_eq!(relance_apres_restauration(Mode::Cible, false), None);
        assert_eq!(relance_apres_restauration(Mode::Ailleurs, true), Some(CibleRelanceEchec::ExeCourant));
        assert_eq!(relance_apres_restauration(Mode::Ailleurs, false), Some(CibleRelanceEchec::ExeCourant));
    }

    #[test]
    fn messages_du_placement() {
        let m = message_echec_installation(V080, V081, "écriture", " disque plein \n", &[]);
        assert!(m.contains("v0.8.1") && m.contains("v0.8.0 continue") && m.contains("Détail : disque plein\n"));
        assert!(m.contains("Rien n'a été modifié"));
        let touches = ["RustPiz.exe.precedent mis de côté".to_string()];
        let m = message_echec_installation(V080, V081, "écriture", "x", &touches);
        assert!(!m.contains("Rien n'a été modifié") && m.contains("• RustPiz.exe.precedent mis de côté"));
        assert!(m.contains("v0.8.0 est resté en place"));
        let m = message_echec_demarrage(V080, V081, raison_poignee(PoigneeMain::EchecDelai), SortEchec::Supprime);
        assert!(m.contains("30 secondes") && m.contains("v0.8.0 est conservé") && m.contains("Elle a été retirée"));
        let m = message_echec_demarrage(V080, V081, raison_poignee(PoigneeMain::EchecSortie), SortEchec::Conserve);
        assert!(!m.contains("retirée") && m.contains(r"C:\scripts\RustPiz.exe.echec") && m.contains("v0.8.0 est conservé"));
        assert!(m.contains("écartée sous le nom"));
        let m = message_echec_demarrage(V080, V081, "x", SortEchec::NonRetrouve);
        assert!(!m.contains("sous le nom") && !m.contains("retirée") && m.contains("n'a pas été retrouvé"));
        assert!(!raison_poignee(PoigneeMain::EchecSortie).is_empty());
        assert_eq!(notification_redemarrage(V081, false), "Redémarrage sur RustPiz v0.8.1…");
        let n = notification_redemarrage(V081, true);
        assert!(n.contains(".conserve") && !n.ends_with('…') && n.encode_utf16().count() <= 255);
        let n = notification_maj(V080, V081, &["é😀".repeat(200)]);
        assert!(n.encode_utf16().count() <= 255 && n.ends_with('…'));
        assert_eq!(notification_maj(V080, V081, &[]), "RustPiz mis à jour : v0.8.0 -> v0.8.1.");
        let n = notification_maj(V080, V081, &["a (b)".to_string()]);
        assert!(n.ends_with("\nConservé : a (b)"));
        assert!(detail_fichier_inattendu("C:\\x", "y").contains("« C:\\x » (y)"));
    }

    /// Relit le tampon comme le ferait Windows (octets en mémoire).
    fn octets(mots: &[u64]) -> Vec<u8> {
        mots.iter().flat_map(|m| m.to_ne_bytes()).collect()
    }

    #[test]
    fn tampon_de_renommage() {
        let nom: Vec<u16> = r"C:\scripts\RustPiz.exe.precedent".encode_utf16().collect();
        let (mots, taille) = tampon_renommage(&nom, false).expect("tampon");
        let b = octets(&mots);
        assert_eq!(taille as usize, RENOMMAGE_DECALAGE_NOM + nom.len() * 2 + 2);
        assert!(b.len() >= taille as usize && b.len() % 8 == 0);
        assert_eq!(&b[0..4], &[0, 0, 0, 0]);
        assert_eq!(&b[8..16], &[0; 8]);
        assert_eq!(u32::from_le_bytes([b[16], b[17], b[18], b[19]]) as usize, nom.len() * 2);
        let relu: Vec<u16> = b[20..20 + nom.len() * 2].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        assert_eq!(relu, nom);
        assert_eq!(&b[20 + nom.len() * 2..20 + nom.len() * 2 + 2], &[0, 0]);
        // Remplacement demandé : premier octet à 1 (BOOLEAN).
        let (mots, _) = tampon_renommage(&nom, true).expect("tampon");
        assert_eq!(&octets(&mots)[0..4], &[1, 0, 0, 0]);
        // Un caractère : au moins sizeof(FILE_RENAME_INFO).
        let (mots, taille) = tampon_renommage(&[b'a' as u16], false).expect("tampon");
        assert_eq!(taille as usize, RENOMMAGE_TAILLE_STRUCTURE);
        assert_eq!(mots.len() * 8, RENOMMAGE_TAILLE_STRUCTURE);
        // Refus.
        assert!(tampon_renommage(&[], false).is_none());
        assert!(tampon_renommage(&[b'a' as u16, 0, b'b' as u16], false).is_none());
        assert!(tampon_renommage(&vec![b'a' as u16; 32_768], false).is_none());
        assert!(tampon_renommage(&vec![b'a' as u16; 32_767], false).is_some());
    }
}
