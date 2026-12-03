//! Vue de l'aperçu (fenêtre enfant `RustPizStudioApercu`) : rendu pur
//! `Apercu::rendre` (toile + textes) au temps de la lecture, double tampon
//! en cache, textes par GDI. Focus clavier (Tab) : Espace = lecture/pause,
//! Gauche/Droite = ±10 ms (Maj : ±50 ms), Début/Fin.
//!
//! L'aperçu est APPROXIMATIF (bandeau toujours affiché) : fenêtre factice,
//! shader jamais exécuté, flou approché (voir `rustpiz_studio::apercu`).

use std::cell::RefCell;

use rustpiz_studio::apercu::{centre_du_modele, couleur_fond, legende, OptionsApercu};
use rustpiz_studio::geometrie::Rect;
use windows::core::w;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, SetFocus, VK_END, VK_HOME, VK_LEFT, VK_RIGHT, VK_SHIFT, VK_SPACE};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, GetClientRect, LoadCursorW, RegisterClassW, CS_HREDRAW, CS_VREDRAW, DLGC_WANTARROWS, DLGC_WANTCHARS, IDC_ARROW,
    WM_DESTROY, WM_ERASEBKGND, WM_GETDLGCODE, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_PAINT, WM_SETFOCUS, WNDCLASSW,
};

use super::etat::{avec, Fenetre};
use super::gdi::{self, Dib};
use super::principale;

pub(crate) const CLASSE: windows::core::PCWSTR = w!("RustPizStudioApercu");

thread_local! {
    /// Double tampon (gardé tant que la taille ne change pas).
    static TAMPON: RefCell<Option<Dib>> = const { RefCell::new(None) };
    /// Image source de la toile (composée par `GdiAlphaBlend`).
    static SOURCE: RefCell<Option<Dib>> = const { RefCell::new(None) };
    static FOCUS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) unsafe fn enregistrer(instance: HINSTANCE) {
    let classe = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(procedure),
        hInstance: instance,
        lpszClassName: CLASSE,
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        ..Default::default()
    };
    let _ = RegisterClassW(&classe);
}

/// Redessine l'aperçu.
pub(crate) unsafe fn invalider() {
    let h = super::etat::poignee(Fenetre::Apercu);
    if !h.0.is_null() {
        let _ = InvalidateRect(Some(h), None, false);
    }
}

unsafe fn peindre(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    if hdc.0.is_null() {
        let _ = EndPaint(hwnd, &ps);
        return;
    }
    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    let (l, h) = (rc.right - rc.left, rc.bottom - rc.top);
    let focus = FOCUS.with(|f| f.get());
    let rendu = avec(|a| {
        let t = a.lecture.temps_chronologie_ms();
        let etat = a.doc.evaluateur().etat(t);
        let centre = centre_du_modele(a.doc.modele());
        let mut options = OptionsApercu::new(a.theme);
        options.accent = a.accent;
        options.facteur_dpi = a.facteur();
        let texte = legende(a.lecture.sens, a.lecture.temps_animation_ms(), a.lecture.duree_ms());
        (a.theme, a.apercu.rendre(l.max(0) as u32, h.max(0) as u32, &etat, centre, &options, Some(&texte)))
    });
    TAMPON.with(|t| {
        let Ok(mut t) = t.try_borrow_mut() else { return };
        let Some(dib) = Dib::assurer(&mut t, l, h) else { return };
        let p = gdi::palette();
        if let Some((theme, r)) = &rendu {
            gdi::remplir(dib.hdc, Rect::new(0, 0, l, h), couleur_fond(*theme));
            SOURCE.with(|s| {
                if let Ok(mut s) = s.try_borrow_mut() {
                    gdi::composer_toile(dib.hdc, &r.toile, 0, 0, &mut s);
                }
            });
            gdi::dessiner_textes(dib.hdc, &r.textes, 0, 0);
        }
        if focus {
            let e = gdi::px(2, gdi::polices().dpi);
            gdi::cadre(dib.hdc, Rect::new(0, 0, l, h), e, p.focus);
        }
        dib.copier(hdc, 0, 0);
    });
    let _ = EndPaint(hwnd, &ps);
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            peindre(hwnd);
            LRESULT(0)
        }
        WM_GETDLGCODE => LRESULT((DLGC_WANTARROWS | DLGC_WANTCHARS) as isize),
        WM_LBUTTONDOWN => {
            let _ = SetFocus(Some(hwnd));
            LRESULT(0)
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            FOCUS.with(|f| f.set(message == WM_SETFOCUS));
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let touche = wparam.0 as u16;
            let maj = GetKeyState(VK_SHIFT.0 as i32) < 0;
            let pas = if maj { 50.0 } else { 10.0 };
            let fait = match touche {
                t if t == VK_SPACE.0 => {
                    principale::basculer_lecture();
                    true
                }
                t if t == VK_LEFT.0 || t == VK_RIGHT.0 => {
                    let signe = if t == VK_LEFT.0 { -1.0 } else { 1.0 };
                    avec(|a| {
                        a.lecture.pause();
                        let u = a.lecture.temps_animation_ms() + signe * pas;
                        a.lecture.aller_animation(u);
                    });
                    principale::temps_change();
                    true
                }
                t if t == VK_HOME.0 || t == VK_END.0 => {
                    avec(|a| {
                        a.lecture.pause();
                        if t == VK_HOME.0 {
                            a.lecture.au_debut();
                        } else {
                            a.lecture.a_la_fin();
                        }
                    });
                    principale::temps_change();
                    true
                }
                _ => false,
            };
            if fait {
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
        }
        WM_DESTROY => {
            for c in [&TAMPON, &SOURCE] {
                c.with(|t| {
                    if let Ok(mut t) = t.try_borrow_mut() {
                        *t = None;
                    }
                });
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
