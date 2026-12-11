//! Contrôles natifs habillés de la fenêtre de paramètres (v0.7.0) :
//! sous-classes des boutons owner-draw (survol), des curseurs (double tampon
//! et custom draw) et des listes déroulantes (peinture entièrement maison,
//! liste dépliée owner-draw).
//!
//! Entrée : les contrôles « sans défaut » (bascules, curseurs, listes,
//! menu latéral, liens) réclament la touche par [`est_entree`]
//! (`DLGC_WANTMESSAGE` dans `WM_GETDLGCODE` pour `WM_KEYDOWN` `VK_RETURN`
//! ET pour le `WM_CHAR` '\r' qui le suit, sinon `IsDialogMessageW`
//! chercherait un raccourci clavier pour ce caractère et émettrait un bip)
//! et l'ignorent (un lien s'ouvre), pour qu'`IsDialogMessageW` ne la
//! transforme pas en « Valider » : même avec `DM_GETDEFID` = 0, il enverrait
//! `IDOK`. Filet de sécurité : `WM_COMMAND` ignore `IDOK` produit par Entrée
//! sur ces contrôles (`ids::ignorer_valider`). Tab et Échap ne sont jamais
//! réclamés (Échap = Fermer), sauf par une liste dépliée (qui se replie,
//! comportement natif).

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, HDC, PAINTSTRUCT};
use windows::Win32::UI::Controls::{
    GetComboBoxInfo, COMBOBOXINFO, DRAWITEMSTRUCT, MEASUREITEMSTRUCT, NMCUSTOMDRAW,
    ODS_COMBOBOXEDIT, ODS_SELECTED, ODT_COMBOBOX, CDDS_ITEMPREPAINT, CDDS_PREPAINT,
    CDRF_NOTIFYITEMDRAW, CDRF_SKIPDEFAULT, TBCD_CHANNEL, TBCD_THUMB, TBCD_TICS,
    TBM_GETTHUMBRECT, WM_MOUSELEAVE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_RETURN,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetDlgCtrlID, GetParent, GetWindowLongPtrW, SendMessageW, SetWindowLongPtrW,
    CB_GETCURSEL, CB_GETDROPPEDSTATE, CB_GETLBTEXT, CB_GETLBTEXTLEN, DLGC_WANTMESSAGE,
    GWLP_USERDATA, MSG, WM_CAPTURECHANGED, WM_ENABLE, WM_ERASEBKGND, WM_GETDLGCODE,
    WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCDESTROY, WM_PAINT, WM_PRINTCLIENT, WM_SETFOCUS,
};

use super::defilement::delta_molette;
use super::dessin::{
    anneau, arrondi, bas_de, ecrire, focus_visible, forme_arrondie, contour_arrondi, icone,
    palette, peindre_toile, polices, px, rect_de, remplir, sombre, trait_fin, Dib, BIT_SURVOL,
    UNE_LIGNE,
};
use super::disposition::Rect;
use super::drapeaux;
use super::icones::Icone;
use super::ids::{sans_defaut, ID_CB_LANGUE};
use super::pages::code_langue_liste;
use super::vectoriel::{pt, CouleurA, Forme, Toile};
use super::vue_page;
use crate::logging;

/// Identifiants des sous-classes (distincts de celle des champs de raccourci,
/// qui utilisent l'identifiant du contrôle, < 4000).
const SOUS_CLASSE_BOUTON: usize = 0x5250_0001;
const SOUS_CLASSE_CURSEUR: usize = 0x5250_0002;
const SOUS_CLASSE_LISTE: usize = 0x5250_0003;

thread_local! {
    /// Liste déroulante survolée (0 = aucune).
    static LISTE_SURVOLEE: Cell<isize> = const { Cell::new(0) };
}

/// Oublie le survol d'une liste (changement de section : une liste masquée
/// sous la souris ne doit pas réapparaître « survolée »).
pub(super) fn oublier_survol() {
    LISTE_SURVOLEE.with(|s| s.set(0));
}

/// Vrai si `lparam` (de `WM_GETDLGCODE`) désigne l'appui sur Entrée
/// (`WM_KEYDOWN` `VK_RETURN`) ou le caractère '\r' qui le suit (`WM_CHAR`
/// 13). Tab (9) et Échap (27) ne sont jamais concernés. Commun aux bascules,
/// curseurs, listes, menu latéral et liens.
pub(super) unsafe fn est_entree(lparam: LPARAM) -> bool {
    let m = lparam.0 as *const MSG;
    if m.is_null() {
        return false;
    }
    let (message, touche) = ((*m).message, (*m).wParam.0);
    (message == WM_KEYDOWN && touche == VK_RETURN.0 as usize) || (message == WM_CHAR && touche == 13)
}

/// Demande `WM_MOUSELEAVE` pour `hwnd`.
unsafe fn suivre_sortie(hwnd: HWND) {
    let mut suivi = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    let _ = TrackMouseEvent(&mut suivi);
}

/// Installe une sous-classe (échec journalisé, non bloquant : le contrôle
/// garde alors son aspect natif).
unsafe fn sous_classer(
    h: HWND,
    procedure: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM, usize, usize) -> LRESULT,
    id: usize,
) {
    if h.0.is_null() {
        return;
    }
    if !SetWindowSubclass(h, Some(procedure), id, 0).as_bool() {
        logging::avertir(&format!(
            "Paramètres : sous-classement du contrôle {} impossible (aspect natif).",
            GetDlgCtrlID(h)
        ));
    }
}

/// Molette reçue par un contrôle d'une page (enfant direct de la fenêtre) :
/// vrai si la page défile, et c'est alors elle qui bouge (le réglage du
/// contrôle ne doit pas changer) ; faux si elle tient (comportement natif).
/// Appel direct, sans message renvoyé : aucune récursion possible avec le
/// `WM_MOUSEWHEEL` de la fenêtre (qu'un contrôle natif peut lui transmettre),
/// celle-ci n'en renvoyant jamais à ses enfants.
pub(super) unsafe fn molette_vers_page(controle: HWND, wparam: WPARAM) -> bool {
    let Ok(parent) = GetParent(controle) else { return false };
    vue_page::molette(parent, delta_molette(wparam.0))
}

// ---------------------------------------------------------------------------
// Boutons owner-draw (bascules, Tester / Valider / Fermer) : survol
// ---------------------------------------------------------------------------

pub(super) unsafe fn sous_classer_bouton(h: HWND) {
    sous_classer(h, procedure_bouton, SOUS_CLASSE_BOUTON);
}

unsafe extern "system" fn procedure_bouton(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _donnees: usize,
) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            let bits = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
            if bits & BIT_SURVOL == 0 {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, bits | BIT_SURVOL);
                suivre_sortie(hwnd);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
        }
        WM_MOUSELEAVE => {
            let bits = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
            if bits & BIT_SURVOL != 0 {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, bits & !BIT_SURVOL);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
        }
        WM_GETDLGCODE => {
            let code = DefSubclassProc(hwnd, msg, wparam, lparam);
            if sans_defaut(GetDlgCtrlID(hwnd)) && est_entree(lparam) {
                return LRESULT(code.0 | DLGC_WANTMESSAGE as isize);
            }
            return code;
        }
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, Some(procedure_bouton), id);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

// ---------------------------------------------------------------------------
// Curseurs (trackbars) : double tampon + custom draw
// ---------------------------------------------------------------------------

pub(super) unsafe fn sous_classer_curseur(h: HWND) {
    sous_classer(h, procedure_curseur, SOUS_CLASSE_CURSEUR);
}

unsafe extern "system" fn procedure_curseur(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _donnees: usize,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            // Le curseur peint dans un DC mémoire (WM_PAINT avec un HDC en
            // wParam, géré par les contrôles communs) : aucun scintillement
            // et aucun résidu du pouce rond, plus large que le pouce natif.
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.0.is_null() {
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                match Dib::new(rc.right - rc.left, rc.bottom - rc.top) {
                    Some(tampon) => {
                        remplir(tampon.hdc, rect_de(rc), palette().fond_contenu);
                        let _ = DefSubclassProc(hwnd, WM_PAINT, WPARAM(tampon.hdc.0 as usize), LPARAM(0));
                        tampon.copier(hdc, 0, 0);
                    }
                    None => {
                        let _ = DefSubclassProc(hwnd, WM_PAINT, WPARAM(hdc.0 as usize), LPARAM(0));
                    }
                }
            }
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        // Page défilante : la molette la fait défiler, pas le curseur.
        WM_MOUSEWHEEL => {
            if molette_vers_page(hwnd, wparam) {
                return LRESULT(0);
            }
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            let r = DefSubclassProc(hwnd, msg, wparam, lparam);
            let _ = InvalidateRect(Some(hwnd), None, false);
            return r;
        }
        WM_GETDLGCODE => {
            let code = DefSubclassProc(hwnd, msg, wparam, lparam);
            if est_entree(lparam) {
                return LRESULT(code.0 | DLGC_WANTMESSAGE as isize);
            }
            return code;
        }
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, Some(procedure_curseur), id);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

/// Custom draw d'un curseur (`NM_CUSTOMDRAW` reçu par la fenêtre) : rail de
/// 4 px (partie gauche en accent) et pouce rond ; graduations supprimées.
pub(super) unsafe fn dessin_curseur(cd: &NMCUSTOMDRAW) -> LRESULT {
    if cd.dwDrawStage == CDDS_PREPAINT {
        return LRESULT(CDRF_NOTIFYITEMDRAW as isize);
    }
    if cd.dwDrawStage != CDDS_ITEMPREPAINT {
        return LRESULT(0);
    }
    match cd.dwItemSpec as u32 {
        TBCD_CHANNEL => {
            peindre_rail(cd);
            LRESULT(CDRF_SKIPDEFAULT as isize)
        }
        TBCD_THUMB => {
            peindre_pouce(cd);
            LRESULT(CDRF_SKIPDEFAULT as isize)
        }
        TBCD_TICS => LRESULT(CDRF_SKIPDEFAULT as isize),
        _ => LRESULT(0),
    }
}

/// Rectangle du pouce d'un curseur.
unsafe fn rect_pouce(curseur: HWND) -> Rect {
    let mut rc = RECT::default();
    let _ = SendMessageW(curseur, TBM_GETTHUMBRECT, None, Some(LPARAM(&mut rc as *mut RECT as isize)));
    rect_de(rc)
}

unsafe fn peindre_rail(cd: &NMCUSTOMDRAW) {
    let p = palette();
    let canal = rect_de(cd.rc);
    let pouce = rect_pouce(cd.hdr.hwndFrom);
    let epaisseur = px(4);
    let cy = (canal.haut + canal.bas) / 2;
    let zone = Rect::new(canal.gauche, cy - epaisseur / 2, canal.droite, cy - epaisseur / 2 + epaisseur);
    if zone.largeur() <= 0 {
        return;
    }
    let mut t = Toile::new(zone.largeur() as u32, zone.hauteur() as u32);
    let rail = forme_arrondie(zone.largeur(), zone.hauteur(), 0.0, epaisseur as f32 / 2.0);
    t.remplir(std::slice::from_ref(&rail), CouleurA::opaque(p.texte_desactive));
    let coupe = ((pouce.gauche + pouce.droite) / 2 - zone.gauche) as f32;
    let gauche = Forme::Intersection(
        Box::new(rail),
        Box::new(Forme::DemiPlan { a: 1.0, b: 0.0, c: -coupe }),
    );
    t.remplir(&[gauche], CouleurA::opaque(p.accent));
    peindre_toile(cd.hdc, &t, zone.gauche, zone.haut);
}

unsafe fn peindre_pouce(cd: &NMCUSTOMDRAW) {
    let p = palette();
    let pouce = rect_de(cd.rc);
    let (cx, cy) = ((pouce.gauche + pouce.droite) / 2, (pouce.haut + pouce.bas) / 2);
    let r = px(9) as f32;
    let anneau_r = r + px(2) as f32;
    let demi = (anneau_r + px(1) as f32).ceil() as i32 + 1;
    let taille = 2 * demi;
    let mut t = Toile::new(taille as u32, taille as u32);
    let centre = pt(demi as f32, demi as f32);
    let fin = trait_fin() as f32;
    if sombre() {
        t.remplir(&[Forme::Disque { centre, rayon: r }], CouleurA::opaque(p.bord));
    } else {
        t.remplir(&[Forme::Disque { centre, rayon: r }], CouleurA::opaque(p.fond_champ));
        t.remplir(
            &[Forme::Anneau { centre, rayon: r - fin / 2.0, epaisseur: fin }],
            CouleurA::opaque(p.bord),
        );
    }
    t.remplir(&[Forme::Disque { centre, rayon: px(5) as f32 }], CouleurA::opaque(p.accent));
    let curseur = cd.hdr.hwndFrom;
    if GetFocus() == curseur && focus_visible(curseur) {
        let e = px(2).max(2) as f32;
        t.remplir(
            &[Forme::Anneau { centre, rayon: anneau_r, epaisseur: e }],
            CouleurA::opaque(p.focus),
        );
    }
    peindre_toile(cd.hdc, &t, cx - demi, cy - demi);
}

// ---------------------------------------------------------------------------
// Listes déroulantes : peinture maison du champ, liste dépliée owner-draw
// ---------------------------------------------------------------------------

pub(super) unsafe fn sous_classer_liste(h: HWND) {
    sous_classer(h, procedure_liste, SOUS_CLASSE_LISTE);
}

/// Hauteur d'un élément de la liste dépliée.
pub(super) fn hauteur_element_liste() -> i32 {
    px(28).max(polices().ligne + px(10))
}

unsafe extern "system" fn procedure_liste(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _donnees: usize,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.0.is_null() {
                peindre_liste(hwnd, hdc);
            }
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_PRINTCLIENT => {
            peindre_liste(hwnd, HDC(wparam.0 as *mut core::ffi::c_void));
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            if LISTE_SURVOLEE.with(|s| s.get()) != hwnd.0 as isize {
                LISTE_SURVOLEE.with(|s| s.set(hwnd.0 as isize));
                suivre_sortie(hwnd);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
        }
        WM_MOUSELEAVE => {
            if LISTE_SURVOLEE.with(|s| s.get()) == hwnd.0 as isize {
                LISTE_SURVOLEE.with(|s| s.set(0));
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
        }
        WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE | WM_LBUTTONUP | WM_KEYDOWN | WM_KEYUP
        | WM_MOUSEWHEEL | WM_CAPTURECHANGED => {
            // Liste FERMÉE sur une page défilante : la molette fait défiler
            // la page, pas la sélection (dépliée : la liste la garde).
            if msg == WM_MOUSEWHEEL
                && SendMessageW(hwnd, CB_GETDROPPEDSTATE, None, None).0 == 0
                && molette_vers_page(hwnd, wparam)
            {
                return LRESULT(0);
            }
            // L'état visible (focus, ouverture, sélection) a pu changer.
            let r = DefSubclassProc(hwnd, msg, wparam, lparam);
            let _ = InvalidateRect(Some(hwnd), None, false);
            return r;
        }
        WM_GETDLGCODE => {
            let code = DefSubclassProc(hwnd, msg, wparam, lparam);
            if est_entree(lparam) {
                // Liste dépliée : Entrée la replie (déjà réclamée) ; liste
                // fermée : Entrée ne valide pas la fenêtre.
                return LRESULT(code.0 | DLGC_WANTMESSAGE as isize);
            }
            return code;
        }
        WM_NCDESTROY => {
            if LISTE_SURVOLEE.with(|s| s.get()) == hwnd.0 as isize {
                LISTE_SURVOLEE.with(|s| s.set(0));
            }
            let _ = RemoveWindowSubclass(hwnd, Some(procedure_liste), id);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

/// Texte de l'élément `index` d'une liste déroulante.
unsafe fn texte_element(liste: HWND, index: usize) -> String {
    let n = SendMessageW(liste, CB_GETLBTEXTLEN, Some(WPARAM(index)), None).0;
    if n <= 0 || n > 4096 {
        return String::new();
    }
    let mut tampon = vec![0u16; n as usize + 1];
    let lu = SendMessageW(
        liste,
        CB_GETLBTEXT,
        Some(WPARAM(index)),
        Some(LPARAM(tampon.as_mut_ptr() as isize)),
    )
    .0;
    if lu <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&tampon[..(lu as usize).min(n as usize)])
}

/// Peint le champ fermé d'une liste déroulante : fond arrondi, bord (accent
/// au focus ou dépliée, avec un trait de 2 px en bas), texte, chevron.
unsafe fn peindre_liste(hwnd: HWND, hdc: HDC) {
    let mut rc = RECT::default();
    if GetClientRect(hwnd, &mut rc).is_err() {
        return;
    }
    let (l, h) = (rc.right - rc.left, rc.bottom - rc.top);
    let Some(tampon) = Dib::new(l, h) else { return };
    let p = palette();
    let survol = LISTE_SURVOLEE.with(|s| s.get()) == hwnd.0 as isize;
    let focus = GetFocus() == hwnd;
    let ouverte = SendMessageW(hwnd, CB_GETDROPPEDSTATE, None, None).0 != 0;
    remplir(tampon.hdc, Rect::new(0, 0, l, h), p.fond_contenu);
    let rayon = px(4);
    let corps = Rect::new(0, 0, l, h);
    let fond = if survol && !ouverte { p.fond_survol } else { p.fond_champ };
    arrondi(tampon.hdc, corps, rayon, CouleurA::opaque(fond));
    let actif = focus || ouverte;
    let bord = if actif {
        p.accent
    } else if survol {
        p.bord_survol
    } else {
        p.bord
    };
    anneau(tampon.hdc, corps, rayon, trait_fin(), CouleurA::opaque(bord));
    if actif {
        let mut t = Toile::new(l as u32, h as u32);
        let trait_bas = bas_de(forme_arrondie(l, h, 0.0, rayon as f32), (h - px(2).max(2)) as f32);
        t.remplir(&[trait_bas], CouleurA::opaque(p.accent));
        peindre_toile(tampon.hdc, &t, 0, 0);
    }
    // Texte de la sélection, dans la zone d'édition du contrôle.
    let mut infos = COMBOBOXINFO { cbSize: std::mem::size_of::<COMBOBOXINFO>() as u32, ..Default::default() };
    let chevron = px(16);
    let marge = px(10);
    let mut zone = Rect::new(marge, 0, l - marge - chevron - px(6), h);
    if GetComboBoxInfo(hwnd, &mut infos).is_ok() {
        let item = rect_de(infos.rcItem);
        zone.haut = item.haut;
        zone.bas = item.bas;
    }
    let index = SendMessageW(hwnd, CB_GETCURSEL, None, None).0;
    if let Ok(index) = usize::try_from(index) {
        let texte = texte_element(hwnd, index);
        let zone = place_drapeau(tampon.hdc, GetDlgCtrlID(hwnd), index, zone);
        ecrire(tampon.hdc, &texte, zone, p.texte, polices().normale.h, UNE_LIGNE);
    }
    let zc = Rect::new(l - marge - chevron, (h - chevron) / 2, l - marge, (h - chevron) / 2 + chevron);
    icone(tampon.hdc, Icone::Chevron, zc, p.texte_secondaire);
    tampon.copier(hdc, 0, 0);
}

/// Liste des langues : dessine le drapeau de l'entrée `index` au début de
/// `zone` et renvoie la place restant au texte (alignée même sans drapeau).
/// Autres listes : `zone` inchangée.
unsafe fn place_drapeau(hdc: HDC, id: i32, index: usize, zone: Rect) -> Rect {
    if id != ID_CB_LANGUE {
        return zone;
    }
    let (l, h) = (px(drapeaux::LARGEUR), px(drapeaux::HAUTEUR));
    let code = code_langue_liste(index).unwrap_or_default();
    if let Some(toile) = drapeaux::toile(&code, l as u32, h as u32) {
        let haut = zone.haut + (zone.bas - zone.haut - h) / 2;
        peindre_toile(hdc, &toile, zone.gauche, haut);
        // Filet : le blanc des bords reste visible sur un fond clair.
        let cadre = Rect::new(zone.gauche, haut, zone.gauche + l, haut + h);
        anneau(hdc, cadre, 0, trait_fin(), CouleurA::opaque(palette().bord));
    }
    Rect::new(zone.gauche + l + px(8), zone.haut, zone.droite, zone.bas)
}

/// `WM_MEASUREITEM` d'une liste déroulante (reçu PENDANT `CreateWindowExW` :
/// n'utilise que des `Cell`). Vrai si traité.
pub(super) unsafe fn mesurer_element(mi: &mut MEASUREITEMSTRUCT, hauteur_champ: i32) -> bool {
    if mi.CtlType != ODT_COMBOBOX {
        return false;
    }
    mi.itemHeight = if mi.itemID == u32::MAX {
        hauteur_champ.max(1) as u32
    } else {
        hauteur_element_liste() as u32
    };
    true
}

/// `WM_DRAWITEM` d'une liste déroulante : éléments de la liste dépliée ; le
/// champ fermé (`ODS_COMBOBOXEDIT`, que le contrôle peut demander hors de
/// `WM_PAINT`) est simplement invalidé : sa peinture complète est faite par
/// la sous-classe.
pub(super) unsafe fn dessiner_element_liste(d: &DRAWITEMSTRUCT) -> bool {
    if d.CtlType != ODT_COMBOBOX {
        return false;
    }
    if d.itemState.0 & ODS_COMBOBOXEDIT.0 != 0 {
        let _ = InvalidateRect(Some(d.hwndItem), None, false);
        return true;
    }
    let zone = rect_de(d.rcItem);
    let (l, h) = (zone.largeur(), zone.hauteur());
    let Some(tampon) = Dib::new(l, h) else { return true };
    let p = palette();
    remplir(tampon.hdc, Rect::new(0, 0, l, h), p.fond_champ);
    if d.itemID != u32::MAX {
        if d.itemState.0 & ODS_SELECTED.0 != 0 {
            let fond = Rect::new(px(3), px(2), l - px(3), h - px(2));
            arrondi(tampon.hdc, fond, px(4), CouleurA::opaque(p.fond_selection));
            let barre_h = px(16).min(h - px(8)).max(px(4));
            let barre = Rect::new(px(3), (h - barre_h) / 2, px(3) + px(3).max(2), (h - barre_h) / 2 + barre_h);
            arrondi(tampon.hdc, barre, px(2), CouleurA::opaque(p.accent));
        }
        let texte = texte_element(d.hwndItem, d.itemID as usize);
        let zone_texte = Rect::new(px(12), 0, l - px(8), h);
        let zone_texte = place_drapeau(tampon.hdc, d.CtlID as i32, d.itemID as usize, zone_texte);
        ecrire(tampon.hdc, &texte, zone_texte, p.texte, polices().normale.h, UNE_LIGNE);
    }
    tampon.copier(d.hDC, zone.gauche, zone.haut);
    true
}

/// Cadre peint par la fenêtre autour d'un champ de raccourci (EDIT sans
/// bord) : fond du champ, bord fin, trait d'accent de 2 px en bas au focus.
pub(super) unsafe fn peindre_cadre_champ(hdc: HDC, cadre: Rect, focus: bool) {
    let p = palette();
    let rayon = px(4);
    let (l, h) = (cadre.largeur(), cadre.hauteur());
    if l <= 0 || h <= 0 {
        return;
    }
    let mut t = Toile::new(l as u32, h as u32);
    t.remplir(&[forme_arrondie(l, h, 0.0, rayon as f32)], CouleurA::opaque(p.fond_champ));
    t.remplir(
        &[contour_arrondi(l, h, rayon as f32, trait_fin() as f32)],
        CouleurA::opaque(if focus { p.bord_survol } else { p.bord }),
    );
    if focus {
        let trait_bas = bas_de(forme_arrondie(l, h, 0.0, rayon as f32), (h - px(2).max(2)) as f32);
        t.remplir(&[trait_bas], CouleurA::opaque(p.accent));
    }
    peindre_toile(hdc, &t, cadre.gauche, cadre.haut);
}

/// Point (coordonnées clientes) d'un `lParam` de message souris.
pub(super) fn point_souris(lparam: LPARAM) -> POINT {
    POINT {
        x: (lparam.0 & 0xFFFF) as u16 as i16 as i32,
        y: ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32,
    }
}
