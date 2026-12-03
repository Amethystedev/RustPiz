//! Lecture, validation et application de la saisie de la fenêtre de
//! paramètres (« Valider », « Tester », annulation d'un test).
//!
//! « Lancer au démarrage » (v0.7.1) est appliqué à Windows, depuis cette
//! fenêtre, par « Valider » seulement (`installation::appliquer_choix`) ;
//! « Tester » et l'annulation d'un test n'y touchent pas et n'écrivent rien.

use std::cell::Cell;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GetDlgItem, GetWindowLongPtrW, IsWindow, SetWindowLongPtrW, GWLP_USERDATA,
};

use super::dessin::BIT_ACTIF;
use super::habillage;
use super::ids::*;
use super::pages::{
    bascule_bits, interrupteur_actif, interrupteur_touche, message, nom_effet_liste,
    position_curseur, selection_liste, CHOIX_DWM,
};
use super::selecteur;
use super::{EFFET_CHOISI, RACCOURCIS};
use crate::animations;
use crate::apparence::ModeCouleur;
use crate::config::{self, Parametres, Raccourcis};
use crate::dwm::EffetDwm;
use crate::hotkey;
use crate::installation::{self, Issue};
use crate::logging;
use crate::themes_barre;
use crate::tray;
use crate::window;

thread_local! {
    /// Un « Tester » a été appliqué sans être enregistré (à annuler à la fermeture).
    pub(super) static TEST_FAIT: Cell<bool> = const { Cell::new(false) };
    /// État de l'interrupteur général avant le 1er test qui l'a modifié.
    pub(super) static ACTIF_AVANT_TEST: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Saisie validée de la fenêtre (commune à « Valider » et « Tester »).
pub(super) struct Saisie {
    parametres: Parametres,
    /// État voulu de l'interrupteur général.
    actif_voulu: bool,
    /// Interrupteur général touché pendant cette ouverture.
    actif_touche: bool,
    effet_dwm: Option<EffetDwm>,
    effet_choisi: bool,
    rearmer_ouverture: bool,
    rearmer_jelly: bool,
    /// La case « Lancer au démarrage » existe (sinon : aucune installation
    /// déclenchée par surprise, l'état réel est seulement enregistré).
    lancer_present: bool,
}

/// Lit et valide tous les contrôles. Erreur (raccourci invalide ou en
/// doublon) : message dans la fenêtre et `None`.
pub(super) unsafe fn lire_saisie(hwnd: HWND) -> Option<Saisie> {
    let [bascule, diminuer, augmenter] = RACCOURCIS.with(|r| match r.try_borrow() {
        Ok(r) => r.clone(),
        Err(_) => [String::new(), String::new(), String::new()],
    });

    // Validation des raccourcis avant toute écriture.
    let mut analyses = Vec::with_capacity(3);
    for (nom, texte) in [
        ("bascule", &bascule),
        ("opacité -", &diminuer),
        ("opacité +", &augmenter),
    ] {
        match hotkey::analyser(texte) {
            Some(a) => analyses.push((nom, a)),
            None => {
                logging::erreur(&format!(
                    "Raccourci « {nom} » invalide (« {texte} ») : enregistrement annulé."
                ));
                message(hwnd, &format!("Raccourci « {nom} » invalide : saisissez-le de nouveau."));
                return None;
            }
        }
    }
    for i in 0..analyses.len() {
        for j in i + 1..analyses.len() {
            if analyses[i].1 == analyses[j].1 {
                message(
                    hwnd,
                    &format!(
                        "Les raccourcis « {} » et « {} » sont identiques.",
                        analyses[i].0, analyses[j].0
                    ),
                );
                return None;
            }
        }
    }

    // Effet : nom de configuration de l'entrée choisie (intégré, perso, ou
    // perso introuvable conservé tel quel, v0.9.0) ; sans sélection, celui
    // du fichier est conservé (jamais remplacé en silence).
    let effet_fenetre = selection_liste(hwnd, ID_CB_EFFET)
        .and_then(nom_effet_liste)
        .unwrap_or_else(|| config::charger().effet_fenetre);
    // Thème : index de la liste triée par nom (même ordre qu'à la
    // construction) ; sans sélection, le thème enregistré est conservé.
    let barre_theme = selection_liste(hwnd, ID_CB_THEME)
        .and_then(|i| themes_barre::tries_par_nom().get(i).map(|(id, _)| id.to_string()))
        .unwrap_or_else(|| config::charger().barre_theme);
    let effet_dwm = selection_liste(hwnd, ID_CB_DWM)
        .and_then(|i| i.checked_sub(1))
        .and_then(|i| CHOIX_DWM.get(i).copied());
    // Section « Options » : sans contrôle (création échouée), la valeur du
    // fichier est conservée.
    let mode_couleur = selection_liste(hwnd, ID_CB_MODE)
        .and_then(ModeCouleur::depuis_index)
        .unwrap_or_else(|| config::charger().mode_couleur);
    // Couleur d'accentuation et favoris (v0.8.3) : sans sélecteur, ceux du
    // fichier.
    let (couleur_accent, couleurs_favorites) = selecteur::saisie().unwrap_or_else(|| {
        let c = config::charger();
        (c.couleur_accent.couleur(), c.couleurs_favorites.favoris)
    });
    // « Lancer au démarrage » : appliqué à Windows par « Valider » seulement.
    // Sans la case (création échouée) : état réel du registre (sinon valeur
    // du fichier), et aucune installation.
    let (lancer_au_demarrage, lancer_present) = match bascule_bits(hwnd, ID_CASE_LANCER) {
        Some(bits) => (bits & BIT_ACTIF != 0, true),
        None => (
            installation::etat_reel().unwrap_or_else(|| config::charger().lancer_au_demarrage),
            false,
        ),
    };

    let parametres = Parametres {
        opacite_defaut: position_curseur(hwnd, ID_TB_OPACITE).unwrap_or(80).clamp(10, 100) as u8,
        activer_au_demarrage: interrupteur_actif(hwnd, ID_SW_DEMARRAGE),
        transparence_explorateur: interrupteur_actif(hwnd, ID_SW_EXPLORATEUR),
        effet_fenetre,
        effet_ouverture: interrupteur_actif(hwnd, ID_SW_OUVERTURE),
        effet_fermeture: interrupteur_actif(hwnd, ID_SW_FERMETURE),
        jelly_actif: interrupteur_actif(hwnd, ID_SW_JELLY),
        jelly_puissance: position_curseur(hwnd, ID_TB_JELLY).unwrap_or(50).clamp(0, 100) as u8,
        barre_active: interrupteur_actif(hwnd, ID_SW_BARRE),
        barre_theme,
        miniatures_actives: interrupteur_actif(hwnd, ID_SW_MINIATURES),
        miniatures_taille: position_curseur(hwnd, ID_TB_MINIATURES)
            .unwrap_or(config::MINIATURES_TAILLE_DEFAUT as i32)
            .clamp(
                config::MINIATURES_TAILLE_MIN as i32,
                config::MINIATURES_TAILLE_MAX as i32,
            ) as u32,
        mode_couleur,
        couleur_accent,
        couleurs_favorites,
        lancer_au_demarrage,
        raccourcis: Raccourcis {
            bascule,
            augmenter,
            diminuer,
        },
    };
    let actif_voulu = interrupteur_actif(hwnd, ID_SW_ACTIF);

    // Réarmements de l'ancien menu, décidés sur l'état AVANT application :
    // case (ré)activée, ou basculée pendant cette ouverture (« décocher puis
    // recocher »).
    let rearmer_ouverture = parametres.effet_ouverture
        && (!animations::ouverture_active() || interrupteur_touche(hwnd, ID_SW_OUVERTURE));
    let rearmer_jelly = parametres.jelly_actif
        && (!animations::jelly_actif() || interrupteur_touche(hwnd, ID_SW_JELLY));
    let effet_choisi = EFFET_CHOISI.with(|c| c.get());
    Some(Saisie {
        parametres,
        actif_voulu,
        actif_touche: interrupteur_touche(hwnd, ID_SW_ACTIF),
        effet_dwm,
        effet_choisi,
        rearmer_ouverture,
        rearmer_jelly,
        lancer_present,
    })
}

/// Suite de « Lancer au démarrage » pour l'application à chaud.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Suite {
    /// Rien de particulier (test, ou installation sans relance réussie).
    Normale,
    /// Installation dans C:\scripts réussie, arrêt imminent.
    RelancePrevue,
    /// Installation en échec : une boîte d'erreur va s'afficher.
    InstallationEchouee,
}

/// Applique à chaud une saisie (réarmements, rechargement, interrupteur
/// général, effet DWM différé). `temporaire` : configuration en mémoire
/// (test) ; `None` : relecture du fichier qui vient d'être écrit.
/// [`Suite::RelancePrevue`] : ni effet DWM différé (il ne serait jamais
/// exécuté) ni barre des tâches (appliquée par la nouvelle instance, ou si
/// la relance échoue). [`Suite::InstallationEchouee`] : pas d'effet DWM
/// différé (il viserait, 3 s plus tard, la boîte d'erreur ou la fenêtre
/// sous le curseur pendant qu'on la lit) ; le reste est appliqué.
pub(super) unsafe fn appliquer_saisie(saisie: &Saisie, temporaire: Option<config::Config>, suite: Suite) {
    let relance_prevue = suite == Suite::RelancePrevue;
    let p = &saisie.parametres;
    logging::info(&format!(
        "Barre des tâches : {} (thème « {} ») ; miniatures : {} ({} %) — \
         application déléguée au fil d'intégration de la barre (v0.6.0).",
        if p.barre_active { "activée" } else { "désactivée" },
        themes_barre::nom(&p.barre_theme),
        if p.miniatures_actives { "activées" } else { "désactivées" },
        p.miniatures_taille
    ));
    animations::rearmer(saisie.effet_choisi, saisie.rearmer_ouverture, saisie.rearmer_jelly);
    // Applique tout à chaud (animations, Jelly, opacité, profils,
    // raccourcis réenregistrés).
    tray::appliquer_configuration_avec(temporaire, !relance_prevue);
    if saisie.actif_touche && saisie.actif_voulu != window::est_actif() {
        window::basculer_activation();
    }
    if let Some(e) = saisie.effet_dwm {
        match suite {
            Suite::RelancePrevue => logging::info(&format!(
                "Effet DWM « {} » non programmé : RustPiz va être relancé depuis C:\\scripts.",
                e.nom()
            )),
            Suite::InstallationEchouee => logging::avertir(&format!(
                "Effet DWM « {} » non programmé : « Lancer au démarrage » a échoué (message d'erreur \
                 affiché) ; les autres réglages sont appliqués.",
                e.nom()
            )),
            Suite::Normale => tray::programmer_effet_dwm(e),
        }
    }
}

/// Coche ou décoche la case « Lancer au démarrage » (bit « touché » conservé).
unsafe fn cocher_lancer(hwnd: HWND, actif: bool) {
    let Ok(h) = GetDlgItem(Some(hwnd), ID_CASE_LANCER) else { return };
    let bits = GetWindowLongPtrW(h, GWLP_USERDATA);
    let bits = if actif { bits | BIT_ACTIF } else { bits & !BIT_ACTIF };
    SetWindowLongPtrW(h, GWLP_USERDATA, bits);
    let _ = InvalidateRect(Some(h), None, false);
}

/// Lit tous les contrôles, enregistre `config.toml`, applique « Lancer au
/// démarrage » (installation), applique à chaud puis ferme la fenêtre.
/// Case non touchée et décochée alors qu'un nouvel essai est en attente
/// (`installation::conserver_intention_au_valider`) : registre non touché,
/// option conservée dans `config.toml`.
/// Erreur d'enregistrement : message dans la fenêtre, qui reste ouverte et
/// rien d'autre n'est fait. Échec de l'installation : la case et
/// `config.toml` reprennent l'état RÉEL du démarrage (illisible : la valeur
/// d'avant ce « Valider »), pas d'effet DWM différé, message dans la
/// fenêtre puis boîte détaillée ; la fenêtre reste ouverte.
pub(super) unsafe fn valider(hwnd: HWND) {
    if installation::operation_en_cours() {
        return;
    }
    let Some(mut saisie) = lire_saisie(hwnd) else { return };
    // Valeur enregistrée AVANT ce « Valider » : conservée si l'installation
    // échoue et que l'état réel du démarrage est illisible.
    let lancer_avant = config::charger().lancer_au_demarrage;
    let conserver = saisie.lancer_present
        && installation::conserver_intention_au_valider(
            interrupteur_touche(hwnd, ID_CASE_LANCER),
            saisie.parametres.lancer_au_demarrage,
            lancer_avant,
        );
    if conserver {
        // Écrit avec le reste de la saisie.
        saisie.parametres.lancer_au_demarrage = true;
    }
    if let Err(e) = config::enregistrer_parametres(&saisie.parametres) {
        logging::erreur(&format!("Enregistrement des paramètres impossible : {e}"));
        message(hwnd, "Erreur d'enregistrement de config.toml (détails dans journal.log).");
        return;
    }
    // Enregistré : plus rien à annuler à la fermeture.
    TEST_FAIT.with(|c| c.set(false));
    ACTIF_AVANT_TEST.with(|c| c.set(None));
    let resultat = if conserver {
        logging::info(
            "Paramètres : case « Lancer au démarrage » non touchée, config.toml à vrai et entrée Run \
             absente : registre inchangé, option conservée (nouvel essai au prochain lancement).",
        );
        Ok(Issue::Inchangee)
    } else if saisie.lancer_present {
        installation::appliquer_choix(saisie.parametres.lancer_au_demarrage)
    } else {
        logging::avertir("Paramètres : case « Lancer au démarrage » absente, entrée de démarrage inchangée.");
        Ok(Issue::Inscrite)
    };
    let suite = match resultat {
        Ok(Issue::RelancePreparee) => Suite::RelancePrevue,
        Ok(_) => Suite::Normale,
        Err(_) => Suite::InstallationEchouee,
    };
    appliquer_saisie(&saisie, None, suite);
    match resultat {
        Ok(Issue::Retiree | Issue::Inscrite | Issue::Inchangee) => {
            let _ = DestroyWindow(hwnd);
        }
        Ok(Issue::RelancePreparee) => {
            let _ = DestroyWindow(hwnd);
            installation::poster_relance();
        }
        Err(e) => {
            // La case et le fichier ne doivent pas mentir : état réel ; s'il
            // est illisible, valeur enregistrée avant ce « Valider ».
            let reel = installation::etat_reel().unwrap_or_else(|| {
                logging::avertir(&format!(
                    "Paramètres : état réel du démarrage illisible, valeur précédente conservée ({lancer_avant})."
                ));
                lancer_avant
            });
            if let Err(err) = config::enregistrer_lancer_au_demarrage(reel) {
                logging::erreur(&format!("Paramètres : état réel du démarrage non enregistré ({err})."));
            }
            cocher_lancer(hwnd, reel);
            message(
                hwnd,
                if saisie.effet_dwm.is_some() {
                    "« Lancer au démarrage » n'a pas pu être appliqué, effet DWM non appliqué (détails dans journal.log)."
                } else {
                    "« Lancer au démarrage » n'a pas pu être appliqué (détails dans journal.log)."
                },
            );
            installation::afficher_echec(hwnd, &e);
            if !IsWindow(Some(hwnd)).as_bool() {
                logging::info("Paramètres : fenêtre fermée pendant le message d'échec.");
            }
        }
    }
}

/// « Tester » : applique TEMPORAIREMENT la saisie (configuration en mémoire,
/// config.toml intact), la fenêtre reste ouverte. Le dernier test prime.
pub(super) unsafe fn tester(hwnd: HWND) {
    let Some(saisie) = lire_saisie(hwnd) else { return };
    // Base = fichier (profils, exclusions) ; seuls les champs de la fenêtre
    // sont remplacés.
    let temporaire = saisie.parametres.appliquer_a(config::charger());
    // État de l'interrupteur général avant le 1er test qui le modifie, pour
    // le rétablir à la fermeture.
    if saisie.actif_touche && ACTIF_AVANT_TEST.with(|c| c.get()).is_none() {
        ACTIF_AVANT_TEST.with(|c| c.set(Some(window::est_actif())));
    }
    TEST_FAIT.with(|c| c.set(true));
    logging::info("Paramètres : test temporaire appliqué (config.toml inchangé).");
    // « Lancer au démarrage » : aucune installation ni écriture en test.
    appliquer_saisie(&saisie, Some(temporaire), Suite::Normale);
    // Mode et couleur d'accentuation testés : appliqués à cette fenêtre
    // seulement (à la réouverture, ceux de config.toml).
    habillage::MODE.with(|m| m.set(saisie.parametres.mode_couleur));
    habillage::ACCENT.with(|a| a.set(saisie.parametres.couleur_accent));
    habillage::appliquer_theme(hwnd);
    message(hwnd, "");
}

/// Fermeture sans enregistrer après un test : retour aux réglages du fichier
/// (rechargement + réarmements) et à l'état de l'interrupteur général.
pub(super) unsafe fn annuler_test() {
    if !TEST_FAIT.with(|c| c.replace(false)) {
        return;
    }
    let fichier = config::charger();
    let rearmer_ouverture = fichier.effet_ouverture && !animations::ouverture_active();
    let rearmer_jelly = fichier.jelly_actif && !animations::jelly_actif();
    animations::rearmer(false, rearmer_ouverture, rearmer_jelly);
    // Les fenêtres déjà rendues transparentes par le test sont remises à
    // l'état d'origine ; le scan réapplique ensuite les règles du fichier.
    window::restaurer_toutes();
    tray::appliquer_configuration(Some(fichier));
    if let Some(avant) = ACTIF_AVANT_TEST.with(|c| c.take()) {
        if avant != window::est_actif() {
            window::basculer_activation();
        }
    }
    logging::info("Paramètres fermés sans enregistrer : retour aux réglages de config.toml.");
}
