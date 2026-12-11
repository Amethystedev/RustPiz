//! RustPiz — point d'entrée.
//!
//! Application Windows 11 native, sans fenêtre visible : une icône dans la
//! zone de notification permet de rendre les fenêtres transparentes via
//! l'API Win32 « layered windows » (`WS_EX_LAYERED` +
//! `SetLayeredWindowAttributes`) et d'appliquer des effets DWM modernes
//! (Mica, Acrylique, Verre).
//!
//! Démarrage : journalisation, configuration, vérification de
//! compatibilité Windows 11, instance unique, fenêtre de message cachée,
//! icône tray (+ notification de démarrage), raccourcis globaux, minuteur
//! de scan des profils, puis boucle de messages.

#![windows_subsystem = "windows"]

mod accent;
mod animations;
mod apparence;
mod barre;
mod changelog;
mod compat;
mod config;
mod dwm;
mod explorer;
mod hotkey;
mod installation;
mod logging;
mod logiciels;
mod logging_dates;
mod maj;
mod parametres;
mod profils;
mod reactivite;
mod reessai_icone;
mod themes_barre;
mod touches;
mod traduction;
mod langue;
mod tray;
mod window;

use traduction::Message;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MessageBoxW, SetProcessDPIAware, TranslateMessage,
    MB_ICONERROR, MB_OK, MSG,
};

/// Version de l'application (affichée dans le journal et les notifications).
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Longueur maximale du texte d'une notification (unités UTF-16, NUL exclu).
const LONGUEUR_NOTIFICATION: usize = 255;

/// Nom du mutex d'instance unique (inchangé depuis la v0.1 ; aussi sondé par
/// le gardien de la mise à jour).
pub(crate) const MUTEX_INSTANCE: PCWSTR = w!("Global\\TransparentWindows_InstanceUnique");

/// Résultat du contrôle d'instance unique.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Instance {
    /// Seule instance (mutex pris).
    Unique,
    /// Mutex impossible à créer : démarrage quand même, mais une autre
    /// instance tourne peut-être (pas de vérification au lancement).
    NonVerifiee,
    /// Une autre instance tourne : arrêt.
    Refusee,
}

/// Garantit qu'un seul exemplaire de l'application tourne à la fois.
/// `attente_ms` (relance après installation, v0.7.1 ; après mise à jour,
/// v0.8.0) : si le mutex existe, on attend qu'il soit libéré par l'ancienne
/// instance (rendu par son gardien, ou abandonné à sa fin) au lieu de
/// s'arrêter tout de suite. [`Instance::Unique`] : la poignée du mutex
/// possédé est mémorisée (`installation::memoriser_mutex`) pour que le
/// gardien de la mise à jour puisse le rendre.
unsafe fn instance_unique(attente_ms: Option<u32>) -> Instance {
    match CreateMutexW(None, true, MUTEX_INSTANCE) {
        Ok(mutex) => {
            if GetLastError() != ERROR_ALREADY_EXISTS {
                installation::memoriser_mutex(mutex);
                return Instance::Unique;
            }
            let Some(attente) = attente_ms else {
                logging::avertir("Une instance est déjà en cours d'exécution : arrêt.");
                return Instance::Refusee;
            };
            logging::info(&format!(
                "Relance : instance précédente encore présente, attente du mutex ({} s au plus).",
                attente / 1000
            ));
            let resultat = WaitForSingleObject(mutex, attente);
            if resultat == WAIT_OBJECT_0 || resultat == WAIT_ABANDONED {
                logging::info("Relance : mutex d'instance unique obtenu.");
                installation::memoriser_mutex(mutex);
                Instance::Unique
            } else {
                logging::avertir("Relance : l'instance précédente ne s'est pas arrêtée à temps : arrêt.");
                Instance::Refusee
            }
        }
        Err(e) => {
            // En cas d'échec du mutex, on continue quand même.
            logging::avertir(&format!("CreateMutexW a échoué : {e}. Démarrage quand même."));
            Instance::NonVerifiee
        }
    }
}

/// Affiche une erreur critique dans une boîte de dialogue
/// (l'application n'a pas de console, c'est le seul canal visible).
unsafe fn erreur_critique(message: &Message) {
    logging::erreur(message);
    let message_large: Vec<u16> = message.local().encode_utf16().chain(std::iter::once(0)).collect();
    MessageBoxW(
        None,
        windows::core::PCWSTR(message_large.as_ptr()),
        windows::core::PCWSTR(langue::large("titre.erreur").as_ptr()),
        MB_OK | MB_ICONERROR,
    );
}

fn main() {
    // Le dossier de configuration doit exister avant la journalisation.
    let dossier = config::chemin_dossier();
    let _ = std::fs::create_dir_all(&dossier);
    logging::initialiser(&config::chemin_journal());

    // Les paniques sont consignées dans le journal plutôt que perdues
    // (l'application n'a pas de console).
    let fil_principal = std::thread::current().id();
    std::panic::set_hook(Box::new(move |infos| {
        logging::erreur(&format!("PANIQUE : {infos}"));
        // Aucune fenêtre ne doit rester masquée (transparence temporaire
        // d'une animation d'ouverture) par nous.
        animations::urgence_restaurer();
        // Barre des tâches : seulement pour une panique du fil principal
        // (fin du processus). Une panique d'un autre fil (fil dédié de la
        // barre, rattrapée par `catch_unwind`, fils d'échange…) ne doit pas
        // arrêter l'intégration. Sans verrou bloquant, 500 ms au plus.
        if std::thread::current().id() == fil_principal {
            barre::arreter(barre::ModeArret::Panique);
        }
    }));

    logging::info(&format!("=== Démarrage de RustPiz v{VERSION} ==="));

    // v0.7.1 : relance après installation dans C:\scripts ? (avant le mutex :
    // attente de la fin réelle de l'ancienne instance.)
    let relance = installation::preparer_demarrage();

    // v0.6.0 : contrôle de la DLL d'intégration de la barre des tâches
    // embarquée (injectée plus tard, seulement si une fonction est active).
    match barre::verifier_dll_embarquee() {
        Ok(taille) => logging::info(&format!(
            "DLL d'intégration de la barre des tâches embarquée : {taille} octets (PE x64 valide, \
             construite pour {}).",
            barre::CHAINE_DLL
        )),
        Err(raison) => logging::avertir(&format!(
            "DLL d'intégration de la barre des tâches embarquée invalide : {raison}."
        )),
    }

    let configuration = config::charger();
    langue::appliquer(&configuration.langue);

    unsafe {
        // Coordonnées en pixels réels, correctes sur écrans haute densité.
        let _ = SetProcessDPIAware();

        let instance = instance_unique(relance.as_ref().map(|r| r.attente_mutex_ms()));
        if instance == Instance::Refusee {
            return;
        }
        // Instance unique confirmée : rotation/purge du journal de démarrage.
        logging::rotation_demarrage();
        installation::journaliser_emplacement();
        // v0.8.0 : résidus d'une mise à jour (`C:\scripts\RustPiz.exe.*`)
        // supprimés selon la règle (exécutable à la cible, hors relance après
        // mise à jour).
        installation::nettoyer_residus_au_demarrage(instance == Instance::Unique);

        // Vérification de compatibilité (Windows 11 = build ≥ 22000).
        compat::verifier();

        // Fenêtre de message cachée : reçoit les rappels du tray, les
        // raccourcis globaux et les minuteurs.
        let hwnd = match tray::creer_fenetre_message() {
            Ok(hwnd) => hwnd,
            Err(e) => {
                erreur_critique(&Message::nouveau("erreur.fenetre", &[("erreur", &e.to_string())]));
                return;
            }
        };

        window::initialiser_etat(configuration.clone(), hwnd);
        animations::initialiser(&configuration);
        let icone = tray::ajouter_icone(hwnd);
        // Relance : suppression sûre de l'ancien exécutable, seulement une
        // fois cette instance démarrée (fenêtre principale et icône créées
        // au premier essai : un échec de démarrage ne supprime rien, même si
        // un réessai ajoute l'icône ensuite) et l'instance précédente
        // terminée. Réessais bornés (~2,5 s) avant la boucle de messages :
        // seuls les événements reçus entre-temps attendent.
        // Relance après mise à jour (v0.8.0) : E2 signalé dès ici (fenêtre
        // créée), suppressions seulement si l'icône est là au premier essai.
        let issue_relance = relance
            .map(|r| installation::finaliser(r, icone))
            .or_else(installation::texte_echec_maj);
        hotkey::enregistrer(hwnd, &configuration.raccourcis);
        tray::demarrer_minuteurs(hwnd);
        // Application des règles automatiques dès l'affichage des fenêtres
        // (crochet hors contexte ; repli sur le scan si impossible).
        reactivite::installer(hwnd);

        // Scan immédiat au démarrage : applique les profils et la
        // transparence automatique (Explorateur, Arke) aux fenêtres déjà
        // ouvertes (sans attendre le premier passage du minuteur).
        profils::scanner();

        // v0.7.2 : « Lancer au démarrage » vérifié à chaque lancement (rien
        // si l'option est désactivée). Aucune boîte ici : relance et échec
        // sont affichés depuis la boucle de messages.
        // Instance unique non vérifiée : aucune installation (une autre
        // instance tourne peut-être).
        let lancement = if instance == Instance::Unique {
            installation::verifier_au_lancement(configuration.lancer_au_demarrage)
        } else {
            logging::avertir(
                "Vérification au lancement non exécutée : instance unique non vérifiée (CreateMutexW).",
            );
            installation::IssueLancement::Normale
        };

        // v0.8.0 : vérification des mises à jour (fil détaché, silencieuse ;
        // proposition depuis la boucle de messages). Seulement si l'option
        // est active, l'instance unique confirmée, aucune relance prévue, et
        // si ce lancement n'est ni une relance après mise à jour ni une
        // instance restaurée après son échec.
        if !configuration.verifier_mises_a_jour {
            logging::info("Mise à jour : vérification désactivée (verifier_mises_a_jour = false).");
        } else if instance != Instance::Unique {
            logging::avertir("Mise à jour : vérification non exécutée (instance unique non vérifiée).");
        } else if lancement == installation::IssueLancement::RelancePrevue {
            logging::info("Mise à jour : vérification non exécutée (relance après installation prévue).");
        } else if !installation::verification_maj_permise() {
            logging::info("Mise à jour : vérification non exécutée (lancement par une mise à jour).");
        } else {
            maj::demarrer_verification(hwnd);
        }

        // Fichiers de langue plus récents sur GitHub : même réglage ; fil
        // détaché, journal seulement.
        if configuration.verifier_mises_a_jour
            && instance == Instance::Unique
            && lancement != installation::IssueLancement::RelancePrevue
        {
            maj::langues::demarrer();
        }

        // Intégration de la barre des tâches (v0.6.0) : injection dans
        // explorer déléguée à un fil dédié ; aucun effet (ni fil) si la
        // barre et les miniatures sont désactivées. Relance prévue : non
        // lancée (appliquée par la nouvelle instance, ou si la relance
        // échoue).
        if lancement.barre_immediate() {
            barre::appliquer(&configuration);
        } else {
            logging::info("Barre des tâches : application différée (relance après installation).");
        }

        // Notification de démarrage : confirme visuellement que
        // l'application tourne (elle n'a ni console ni fenêtre). Aucune si
        // une relance est prévue (annoncée par sa boîte).
        if let Some(texte) =
            installation::notification_demarrage(VERSION, issue_relance.as_deref(), lancement)
        {
            // Icône pas encore là : la notification est émise à son ajout.
            tray::notifier_demarrage(
                hwnd,
                &installation::tronquer_utf16(&texte, LONGUEUR_NOTIFICATION),
            );
        }

        logging::info("Application initialisée, entrée dans la boucle de messages.");

        // Boucle de messages Win32 classique.
        let mut message = MSG::default();
        loop {
            let resultat = GetMessageW(&mut message, None, 0, 0);
            if resultat.0 <= 0 {
                break; // 0 = WM_QUIT reçu, -1 = erreur
            }
            // Navigation clavier (Tab, Entrée, Echap) de la fenêtre de
            // paramètres seulement : message déjà distribué si traité.
            if parametres::traiter_message_dialogue(&message) {
                continue;
            }
            let _ = TranslateMessage(&message);
            let _ = DispatchMessageW(&message);
        }

        // Nettoyage : on restaure l'état d'origine de toutes les fenêtres
        // avant de quitter, pour ne laisser aucune fenêtre modifiée.
        logging::info("Arrêt demandé, nettoyage...");
        // Ordre : transparence d'abord (immédiat), puis la barre (bornée).
        reactivite::arreter();
        animations::arreter();
        window::restaurer_toutes();
        barre::arreter(barre::ModeArret::Quitter);
        // Raccourcis et icône : retirés à WM_DESTROY (chemin de « Quitter »).
        // v0.8.0 : relance après mise à jour confirmée (ou en attente) :
        // gardien, APRÈS toutes les restaurations (mutex rendu, attente du
        // démarrage complet de la nouvelle version, 120 s au plus).
        installation::maj::fin_de_main();
    }

    logging::info("=== Arrêt propre de RustPiz ===");
}
