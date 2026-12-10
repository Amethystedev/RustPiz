//! Tableau des logiciels transparents (section « Transparence », Win32) :
//! ajout par clic sur la fenêtre du logiciel, retrait.
//!
//! Ajout et retrait sont enregistrés IMMÉDIATEMENT dans `config.toml` (la
//! seule clé `logiciels_transparents`) puis appliqués, sans attendre
//! « Valider » : « Fermer » ne les annule pas.
//!
//! Capture : la fenêtre est réduite, une carte (module `carte`) affiche la
//! consigne et un minuteur observe le bouton principal de la souris (aucun
//! crochet). Les clics sur le bureau, la barre des tâches, le shell et
//! RustPiz sont ignorés ; « Annuler », Échap ou 60 s annulent.

use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    GetDlgItem, GetSystemMetrics, KillTimer, SendMessageW, SetForegroundWindow, SetTimer,
    ShowWindow, LB_ADDSTRING, LB_GETCURSEL, LB_RESETCONTENT, LB_SETCURSEL, SM_SWAPBUTTON,
    SW_MINIMIZE, SW_RESTORE,
};

use super::carte::{self, Position};
use super::ids::ID_LISTE_LOGICIELS;
use super::large;
use crate::config;
use crate::logging;
use crate::logiciels::{self, Refus};
use crate::{profils, window};

/// Minuteur de la capture (sur la fenêtre de paramètres).
pub(super) const MINUTEUR_CAPTURE: usize = 7;
const PERIODE_MS: u32 = 25;
/// Durée maximale d'attente du clic, en nombre de périodes (60 s).
const PERIODES_MAX: u32 = 60_000 / PERIODE_MS;

thread_local! {
    /// Périodes écoulées depuis le début de la capture.
    static PERIODES: Cell<u32> = const { Cell::new(0) };
    /// Bouton principal enfoncé à la période précédente.
    static ENFONCE: Cell<bool> = const { Cell::new(false) };
    /// Capture ou carte en cours (anti-réentrance).
    static OCCUPE: Cell<bool> = const { Cell::new(false) };
    /// Ajout en attente de confirmation : nom et fenêtre cliquée.
    static CHOIX: RefCell<Option<(String, HWND)>> = const { RefCell::new(None) };
}

unsafe fn enfoncee(touche: u16) -> bool {
    GetAsyncKeyState(touche as i32) < 0
}

/// Bouton principal (gauche, ou droit pour les boutons inversés).
unsafe fn bouton_principal() -> u16 {
    if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
        VK_RBUTTON.0
    } else {
        VK_LBUTTON.0
    }
}

/// Remplit le tableau avec la liste du fichier.
pub(super) unsafe fn remplir(hwnd: HWND, liste: &[String]) {
    let Ok(h) = GetDlgItem(Some(hwnd), ID_LISTE_LOGICIELS) else { return };
    let _ = SendMessageW(h, LB_RESETCONTENT, None, None);
    for nom in liste {
        let texte = large(&logiciels::libelle(nom));
        let _ = SendMessageW(h, LB_ADDSTRING, Some(WPARAM(0)), Some(LPARAM(texte.as_ptr() as isize)));
    }
    if !liste.is_empty() {
        let _ = SendMessageW(h, LB_SETCURSEL, Some(WPARAM(0)), None);
    }
    let _ = InvalidateRect(Some(h), None, true);
}

/// Enregistre la liste, l'affiche et l'applique aux fenêtres ouvertes.
unsafe fn appliquer(hwnd: HWND, liste: Vec<String>) -> Result<(), String> {
    config::enregistrer_logiciels(&liste).map_err(|e| {
        logging::erreur(&format!("Logiciels transparents : {e}"));
        e
    })?;
    remplir(hwnd, &liste);
    window::definir_logiciels(liste);
    profils::scanner();
    Ok(())
}

/// Abandonne la capture ou la carte et rétablit les paramètres.
unsafe fn finir(hwnd: HWND) {
    let _ = KillTimer(Some(hwnd), MINUTEUR_CAPTURE);
    carte::fermer();
    CHOIX.with(|c| c.borrow_mut().take());
    OCCUPE.with(|o| o.set(false));
    let _ = ShowWindow(hwnd, SW_RESTORE);
    let _ = SetForegroundWindow(hwnd);
}

unsafe fn annuler(hwnd: HWND, _principal: bool) {
    finir(hwnd);
}

/// Message à acquitter.
unsafe fn informer(hwnd: HWND, titre: &str, texte: &str) {
    OCCUPE.with(|o| o.set(true));
    if !carte::montrer(hwnd, titre, texte, &["OK"], Position::Centre, annuler) {
        logging::avertir(&format!("Logiciels transparents : {texte}"));
        finir(hwnd);
    }
}

/// Clic sur « Ajouter… » : consigne, puis attente du clic.
pub(super) unsafe fn ajouter(hwnd: HWND) {
    if OCCUPE.with(|o| o.replace(true)) {
        return;
    }
    PERIODES.with(|p| p.set(0));
    // Le clic sur « Ajouter » peut être encore en cours.
    ENFONCE.with(|e| e.set(true));
    let affichee = carte::montrer(
        hwnd,
        "Cliquez sur la barre de titre",
        "Cliquez maintenant sur la barre de titre du logiciel à rendre transparent. \
         S'il n'est pas ouvert, ouvrez-le d'abord. Échap annule.",
        &["Annuler"],
        Position::Bas,
        annuler,
    );
    if !affichee || SetTimer(Some(hwnd), MINUTEUR_CAPTURE, PERIODE_MS, None) == 0 {
        logging::erreur("Logiciels transparents : capture impossible.");
        finir(hwnd);
        return;
    }
    let _ = ShowWindow(hwnd, SW_MINIMIZE);
}

/// Ce que désigne un clic.
enum Cible {
    Logiciel(String, HWND),
    /// Bureau, barre des tâches, shell, RustPiz : on continue d'attendre.
    Ignoree,
    Refusee(&'static str),
}

unsafe fn cible_du_clic() -> Cible {
    let Some(fenetre) = window::fenetre_sous_curseur() else {
        return Cible::Ignoree;
    };
    if window::est_exclue_pour_ajout(fenetre) {
        return Cible::Ignoree;
    }
    let Some(nom) = window::nom_logiciel(fenetre) else {
        return Cible::Refusee("Impossible d'identifier le logiciel de cette fenêtre.");
    };
    let propre = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    if propre.as_deref() == Some(nom.as_str()) {
        return Cible::Ignoree;
    }
    // Explorateur : seules ses fenêtres de fichiers comptent.
    if nom == "explorer.exe" && !window::est_fenetre_explorateur(fenetre) {
        return Cible::Ignoree;
    }
    match logiciels::normaliser(&nom) {
        Ok(nom) => Cible::Logiciel(nom, fenetre),
        Err(_) => Cible::Refusee("Ce logiciel ne peut pas être ajouté."),
    }
}

/// Période du minuteur de capture.
pub(super) unsafe fn sur_minuteur(hwnd: HWND) {
    let periodes = PERIODES.with(|p| p.replace(p.get() + 1));
    if enfoncee(VK_ESCAPE.0) || periodes >= PERIODES_MAX {
        finir(hwnd);
        return;
    }
    let appui = enfoncee(bouton_principal());
    let avant = ENFONCE.with(|e| e.replace(appui));
    if !appui || avant {
        return;
    }
    let cible = cible_du_clic();
    if matches!(cible, Cible::Ignoree) {
        return;
    }
    let _ = KillTimer(Some(hwnd), MINUTEUR_CAPTURE);
    match cible {
        Cible::Ignoree => {}
        Cible::Refusee(raison) => informer(hwnd, "Ajout impossible", raison),
        Cible::Logiciel(nom, fenetre) => demander(hwnd, nom, fenetre),
    }
}

/// Carte de confirmation de l'ajout.
unsafe fn demander(hwnd: HWND, nom: String, fenetre: HWND) {
    let libelle = logiciels::libelle(&nom);
    if logiciels::contient(&config::charger().logiciels_transparents, &nom) {
        informer(hwnd, "Déjà dans la liste", &format!("{libelle} est déjà transparent."));
        return;
    }
    CHOIX.with(|c| *c.borrow_mut() = Some((nom, fenetre)));
    if !carte::montrer(
        hwnd,
        "Activer la transparence ?",
        &format!("Logiciel détecté : {libelle}"),
        &["Activer", "Annuler"],
        Position::Centre,
        confirmer,
    ) {
        finir(hwnd);
    }
}

unsafe fn confirmer(hwnd: HWND, accepte: bool) {
    let choix = CHOIX.with(|c| c.borrow_mut().take());
    let Some((nom, fenetre)) = choix.filter(|_| accepte) else {
        finir(hwnd);
        return;
    };
    // Liste relue : le fichier fait foi.
    let mut liste = config::charger().logiciels_transparents;
    if logiciels::ajouter(&mut liste, &nom) == Err(Refus::ListePleine) {
        informer(hwnd, "Ajout impossible", "La liste est pleine.");
        return;
    }
    if let Err(e) = appliquer(hwnd, liste) {
        informer(hwnd, "Liste non enregistrée", &e);
        return;
    }
    logging::info(&format!("Logiciels transparents : {nom} ajouté."));
    // Fenêtre toujours opaque alors qu'elle devrait être transparente.
    if window::est_actif() && window::opacite_courante() < 100 && !window::est_modifiee(fenetre) {
        informer(
            hwnd,
            "Ajouté, mais fenêtre inchangée",
            "Cette fenêtre n'a pas pu être rendue transparente : logiciel lancé en \
             administrateur, plein écran, ou fenêtre à affichage particulier.",
        );
        return;
    }
    finir(hwnd);
}

/// Clic sur « Retirer » : retire la ligne choisie et rend ses fenêtres.
pub(super) unsafe fn retirer(hwnd: HWND) {
    if OCCUPE.with(|o| o.get()) {
        return;
    }
    let Ok(h) = GetDlgItem(Some(hwnd), ID_LISTE_LOGICIELS) else { return };
    let index = SendMessageW(h, LB_GETCURSEL, None, None).0;
    let mut liste = config::charger().logiciels_transparents;
    let Some(index) = usize::try_from(index).ok().filter(|i| *i < liste.len()) else {
        return;
    };
    let nom = liste.remove(index);
    match appliquer(hwnd, liste) {
        Ok(()) => logging::info(&format!("Logiciels transparents : {nom} retiré.")),
        Err(e) => informer(hwnd, "Liste non enregistrée", &e),
    }
}

/// Fermeture de la fenêtre : capture et carte abandonnées (avant la
/// libération des polices).
pub(super) unsafe fn reinitialiser() {
    carte::fermer();
    CHOIX.with(|c| c.borrow_mut().take());
    OCCUPE.with(|o| o.set(false));
}
