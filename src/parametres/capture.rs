//! Capture d'un raccourci clavier dans les champs de la fenêtre de
//! paramètres (EDIT en lecture seule sous-classés).

use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, SetFocus, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetDlgCtrlID, GetNextDlgTabItem, GetParent, HideCaret, DLGC_HASSETSEL, DLGC_WANTALLKEYS,
    DLGC_WANTARROWS, DLGC_WANTCHARS, DLGC_WANTTAB, WM_CHAR, WM_CONTEXTMENU, WM_DEADCHAR,
    WM_GETDLGCODE, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_MOUSEWHEEL,
    WM_NCDESTROY, WM_SETFOCUS, WM_SYSCHAR, WM_SYSDEADCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use super::controles::molette_vers_page;
use super::ids::CHAMPS;
use super::pages::{definir_texte_hwnd, message};
use super::RACCOURCIS;
use crate::hotkey;
use crate::touches::{self, Appui, Modificateurs};
use crate::tray;

thread_local! {
    /// Capture en cours : (HWND du champ, texte à restaurer en cas d'abandon).
    pub(super) static CAPTURE: RefCell<Option<(isize, String)>> = const { RefCell::new(None) };
}

/// Texte d'un champ en attente de combinaison.
pub(super) const TEXTE_CAPTURE: &str = "Appuyez sur les touches…";

/// Index du champ dans `RACCOURCIS`.
pub(super) fn index_champ(id: i32) -> Option<usize> {
    CHAMPS.iter().position(|c| *c == id)
}

/// Vrai si `champ` est en capture.
pub(super) fn en_capture(champ: HWND) -> bool {
    CAPTURE.with(|c| match c.try_borrow() {
        Ok(c) => c.as_ref().is_some_and(|(h, _)| *h == champ.0 as isize),
        Err(_) => false,
    })
}

/// Vrai si une capture est en cours dans un des champs.
pub(super) fn capture_active() -> bool {
    CAPTURE.with(|c| match c.try_borrow() {
        Ok(c) => c.is_some(),
        Err(_) => true,
    })
}

/// Retire la capture de `champ` et renvoie le texte à restaurer.
pub(super) fn prendre_capture(champ: HWND) -> Option<String> {
    CAPTURE.with(|c| match c.try_borrow_mut() {
        Ok(mut c) if c.as_ref().is_some_and(|(h, _)| *h == champ.0 as isize) => {
            c.take().map(|(_, texte)| texte)
        }
        _ => None,
    })
}

/// Modificateurs actuellement tenus (état synchronisé avec la file de
/// messages : celui du message clavier en cours de traitement).
pub(super) fn modificateurs_tenus() -> Modificateurs {
    let tenue = |vk: u16| unsafe { GetKeyState(vk as i32) } < 0;
    Modificateurs {
        ctrl: tenue(VK_CONTROL.0),
        alt: tenue(VK_MENU.0),
        shift: tenue(VK_SHIFT.0),
        win: tenue(VK_LWIN.0) || tenue(VK_RWIN.0),
    }
}

/// Passe `champ` en capture (focus ou clic).
pub(super) unsafe fn demarrer_capture(champ: HWND) {
    if en_capture(champ) {
        return;
    }
    let Some(index) = index_champ(GetDlgCtrlID(champ)) else {
        return;
    };
    let ancien = RACCOURCIS.with(|r| match r.try_borrow() {
        Ok(r) => r[index].clone(),
        Err(_) => String::new(),
    });
    let pose = CAPTURE.with(|c| match c.try_borrow_mut() {
        Ok(mut c) => {
            *c = Some((champ.0 as isize, ancien));
            true
        }
        Err(_) => false,
    });
    if !pose {
        return;
    }
    // Sans cela, la combinaison déjà enregistrée par l'application serait
    // interceptée par RegisterHotKey et n'arriverait jamais au champ.
    tray::suspendre_raccourcis();
    definir_texte_hwnd(champ, TEXTE_CAPTURE);
}

/// Abandonne la capture de `champ` (Echap, Tab, perte de focus) en
/// restaurant l'ancien texte.
pub(super) unsafe fn annuler_capture(champ: HWND) {
    if let Some(ancien) = prendre_capture(champ) {
        definir_texte_hwnd(champ, &ancien);
    }
}

/// Aperçu des modificateurs tenus pendant la capture.
pub(super) unsafe fn apercu_capture(champ: HWND) {
    let m = modificateurs_tenus();
    let texte = if m.aucun() {
        TEXTE_CAPTURE.to_string()
    } else {
        format!("{}…", m.prefixe())
    };
    definir_texte_hwnd(champ, &texte);
}

/// Traite l'appui d'une touche pendant la capture.
pub(super) unsafe fn traiter_touche(champ: HWND, vk: u32) {
    let parent = GetParent(champ).unwrap_or_default();
    match touches::evaluer_appui(modificateurs_tenus(), vk) {
        Appui::ModificateurSeul => apercu_capture(champ),
        Appui::Annuler => {
            annuler_capture(champ);
            tray::reprendre_raccourcis();
        }
        Appui::Quitter { arriere } => {
            annuler_capture(champ);
            tray::reprendre_raccourcis();
            if !parent.0.is_null() {
                if let Ok(suivant) = GetNextDlgTabItem(parent, Some(champ), arriere) {
                    let _ = SetFocus(Some(suivant));
                }
            }
        }
        Appui::SansModificateur => {
            definir_texte_hwnd(champ, TEXTE_CAPTURE);
            message(
                parent,
                "Une touche seule n'est admise que pour F1 à F24 : ajoutez Ctrl, Alt ou Win.",
            );
        }
        Appui::Inconnue => {
            definir_texte_hwnd(champ, TEXTE_CAPTURE);
            message(
                parent,
                "Touche non prise en charge : lettres, chiffres, F1-F24, flèches, Espace, Tab, \
                 Echap, Suppr, Insertion, Début, Fin, Page préc./suiv.",
            );
        }
        Appui::Valide(texte) => {
            // Double vérification : le texte doit être accepté par l'analyse
            // utilisée à l'enregistrement des raccourcis globaux.
            if hotkey::analyser(&texte).is_none() {
                definir_texte_hwnd(champ, TEXTE_CAPTURE);
                message(parent, "Combinaison refusée.");
                return;
            }
            let Some(index) = index_champ(GetDlgCtrlID(champ)) else {
                return;
            };
            RACCOURCIS.with(|r| {
                if let Ok(mut r) = r.try_borrow_mut() {
                    r[index] = texte.clone();
                }
            });
            let _ = prendre_capture(champ);
            tray::reprendre_raccourcis();
            definir_texte_hwnd(champ, &texte);
            message(parent, "");
        }
    }
}

/// Procédure de sous-classe des champs de raccourci.
pub(super) unsafe extern "system" fn procedure_champ(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id_sous_classe: usize,
    _donnees: usize,
) -> LRESULT {
    match msg {
        WM_GETDLGCODE => {
            if en_capture(hwnd) {
                // Toutes les touches (Tab, Entrée, Echap, flèches) au champ.
                return LRESULT(
                    (DLGC_WANTALLKEYS | DLGC_WANTCHARS | DLGC_WANTARROWS | DLGC_WANTTAB) as isize,
                );
            }
            // Hors capture : comportement de l'EDIT, sans la sélection
            // automatique du texte à l'arrivée par Tab.
            let code = DefSubclassProc(hwnd, msg, wparam, lparam).0;
            return LRESULT(code & !(DLGC_HASSETSEL as isize));
        }
        WM_SETFOCUS => {
            let r = DefSubclassProc(hwnd, msg, wparam, lparam);
            let _ = HideCaret(Some(hwnd));
            demarrer_capture(hwnd);
            // Cadre peint par la fenêtre : trait d'accent au focus.
            super::invalider_cadre(hwnd);
            return r;
        }
        WM_LBUTTONDOWN => {
            // Le 1er clic donne le focus (donc la capture) ; un clic sur le
            // champ qui a déjà le focus relance la capture.
            let r = DefSubclassProc(hwnd, msg, wparam, lparam);
            if GetFocus() == hwnd && !en_capture(hwnd) {
                demarrer_capture(hwnd);
            }
            return r;
        }
        WM_KILLFOCUS => {
            annuler_capture(hwnd);
            super::invalider_cadre(hwnd);
            // Raccourcis rétablis, sauf si le focus passe à un autre champ de
            // raccourci (sa capture re-suspend aussitôt).
            let suivant = HWND(wparam.0 as *mut core::ffi::c_void);
            let autre_champ = !suivant.0.is_null()
                && suivant != hwnd
                && index_champ(GetDlgCtrlID(suivant)).is_some();
            if !autre_champ && !capture_active() {
                tray::reprendre_raccourcis();
            }
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if en_capture(hwnd) {
                traiter_touche(hwnd, wparam.0 as u32);
                return LRESULT(0);
            }
        }
        WM_KEYUP | WM_SYSKEYUP => {
            if en_capture(hwnd) {
                apercu_capture(hwnd);
                return LRESULT(0);
            }
        }
        WM_CHAR | WM_SYSCHAR | WM_DEADCHAR | WM_SYSDEADCHAR => {
            if en_capture(hwnd) {
                return LRESULT(0);
            }
        }
        // Page défilante : molette transmise explicitement (sans dépendre de
        // la propagation par l'EDIT natif) ; sinon comportement natif.
        WM_MOUSEWHEEL => {
            if molette_vers_page(hwnd, wparam) {
                return LRESULT(0);
            }
        }
        // Pas de menu Copier/Coller sur un champ de raccourci.
        WM_CONTEXTMENU => return LRESULT(0),
        WM_NCDESTROY => {
            let _ = prendre_capture(hwnd);
            let _ = RemoveWindowSubclass(hwnd, Some(procedure_champ), id_sous_classe);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}
