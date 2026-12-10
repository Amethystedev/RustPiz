//! Carte flottante au style de la fenêtre de paramètres (Win32) : consigne
//! pendant la capture d'une fenêtre, confirmation et messages. Toujours au
//! premier plan, sans propriétaire (elle reste visible quand les paramètres
//! sont réduits). Une seule à la fois.
//!
//! Le premier bouton est l'action principale (Entrée), les autres annulent
//! (Échap). Polices et palette sont celles de la fenêtre de paramètres : la
//! carte doit être fermée avant elle.

use std::cell::{Cell, RefCell};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, MonitorFromPoint, DT_WORDBREAK,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, LoadCursorW, RegisterClassW,
    SetForegroundWindow, ShowWindow, IDC_ARROW, SW_SHOW, SW_SHOWNOACTIVATE, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_PAINT, WNDCLASSW, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use super::dessin::{
    anneau, arrondi, ecrire, palette, polices, px, remplir, Dib, MesureurGdi, MesureurSecours,
    CENTRE, UNE_LIGNE,
};
use super::disposition::Rect;
use super::mise_en_page::Mesureur;
use super::vectoriel::CouleurA;

const CLASSE: PCWSTR = w!("RustPizCarte");

/// Réponse : fenêtre de paramètres, vrai pour l'action principale.
pub(super) type Rappel = unsafe fn(HWND, bool);

/// Emplacement sur l'écran qui contient la souris.
#[derive(Clone, Copy)]
pub(super) enum Position {
    /// En bas au centre : les barres de titre restent accessibles. La carte
    /// ne prend pas le focus.
    Bas,
    Centre,
}

struct Contenu {
    parametres: HWND,
    titre: String,
    texte: String,
    boutons: Vec<(String, Rect)>,
    corps: Rect,
    rappel: Rappel,
}

thread_local! {
    static CARTE: Cell<isize> = const { Cell::new(0) };
    static CONTENU: RefCell<Option<Contenu>> = const { RefCell::new(None) };
    /// Bouton sur lequel la souris a été enfoncée.
    static APPUI: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Ferme la carte si elle est ouverte.
pub(super) unsafe fn fermer() {
    let brut = CARTE.with(|c| c.replace(0));
    if brut != 0 {
        let _ = DestroyWindow(HWND(brut as *mut core::ffi::c_void));
    }
    CONTENU.with(|c| c.borrow_mut().take());
    APPUI.with(|a| a.set(None));
}

/// Affiche une carte (remplace la précédente). Faux si Windows la refuse.
pub(super) unsafe fn montrer(
    parametres: HWND,
    titre: &str,
    texte: &str,
    boutons: &[&str],
    position: Position,
    rappel: Rappel,
) -> bool {
    fermer();
    let gdi = MesureurGdi::new();
    let secours = MesureurSecours;
    let m: &dyn Mesureur = match &gdi {
        Some(g) => g,
        None => &secours,
    };
    let (marge, largeur) = (px(24), px(460));
    let utile = largeur - 2 * marge;
    let haut_texte = marge + polices().ligne_titre + px(10);
    let corps = Rect::new(marge, haut_texte, marge + utile, haut_texte + m.hauteur(texte, utile) + px(4));
    let y = corps.bas + px(18);
    let mut droite = largeur - marge;
    let mut places = vec![(String::new(), Rect::default()); boutons.len()];
    // De droite à gauche : le bouton principal reste le plus à gauche.
    for (i, texte_bouton) in boutons.iter().enumerate().rev() {
        let l = (m.largeur(texte_bouton) + px(32)).max(px(110));
        places[i] = (texte_bouton.to_string(), Rect::new(droite - l, y, droite, y + px(34)));
        droite -= l + px(8);
    }
    let hauteur = y + px(34) + marge;

    let instance = GetModuleHandleW(None).ok().map(HINSTANCE::from);
    let classe = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: instance.unwrap_or_default(),
        lpszClassName: CLASSE,
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        ..Default::default()
    };
    // Échec attendu si la classe est déjà enregistrée.
    let _ = RegisterClassW(&classe);

    let mut souris = POINT::default();
    let _ = GetCursorPos(&mut souris);
    let mut infos = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(MonitorFromPoint(souris, MONITOR_DEFAULTTONEAREST), &mut infos);
    let zone = infos.rcWork;
    let x = zone.left + (zone.right - zone.left - largeur) / 2;
    let y = match position {
        Position::Bas => zone.bottom - hauteur - px(48),
        Position::Centre => zone.top + (zone.bottom - zone.top - hauteur) / 2,
    };

    CONTENU.with(|c| {
        *c.borrow_mut() = Some(Contenu {
            parametres,
            titre: titre.to_string(),
            texte: texte.to_string(),
            boutons: places,
            corps,
            rappel,
        })
    });
    let Ok(carte) = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        CLASSE,
        w!("RustPiz"),
        WS_POPUP,
        x,
        y,
        largeur,
        hauteur,
        None,
        None,
        instance,
        None,
    ) else {
        CONTENU.with(|c| c.borrow_mut().take());
        return false;
    };
    CARTE.with(|c| c.set(carte.0 as isize));
    let coins = DWMWCP_ROUND;
    let _ = DwmSetWindowAttribute(
        carte,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &coins as *const _ as *const core::ffi::c_void,
        std::mem::size_of_val(&coins) as u32,
    );
    match position {
        Position::Bas => {
            let _ = ShowWindow(carte, SW_SHOWNOACTIVATE);
        }
        Position::Centre => {
            let _ = ShowWindow(carte, SW_SHOW);
            let _ = SetForegroundWindow(carte);
        }
    }
    true
}

unsafe fn peindre(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    CONTENU.with(|c| {
        let Ok(c) = c.try_borrow() else { return };
        let Some(c) = c.as_ref() else { return };
        let marge = c.corps.gauche;
        let largeur = c.corps.droite + marge;
        let hauteur = c.boutons.first().map_or(c.corps.bas, |b| b.1.bas) + marge;
        let Some(tampon) = Dib::new(largeur, hauteur) else { return };
        let p = palette();
        let tout = Rect::new(0, 0, largeur, hauteur);
        remplir(tampon.hdc, tout, p.fond_contenu);
        anneau(tampon.hdc, tout, px(8), px(1).max(1), CouleurA::opaque(p.bord));
        // Repère d'accent à gauche du titre.
        let ligne = polices().ligne_titre;
        arrondi(tampon.hdc, Rect::new(px(10), marge, px(14), marge + ligne), px(2), CouleurA::opaque(p.accent));
        let titre = Rect::new(marge, marge, c.corps.droite, marge + ligne);
        ecrire(tampon.hdc, &c.titre, titre, p.texte, polices().titre.h, UNE_LIGNE);
        ecrire(tampon.hdc, &c.texte, c.corps, p.texte_secondaire, polices().normale.h, DT_WORDBREAK);
        for (i, (texte, r)) in c.boutons.iter().enumerate() {
            let primaire = i == 0;
            let (fond, encre) = if primaire { (p.accent, p.texte_sur_accent) } else { (p.fond_champ, p.texte) };
            arrondi(tampon.hdc, *r, px(4), CouleurA::opaque(fond));
            if !primaire {
                anneau(tampon.hdc, *r, px(4), px(1).max(1), CouleurA::opaque(p.bord));
            }
            ecrire(tampon.hdc, texte, *r, encre, polices().normale.h, CENTRE);
        }
        tampon.copier(hdc, 0, 0);
    });
    let _ = EndPaint(hwnd, &ps);
}

fn bouton_sous(lparam: LPARAM) -> Option<usize> {
    let x = (lparam.0 & 0xFFFF) as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
    CONTENU.with(|c| {
        c.try_borrow().ok()?.as_ref()?.boutons.iter().position(|(_, r)| {
            x >= r.gauche && x < r.droite && y >= r.haut && y < r.bas
        })
    })
}

/// Ferme la carte puis transmet la réponse (le rappel peut en ouvrir une
/// autre : aucun emprunt n'est conservé).
unsafe fn repondre(principal: bool) {
    let suite = CONTENU.with(|c| c.try_borrow().ok().and_then(|c| c.as_ref().map(|c| (c.parametres, c.rappel))));
    fermer();
    if let Some((parametres, rappel)) = suite {
        rappel(parametres, principal);
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            peindre(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            APPUI.with(|a| a.set(bouton_sous(lparam)));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let relache = bouton_sous(lparam);
            if let Some(i) = APPUI.with(|a| a.replace(None)).filter(|i| relache == Some(*i)) {
                repondre(i == 0);
            }
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 == VK_RETURN.0 as usize => {
            repondre(true);
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => {
            repondre(false);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
