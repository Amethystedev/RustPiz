//! Création des contrôles de la fenêtre de paramètres (menu latéral, pages
//! des sept sections, message, boutons du pied) à partir de la mise en page
//! pure ([`super::mise_en_page`]), et accès à leurs valeurs.
//!
//! Ordre de création = ordre de tabulation : menu, contrôles des pages (dans
//! l'ordre des sections), message, Tester, Valider, Fermer (puis la barre de
//! défilement de la page, non focusable, sur les écrans trop bas). Les
//! groupes de navigation aux flèches (`WS_GROUP`) sont posés par [`creer`]
//! selon `ids::debut_de_groupe` (voir `ids::ordre_creation`).

use std::cell::Cell;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    CB_SETMINVISIBLE, TBM_SETLINESIZE, TBM_SETPAGESIZE, TBM_SETPOS, TBM_SETRANGE, TBS_NOTICKS,
};
use windows::Win32::UI::Shell::SetWindowSubclass;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetDlgItem, GetWindowLongPtrW, GetWindowRect, SendMessageW,
    SetWindowLongPtrW, SetWindowPos, BS_OWNERDRAW, CBS_DROPDOWNLIST, CBS_HASSTRINGS,
    CBS_OWNERDRAWFIXED, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY, LB_SETITEMHEIGHT, CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL, CB_SETITEMHEIGHT,
    ES_AUTOHSCROLL, ES_CENTER, ES_READONLY, ES_UPPERCASE, GWLP_USERDATA, HMENU, SBS_VERT, SWP_NOACTIVATE,
    SWP_NOSIZE, SWP_NOZORDER, WINDOW_EX_STYLE, WINDOW_STYLE, WM_SETFONT, WM_SETTEXT, WS_CHILD,
    WS_GROUP, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

use super::a_propos::{CLASSE_ENTETE, CLASSE_LIEN};
use super::selecteur;
use super::capture::procedure_champ;
use super::controles::{
    hauteur_element_liste, sous_classer_bouton, sous_classer_curseur, sous_classer_liste,
};
use super::dessin::{police, polices, px, BIT_ACTIF, BIT_TOUCHE};
use super::disposition::{
    elements_visibles_liste, Disposition, Rect, BOUTON_FERMER, BOUTON_TESTER, BOUTON_VALIDER,
};
use super::ids::*;
use super::liste_effets::{self, EntreeEffet};
use super::logiciels_ui;
use super::mise_en_page::{hauteur_rangee, zone_saisie, Element, Genre};
use super::{large, CADRES, ENTREES_EFFETS, ENTREES_LANGUES, RACCOURCIS};
use crate::animations::{self, perso, EffetAnimation, Moteur};
use crate::apparence::ModeCouleur;
use crate::config::{self, Config};
use crate::dwm::EffetDwm;
use crate::installation;
use crate::logging;
use crate::themes_barre;
use crate::traduction::{self, t, tv};
use crate::langue;
use crate::window;

/// `TBM_GETPOS` (WM_USER) : absent de la crate, défini localement.
pub(super) const TBM_GETPOS: u32 = 1024;

// Styles des contrôles STATIC (valeurs Win32 documentées, absentes sous ces
// noms de la crate).
const SS_NOPREFIX: u32 = 0x0080;
const SS_CENTERIMAGE: u32 = 0x0200;
const SS_ENDELLIPSIS: u32 = 0x4000;

/// Effets DWM de la liste ; l'élément 0 de la liste est « (ne rien changer) ».
pub(super) const CHOIX_DWM: [EffetDwm; 5] = [
    EffetDwm::Aucun,
    EffetDwm::Mica,
    EffetDwm::MicaAlt,
    EffetDwm::Acrylique,
    EffetDwm::Verre,
];

thread_local! {
    /// Identifiant du dernier contrôle créé (`None` : aucun), pour
    /// `ids::debut_de_groupe`.
    static PRECEDENT: Cell<Option<i32>> = const { Cell::new(None) };
}

/// Crée un contrôle enfant (style `WS_CHILD | WS_VISIBLE | style`, plus
/// `WS_GROUP` s'il ouvre un groupe de navigation aux flèches) dans le
/// rectangle `r` et lui applique la police de la fenêtre. Instance = module
/// de l'exécutable (celle des classes maison). HWND nul en cas d'échec
/// (journalisé).
pub(super) unsafe fn creer(
    parent: HWND,
    classe: PCWSTR,
    texte: &str,
    style: u32,
    exstyle: u32,
    r: Rect,
    id: i32,
) -> HWND {
    let texte = large(texte);
    let groupe = if debut_de_groupe(PRECEDENT.with(|p| p.replace(Some(id))), id) { WS_GROUP.0 } else { 0 };
    let instance = GetModuleHandleW(None).ok().map(HINSTANCE::from);
    match CreateWindowExW(
        WINDOW_EX_STYLE(exstyle),
        classe,
        PCWSTR(texte.as_ptr()),
        WINDOW_STYLE((WS_CHILD | WS_VISIBLE).0 | style | groupe),
        r.gauche,
        r.haut,
        r.largeur(),
        r.hauteur(),
        Some(parent),
        Some(HMENU(id as isize as *mut core::ffi::c_void)),
        instance,
        None,
    ) {
        Ok(controle) => {
            let _ = SendMessageW(
                controle,
                WM_SETFONT,
                Some(WPARAM(police().0 as usize)),
                Some(LPARAM(1)),
            );
            controle
        }
        Err(e) => {
            logging::erreur(&format!("Paramètres : création du contrôle {id} impossible : {e}"));
            HWND::default()
        }
    }
}

/// Style commun des contrôles focusables (`WS_GROUP` est ajouté par
/// [`creer`] : chaque réglage forme son propre groupe, les flèches ne
/// passent pas d'un contrôle à l'autre, sauf entre les boutons du pied et
/// entre les deux liens).
const FOCUSABLE: u32 = WS_TABSTOP.0;

/// Libellé sur une ligne, centré verticalement.
unsafe fn libelle(parent: HWND, texte: &str, r: Rect, id: i32) {
    creer(parent, w!("STATIC"), texte, SS_NOPREFIX | SS_CENTERIMAGE | SS_ENDELLIPSIS, 0, r, id);
}

/// Bascule owner-draw (interrupteur ou case), état initial `actif`.
unsafe fn bascule(parent: HWND, texte: &str, actif: bool, r: Rect, id: i32) {
    let h = creer(parent, w!("BUTTON"), texte, BS_OWNERDRAW as u32 | FOCUSABLE, 0, r, id);
    if !h.0.is_null() {
        SetWindowLongPtrW(h, GWLP_USERDATA, if actif { BIT_ACTIF } else { 0 });
        sous_classer_bouton(h);
    }
}

/// Curseur horizontal (trackbar) `min..=max` à la position `pos`.
unsafe fn curseur(parent: HWND, min: u16, max: u16, pos: i32, r: Rect, id: i32) {
    let h = creer(parent, w!("msctls_trackbar32"), "", TBS_NOTICKS | FOCUSABLE, 0, r, id);
    if h.0.is_null() {
        return;
    }
    let plage = ((max as isize) << 16) | min as isize;
    let _ = SendMessageW(h, TBM_SETRANGE, Some(WPARAM(1)), Some(LPARAM(plage)));
    let _ = SendMessageW(h, TBM_SETPAGESIZE, Some(WPARAM(0)), Some(LPARAM(10)));
    let _ = SendMessageW(h, TBM_SETLINESIZE, Some(WPARAM(0)), Some(LPARAM(1)));
    let pos = pos.clamp(min as i32, max as i32);
    let _ = SendMessageW(h, TBM_SETPOS, Some(WPARAM(1)), Some(LPARAM(pos as isize)));
    sous_classer_curseur(h);
}

/// Hauteur du champ fermé d'une liste déroulante (zone de sélection) pour
/// une rangée de hauteur `rangee` (le contrôle ajoute ~3 px de bord de
/// chaque côté).
pub(super) fn hauteur_champ_liste() -> i32 {
    (hauteur_rangee(super::dessin::DPI.with(|d| d.get()), polices().ligne) - px(6)).max(polices().ligne)
}

/// Liste déroulante owner-draw contenant `elements`, sélection `index`,
/// dans la rangée `r`.
///
/// Hauteur de la liste dépliée : avec les contrôles communs v6 (manifeste),
/// la hauteur de création est IGNORÉE (elle ne compte qu'avec
/// `CBS_NOINTEGRALHEIGHT`) ; c'est `CB_SETMINVISIBLE` qui fixe le nombre
/// d'éléments visibles (30 par défaut). Il est fixé à 10 au plus, et moins
/// sur un écran très bas pour que la liste tienne d'un côté du champ
/// (`disposition::elements_visibles_liste`, zone de travail du moniteur).
/// La hauteur de création reste cohérente avec ce nombre (comctl32 v5).
unsafe fn liste(parent: HWND, elements: &[String], index: usize, r: Rect, id: i32) {
    let hauteur_zone = super::ZONE_TRAVAIL.with(|z| z.get()).hauteur();
    let max = elements_visibles_liste(hauteur_element_liste(), r.hauteur(), hauteur_zone);
    let visibles = (elements.len().max(1) as i32).min(max);
    let deplie = Rect::new(
        r.gauche,
        r.haut,
        r.droite,
        r.bas + visibles * hauteur_element_liste() + px(4),
    );
    let style = (CBS_DROPDOWNLIST | CBS_OWNERDRAWFIXED | CBS_HASSTRINGS) as u32 | WS_VSCROLL.0 | FOCUSABLE;
    let h = creer(parent, w!("COMBOBOX"), "", style, 0, deplie, id);
    if h.0.is_null() {
        return;
    }
    // Hauteurs explicites (WM_SETFONT ne doit pas les recalculer) : champ
    // fermé (-1) et éléments de la liste dépliée (0).
    let _ = SendMessageW(h, CB_SETITEMHEIGHT, Some(WPARAM(usize::MAX)), Some(LPARAM(hauteur_champ_liste() as isize)));
    let _ = SendMessageW(h, CB_SETITEMHEIGHT, Some(WPARAM(0)), Some(LPARAM(hauteur_element_liste() as isize)));
    if SendMessageW(h, CB_SETMINVISIBLE, Some(WPARAM(max as usize)), None).0 == 0 {
        logging::avertir(&format!("Paramètres : CB_SETMINVISIBLE refusé pour la liste {id}."));
    }
    for element in elements {
        let texte = large(element);
        let _ = SendMessageW(h, CB_ADDSTRING, Some(WPARAM(0)), Some(LPARAM(texte.as_ptr() as isize)));
    }
    let _ = SendMessageW(h, CB_SETCURSEL, Some(WPARAM(index)), Some(LPARAM(0)));
    // Champ fermé centré verticalement dans sa rangée.
    let mut reel = RECT::default();
    if GetWindowRect(h, &mut reel).is_ok() {
        let hauteur = reel.bottom - reel.top;
        let y = r.haut + (r.hauteur() - hauteur) / 2;
        let _ = SetWindowPos(h, None, r.gauche, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
    sous_classer_liste(h);
}

/// Mémorise le cadre (peint par la fenêtre) d'un champ de `CADRES_PEINTS`.
fn memoriser_cadre(id: i32, cadre: Rect) {
    if let Some(i) = CADRES_PEINTS.iter().position(|c| *c == id) {
        CADRES.with(|c| {
            let mut cadres = c.get();
            cadres[i] = cadre;
            c.set(cadres);
        });
    }
}

/// Champ du code hexadécimal de la couleur d'accentuation (v0.8.3) : EDIT
/// modifiable SANS bord (cadre peint par la fenêtre), majuscules, longueur
/// bornée, sous-classé (Entrée confirme le code).
unsafe fn champ_hex(parent: HWND, cadre: Rect, id: i32) {
    let dpi = super::dessin::DPI.with(|d| d.get());
    let zone = zone_saisie(cadre, polices().ligne, dpi);
    let style = (ES_AUTOHSCROLL | ES_UPPERCASE) as u32 | FOCUSABLE;
    let h = creer(parent, w!("EDIT"), &selecteur::texte_hex_initial(), style, 0, zone, id);
    memoriser_cadre(id, cadre);
    selecteur::preparer_champ_hex(h);
}

/// Champ de raccourci : EDIT en lecture seule SANS bord (le cadre `cadre`
/// est peint par la fenêtre), sous-classé pour la capture.
unsafe fn champ_raccourci(parent: HWND, texte: &str, cadre: Rect, id: i32) {
    let dpi = super::dessin::DPI.with(|d| d.get());
    let zone = zone_saisie(cadre, polices().ligne, dpi);
    let style = (ES_READONLY | ES_CENTER | ES_AUTOHSCROLL) as u32 | FOCUSABLE;
    let h = creer(parent, w!("EDIT"), texte, style, 0, zone, id);
    memoriser_cadre(id, cadre);
    if h.0.is_null() {
        return;
    }
    // Identifiant de sous-classe = identifiant du contrôle ; aucune donnée
    // de référence (l'état de capture est dans un thread_local indexé par
    // HWND). Retrait au WM_NCDESTROY du champ.
    if !SetWindowSubclass(h, Some(procedure_champ), id as usize, 0).as_bool() {
        logging::erreur(&format!(
            "Paramètres : sous-classement du champ {id} impossible (capture indisponible)."
        ));
    }
}

/// Tableau des logiciels : liste SANS bord, à l'intérieur du cadre `cadre`
/// peint par la fenêtre.
unsafe fn tableau_logiciels(parent: HWND, cadre: Rect, liste_noms: &[String], id: i32) {
    let zone = Rect::new(cadre.gauche + px(3), cadre.haut + px(3), cadre.droite - px(3), cadre.bas - px(3));
    let style = (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32 | WS_VSCROLL.0 | FOCUSABLE;
    let h = creer(parent, w!("LISTBOX"), "", style, 0, zone, id);
    memoriser_cadre(id, cadre);
    if h.0.is_null() {
        return;
    }
    let _ = SendMessageW(h, LB_SETITEMHEIGHT, Some(WPARAM(0)), Some(LPARAM((polices().ligne + px(4)) as isize)));
    logiciels_ui::remplir(parent, liste_noms);
}

/// Lit la position d'un curseur.
pub(super) unsafe fn position_curseur(parent: HWND, id: i32) -> Option<i32> {
    let h = GetDlgItem(Some(parent), id).ok()?;
    Some(SendMessageW(h, TBM_GETPOS, None, None).0 as i32)
}

/// Sélection d'une liste déroulante (`None` si aucune).
pub(super) unsafe fn selection_liste(parent: HWND, id: i32) -> Option<usize> {
    let h = GetDlgItem(Some(parent), id).ok()?;
    let index = SendMessageW(h, CB_GETCURSEL, None, None).0;
    usize::try_from(index).ok()
}

/// Remplace le texte d'une fenêtre (WM_SETTEXT).
pub(super) unsafe fn definir_texte_hwnd(h: HWND, texte: &str) {
    if h.0.is_null() {
        return;
    }
    let texte = large(texte);
    let _ = SendMessageW(h, WM_SETTEXT, Some(WPARAM(0)), Some(LPARAM(texte.as_ptr() as isize)));
}

/// Remplace le texte d'un contrôle par son identifiant.
pub(super) unsafe fn definir_texte(parent: HWND, id: i32, texte: &str) {
    if let Ok(h) = GetDlgItem(Some(parent), id) {
        definir_texte_hwnd(h, texte);
    }
}

/// Message au-dessus du pied (erreurs, refus de capture ; vide = effacé).
pub(super) unsafe fn message(parent: HWND, texte: &str) {
    definir_texte(parent, ID_MESSAGE, texte);
}

// ---------------------------------------------------------------------------
// Bascules (état dans GWLP_USERDATA : bit 0 = activé, bit 1 = touché,
// bit 2 = survolé)
// ---------------------------------------------------------------------------

/// Bits d'une bascule (`None` si le contrôle n'existe pas).
pub(super) unsafe fn bascule_bits(parent: HWND, id: i32) -> Option<isize> {
    GetDlgItem(Some(parent), id).ok().map(|h| GetWindowLongPtrW(h, GWLP_USERDATA))
}

/// État d'une bascule.
pub(super) unsafe fn interrupteur_actif(parent: HWND, id: i32) -> bool {
    bascule_bits(parent, id).unwrap_or(0) & BIT_ACTIF != 0
}

/// Vrai si l'utilisateur a basculé le contrôle depuis l'ouverture.
pub(super) unsafe fn interrupteur_touche(parent: HWND, id: i32) -> bool {
    bascule_bits(parent, id).unwrap_or(0) & BIT_TOUCHE != 0
}

/// Bascule un interrupteur ou la case (clic, espace, double-clic) et le
/// redessine (le bit de survol est conservé).
pub(super) unsafe fn basculer_interrupteur(h: HWND) {
    let bits = GetWindowLongPtrW(h, GWLP_USERDATA);
    SetWindowLongPtrW(h, GWLP_USERDATA, (bits ^ BIT_ACTIF) | BIT_TOUCHE);
    let _ = InvalidateRect(Some(h), None, false);
}

// ---------------------------------------------------------------------------
// Construction et remplissage
// ---------------------------------------------------------------------------

/// Libellé d'un effet dans la liste (« (approx.) » conservé ; effet connu
/// indisponible signalé, l'élément restant sélectionnable).
pub(super) fn libelle_effet(effet: EffetAnimation) -> String {
    if animations::effet_disponible(effet) {
        effet.libelle_menu()
    } else if effet.moteur() == Moteur::Shader {
        tv("effets.indisponible_journal", &[("nom", &effet.libelle_menu())])
    } else {
        tv("effets.indisponible_gpu", &[("nom", &effet.libelle_menu())])
    }
}

/// Entrées de la liste des effets (intégrés, puis effets perso installés)
/// et index de `selection` (nom de configuration) : voir
/// [`liste_effets::construire`].
fn entrees_effets(selection: &str) -> (Vec<EntreeEffet>, usize) {
    let integres: Vec<(String, String)> = EffetAnimation::TOUS
        .iter()
        .map(|e| (e.nom_config().to_string(), libelle_effet(*e)))
        .collect();
    let perso: Vec<(String, String)> = perso::lister()
        .into_iter()
        .map(|r| {
            let libelle = liste_effets::libelle_perso(&r.nom, animations::effet_perso_disponible(r.cle));
            (r.id.nom_config(), libelle)
        })
        .collect();
    liste_effets::construire(&integres, &perso, selection)
}

/// Mémorise les noms de configuration des entrées de la liste des effets
/// (même index que la liste déroulante).
fn memoriser_entrees_effets(entrees: Vec<EntreeEffet>) {
    ENTREES_EFFETS.with(|c| match c.try_borrow_mut() {
        Ok(mut c) => *c = entrees.into_iter().map(|e| e.nom_config).collect(),
        Err(_) => logging::avertir("Paramètres : liste des effets occupée, noms non mémorisés."),
    });
}

/// Nom de configuration de l'entrée `index` de la liste des effets.
pub(super) fn nom_effet_liste(index: usize) -> Option<String> {
    ENTREES_EFFETS.with(|c| c.try_borrow().ok().and_then(|c| c.get(index).cloned()))
}

/// Reconstruit la liste des effets (après un import ou une suppression)
/// avec `selection` (nom de configuration) sélectionnée, et met à jour le
/// texte d'état de la section.
pub(super) unsafe fn remplir_liste_effets(hwnd: HWND, selection: &str) {
    let Ok(h) = GetDlgItem(Some(hwnd), ID_CB_EFFET) else { return };
    let (entrees, index) = entrees_effets(selection);
    let libelles: Vec<Vec<u16>> = entrees.iter().map(|e| large(&e.libelle)).collect();
    memoriser_entrees_effets(entrees);
    let _ = SendMessageW(h, CB_RESETCONTENT, None, None);
    for texte in &libelles {
        let _ = SendMessageW(h, CB_ADDSTRING, Some(WPARAM(0)), Some(LPARAM(texte.as_ptr() as isize)));
    }
    let _ = SendMessageW(h, CB_SETCURSEL, Some(WPARAM(index)), Some(LPARAM(0)));
    let _ = InvalidateRect(Some(h), None, false);
    definir_texte(hwnd, ID_ETAT_EFFETS, &texte_etat_effets());
}

/// État initial d'une bascule d'après la configuration.
fn bascule_initiale(id: i32, cfg: &Config) -> bool {
    match id {
        // Interrupteur général : état courant (non persisté).
        ID_SW_ACTIF => window::est_actif(),
        ID_SW_DEMARRAGE => cfg.activer_au_demarrage,
        ID_SW_JELLY => cfg.jelly_actif,
        ID_SW_OUVERTURE => cfg.effet_ouverture,
        ID_SW_FERMETURE => cfg.effet_fermeture,
        ID_SW_BARRE => cfg.barre_active,
        ID_SW_MINIATURES => cfg.miniatures_actives,
        ID_CASE_LANCER => cfg.lancer_au_demarrage,
        _ => false,
    }
}

/// Plage et position initiale d'un curseur.
fn curseur_initial(id: i32, cfg: &Config) -> (u16, u16, i32) {
    match id {
        // Minimum 10 % (comme `Config::valider` / OPACITE_MIN) : 0 % rendrait
        // les fenêtres invisibles.
        ID_TB_OPACITE => (10, 100, cfg.opacite_defaut as i32),
        ID_TB_JELLY => (0, 100, cfg.jelly_puissance.min(100) as i32),
        ID_TB_MINIATURES => (
            config::MINIATURES_TAILLE_MIN as u16,
            config::MINIATURES_TAILLE_MAX as u16,
            cfg.miniatures_taille
                .clamp(config::MINIATURES_TAILLE_MIN, config::MINIATURES_TAILLE_MAX) as i32,
        ),
        _ => (0, 100, 0),
    }
}

/// Texte initial de la valeur affichée à droite d'un curseur.
fn valeur_initiale(id: i32, cfg: &Config) -> String {
    let curseur = match id {
        ID_VAL_OPACITE => ID_TB_OPACITE,
        ID_VAL_JELLY => ID_TB_JELLY,
        ID_VAL_MINIATURES => ID_TB_MINIATURES,
        _ => return String::new(),
    };
    let (min, max, pos) = curseur_initial(curseur, cfg);
    format!("{} %", pos.clamp(min as i32, max as i32))
}

/// Éléments et sélection initiale d'une liste déroulante.
fn liste_initiale(id: i32, cfg: &Config) -> (Vec<String>, usize) {
    match id {
        ID_CB_DWM => {
            let mut choix = vec![t("dwm.ne_rien_changer")];
            choix.extend(CHOIX_DWM.iter().map(|e| t(e.cle())));
            (choix, 0)
        }
        ID_CB_EFFET => {
            // Effets intégrés puis effets perso (v0.9.0) ; noms de
            // configuration mémorisés pour « Valider » / « Tester ».
            let (entrees, index) = entrees_effets(&cfg.effet_fenetre);
            let libelles = entrees.iter().map(|e| e.libelle.clone()).collect();
            memoriser_entrees_effets(entrees);
            (libelles, index)
        }
        ID_CB_THEME => {
            let themes = themes_barre::tries_par_nom();
            let index = themes
                .iter()
                .position(|(id, _)| *id == themes_barre::normaliser(&cfg.barre_theme))
                .unwrap_or(0);
            (themes.iter().map(|(_, n)| n.to_string()).collect(), index)
        }
        ID_CB_MODE => (
            ModeCouleur::TOUS.iter().map(|m| m.libelle()).collect(),
            cfg.mode_couleur.index(),
        ),
        ID_CB_LANGUE => {
            // « Automatique » puis les langues disponibles ; un code absent
            // de la liste (fichier retiré) affiche « Automatique » sans être
            // réécrit tant que la liste n'est pas changée.
            let mut codes = vec![traduction::AUTO.to_string()];
            let mut noms = vec![t("options.langue_auto")];
            for (code, nom) in langue::disponibles() {
                codes.push(code);
                noms.push(nom);
            }
            let trouve = codes.iter().position(|c| c.eq_ignore_ascii_case(cfg.langue.trim()));
            if trouve.is_none() {
                codes[0] = cfg.langue.clone();
            }
            ENTREES_LANGUES.with(|c| match c.try_borrow_mut() {
                Ok(mut c) => *c = codes,
                Err(_) => logging::avertir("Paramètres : liste des langues occupée, codes non mémorisés."),
            });
            (noms, trouve.unwrap_or(0))
        }
        _ => (Vec::new(), 0),
    }
}

/// Code de langue de l'entrée `index` de la liste des langues.
pub(super) fn code_langue_liste(index: usize) -> Option<String> {
    ENTREES_LANGUES.with(|c| c.try_borrow().ok().and_then(|c| c.get(index).cloned()))
}

/// Crée le contrôle d'un élément de page.
unsafe fn creer_element(hwnd: HWND, e: &Element, cfg: &Config, raccourcis: &[String; 3]) {
    match e.genre {
        Genre::Interrupteur | Genre::Case => {
            bascule(hwnd, &e.texte, bascule_initiale(e.id, cfg), e.rect, e.id);
        }
        Genre::Libelle => libelle(hwnd, &e.texte, e.rect, e.id),
        Genre::Valeur => libelle(hwnd, &valeur_initiale(e.id, cfg), e.rect, e.id),
        Genre::Curseur => {
            let (min, max, pos) = curseur_initial(e.id, cfg);
            curseur(hwnd, min, max, pos, e.rect, e.id);
        }
        Genre::Liste => {
            let (elements, index) = liste_initiale(e.id, cfg);
            liste(hwnd, &elements, index, e.rect, e.id);
        }
        Genre::Champ => {
            let texte = CHAMPS
                .iter()
                .position(|c| *c == e.id)
                .map(|i| raccourcis[i].as_str())
                .unwrap_or("");
            champ_raccourci(hwnd, texte, e.rect, e.id);
        }
        // Textes multilignes (SS_LEFT implicite : coupure aux mots), « & »
        // affiché tel quel (SS_NOPREFIX). Chemin de l'exécutable : lignes déjà
        // coupées à une largeur inférieure à celle du contrôle
        // (`mise_en_page::couper_chemin`), le contrôle ne les recoupe pas.
        Genre::Texte => {
            creer(hwnd, w!("STATIC"), &e.texte, SS_NOPREFIX, 0, e.rect, e.id);
        }
        Genre::APropos => {
            creer(hwnd, CLASSE_ENTETE, "", 0, 0, e.rect, e.id);
        }
        Genre::Lien => {
            creer(hwnd, CLASSE_LIEN, &e.texte, FOCUSABLE, 0, e.rect, e.id);
        }
        // Sélecteur de couleur (v0.8.3) : contrôles maison (l'aperçu n'est
        // pas focusable), champ hexadécimal, boutons secondaires.
        Genre::Roue | Genre::BarreValeur | Genre::Favoris => {
            creer(hwnd, selecteur::CLASSE, "", FOCUSABLE, 0, e.rect, e.id);
        }
        Genre::Apercu => {
            creer(hwnd, selecteur::CLASSE, "", 0, 0, e.rect, e.id);
        }
        Genre::ChampHex => champ_hex(hwnd, e.rect, e.id),
        Genre::ListeLogiciels => {
            tableau_logiciels(hwnd, e.rect, &cfg.logiciels_transparents, e.id);
        }
        Genre::Bouton => {
            let h = creer(hwnd, w!("BUTTON"), &e.texte, BS_OWNERDRAW as u32 | FOCUSABLE, 0, e.rect, e.id);
            sous_classer_bouton(h);
        }
    }
}

/// Crée tous les contrôles (dans `WM_CREATE`) et les pré-remplit avec
/// `config.toml`. `d` : disposition calculée avant la création de la
/// fenêtre ; `plan` : éléments de toutes les pages, dans l'ordre.
pub(super) unsafe fn construire(hwnd: HWND, d: &Disposition, plan: &[Element]) {
    let mut cfg = config::charger();
    // « Lancer au démarrage » : état RÉEL de Windows (lu une fois), sinon
    // la valeur du fichier si le registre est illisible.
    cfg.lancer_au_demarrage = lancer_initial(&cfg);
    PRECEDENT.with(|p| p.set(None));
    // Sélecteur de couleur : couleur et favoris du fichier (avant la
    // création du champ hexadécimal, qui affiche le code).
    selecteur::initialiser(cfg.couleur_accent.couleur(), cfg.couleurs_favorites.favoris);

    // Menu latéral (premier de l'ordre de tabulation).
    creer(hwnd, super::menu_lateral::CLASSE, "", FOCUSABLE, 0, d.menu, ID_MENU);

    let raccourcis = [
        cfg.raccourcis.bascule.clone(),
        cfg.raccourcis.diminuer.clone(),
        cfg.raccourcis.augmenter.clone(),
    ];
    for e in plan {
        creer_element(hwnd, e, &cfg, &raccourcis);
    }
    RACCOURCIS.with(|r| {
        if let Ok(mut r) = r.try_borrow_mut() {
            *r = raccourcis;
        }
    });

    // Message (au-dessus du filet du pied), puis boutons du pied.
    creer(hwnd, w!("STATIC"), "", SS_NOPREFIX, 0, d.message, ID_MESSAGE);
    for (rang, cle, id) in [
        (BOUTON_TESTER, "params.tester", ID_TESTER),
        (BOUTON_VALIDER, "params.valider", ID_VALIDER),
        (BOUTON_FERMER, "params.fermer", ID_FERMER),
    ] {
        let h = creer(hwnd, w!("BUTTON"), &t(cle), BS_OWNERDRAW as u32 | FOCUSABLE, 0, d.boutons[rang], id);
        sous_classer_bouton(h);
    }
    // Barre de défilement de la page (écran trop bas seulement), non
    // focusable : le défilement suit le focus clavier (voir `vue_page`).
    if let Some(r) = d.defilement {
        creer(hwnd, w!("SCROLLBAR"), "", SBS_VERT as u32, 0, r, ID_DEFILEMENT);
    }

    maj_etat_jelly(hwnd);
}

/// État initial de « Lancer au démarrage » : registre (entrée de démarrage
/// effective), repli sur `config.toml` ; un écart est journalisé.
fn lancer_initial(cfg: &Config) -> bool {
    match installation::etat_reel() {
        Some(reel) => {
            if reel != cfg.lancer_au_demarrage {
                logging::avertir(&format!(
                    "Paramètres : « Lancer au démarrage » vaut {} dans config.toml mais {} dans \
                     Windows : la case affiche l'état réel.",
                    cfg.lancer_au_demarrage, reel
                ));
            }
            reel
        }
        None => cfg.lancer_au_demarrage,
    }
}

/// Texte d'état de la section des effets (vide si tout va bien).
pub(super) fn texte_etat_effets() -> String {
    let mut lignes = Vec::new();
    if let Some(raison) = animations::indisponibilite() {
        lignes.push(tv("effets.etat_animations", &[("raison", &raison.to_string())]));
    }
    let perso = perso::lister();
    let perso_indisponibles = perso
        .iter()
        .filter(|r| !animations::effet_perso_disponible(r.cle))
        .count();
    if perso_indisponibles > 0
        || EffetAnimation::TOUS
            .iter()
            .any(|e| e.moteur() == Moteur::Shader && !animations::effet_disponible(*e))
    {
        lignes.push(t("effets.etat_compilation"));
    }
    let ignores = perso::ignores();
    if ignores > 0 {
        lignes.push(tv("effets.etat_ignores", &[("nombre", &ignores.to_string())]));
    }
    lignes.join("\r\n")
}

/// Met à jour le texte d'état de la section Jelly (interrupteur et curseur
/// courants + état du module).
pub(super) unsafe fn maj_etat_jelly(hwnd: HWND) {
    let actif = interrupteur_actif(hwnd, ID_SW_JELLY);
    let puissance = position_curseur(hwnd, ID_TB_JELLY).unwrap_or(50);
    let texte = if let Some(raison) = animations::indisponibilite() {
        tv("jelly.indisponible", &[("raison", &raison.to_string())])
    } else if actif && animations::jelly_desactive() {
        if interrupteur_touche(hwnd, ID_SW_JELLY) {
            t("jelly.rearme_validation")
        } else {
            t("jelly.desactive")
        }
    } else if actif && puissance == 0 {
        t("jelly.puissance_zero")
    } else {
        String::new()
    };
    definir_texte(hwnd, ID_ETAT_JELLY, &texte);
}
