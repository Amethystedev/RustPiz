//! Vue de la timeline (fenêtre enfant `RustPizStudioTimeline`) : rendu pur
//! `rendu_timeline::rendre` en double tampon, interactions souris et
//! clavier, barres de défilement natives.
//!
//! Souris : clic = choisir (image clé, piste, tête) ; glisser une image clé
//! (temps ET valeur, Maj = un seul axe, Échap = annuler ; un glisser = UNE
//! entrée « Annuler ») ; glisser la règle ou la tête = déplacer la tête de
//! lecture ; double-clic sur une piste = ajouter une image clé ; bouton du
//! milieu = défiler ; molette = pistes, Ctrl+molette = zoom sous la souris,
//! Maj+molette (ou molette horizontale, ou barre) = temps ; clic droit =
//! menu contextuel (supprimer, interpolation, pistes).
//!
//! Clavier (la timeline a le focus, Tab y mène) : flèches = image voisine
//! (Haut/Bas : piste voisine), Début/Fin ; Ctrl+Gauche/Droite = temps ±1 ms
//! (Maj : ±10 ms), Ctrl+Haut/Bas = valeur ± un pas (Maj : x10), une seule
//! entrée « Annuler » tant que Ctrl reste enfoncé ; Suppr = supprimer ;
//! Entrée = ajouter une image clé à la tête de lecture ; Espace =
//! lecture/pause ; + / - / 0 = zoom avant, arrière, toute la durée ;
//! Maj+F10 ou touche Menu = menu contextuel.

use std::cell::RefCell;

use rustpiz_rpfx::{Cible, Interp};
use rustpiz_studio::chrono_vue::{naviguer, pas_valeur, Contrainte, Direction, Glisser, PositionGlisser, Touche};
use rustpiz_studio::commandes::{echapper, Commande};
use rustpiz_studio::edition::{nom_interp, nom_piste, SelImage};
use rustpiz_studio::geometrie::{dpi, Rect};
use rustpiz_studio::rendu_timeline::{rendre, EtatAffichage};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, ClientToScreen, EndPaint, InvalidateRect, ScreenToClient, PAINTSTRUCT};
use windows::Win32::UI::Controls::{SetScrollInfo, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ADD, VK_CONTROL, VK_DELETE,
    VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_NUMPAD0, VK_OEM_MINUS, VK_OEM_PLUS, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE,
    VK_SUBTRACT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DefWindowProcW, DestroyMenu, GetClientRect, GetCursorPos, GetScrollInfo, LoadCursorW,
    RegisterClassW, SetCursor, TrackPopupMenu, CS_DBLCLKS, DLGC_WANTARROWS, DLGC_WANTCHARS, DLGC_WANTMESSAGE, HMENU,
    HTCLIENT, IDC_ARROW, IDC_SIZEALL, IDC_SIZEWE, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG, SB_BOTTOM, SB_HORZ,
    SB_LINEDOWN, SB_LINEUP, SB_PAGEDOWN, SB_PAGEUP, SB_THUMBTRACK, SB_TOP, SB_VERT, SCROLLINFO, SIF_ALL, SIF_DISABLENOSCROLL,
    SIF_PAGE, SIF_POS, SIF_RANGE, SIF_TRACKPOS, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_CAPTURECHANGED, WM_CONTEXTMENU, WM_DESTROY,
    WM_ERASEBKGND, WM_GETDLGCODE, WM_HSCROLL, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONDOWN, WM_SETCURSOR,
    WM_SETFOCUS, WM_SIZE, WM_VSCROLL, WNDCLASSW,
};

use super::etat::{avec, poignee, Fenetre, Glissement, Gravite};
use super::gdi::Dib;
use super::{large, principale, x_lparam, y_lparam};

pub(crate) const CLASSE: PCWSTR = w!("RustPizStudioTimeline");
/// Commande locale du menu contextuel : ajouter une image clé au point cliqué.
const ID_ICI: u32 = 900;

thread_local! {
    static TAMPON: RefCell<Option<Dib>> = const { RefCell::new(None) };
    static FOCUS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SUIVI_SORTIE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) unsafe fn enregistrer(instance: HINSTANCE) {
    let classe = WNDCLASSW {
        style: CS_DBLCLKS,
        lpfnWndProc: Some(procedure),
        hInstance: instance,
        lpszClassName: CLASSE,
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        ..Default::default()
    };
    let _ = RegisterClassW(&classe);
}

/// Redessine la timeline.
pub(crate) unsafe fn invalider() {
    let h = poignee(Fenetre::Chrono);
    if !h.0.is_null() {
        let _ = InvalidateRect(Some(h), None, false);
    }
}

/// Zone cliente de la timeline (repère de la vue).
unsafe fn zone(hwnd: HWND) -> Rect {
    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    Rect::new(0, 0, (rc.right - rc.left).max(0), (rc.bottom - rc.top).max(0))
}

/// Met la vue à la taille de la fenêtre (après `WM_SIZE`, DPI, document).
pub(crate) unsafe fn adapter_vue() {
    let h = poignee(Fenetre::Chrono);
    if h.0.is_null() {
        return;
    }
    let z = zone(h);
    avec(|a| {
        let f = a.facteur();
        let figer = a.glisser.is_some();
        a.vue.mettre_a_jour(z, f, &a.doc, figer);
    });
    maj_barres();
}

/// Met à jour les barres de défilement (hors emprunt de l'état).
pub(crate) unsafe fn maj_barres() {
    let h = poignee(Fenetre::Chrono);
    if h.0.is_null() {
        return;
    }
    let Some((horiz, vert)) = avec(|a| {
        let t = &a.vue.temps;
        let d = &a.vue.disp;
        let total_x = (t.duree_ms() * t.px_par_ms()).round().clamp(0.0, 1e9) as i32;
        let page_x = (d.temps_x1 - d.temps_x0).max(1);
        let pos_x = (t.debut_ms() * t.px_par_ms()).round().clamp(0.0, 1e9) as i32;
        let total_y = a.vue.pistes.hauteur_totale(d);
        let page_y = d.pistes.hauteur().max(1);
        ((total_x, page_x, pos_x), (total_y, page_y, a.vue.pistes.defilement_y()))
    }) else {
        return;
    };
    for (barre, (total, page, pos)) in [(SB_HORZ, horiz), (SB_VERT, vert)] {
        let si = SCROLLINFO {
            cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS | SIF_DISABLENOSCROLL,
            nMin: 0,
            nMax: (total - 1).max(0),
            nPage: page.max(0) as u32,
            nPos: pos,
            nTrackPos: 0,
        };
        let _ = SetScrollInfo(h, barre, &si, true);
    }
}

unsafe fn peindre(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    if hdc.0.is_null() {
        let _ = EndPaint(hwnd, &ps);
        return;
    }
    let z = zone(hwnd);
    let focus = FOCUS.with(|f| f.get());
    let rendu = avec(|a| {
        let mut etat = EtatAffichage::new(a.theme);
        etat.accent = a.accent;
        etat.selection = a.selection;
        etat.survol = a.survol;
        etat.piste_choisie = a.piste_choisie;
        etat.tete_ms = a.lecture.temps_chronologie_ms();
        etat.focus = focus;
        rendre(&a.vue, &a.doc, &etat)
    });
    TAMPON.with(|t| {
        let Ok(mut t) = t.try_borrow_mut() else { return };
        let Some(dib) = Dib::assurer(&mut t, z.largeur(), z.hauteur()) else { return };
        let p = super::gdi::palette();
        super::gdi::remplir(dib.hdc, z, p.fond_contenu);
        if let Some(r) = &rendu {
            dib.charger(&r.toile, 0, 0);
            super::gdi::dessiner_textes(dib.hdc, &r.textes, 0, 0);
        }
        if focus {
            // Anneau discret autour de la zone (l'image choisie a le sien).
            super::gdi::cadre(dib.hdc, z, super::gdi::px(1, super::gdi::polices().dpi), p.focus);
        }
        dib.copier(hdc, 0, 0);
    });
    let _ = EndPaint(hwnd, &ps);
}

fn touche_enfoncee(vk: u16) -> bool {
    unsafe { GetKeyState(vk as i32) < 0 }
}

/// Fin d'un glisser (souris relâchée, capture perdue) ; `annuler` : Échap.
unsafe fn finir_glisser(annuler: bool) {
    let fini = avec(|a| {
        let Some(g) = a.glisser.take() else { return false };
        a.doc.sceller();
        if annuler && g.modifie && g.session.is_some() {
            a.doc.annuler();
            a.noter("Déplacement annulé.", Gravite::Info);
        }
        true
    })
    .unwrap_or(false);
    if fini {
        let _ = ReleaseCapture();
        principale::document_change(None);
    }
}

/// Clic gauche en `(x, y)`.
unsafe fn clic(hwnd: HWND, x: i32, y: i32) {
    let _ = SetFocus(Some(hwnd));
    let capture = avec(|a| {
        let tete = a.lecture.temps_chronologie_ms();
        let t = a.vue.toucher(&a.doc, tete, x, y);
        a.session_clavier = None;
        match t {
            Touche::ImageCle(sel) => {
                a.selection = Some(sel);
                a.piste_choisie = Some(sel.cible);
                if let Some(g) = a.vue.commencer_glisser(&a.doc, t, x, y) {
                    let session = a.doc.debut_glisser();
                    a.glisser = Some(Glissement { g, session: Some(session), modifie: false });
                }
            }
            Touche::TeteLecture | Touche::Regle { .. } => {
                a.lecture.pause();
                if let Touche::Regle { t_ms } = t {
                    a.lecture.aller_chronologie(t_ms);
                }
                a.glisser = Some(Glissement { g: Glisser::Tete, session: None, modifie: false });
            }
            Touche::Piste { cible, .. } => {
                a.piste_choisie = Some(cible);
                a.selection = None;
            }
            Touche::Etiquette(c) => {
                a.piste_choisie = Some(c);
                a.selection = None;
            }
            Touche::Rien => {}
        }
        a.glisser.is_some()
    })
    .unwrap_or(false);
    if capture {
        SetCapture(hwnd);
    }
    principale::selection_change();
}

/// Déplacement de la souris pendant un glisser ou en survol.
unsafe fn mouvement(hwnd: HWND, x: i32, y: i32) {
    let contrainte = if touche_enfoncee(VK_SHIFT.0) { Contrainte::Axe } else { Contrainte::Libre };
    // 0 : rien ; 1 : document ; 2 : temps ; 3 : vue seule.
    let quoi = avec(|a| {
        if let Some(g) = a.glisser {
            match a.vue.suivre_glisser(&g.g, x, y, contrainte) {
                PositionGlisser::Image { sel, t_ms, v } => {
                    match a.doc.deplacer_image(sel, t_ms, v, g.session) {
                        Ok(b) => {
                            if let Some(m) = b.message {
                                a.noter(m, Gravite::Info);
                            }
                            if let Some(gl) = a.glisser.as_mut() {
                                gl.modifie = true;
                            }
                        }
                        Err(r) => a.noter(r.message, Gravite::Erreur),
                    }
                    1
                }
                PositionGlisser::Tete { t_ms } => {
                    a.lecture.aller_chronologie(t_ms);
                    2
                }
                PositionGlisser::Debut { debut_ms } => {
                    a.vue.temps.definir_debut(debut_ms);
                    3
                }
            }
        } else {
            let tete = a.lecture.temps_chronologie_ms();
            let t = a.vue.toucher(&a.doc, tete, x, y);
            if t != a.survol {
                a.survol = t;
                3
            } else {
                0
            }
        }
    })
    .unwrap_or(0);
    if !SUIVI_SORTIE.with(|s| s.replace(true)) {
        let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
        let _ = TrackMouseEvent(&mut tme);
    }
    match quoi {
        1 => principale::document_change(None),
        2 => principale::temps_change(),
        3 => {
            invalider();
            maj_barres();
        }
        _ => {}
    }
}

/// Double-clic : image clé ajoutée sur la piste, à l'instant pointé.
unsafe fn double_clic(x: i32, y: i32) {
    avec(|a| {
        let tete = a.lecture.temps_chronologie_ms();
        if let Touche::Piste { cible, t_ms, .. } = a.vue.toucher(&a.doc, tete, x, y) {
            ajouter_image(a, cible, t_ms);
        }
    });
    principale::document_change(None);
}

/// Ajoute une image clé et la choisit (refus : barre d'état).
pub(crate) fn ajouter_image(a: &mut super::etat::App, cible: Cible, t_ms: f64) {
    let t = (t_ms * 10.0).round() / 10.0;
    match a.doc.ajouter_image(cible, t) {
        Ok(index) => {
            a.selection = Some(SelImage { cible, index });
            a.piste_choisie = Some(cible);
            a.noter(format!("Image clé ajoutée sur {} à {} ms.", nom_piste(cible), rustpiz_studio::texte::nombre_fr(t, 1)), Gravite::Info);
        }
        Err(r) => a.noter(r.message, Gravite::Erreur),
    }
}

/// Molette (`horizontal` : molette horizontale).
unsafe fn molette(hwnd: HWND, wparam: WPARAM, lparam: LPARAM, horizontal: bool) {
    let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16 as f64 / 120.0;
    let cles = (wparam.0 & 0xFFFF) as u32;
    let (ctrl, maj) = (cles & 0x0008 != 0, cles & 0x0004 != 0);
    let mut p = POINT { x: x_lparam(lparam), y: y_lparam(lparam) };
    let _ = ScreenToClient(hwnd, &mut p);
    avec(|a| {
        let f = a.facteur();
        if horizontal {
            a.vue.temps.defiler_px(delta * dpi(48.0, f) as f64);
        } else if ctrl {
            a.vue.temps.zoomer(1.25f64.powf(delta), p.x as f64);
        } else if maj {
            a.vue.temps.defiler_px(-delta * dpi(48.0, f) as f64);
        } else {
            let pas = (a.vue.disp.hauteur_piste / 2).max(1);
            let disp = a.vue.disp;
            a.vue.pistes.defiler_y(&disp, (-delta * pas as f64).round() as i32);
        }
    });
    invalider();
    maj_barres();
}

/// Barres de défilement.
unsafe fn defilement(hwnd: HWND, barre: windows::Win32::UI::WindowsAndMessaging::SCROLLBAR_CONSTANTS, code: i32) {
    let mut si = SCROLLINFO { cbSize: std::mem::size_of::<SCROLLINFO>() as u32, fMask: SIF_ALL | SIF_TRACKPOS, ..Default::default() };
    if GetScrollInfo(hwnd, barre, &mut si).is_err() {
        return;
    }
    let ligne = avec(|a| dpi(32.0, a.facteur())).unwrap_or(32);
    let page = si.nPage as i32;
    let pos = match code {
        c if c == SB_LINEUP.0 => si.nPos - ligne,
        c if c == SB_LINEDOWN.0 => si.nPos + ligne,
        c if c == SB_PAGEUP.0 => si.nPos - page,
        c if c == SB_PAGEDOWN.0 => si.nPos + page,
        c if c == SB_THUMBTRACK.0 => si.nTrackPos,
        c if c == SB_TOP.0 => si.nMin,
        c if c == SB_BOTTOM.0 => si.nMax,
        _ => return,
    };
    avec(|a| {
        if barre == SB_HORZ {
            let ppm = a.vue.temps.px_par_ms();
            if ppm > 0.0 {
                a.vue.temps.definir_debut(pos as f64 / ppm);
            }
        } else {
            let disp = a.vue.disp;
            let actuel = a.vue.pistes.defilement_y();
            a.vue.pistes.defiler_y(&disp, pos - actuel);
        }
    });
    invalider();
    maj_barres();
}

/// Touche enfoncée ; vrai si traitée.
unsafe fn touche(vk: u16) -> bool {
    let ctrl = touche_enfoncee(VK_CONTROL.0);
    let maj = touche_enfoncee(VK_SHIFT.0);
    let direction = match vk {
        v if v == VK_LEFT.0 => Some(Direction::Gauche),
        v if v == VK_RIGHT.0 => Some(Direction::Droite),
        v if v == VK_UP.0 => Some(Direction::Haut),
        v if v == VK_DOWN.0 => Some(Direction::Bas),
        v if v == VK_HOME.0 => Some(Direction::Debut),
        v if v == VK_END.0 => Some(Direction::Fin),
        _ => None,
    };
    if let Some(dir) = direction {
        if ctrl && !matches!(dir, Direction::Debut | Direction::Fin) {
            ajuster(dir, maj);
        } else {
            avec(|a| {
                a.session_clavier = None;
                a.doc.sceller();
                if let Some(s) = naviguer(&a.doc, a.selection, dir) {
                    a.selection = Some(s);
                    a.piste_choisie = Some(s.cible);
                    let doc = &a.doc;
                    a.vue.rendre_visible(doc, s);
                }
            });
            maj_barres();
            principale::selection_change();
        }
        return true;
    }
    match vk {
        v if v == VK_DELETE.0 => principale::executer(Commande::SupprimerImage),
        v if v == VK_SPACE.0 => principale::basculer_lecture(),
        v if v == VK_RETURN.0 => principale::executer(Commande::AjouterImageTete),
        v if v == VK_ESCAPE.0 => finir_glisser(true),
        v if v == VK_ADD.0 || v == VK_OEM_PLUS.0 => principale::executer(Commande::ZoomPlus),
        v if v == VK_SUBTRACT.0 || v == VK_OEM_MINUS.0 => principale::executer(Commande::ZoomMoins),
        v if v == u16::from(b'0') || v == VK_NUMPAD0.0 => principale::executer(Commande::ToutVoir),
        _ => return false,
    }
    true
}

/// Ctrl+flèche : ajuste temps (Gauche/Droite) ou valeur (Haut/Bas) de
/// l'image choisie ; une entrée « Annuler » par appui continu de Ctrl.
unsafe fn ajuster(dir: Direction, fort: bool) {
    avec(|a| {
        let Some(sel) = a.selection else {
            a.noter("Choisissez d'abord une image clé (clic ou flèches).", Gravite::Info);
            return;
        };
        let Some(image) = a.doc.image(sel) else { return };
        let k = if fort { 10.0 } else { 1.0 };
        let plage = a.vue.pistes.index_de(sel.cible).and_then(|i| a.vue.pistes.plages.get(i).copied()).unwrap_or(sel.cible.bornes());
        let (t, v) = match dir {
            Direction::Gauche => (image.t_ms - k, image.v),
            Direction::Droite => (image.t_ms + k, image.v),
            Direction::Haut => (image.t_ms, image.v + k * pas_valeur(plage)),
            _ => (image.t_ms, image.v - k * pas_valeur(plage)),
        };
        let session = *a.session_clavier.get_or_insert_with(|| a.doc.debut_glisser());
        match a.doc.deplacer_image(sel, t, v, Some(session)) {
            Ok(b) => {
                if let Some(m) = b.message {
                    a.noter(m, Gravite::Info);
                }
            }
            Err(r) => a.noter(r.message, Gravite::Erreur),
        }
    });
    principale::document_change(None);
}

/// Menu contextuel en `(x, y)` (coordonnées clientes ; `None` : clavier,
/// à la position de l'image choisie).
unsafe fn menu_contextuel(hwnd: HWND, point: Option<(i32, i32)>) {
    // Informations lues (et sélection mise à jour) AVANT le menu, qui pompe
    // les messages.
    let Some((sel, piste, ici, ajoutables, interp, (cx, cy))) = avec(|a| {
        let tete = a.lecture.temps_chronologie_ms();
        let (x, y) = match point {
            Some(p) => p,
            None => a
                .selection
                .and_then(|s| a.vue.position_image(&a.doc, s))
                .map(|(x, y)| (x as i32, y as i32))
                .unwrap_or((a.vue.disp.pistes.gauche + 20, a.vue.disp.pistes.haut + 10)),
        };
        let mut ici = None;
        if point.is_some() {
            match a.vue.toucher(&a.doc, tete, x, y) {
                Touche::ImageCle(s) => {
                    a.selection = Some(s);
                    a.piste_choisie = Some(s.cible);
                }
                Touche::Piste { cible, t_ms, .. } => {
                    a.piste_choisie = Some(cible);
                    a.selection = None;
                    ici = Some((cible, t_ms));
                }
                Touche::Etiquette(c) => {
                    a.piste_choisie = Some(c);
                    a.selection = None;
                }
                _ => {}
            }
        }
        let interp = a.selection.and_then(|s| a.doc.image(s)).map(|i| i.interp);
        (a.selection, a.piste_choisie, ici, a.doc.pistes_ajoutables(), interp, (x, y))
    }) else {
        return;
    };
    principale::selection_change();
    let Ok(menu) = CreatePopupMenu() else { return };
    let ajouter = |m: HMENU, drapeaux, id: u32, texte: &str| {
        let t = large(texte);
        let _ = AppendMenuW(m, drapeaux, id as usize, PCWSTR(t.as_ptr()));
    };
    if let Some(s) = sel {
        let premiere = s.index == 0;
        let gris = if premiere { MF_GRAYED } else { MF_STRING };
        ajouter(menu, MF_STRING | gris, Commande::SupprimerImage.id() as u32, &Commande::SupprimerImage.texte_menu());
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        ajouter(menu, MF_GRAYED, 0, "Interpolation du segment qui arrive :");
        for (k, i) in Interp::TOUTES.iter().enumerate() {
            let coche = if interp == Some(*i) && !premiere { MF_CHECKED } else { MF_STRING };
            ajouter(menu, MF_STRING | gris | coche, Commande::Interpolation(k).id() as u32, &format!("    {}", echapper(nom_interp(*i))));
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    }
    if let Some((c, t)) = ici {
        ajouter(menu, MF_STRING, ID_ICI, &format!("Ajouter une image clé ici ({}, {} ms)", echapper(&nom_piste(c)), rustpiz_studio::texte::nombre_fr(t, 0)));
    }
    if piste.is_some() {
        ajouter(menu, MF_STRING, Commande::AjouterImageTete.id() as u32, &Commande::AjouterImageTete.texte_menu());
    }
    if let Ok(sous) = CreatePopupMenu() {
        for c in &ajoutables {
            if let Some(k) = Cible::TOUTES.iter().position(|x| x == c) {
                ajouter(sous, MF_STRING, Commande::AjouterPiste(k).id() as u32, &Commande::AjouterPiste(k).libelle());
            }
        }
        let gris = if ajoutables.is_empty() { MF_GRAYED } else { MF_STRING };
        let t = large("Ajouter une &piste");
        let _ = AppendMenuW(menu, MF_POPUP | gris, sous.0 as usize, PCWSTR(t.as_ptr()));
    }
    if let Some(c) = piste {
        ajouter(menu, MF_STRING, Commande::SupprimerPiste.id() as u32, &format!("Supprimer la piste « {} »", echapper(&nom_piste(c))));
    }
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    ajouter(menu, MF_STRING, Commande::ToutVoir.id() as u32, &Commande::ToutVoir.texte_menu());
    let mut p = POINT { x: cx, y: cy };
    let _ = ClientToScreen(hwnd, &mut p);
    let choix = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, hwnd, None).0 as u32;
    let _ = DestroyMenu(menu);
    if choix == ID_ICI {
        if let Some((c, t)) = ici {
            avec(|a| ajouter_image(a, c, t));
            principale::document_change(None);
        }
    } else if let Some(cmd) = u16::try_from(choix).ok().and_then(Commande::depuis_id) {
        principale::executer(cmd);
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            peindre(hwnd);
            LRESULT(0)
        }
        WM_SIZE => {
            adapter_vue();
            invalider();
            LRESULT(0)
        }
        WM_GETDLGCODE => {
            let mut code = DLGC_WANTARROWS | DLGC_WANTCHARS;
            let m = lparam.0 as *const MSG;
            if !m.is_null() && (*m).message == WM_KEYDOWN {
                let vk = (*m).wParam.0 as u16;
                if vk == VK_RETURN.0 || vk == VK_ESCAPE.0 {
                    code |= DLGC_WANTMESSAGE;
                }
            }
            LRESULT(code as isize)
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            FOCUS.with(|f| f.set(message == WM_SETFOCUS));
            if message == WM_KILLFOCUS {
                avec(|a| {
                    a.session_clavier = None;
                    a.doc.sceller();
                });
            }
            invalider();
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            clic(hwnd, x_lparam(lparam), y_lparam(lparam));
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            double_clic(x_lparam(lparam), y_lparam(lparam));
            LRESULT(0)
        }
        WM_MBUTTONDOWN => {
            let _ = SetFocus(Some(hwnd));
            let x = x_lparam(lparam);
            let pris = avec(|a| {
                if a.glisser.is_none() {
                    a.glisser = Some(Glissement { g: a.vue.commencer_defilement(x), session: None, modifie: false });
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
            if pris {
                SetCapture(hwnd);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_MBUTTONUP => {
            finir_glisser(false);
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            // Capture perdue (autre fenêtre, Alt+Tab) : le glisser s'arrête.
            if lparam.0 != hwnd.0 as isize {
                finir_glisser(false);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            mouvement(hwnd, x_lparam(lparam), y_lparam(lparam));
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            SUIVI_SORTIE.with(|s| s.set(false));
            let change = avec(|a| std::mem::replace(&mut a.survol, Touche::Rien) != Touche::Rien).unwrap_or(false);
            if change {
                invalider();
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            molette(hwnd, wparam, lparam, message == WM_MOUSEHWHEEL);
            LRESULT(0)
        }
        WM_HSCROLL | WM_VSCROLL => {
            defilement(hwnd, if message == WM_HSCROLL { SB_HORZ } else { SB_VERT }, (wparam.0 & 0xFFFF) as i32);
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            let _ = SetFocus(Some(hwnd));
            LRESULT(0)
        }
        WM_CONTEXTMENU => {
            let (x, y) = (x_lparam(lparam), y_lparam(lparam));
            let point = if x == -1 && y == -1 {
                None
            } else {
                let mut p = POINT { x, y };
                let _ = ScreenToClient(hwnd, &mut p);
                Some((p.x, p.y))
            };
            menu_contextuel(hwnd, point);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if touche(wparam.0 as u16) {
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
        }
        WM_KEYUP => {
            if wparam.0 as u16 == VK_CONTROL.0 {
                avec(|a| {
                    if a.session_clavier.take().is_some() {
                        a.doc.sceller();
                    }
                });
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
                let mut p = POINT::default();
                if GetCursorPos(&mut p).is_ok() && ScreenToClient(hwnd, &mut p).as_bool() {
                    let t = avec(|a| {
                        let tete = a.lecture.temps_chronologie_ms();
                        a.vue.toucher(&a.doc, tete, p.x, p.y)
                    });
                    let curseur = match t {
                        Some(Touche::ImageCle(_)) => Some(IDC_SIZEALL),
                        Some(Touche::TeteLecture) | Some(Touche::Regle { .. }) => Some(IDC_SIZEWE),
                        _ => None,
                    };
                    if let Some(c) = curseur {
                        if let Ok(h) = LoadCursorW(None, c) {
                            SetCursor(Some(h));
                            return LRESULT(1);
                        }
                    }
                }
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_DESTROY => {
            TAMPON.with(|t| {
                if let Ok(mut t) = t.try_borrow_mut() {
                    *t = None;
                }
            });
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
