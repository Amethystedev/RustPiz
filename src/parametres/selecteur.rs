//! Sélecteur de la couleur d'accentuation (v0.8.3, partie Win32) : classe
//! maison `RustPizCouleur` (roue teinte / saturation, barre de luminosité,
//! aperçu, grille des favoris : un contrôle par rôle, distingué par son
//! identifiant), champ du code hexadécimal (EDIT sous-classé) et boutons
//! (Ajouter aux favoris, Retirer des favoris, Réinitialiser). La logique
//! (état, géométrie, clavier, rendu des dégradés) est dans le module pur
//! [`super::roue`] ; les codes et favoris dans [`crate::accent`].
//!
//! Choix d'interface : sélecteur INLINE dans la section « Options » (pas de
//! fenêtre surgissante) : tous ses contrôles sont des enfants directs de la
//! fenêtre, comme les autres réglages, donc la navigation (Tab / Maj+Tab),
//! la page défilante des petits écrans, la mise à l'échelle DPI et le thème
//! fonctionnent sans mécanisme supplémentaire.
//!
//! Aucun aperçu de la fenêtre pendant le choix (comme le mode de couleur) :
//! la roue, la barre, l'aperçu et le champ montrent la couleur choisie ;
//! l'accent de la fenêtre change avec « Tester » ou « Valider ». Les favoris
//! sont enregistrés par « Valider » (« Fermer » les abandonne, comme tout
//! le reste de la fenêtre).
//!
//! Souris : clic ou glisser dans la roue / la barre (capture de la souris) ;
//! clic sur un favori = le choisir. Clavier (`WM_GETDLGCODE` : flèches et
//! caractères réclamés, Entrée réclamée, Tab / Échap laissés au dialogue) :
//! roue = flèches Gauche/Droite (teinte), Haut/Bas (saturation) ; barre =
//! flèches (luminosité) ; favoris = flèches (case), Entrée / Espace (choisir),
//! Suppr / Retour arrière (retirer). Champ hexadécimal : synchronisé à la
//! frappe dès que le code est valide (`#RGB` ou `#RRGGBB`, `#` facultatif) ;
//! Entrée ou sortie du champ : code normalisé, ou message d'erreur et retour
//! au dernier code valide.
//!
//! État : `Cell` de valeurs `Copy` (aucun emprunt pendant un appel Win32) ;
//! seul le cache du rendu de la roue est un `RefCell`, vidé avant usage.

use std::cell::{Cell, RefCell};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, HDC, PAINTSTRUCT};
use windows::Win32::UI::Controls::{EM_SETLIMITTEXT, EM_SETSEL};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetFocus, ReleaseCapture, SetCapture, SetFocus, VK_BACK, VK_DELETE, VK_DOWN,
    VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, GetClientRect, GetDlgCtrlID, GetDlgItem, GetParent, LoadCursorW,
    RegisterClassW, SendMessageW, DLGC_WANTARROWS, DLGC_WANTCHARS, DLGC_WANTMESSAGE, IDC_ARROW,
    UISF_HIDEFOCUS, UIS_CLEAR, WM_CAPTURECHANGED, WM_CHANGEUISTATE, WM_CHAR, WM_ERASEBKGND,
    WM_GETDLGCODE, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT, WM_SETFOCUS, WM_UPDATEUISTATE, WNDCLASSW,
};

use super::controles::{est_entree, molette_vers_page, point_souris};
use super::dessin::{
    anneau, arrondi, ecrire, focus_visible, icone, palette, peindre_toile, px, remplir,
    texte_fenetre, theme_courant, trait_fin, Dib, DPI, UNE_LIGNE,
};
use super::disposition::Rect;
use super::icones::Icone;
use super::ids::{
    COULEURS, ID_APERCU_ACCENT, ID_BT_ACCENT_DEFAUT, ID_BT_FAVORI_AJOUTER, ID_BT_FAVORI_RETIRER,
    ID_ED_HEX, ID_FAVORIS, ID_ROUE_ACCENT, ID_VALEUR_ACCENT,
};
use super::pages::{definir_texte_hwnd, message};
use super::roue::{
    cases_favoris, deplacer_curseur_favori, disque_roue, favori_au_point, rendre_barre,
    rendre_roue, touche_roue, touche_valeur, valeur_au_point, y_de_valeur, zone_barre,
    EtatSelecteur, Touche,
};
use super::vectoriel::{pt, CouleurA, Forme, Toile};
use crate::accent::{formater_hex, parser_hex, Ajout, Favoris, Tsv, MAX_FAVORIS};
use crate::apparence::{accent_defaut, noir_ou_blanc, Couleur, Theme, BLANC, NOIR};

/// Classe des contrôles maison du sélecteur.
pub(super) const CLASSE: PCWSTR = w!("RustPizCouleur");

/// Identifiant de la sous-classe du champ hexadécimal (distinct de ceux de
/// `controles` et des champs de raccourci).
const SOUS_CLASSE_HEX: usize = 0x5250_0004;

/// Longueur maximale saisie dans le champ hexadécimal (espaces tolérés).
const LONGUEUR_HEX_MAX: usize = 16;

/// Messages de la ligne d'état.
const MESSAGE_HEX_INVALIDE: &str =
    "Code couleur invalide : saisissez #RRGGBB ou #RGB (chiffres 0 à 9, lettres A à F).";
const MESSAGE_DEJA_FAVORI: &str = "Cette couleur est déjà dans les favoris.";
const MESSAGE_PAS_FAVORI: &str =
    "La couleur choisie n'est pas dans les favoris : cliquez d'abord sur le favori à retirer.";

thread_local! {
    /// Choix en cours (`None` : sélecteur non construit).
    static ETAT: Cell<Option<EtatSelecteur>> = const { Cell::new(None) };
    /// Favoris en cours de modification.
    static FAVORIS: Cell<Favoris> = Cell::new(Favoris::default());
    /// Case de la grille au curseur clavier.
    static CURSEUR_FAVORI: Cell<usize> = const { Cell::new(0) };
    /// Vrai pendant l'écriture du champ par le sélecteur (son `EN_CHANGE`
    /// est ignoré).
    static SYNCHRO_HEX: Cell<bool> = const { Cell::new(false) };
    /// La ligne de message affiche une erreur du sélecteur (effacée au
    /// premier code valide).
    static MESSAGE_AFFICHE: Cell<bool> = const { Cell::new(false) };
    /// Rendu de la roue : (largeur, hauteur, luminosité x 10 000, image).
    static CACHE_ROUE: RefCell<Option<(i32, i32, i64, Toile)>> = const { RefCell::new(None) };
}

/// Enregistre la classe (échec ignoré si déjà enregistrée).
pub(super) unsafe fn enregistrer(instance: HINSTANCE) {
    let classe = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: instance,
        lpszClassName: CLASSE,
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        ..Default::default()
    };
    let _ = RegisterClassW(&classe);
}

/// Thème installé (clair si aucun).
fn theme() -> Theme {
    theme_courant().unwrap_or(Theme::Clair)
}

/// État d'ouverture (avant la création des contrôles) : couleur et favoris
/// de config.toml.
pub(super) fn initialiser(choisie: Option<Couleur>, favoris: Favoris) {
    ETAT.with(|e| e.set(Some(EtatSelecteur::initial(choisie, accent_defaut(theme())))));
    FAVORIS.with(|f| f.set(favoris));
    CURSEUR_FAVORI.with(|c| c.set(0));
    SYNCHRO_HEX.with(|s| s.set(false));
    MESSAGE_AFFICHE.with(|m| m.set(false));
}

/// Oublie tout (fermeture de la fenêtre).
pub(super) fn reinitialiser() {
    ETAT.with(|e| e.set(None));
    FAVORIS.with(|f| f.set(Favoris::default()));
    CURSEUR_FAVORI.with(|c| c.set(0));
    SYNCHRO_HEX.with(|s| s.set(false));
    MESSAGE_AFFICHE.with(|m| m.set(false));
    CACHE_ROUE.with(|c| {
        if let Ok(mut c) = c.try_borrow_mut() {
            *c = None;
        }
    });
}

/// Couleur choisie (`None` : couleur du thème) et favoris, pour « Tester »
/// et « Valider » ; `None` si le sélecteur n'a pas été construit.
pub(super) fn saisie() -> Option<(Option<Couleur>, Favoris)> {
    ETAT.with(|e| e.get()).map(|e| (e.choix(), FAVORIS.with(|f| f.get())))
}

/// Texte initial du champ hexadécimal.
pub(super) fn texte_hex_initial() -> String {
    ETAT.with(|e| e.get()).map(|e| formater_hex(e.couleur)).unwrap_or_default()
}

fn etat() -> EtatSelecteur {
    ETAT.with(|e| e.get()).unwrap_or_else(|| EtatSelecteur::initial(None, accent_defaut(theme())))
}

/// Contrôle `id` de la fenêtre (HWND nul s'il n'existe pas).
unsafe fn controle(parent: HWND, id: i32) -> HWND {
    GetDlgItem(Some(parent), id).unwrap_or_default()
}

/// Redessine les contrôles maison.
unsafe fn invalider_controles(parent: HWND) {
    for id in COULEURS {
        let h = controle(parent, id);
        if !h.0.is_null() {
            let _ = InvalidateRect(Some(h), None, false);
        }
    }
}

/// Écrit le code de la couleur choisie dans le champ (son `EN_CHANGE` est
/// ignoré).
unsafe fn ecrire_hex(parent: HWND, c: Couleur) {
    let h = controle(parent, ID_ED_HEX);
    if h.0.is_null() || texte_fenetre(h) == formater_hex(c) {
        return;
    }
    SYNCHRO_HEX.with(|s| s.set(true));
    definir_texte_hwnd(h, &formater_hex(c));
    SYNCHRO_HEX.with(|s| s.set(false));
}

/// Efface le message du sélecteur s'il en affichait un.
unsafe fn effacer_message(parent: HWND) {
    if MESSAGE_AFFICHE.with(|m| m.replace(false)) {
        message(parent, "");
    }
}

/// Affiche un message du sélecteur dans la ligne d'état.
unsafe fn afficher_message(parent: HWND, texte: &str) {
    MESSAGE_AFFICHE.with(|m| m.set(true));
    message(parent, texte);
}

/// Nouveau choix : état, champ hexadécimal (sauf si la saisie vient de lui)
/// et contrôles maison repeints.
unsafe fn changer(parent: HWND, nouvel: EtatSelecteur, depuis_hex: bool) {
    ETAT.with(|e| e.set(Some(nouvel)));
    if !depuis_hex {
        ecrire_hex(parent, nouvel.couleur);
    }
    invalider_controles(parent);
}

/// Le thème de la fenêtre a changé (Tester, thème de Windows) : un choix
/// « couleur du thème » prend le nouvel accent par défaut.
pub(super) unsafe fn theme_change(parent: HWND, theme: Theme) {
    let Some(e) = ETAT.with(|e| e.get()) else { return };
    let apres = e.apres_changement_de_theme(accent_defaut(theme));
    if apres != e {
        changer(parent, apres, false);
    }
}

// ---------------------------------------------------------------------------
// Champ hexadécimal
// ---------------------------------------------------------------------------

/// `EN_CHANGE` du champ : un code valide met à jour la roue aussitôt.
pub(super) unsafe fn hex_modifie(parent: HWND) {
    if SYNCHRO_HEX.with(|s| s.get()) {
        return;
    }
    let h = controle(parent, ID_ED_HEX);
    if h.0.is_null() {
        return;
    }
    if let Some(c) = parser_hex(&texte_fenetre(h)) {
        effacer_message(parent);
        let e = etat();
        if c != e.couleur {
            changer(parent, e.avec_couleur(c), true);
        }
    }
}

/// Entrée dans le champ ou sortie du champ : code normalisé (`#RRGGBB`), ou
/// message d'erreur et retour au dernier code valide.
unsafe fn confirmer_hex(parent: HWND) {
    let h = controle(parent, ID_ED_HEX);
    if h.0.is_null() {
        return;
    }
    let texte = texte_fenetre(h);
    let e = etat();
    match parser_hex(&texte) {
        Some(c) => {
            effacer_message(parent);
            if c != e.couleur {
                changer(parent, e.avec_couleur(c), true);
            }
        }
        None if texte.trim().is_empty() => {}
        None => afficher_message(parent, MESSAGE_HEX_INVALIDE),
    }
    ecrire_hex(parent, etat().couleur);
}

/// `EN_KILLFOCUS` du champ (ignoré pendant la fermeture de la fenêtre).
pub(super) unsafe fn hex_quitte(parent: HWND) {
    if super::est_ouverte() {
        confirmer_hex(parent);
    }
}

/// Crée le sous-classement du champ hexadécimal et limite sa longueur.
pub(super) unsafe fn preparer_champ_hex(h: HWND) {
    if h.0.is_null() {
        return;
    }
    let _ = SendMessageW(h, EM_SETLIMITTEXT, Some(WPARAM(LONGUEUR_HEX_MAX)), None);
    if !SetWindowSubclass(h, Some(procedure_hex), SOUS_CLASSE_HEX, 0).as_bool() {
        crate::logging::avertir(
            "Paramètres : sous-classement du champ hexadécimal impossible (Entrée y validera la fenêtre).",
        );
    }
}

unsafe extern "system" fn procedure_hex(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _donnees: usize,
) -> LRESULT {
    match msg {
        WM_GETDLGCODE => {
            // Entrée confirme le code (et ne valide pas la fenêtre).
            let code = DefSubclassProc(hwnd, msg, wparam, lparam);
            if est_entree(lparam) {
                return LRESULT(code.0 | DLGC_WANTMESSAGE as isize);
            }
            return code;
        }
        WM_KEYDOWN if wparam.0 == VK_RETURN.0 as usize => {
            if let Ok(parent) = GetParent(hwnd) {
                confirmer_hex(parent);
            }
            let _ = SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            return LRESULT(0);
        }
        // Caractère '\r' d'Entrée : avalé (pas de bip du champ).
        WM_CHAR if wparam.0 == 13 => return LRESULT(0),
        WM_SETFOCUS | WM_KILLFOCUS => {
            let r = DefSubclassProc(hwnd, msg, wparam, lparam);
            // Cadre peint par la fenêtre : trait d'accent au focus.
            super::invalider_cadre(hwnd);
            return r;
        }
        WM_MOUSEWHEEL => {
            if molette_vers_page(hwnd, wparam) {
                return LRESULT(0);
            }
        }
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, Some(procedure_hex), id);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

// ---------------------------------------------------------------------------
// Boutons et favoris
// ---------------------------------------------------------------------------

/// Choisit le favori `i`.
unsafe fn choisir_favori(parent: HWND, i: usize) {
    if let Some(c) = FAVORIS.with(|f| f.get()).get(i) {
        CURSEUR_FAVORI.with(|k| k.set(i));
        effacer_message(parent);
        changer(parent, etat().avec_couleur(c), false);
    }
}

/// Retire le favori `i`.
unsafe fn retirer_favori(parent: HWND, i: usize) {
    let mut f = FAVORIS.with(|f| f.get());
    if f.retirer(i).is_some() {
        FAVORIS.with(|x| x.set(f));
        let curseur = if f.is_empty() { 0 } else { i.min(f.len() - 1) };
        CURSEUR_FAVORI.with(|k| k.set(curseur));
        effacer_message(parent);
        invalider_controles(parent);
    }
}

/// Clic (ou Entrée / Espace) sur un bouton du sélecteur.
pub(super) unsafe fn commande(parent: HWND, id: i32) {
    let e = etat();
    match id {
        ID_BT_FAVORI_AJOUTER => {
            let mut f = FAVORIS.with(|f| f.get());
            match f.ajouter(e.couleur) {
                Ajout::Ajoutee => {
                    FAVORIS.with(|x| x.set(f));
                    CURSEUR_FAVORI.with(|k| k.set(f.len() - 1));
                    effacer_message(parent);
                    invalider_controles(parent);
                }
                Ajout::DejaPresente => afficher_message(parent, MESSAGE_DEJA_FAVORI),
                Ajout::Plein => afficher_message(
                    parent,
                    &format!("{MAX_FAVORIS} favoris au plus : retirez-en un avant d'en ajouter."),
                ),
            }
        }
        ID_BT_FAVORI_RETIRER => match FAVORIS.with(|f| f.get()).position(e.couleur) {
            Some(i) => retirer_favori(parent, i),
            None => afficher_message(parent, MESSAGE_PAS_FAVORI),
        },
        ID_BT_ACCENT_DEFAUT => {
            effacer_message(parent);
            changer(parent, EtatSelecteur::reinitialise(accent_defaut(theme())), false);
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Contrôles maison
// ---------------------------------------------------------------------------

/// Affiche les indicateurs de focus clavier dans toute la fenêtre.
unsafe fn montrer_focus_clavier(parent: HWND) {
    let _ = SendMessageW(
        parent,
        WM_CHANGEUISTATE,
        Some(WPARAM(((UISF_HIDEFOCUS as usize) << 16) | UIS_CLEAR as usize)),
        None,
    );
}

/// Taille cliente d'un contrôle.
unsafe fn taille(hwnd: HWND) -> (i32, i32) {
    let mut rc = RECT::default();
    if GetClientRect(hwnd, &mut rc).is_err() {
        return (0, 0);
    }
    (rc.right - rc.left, rc.bottom - rc.top)
}

fn dpi() -> u32 {
    DPI.with(|d| d.get())
}

/// Clic ou glisser au point `(x, y)` de la roue ou de la barre.
unsafe fn appliquer_point(hwnd: HWND, id: i32, x: i32, y: i32) {
    let Ok(parent) = GetParent(hwnd) else { return };
    let (l, h) = taille(hwnd);
    let e = etat();
    let tsv = match id {
        ID_ROUE_ACCENT => disque_roue(l, h, dpi()).tsv_au_point(x as f32 + 0.5, y as f32 + 0.5, e.tsv),
        ID_VALEUR_ACCENT => Tsv { valeur: valeur_au_point(zone_barre(l, h, dpi()), y), ..e.tsv },
        _ => return,
    };
    effacer_message(parent);
    changer(parent, e.avec_tsv(tsv), false);
}

/// Touche de navigation d'un code virtuel.
fn touche(vk: u16) -> Option<Touche> {
    Some(match vk {
        v if v == VK_LEFT.0 => Touche::Gauche,
        v if v == VK_RIGHT.0 => Touche::Droite,
        v if v == VK_UP.0 => Touche::Haut,
        v if v == VK_DOWN.0 => Touche::Bas,
        v if v == VK_PRIOR.0 => Touche::PagePrecedente,
        v if v == VK_NEXT.0 => Touche::PageSuivante,
        v if v == VK_HOME.0 => Touche::Debut,
        v if v == VK_END.0 => Touche::Fin,
        _ => return None,
    })
}

/// Appui d'une touche sur un contrôle focusable du sélecteur ; vrai si traité.
unsafe fn clavier(hwnd: HWND, id: i32, vk: u16) -> bool {
    let Ok(parent) = GetParent(hwnd) else { return false };
    let e = etat();
    match (id, touche(vk)) {
        (ID_ROUE_ACCENT, Some(k)) => changer(parent, e.avec_tsv(touche_roue(e.tsv, k)), false),
        (ID_VALEUR_ACCENT, Some(k)) => changer(parent, e.avec_tsv(touche_valeur(e.tsv, k)), false),
        (ID_FAVORIS, Some(k)) => {
            let n = FAVORIS.with(|f| f.get()).len();
            let i = CURSEUR_FAVORI.with(|c| c.get());
            CURSEUR_FAVORI.with(|c| c.set(deplacer_curseur_favori(i, n, k)));
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        (ID_FAVORIS, None) if vk == VK_RETURN.0 || vk == VK_SPACE.0 => {
            choisir_favori(parent, CURSEUR_FAVORI.with(|c| c.get()));
        }
        (ID_FAVORIS, None) if vk == VK_DELETE.0 || vk == VK_BACK.0 => {
            retirer_favori(parent, CURSEUR_FAVORI.with(|c| c.get()));
        }
        _ => return false,
    }
    effacer_message(parent);
    montrer_focus_clavier(parent);
    true
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let id = GetDlgCtrlID(hwnd);
    let focusable = id != ID_APERCU_ACCENT;
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.0.is_null() {
                peindre(hwnd, id, hdc);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_GETDLGCODE if focusable => {
            // Flèches et caractères (Espace) au contrôle ; Entrée réclamée
            // (sinon IsDialogMessageW la transformerait en « Valider »).
            let mut code = DLGC_WANTARROWS | DLGC_WANTCHARS;
            if est_entree(lparam) {
                code |= DLGC_WANTMESSAGE;
            }
            LRESULT(code as isize)
        }
        WM_LBUTTONDOWN if focusable => {
            let _ = SetFocus(Some(hwnd));
            let p = point_souris(lparam);
            if id == ID_FAVORIS {
                let n = FAVORIS.with(|f| f.get()).len();
                if let Some(i) = favori_au_point(dpi(), n, p.x, p.y) {
                    if let Ok(parent) = GetParent(hwnd) {
                        choisir_favori(parent, i);
                    }
                }
            } else {
                let _ = SetCapture(hwnd);
                appliquer_point(hwnd, id, p.x, p.y);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if GetCapture() == hwnd {
                let p = point_souris(lparam);
                appliquer_point(hwnd, id, p.x, p.y);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if GetCapture() == hwnd {
                let _ = ReleaseCapture();
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => LRESULT(0),
        WM_KEYDOWN if focusable => {
            if clavier(hwnd, id, wparam.0 as u16) {
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        // Caractères (Espace, '\r') : avalés, sans bip.
        WM_CHAR if focusable => LRESULT(0),
        // Page défilante : la molette la fait défiler ; jamais la couleur.
        WM_MOUSEWHEEL => {
            let _ = molette_vers_page(hwnd, wparam);
            LRESULT(0)
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_UPDATEUISTATE => {
            let r = DefWindowProcW(hwnd, msg, wparam, lparam);
            let _ = InvalidateRect(Some(hwnd), None, false);
            r
        }
        WM_NCDESTROY => {
            if GetCapture() == hwnd {
                let _ = ReleaseCapture();
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Repère circulaire (anneau blanc bordé de noir, centre de la couleur
/// choisie) centré en `(x, y)` de `hdc` ; rayon extérieur 6 px logiques
/// (dans la marge `roue::MARGE_FOCUS` quand il est au bord du disque).
unsafe fn repere(hdc: HDC, x: f32, y: f32, couleur: Couleur) {
    let r = px(5) as f32;
    let demi = (r + px(3) as f32).ceil() as i32 + 1;
    let mut t = Toile::new((2 * demi) as u32, (2 * demi) as u32);
    let centre = pt(demi as f32 + (x - x.floor()), demi as f32 + (y - y.floor()));
    t.remplir(&[Forme::Disque { centre, rayon: r + px(1) as f32 }], CouleurA::avec_alpha(NOIR, 170));
    t.remplir(&[Forme::Disque { centre, rayon: r }], CouleurA::opaque(BLANC));
    t.remplir(&[Forme::Disque { centre, rayon: r - px(2) as f32 }], CouleurA::opaque(couleur));
    peindre_toile(hdc, &t, x.floor() as i32 - demi, y.floor() as i32 - demi);
}

unsafe fn peindre(hwnd: HWND, id: i32, hdc: HDC) {
    let (l, h) = taille(hwnd);
    let Some(tampon) = Dib::new(l, h) else { return };
    let p = palette();
    remplir(tampon.hdc, Rect::new(0, 0, l, h), p.fond_contenu);
    let focus = GetFocus() == hwnd && focus_visible(hwnd);
    let e = etat();
    match id {
        ID_ROUE_ACCENT => peindre_roue(tampon.hdc, l, h, e, focus),
        ID_VALEUR_ACCENT => peindre_barre(tampon.hdc, l, h, e, focus),
        ID_APERCU_ACCENT => peindre_apercu(tampon.hdc, l, h, e),
        ID_FAVORIS => peindre_favoris(tampon.hdc, e, focus),
        _ => {}
    }
    tampon.copier(hdc, 0, 0);
}

unsafe fn peindre_roue(hdc: HDC, l: i32, h: i32, e: EtatSelecteur, focus: bool) {
    let p = palette();
    let d = disque_roue(l, h, dpi());
    let cle = (e.tsv.valeur * 10_000.0).round() as i64;
    // Image en cache (même taille, même luminosité) : le glisser dans la
    // roue ne recalcule pas le dégradé.
    let cache = CACHE_ROUE.with(|c| c.try_borrow_mut().ok().and_then(|mut c| c.take()));
    let toile = match cache {
        Some((cl, ch, cv, t)) if (cl, ch, cv) == (l, h, cle) => t,
        _ => rendre_roue(l.max(0) as u32, h.max(0) as u32, &d, e.tsv.valeur),
    };
    peindre_toile(hdc, &toile, 0, 0);
    CACHE_ROUE.with(|c| {
        if let Ok(mut c) = c.try_borrow_mut() {
            *c = Some((l, h, cle, toile));
        }
    });
    // Liseré discret (roue claire sur fond clair).
    let mut t = Toile::new(l.max(0) as u32, h.max(0) as u32);
    let centre = pt(d.cx, d.cy);
    t.remplir(
        &[Forme::Anneau { centre, rayon: d.rayon - 0.5, epaisseur: trait_fin() as f32 }],
        CouleurA::avec_alpha(p.bord, 140),
    );
    if focus {
        let ep = px(2).max(2) as f32;
        t.remplir(
            &[Forme::Anneau { centre, rayon: d.rayon + px(2) as f32 - ep / 2.0 + 0.5, epaisseur: ep }],
            CouleurA::opaque(p.focus),
        );
    }
    peindre_toile(hdc, &t, 0, 0);
    let (x, y) = d.point_de(e.tsv);
    repere(hdc, x, y, e.couleur);
}

unsafe fn peindre_barre(hdc: HDC, l: i32, h: i32, e: EtatSelecteur, focus: bool) {
    let p = palette();
    let z = zone_barre(l, h, dpi());
    let rayon = px(4);
    let toile = rendre_barre(l.max(0) as u32, h.max(0) as u32, z, e.tsv, rayon as f32);
    peindre_toile(hdc, &toile, 0, 0);
    anneau(hdc, z, rayon, trait_fin(), CouleurA::avec_alpha(p.bord, 140));
    if focus {
        anneau(hdc, z.gonfle(px(3), px(3)), rayon + px(3), px(2).max(2), CouleurA::opaque(p.focus));
    }
    // Repère : barrette blanche bordée de noir à la luminosité courante.
    let y = y_de_valeur(z, e.tsv.valeur);
    let demi = px(3);
    let r = Rect::new(z.gauche - px(2), y - demi, z.droite + px(2), y + demi + 1);
    arrondi(hdc, r.gonfle(1, 1), demi + 1, CouleurA::avec_alpha(NOIR, 170));
    arrondi(hdc, r, demi, CouleurA::opaque(BLANC));
    arrondi(hdc, r.gonfle(-px(2), -px(2)), 1, CouleurA::opaque(e.couleur));
}

unsafe fn peindre_apercu(hdc: HDC, l: i32, h: i32, e: EtatSelecteur) {
    let p = palette();
    let cote = px(24).min(h).max(1);
    let haut = (h - cote) / 2;
    let pastille = Rect::new(0, haut, cote, haut + cote);
    arrondi(hdc, pastille, px(4), CouleurA::opaque(e.couleur));
    anneau(hdc, pastille, px(4), trait_fin(), CouleurA::opaque(p.bord));
    let texte = if e.par_defaut { "Couleur du thème" } else { "Couleur personnalisée" };
    let zone = Rect::new(cote + px(10), 0, l, h);
    ecrire(hdc, texte, zone, p.texte_secondaire, super::dessin::polices().normale.h, UNE_LIGNE);
}

unsafe fn peindre_favoris(hdc: HDC, e: EtatSelecteur, focus: bool) {
    let p = palette();
    let f = FAVORIS.with(|f| f.get());
    let curseur = CURSEUR_FAVORI.with(|c| c.get()).min(f.len().saturating_sub(1));
    let rayon = px(4);
    for (i, case) in cases_favoris(dpi()).iter().enumerate() {
        match f.get(i) {
            Some(c) => {
                arrondi(hdc, *case, rayon, CouleurA::opaque(c));
                anneau(hdc, *case, rayon, trait_fin(), CouleurA::avec_alpha(p.bord, 200));
                // Favori égal à la couleur choisie : coche.
                if c == e.couleur {
                    let marge = px(4);
                    icone(hdc, Icone::Coche, case.gonfle(-marge, -marge), noir_ou_blanc(c));
                }
            }
            None => {
                anneau(hdc, *case, rayon, trait_fin(), CouleurA::avec_alpha(p.bord, 110));
            }
        }
        if focus && i == curseur {
            let anneau_r = case.gonfle(px(4), px(4));
            anneau(hdc, anneau_r, rayon + px(4), px(2).max(2), CouleurA::opaque(p.focus));
        }
    }
    debug_assert!(f.len() <= MAX_FAVORIS);
}
