//! Page défilante de la fenêtre de paramètres (v0.7.0), filet de sécurité
//! des écrans trop bas pour la disposition compacte
//! (`Disposition::defilement`). Sans effet (aucun appel Win32) quand la
//! page tient : la disposition normale ou compacte est alors inchangée.
//!
//! Choix : les contrôles des pages restent des enfants DIRECTS de la
//! fenêtre (aucun conteneur intermédiaire : notifications `WM_COMMAND`,
//! `WM_NOTIFY`, `WM_DRAWITEM`, `WM_CTLCOLOR*`, `GetDlgItem` et navigation
//! `IsDialogMessageW` inchangés). Défiler = déplacer les contrôles de la
//! section affichée, puis les découper à la VUE (`page`) par une région de
//! fenêtre (`SetWindowRgn`) : un contrôle ne déborde jamais sur le titre, le
//! message ou le pied, et sa partie cachée ne reçoit pas les clics. Les
//! cadres des champs de raccourci (peints par la fenêtre) sont découpés de
//! même (`IntersectClipRect`).
//!
//! Accès : souris = barre de défilement (contrôle `SCROLLBAR` non
//! focusable, dans la marge droite) et molette au-dessus du panneau (y
//! compris sur un curseur, une liste fermée ou un champ de raccourci, dont le
//! réglage ne change alors pas) ; aucun défilement tant qu'une liste est
//! dépliée ;
//! clavier = la page suit le focus (Tab / Maj+Tab, y compris depuis un
//! champ de raccourci) : le contrôle focalisé, son libellé et les textes
//! qui le suivent (aides, notes) sont rendus visibles
//! (`defilement::zone_a_montrer`). Un contrôle masqué par la région reste
//! atteignable par Tab, puis il est amené dans la vue.

use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateRectRgn, DeleteObject, MapWindowPoints, RedrawWindow, SetWindowRgn, HGDIOBJ,
    RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE, RDW_UPDATENOW,
};
use windows::Win32::UI::Controls::SetScrollInfo;
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    GetDlgCtrlID, GetDlgItem, GetParent, GetScrollInfo, GetWindowRect, IsChild, SendMessageW,
    SetWindowPos, ShowWindow, CB_GETDROPPEDSTATE, SB_BOTTOM, SB_CTL, SB_LINEDOWN, SB_LINEUP, SB_PAGEDOWN, SB_PAGEUP,
    SB_THUMBPOSITION, SB_THUMBTRACK, SB_TOP, SCROLLINFO, SIF_PAGE, SIF_POS, SIF_RANGE,
    SIF_TRACKPOS, SWP_NOACTIVATE, SWP_NOCOPYBITS, SWP_NOREDRAW, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE,
    SW_SHOW,
};

use super::defilement::{self, Bloc, Commande};
use super::dessin::{px, rect_win};
use super::disposition::{Disposition, Rect};
use super::ids::{focusable, CADRES_PEINTS, ID_DEFILEMENT, LISTES, PAGES};
use super::mise_en_page::Element;
use super::sections::Section;
use super::{disposition_courante, section_courante, CADRES};

thread_local! {
    /// Décalage de la section affichée (pixels ; 0 = haut du contenu).
    static DECALAGE: Cell<i32> = const { Cell::new(0) };
    /// Contrôles des pages : identifiant et rectangle à décalage 0
    /// (coordonnées clientes, page virtuelle).
    static ELEMENTS: RefCell<Vec<(i32, Rect)>> = const { RefCell::new(Vec::new()) };
    /// Dernier contrôle focalisé vu par [`suivre_focus`].
    static DERNIER_FOCUS: Cell<isize> = const { Cell::new(0) };
}

/// Disposition courante si la page défile.
fn active() -> Option<Disposition> {
    disposition_courante().filter(|d| d.defilement.is_some())
}

/// Mémorise les rectangles des contrôles (WM_CREATE, avant leur création).
pub(super) fn memoriser(plan: &[Element]) {
    DECALAGE.with(|d| d.set(0));
    DERNIER_FOCUS.with(|f| f.set(0));
    ELEMENTS.with(|e| {
        if let Ok(mut e) = e.try_borrow_mut() {
            *e = plan.iter().map(|el| (el.id, el.rect)).collect();
        }
    });
}

/// Oublie tout (fermeture de la fenêtre).
pub(super) fn reinitialiser() {
    DECALAGE.with(|d| d.set(0));
    DERNIER_FOCUS.with(|f| f.set(0));
    ELEMENTS.with(|e| {
        if let Ok(mut e) = e.try_borrow_mut() {
            e.clear();
        }
    });
}

/// Rectangle mémorisé (décalage 0) d'un contrôle.
fn rect_initial(id: i32) -> Option<Rect> {
    ELEMENTS.with(|e| e.try_borrow().ok().and_then(|e| e.iter().find(|(i, _)| *i == id).map(|(_, r)| *r)))
}

/// Blocs de la section (relatifs au haut du contenu), dans l'ordre de
/// tabulation.
fn blocs(section: Section, d: &Disposition) -> Vec<(i32, Bloc)> {
    PAGES[section.index()]
        .iter()
        .filter_map(|id| {
            rect_initial(*id).map(|r| (*id, Bloc { rect: r.decale(0, -d.page.haut), focusable: focusable(*id) }))
        })
        .collect()
}

/// Hauteur du contenu de la section.
fn contenu(section: Section, d: &Disposition) -> i32 {
    blocs(section, d).iter().map(|(_, b)| b.rect.bas).max().unwrap_or(0)
}

/// Rectangle client actuel d'un contrôle.
unsafe fn rect_client(hwnd: HWND, controle: HWND) -> Option<Rect> {
    let mut rc = RECT::default();
    GetWindowRect(controle, &mut rc).ok()?;
    let mut points = [POINT { x: rc.left, y: rc.top }, POINT { x: rc.right, y: rc.bottom }];
    MapWindowPoints(None, Some(hwnd), &mut points);
    Some(Rect::new(points[0].x, points[0].y, points[1].x, points[1].y))
}

/// Déplace verticalement les contrôles de `section` de `delta` pixels
/// (sans peinture : la vue est repeinte une fois par l'appelant).
unsafe fn deplacer(hwnd: HWND, section: Section, delta: i32) {
    if delta == 0 {
        return;
    }
    for id in PAGES[section.index()] {
        let Ok(h) = GetDlgItem(Some(hwnd), *id) else { continue };
        let Some(r) = rect_client(hwnd, h) else { continue };
        let _ = SetWindowPos(
            h,
            None,
            r.gauche,
            r.haut + delta,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW | SWP_NOCOPYBITS,
        );
    }
}

/// Découpe les contrôles de `section` à la vue (région de fenêtre ; aucune
/// région s'ils sont entièrement visibles).
unsafe fn decouper(hwnd: HWND, section: Section, vue: Rect) {
    for id in PAGES[section.index()] {
        let Ok(h) = GetDlgItem(Some(hwnd), *id) else { continue };
        let Some(r) = rect_client(hwnd, h) else { continue };
        match defilement::partie_visible(r, vue) {
            None => {
                let _ = SetWindowRgn(h, None, false);
            }
            Some((haut, bas)) => {
                let region = CreateRectRgn(0, haut, r.largeur(), bas);
                if region.is_invalid() {
                    continue;
                }
                // La région appartient au système après un succès.
                if SetWindowRgn(h, Some(region), false) == 0 {
                    let _ = DeleteObject(HGDIOBJ(region.0));
                }
            }
        }
    }
}

/// Cadres des champs (raccourcis, code hexadécimal) au décalage courant.
fn maj_cadres(section: Section, decalage: i32) {
    let mut cadres = CADRES.with(|c| c.get());
    for (i, id) in CADRES_PEINTS.iter().enumerate() {
        if let Some(r) = rect_initial(*id) {
            let dans_section = PAGES[section.index()].contains(id);
            cadres[i] = if dans_section { r.decale(0, -decalage) } else { r };
        }
    }
    CADRES.with(|c| c.set(cadres));
}

/// Barre de défilement : plage, page et position de la section ; masquée
/// si le contenu tient dans la vue.
unsafe fn maj_barre(hwnd: HWND, section: Section, d: &Disposition) {
    let Ok(barre) = GetDlgItem(Some(hwnd), ID_DEFILEMENT) else { return };
    let vue = d.page.hauteur();
    let total = contenu(section, d);
    if total <= vue {
        let _ = ShowWindow(barre, SW_HIDE);
        return;
    }
    let infos = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
        nMin: 0,
        nMax: total - 1,
        nPage: vue.max(1) as u32,
        nPos: DECALAGE.with(|c| c.get()),
        nTrackPos: 0,
    };
    let _ = SetScrollInfo(barre, SB_CTL, &infos, true);
    let _ = ShowWindow(barre, SW_SHOW);
}

/// Changement de section (dans `afficher_section`, peinture suspendue) :
/// l'ancienne section revient au décalage 0, la nouvelle est découpée à la
/// vue et la barre reflète son contenu.
pub(super) unsafe fn changer_section(hwnd: HWND, ancienne: Section, nouvelle: Section) {
    let Some(d) = active() else { return };
    let decalage = DECALAGE.with(|c| c.replace(0));
    deplacer(hwnd, ancienne, decalage);
    decouper(hwnd, nouvelle, d.page);
    maj_cadres(nouvelle, 0);
    maj_barre(hwnd, nouvelle, &d);
}

/// Vrai si une liste déroulante de `section` est dépliée.
unsafe fn liste_depliee(hwnd: HWND, section: Section) -> bool {
    PAGES[section.index()].iter().filter(|id| LISTES.contains(id)).any(|id| {
        GetDlgItem(Some(hwnd), *id)
            .is_ok_and(|h| SendMessageW(h, CB_GETDROPPEDSTATE, None, None).0 != 0)
    })
}

/// Fait défiler la section affichée jusqu'au décalage `voulu` (borné),
/// puis repeint la vue une seule fois. Sans effet tant qu'une liste est
/// dépliée (sa liste, fenêtre séparée, se détacherait de son champ) : vaut
/// pour le clavier, la molette et la barre.
pub(super) unsafe fn defiler(hwnd: HWND, voulu: i32) {
    let Some(d) = active() else { return };
    let section = section_courante();
    if liste_depliee(hwnd, section) {
        return;
    }
    let nouveau = defilement::borner(voulu, d.page.hauteur(), contenu(section, &d));
    let ancien = DECALAGE.with(|c| c.get());
    if nouveau == ancien {
        return;
    }
    deplacer(hwnd, section, ancien - nouveau);
    DECALAGE.with(|c| c.set(nouveau));
    decouper(hwnd, section, d.page);
    maj_cadres(section, nouveau);
    maj_barre(hwnd, section, &d);
    let zone = rect_win(d.page.gonfle(px(4), px(2)));
    let _ = RedrawWindow(
        Some(hwnd),
        Some(&zone),
        None,
        RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
    );
}

/// Molette (`delta` : 120 par cran, positif vers le haut).
pub(super) unsafe fn molette(hwnd: HWND, delta: i32) -> bool {
    let Some(d) = active() else { return false };
    let section = section_courante();
    let total = contenu(section, &d);
    if total <= d.page.hauteur() {
        return false;
    }
    let decalage = DECALAGE.with(|c| c.get());
    defiler(hwnd, defilement::apres_molette(decalage, delta, px(48), d.page.hauteur(), total));
    true
}

/// `WM_VSCROLL` de la barre de défilement (`code` = LOWORD(wParam)).
pub(super) unsafe fn commande_barre(hwnd: HWND, barre: HWND, code: i32) {
    let Some(d) = active() else { return };
    let commande = match code {
        c if c == SB_LINEUP.0 => Commande::LigneHaut,
        c if c == SB_LINEDOWN.0 => Commande::LigneBas,
        c if c == SB_PAGEUP.0 => Commande::PageHaut,
        c if c == SB_PAGEDOWN.0 => Commande::PageBas,
        c if c == SB_TOP.0 => Commande::Debut,
        c if c == SB_BOTTOM.0 => Commande::Fin,
        c if c == SB_THUMBTRACK.0 || c == SB_THUMBPOSITION.0 => {
            let mut infos = SCROLLINFO {
                cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
                fMask: SIF_TRACKPOS,
                ..Default::default()
            };
            if GetScrollInfo(barre, SB_CTL, &mut infos).is_err() {
                return;
            }
            Commande::Position(infos.nTrackPos)
        }
        _ => return,
    };
    let section = section_courante();
    let decalage = DECALAGE.with(|c| c.get());
    let total = contenu(section, &d);
    defiler(hwnd, defilement::apres_commande(decalage, commande, px(24), d.page.hauteur(), total));
}

/// Rend visible le contrôle focalisé s'il appartient à la section affichée :
/// à un CHANGEMENT de focus, avec son libellé et les textes qui le suivent ;
/// sinon (touche sur le même contrôle), le contrôle seul. Appelé après
/// chaque message clavier traité par `IsDialogMessageW` et à la
/// réactivation de la fenêtre.
pub(super) unsafe fn suivre_focus(hwnd: HWND) {
    let Some(d) = active() else { return };
    let focus = GetFocus();
    if focus.0.is_null() || !IsChild(hwnd, focus).as_bool() {
        return;
    }
    let change = DERNIER_FOCUS.with(|f| f.replace(focus.0 as isize)) != focus.0 as isize;
    let section = section_courante();
    let mut id = GetDlgCtrlID(focus);
    if !PAGES[section.index()].contains(&id) {
        match GetParent(focus) {
            Ok(p) if p != hwnd => id = GetDlgCtrlID(p),
            _ => return,
        }
    }
    let blocs = blocs(section, &d);
    let Some(index) = blocs.iter().position(|(i, _)| *i == id) else { return };
    let vue = d.page.hauteur();
    let zone = if change {
        let seuls: Vec<Bloc> = blocs.iter().map(|(_, b)| *b).collect();
        defilement::zone_a_montrer(&seuls, index, vue)
    } else {
        let r = blocs[index].1.rect;
        Some((r.haut, r.bas))
    };
    let Some(zone) = zone else { return };
    let total = contenu(section, &d);
    let decalage = DECALAGE.with(|c| c.get());
    let voulu = defilement::pour_montrer(decalage, vue, total, zone);
    if voulu != decalage {
        defiler(hwnd, voulu);
    }
}

/// Vue de la page si elle défile (découpe des cadres peints par la fenêtre).
pub(super) fn vue_decoupee() -> Option<Rect> {
    active().map(|d| d.page)
}

/// Vrai si le point client `(x, y)` est dans le panneau de droite (molette).
pub(super) fn dans_panneau(x: i32, y: i32) -> bool {
    active().is_some_and(|d| d.contenu.contient(x, y))
}

