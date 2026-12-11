//! Menu latéral de la fenêtre de paramètres (v0.7.0) : classe maison
//! `RustPizMenuLateral`, UN seul contrôle focusable (`ID_MENU`) qui peint
//! toute la colonne de gauche (logo, « RustPiz », entrées avec icône).
//!
//! Souris : survol (fond), clic = focus + section. Clavier (`WM_GETDLGCODE`
//! = `DLGC_WANTARROWS`) : Haut/Bas/Début/Fin changent immédiatement de
//! section (sans bouclage) ; Entrée est réclamée et ignorée (elle ne valide
//! pas la fenêtre) ; Tab, Échap restent au dialogue. L'anneau de focus suit
//! l'état d'interface (`UISF_HIDEFOCUS`) et apparaît dès qu'une touche de
//! navigation est utilisée.

use std::cell::Cell;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_DOWN, VK_END, VK_HOME,
    VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, GetClientRect, GetParent, LoadCursorW, RegisterClassW, SendMessageW,
    DLGC_WANTARROWS, DLGC_WANTMESSAGE, IDC_ARROW, UISF_HIDEFOCUS, UIS_CLEAR,
    WM_CHANGEUISTATE, WM_ERASEBKGND, WM_GETDLGCODE, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN,
    WM_MOUSEMOVE, WM_PAINT, WM_SETFOCUS, WM_UPDATEUISTATE, WNDCLASSW,
};

use super::controles::{est_entree, point_souris};
use super::dessin::{
    anneau, arrondi, ecrire, focus_visible, icone, palette, peindre_toile, polices, px, rect_de,
    remplir, trait_fin, Dib, UNE_LIGNE,
};
use super::disposition::Rect;
use super::icones::dessiner_logo;
use super::sections::{Groupe, Section};
use super::vectoriel::CouleurA;

/// Classe de fenêtre du menu.
pub(super) const CLASSE: PCWSTR = w!("RustPizMenuLateral");

thread_local! {
    /// Entrée survolée (indice de `Section::TOUTES`, -1 = aucune).
    static SURVOL: Cell<isize> = const { Cell::new(-1) };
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

/// Remet l'état du menu à zéro (fermeture de la fenêtre).
pub(super) fn reinitialiser() {
    SURVOL.with(|s| s.set(-1));
}

/// Affiche les indicateurs de focus clavier dans toute la fenêtre.
unsafe fn montrer_focus_clavier(hwnd: HWND) {
    if let Ok(parent) = GetParent(hwnd) {
        let _ = SendMessageW(
            parent,
            WM_CHANGEUISTATE,
            Some(WPARAM(((UISF_HIDEFOCUS as usize) << 16) | UIS_CLEAR as usize)),
            None,
        );
    }
}

/// Change de section (la fenêtre affiche la page et repeint le menu).
unsafe fn choisir(hwnd: HWND, section: Section) {
    if let Ok(parent) = GetParent(hwnd) {
        super::choisir_section(parent, section);
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.0.is_null() {
                peindre(hwnd, hdc);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let p = point_souris(lparam);
            let index = super::disposition_courante()
                .and_then(|d| d.entree_au_point(p.x, p.y))
                .map_or(-1, |s| s.index() as isize);
            if SURVOL.with(|s| s.replace(index)) != index {
                let mut suivi = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut suivi);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if SURVOL.with(|s| s.replace(-1)) != -1 {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let _ = SetFocus(Some(hwnd));
            let p = point_souris(lparam);
            if let Some(s) = super::disposition_courante().and_then(|d| d.entree_au_point(p.x, p.y)) {
                choisir(hwnd, s);
            }
            LRESULT(0)
        }
        WM_GETDLGCODE => {
            // Entrée (et son WM_CHAR '\r') réclamée et ignorée.
            let mut code = DLGC_WANTARROWS;
            if est_entree(lparam) {
                code |= DLGC_WANTMESSAGE;
            }
            LRESULT(code as isize)
        }
        WM_KEYDOWN => {
            let actuelle = super::section_courante();
            let vk = wparam.0 as u16;
            let cible = if vk == VK_UP.0 {
                actuelle.precedente()
            } else if vk == VK_DOWN.0 {
                actuelle.suivante()
            } else if vk == VK_HOME.0 {
                Section::depuis_index(0)
            } else if vk == VK_END.0 {
                Section::depuis_index(Section::TOUTES.len() - 1)
            } else {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            };
            montrer_focus_clavier(hwnd);
            if let Some(s) = cible {
                choisir(hwnd, s);
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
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
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Peint la colonne : fond, logo + nom, entrées (sélection, survol, focus).
unsafe fn peindre(hwnd: HWND, hdc: windows::Win32::Graphics::Gdi::HDC) {
    let mut rc = RECT::default();
    if GetClientRect(hwnd, &mut rc).is_err() {
        return;
    }
    let client = rect_de(rc);
    let Some(tampon) = Dib::new(client.largeur(), client.hauteur()) else { return };
    let p = palette();
    let f = polices();
    remplir(tampon.hdc, client, p.fond_barre);
    let Some(d) = super::disposition_courante() else {
        tampon.copier(hdc, 0, 0);
        return;
    };

    // En-tête : logo + « RustPiz » (coordonnées de l'en-tête = celles du
    // menu, qui couvre toute la colonne).
    let logo = d.zone_logo();
    peindre_toile(tampon.hdc, &dessiner_logo(logo.largeur().max(0) as u32), logo.gauche, logo.haut);
    ecrire(tampon.hdc, "RustPiz", d.zone_nom(), p.texte, f.marque.h, UNE_LIGNE);

    // Filet discret au-dessus du groupe du bas.
    if let Some(premier_bas) = Section::TOUTES.iter().find(|s| s.groupe() == Groupe::Bas) {
        let r = d.entrees[premier_bas.index()];
        let y = r.haut - px(8);
        remplir(tampon.hdc, Rect::new(r.gauche + px(4), y, r.droite - px(4), y + trait_fin()), p.separateur);
    }

    let selection = super::section_courante();
    let survol = SURVOL.with(|s| s.get());
    let focus = GetFocus() == hwnd && focus_visible(hwnd);
    for s in Section::TOUTES {
        let r = d.entrees[s.index()];
        let choisie = s == selection;
        let survolee = survol == s.index() as isize;
        if choisie {
            arrondi(tampon.hdc, r, px(4), CouleurA::opaque(p.fond_selection));
            let h = px(16).min(r.hauteur() - px(8)).max(px(4));
            let cy = (r.haut + r.bas) / 2;
            let barrette = Rect::new(r.gauche, cy - h / 2, r.gauche + px(3).max(2), cy - h / 2 + h);
            arrondi(tampon.hdc, barrette, px(2), CouleurA::opaque(p.accent));
        } else if survolee {
            arrondi(tampon.hdc, r, px(4), CouleurA::opaque(p.fond_survol));
        }
        let couleur = if choisie {
            p.accent_texte
        } else if survolee {
            p.texte
        } else {
            p.texte_secondaire
        };
        icone(tampon.hdc, s.icone(), d.zone_icone(s), couleur);
        ecrire(tampon.hdc, &s.libelle(), d.zone_libelle(s), couleur, f.normale.h, UNE_LIGNE);
        if choisie && focus {
            anneau(tampon.hdc, r, px(4), px(2).max(2), CouleurA::opaque(p.focus));
        }
    }
    tampon.copier(hdc, 0, 0);
}
