//! Dessin GDI de la fenêtre de paramètres (v0.7.0) : DPI, polices, ressources
//! du thème (palette + pinceaux), double tampon, rendu des toiles vectorielles
//! (`GdiAlphaBlend`) et contrôles owner-draw (interrupteurs, case à cocher,
//! boutons Tester / Valider / Fermer).
//!
//! Durée de vie des objets GDI :
//! - polices : créées à l'ouverture de la fenêtre ([`initialiser_polices`]),
//!   détruites à `WM_NCDESTROY` (après les contrôles qui les utilisent) ;
//! - pinceaux du thème ([`Ressources`]) : créés à l'ouverture et à chaque
//!   changement de thème ; les anciens ne sont détruits qu'APRÈS
//!   l'installation des nouveaux (aucun contrôle ne garde un pinceau renvoyé
//!   par `WM_CTLCOLOR*` au-delà de sa peinture) ; détruits à `WM_NCDESTROY` ;
//! - objets temporaires (DIB, DC mémoire) : RAII ([`Dib`]), chaque
//!   `SelectObject` est annulé avant la destruction.
//!
//! État : `Cell` de valeurs `Copy` uniquement (aucun `RefCell`) : aucun
//! emprunt n'est tenu pendant un appel Win32, donc aucune réentrance
//! possible (messages reçus pendant `CreateWindowExW`, `SendMessageW`…).

use std::cell::Cell;

use windows::Win32::Foundation::{COLORREF, HWND, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontIndirectW, CreateSolidBrush,
    DeleteDC, DeleteObject, DrawTextW, FillRect, GdiAlphaBlend, GdiFlush, GetStockObject,
    GetSysColorBrush, GetTextExtentPoint32W, GetTextMetricsW, SelectObject, SetBkMode,
    SetDCBrushColor, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, BLENDFUNCTION, COLOR_WINDOW, DC_BRUSH, DEFAULT_GUI_FONT, DIB_RGB_COLORS,
    DRAW_TEXT_FORMAT, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_EXPANDTABS, DT_LEFT,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, FW_SEMIBOLD, HBITMAP, HBRUSH, HDC,
    HFONT, HGDIOBJ, SRCCOPY, TEXTMETRICW, TRANSPARENT,
};
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, GetWindowTextW, SendMessageW, SystemParametersInfoW, GWLP_USERDATA,
    NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    UISF_HIDEFOCUS, WM_QUERYUISTATE,
};

use super::disposition::Rect;
use super::icones::{self, Icone};
use super::ids::ID_CASE_LANCER;
use super::mise_en_page::{
    Genre, Mesureur, COTE_CASE, ECART_CASE, ECART_PILULE, HAUTEUR_PILULE, LARGEUR_PILULE,
    RETRAIT_BASCULE,
};
use super::vectoriel::{CouleurA, Forme, Toile};
use crate::apparence::{self, Couleur, Palette, Theme};
use crate::logging;

thread_local! {
    /// DPI utilisé pour la mise à l'échelle (DPI système).
    pub(super) static DPI: Cell<u32> = const { Cell::new(96) };
    /// Polices de la fenêtre (None = fermée : police de stock).
    static POLICES: Cell<Option<Polices>> = const { Cell::new(None) };
    /// Thème courant : palette et pinceaux (None = fermée).
    static RESSOURCES: Cell<Option<Ressources>> = const { Cell::new(None) };
}

/// Met une dimension logique (96 DPI) à l'échelle du DPI système.
pub(super) fn px(valeur: i32) -> i32 {
    let dpi = DPI.with(|d| d.get()).max(96) as i32;
    (valeur * dpi + 48) / 96
}

/// Épaisseur d'un trait fin (1 px logique, au moins 1 px).
pub(super) fn trait_fin() -> i32 {
    px(1).max(1)
}

/// COLORREF d'une couleur de la palette.
pub(super) fn cref(c: Couleur) -> COLORREF {
    COLORREF(c.colorref())
}

pub(super) fn rect_win(r: Rect) -> RECT {
    RECT { left: r.gauche, top: r.haut, right: r.droite, bottom: r.bas }
}

pub(super) fn rect_de(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

/// Chaîne large sans NUL final (DrawTextW, GetTextExtentPoint32W).
fn utf16(texte: &str) -> Vec<u16> {
    texte.encode_utf16().collect()
}

fn objet(h: impl Into<*mut core::ffi::c_void>) -> HGDIOBJ {
    HGDIOBJ(h.into())
}

// ---------------------------------------------------------------------------
// Polices
// ---------------------------------------------------------------------------

/// Police créée (ou de stock si la création a échoué : à ne pas détruire).
#[derive(Clone, Copy)]
pub(super) struct Police {
    pub(super) h: HFONT,
    possedee: bool,
}

/// Polices de la fenêtre et hauteurs de ligne mesurées.
#[derive(Clone, Copy)]
pub(super) struct Polices {
    /// Police des messages du système (Segoe UI sous Windows 11).
    pub(super) normale: Police,
    /// Normale soulignée (liens survolés / au focus).
    pub(super) soulignee: Police,
    /// Titre de section (x 5/3, semi-gras).
    pub(super) titre: Police,
    /// Nom « RustPiz » du menu (x 4/3, semi-gras).
    pub(super) marque: Police,
    /// Nom dans « À propos » (x 7/3, semi-gras).
    pub(super) grande: Police,
    pub(super) ligne: i32,
    pub(super) ligne_titre: i32,
    pub(super) ligne_grande: i32,
}

fn police_stock() -> Police {
    Police { h: unsafe { HFONT(GetStockObject(DEFAULT_GUI_FONT).0) }, possedee: false }
}

/// Hauteur de ligne (`tmHeight`) d'une police.
unsafe fn hauteur_ligne(police: HFONT) -> i32 {
    let hdc = CreateCompatibleDC(None);
    if hdc.0.is_null() {
        return px(16);
    }
    let ancienne = SelectObject(hdc, objet(police.0));
    let mut tm = TEXTMETRICW::default();
    let h = if GetTextMetricsW(hdc, &mut tm).as_bool() { tm.tmHeight } else { px(16) };
    let _ = SelectObject(hdc, ancienne);
    let _ = DeleteDC(hdc);
    h.max(1)
}

/// Crée les polices de la fenêtre (police des messages du système et
/// dérivées), en remplaçant d'éventuelles anciennes.
pub(super) unsafe fn initialiser_polices() {
    liberer_polices();
    let mut metriques = NONCLIENTMETRICSW {
        cbSize: std::mem::size_of::<NONCLIENTMETRICSW>() as u32,
        ..Default::default()
    };
    let base = match SystemParametersInfoW(
        SPI_GETNONCLIENTMETRICS,
        metriques.cbSize,
        Some(&mut metriques as *mut NONCLIENTMETRICSW as *mut core::ffi::c_void),
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
    ) {
        Ok(()) => Some(metriques.lfMessageFont),
        Err(e) => {
            logging::avertir(&format!(
                "Paramètres : police système indisponible ({e}), police par défaut utilisée."
            ));
            None
        }
    };
    let creer = |echelle: Option<(i32, i32)>, souligne: bool| -> Police {
        let Some(mut lf) = base else { return police_stock() };
        if let Some((num, den)) = echelle {
            lf.lfHeight = lf.lfHeight * num / den;
            lf.lfWeight = FW_SEMIBOLD.0 as i32;
        }
        if souligne {
            lf.lfUnderline = 1;
        }
        let h = CreateFontIndirectW(&lf);
        if h.0.is_null() {
            logging::avertir("Paramètres : création d'une police impossible (police par défaut).");
            police_stock()
        } else {
            Police { h, possedee: true }
        }
    };
    let normale = creer(None, false);
    let soulignee = creer(None, true);
    let titre = creer(Some((5, 3)), false);
    let marque = creer(Some((4, 3)), false);
    let grande = creer(Some((7, 3)), false);
    let polices = Polices {
        normale,
        soulignee,
        titre,
        marque,
        grande,
        ligne: hauteur_ligne(normale.h),
        ligne_titre: hauteur_ligne(titre.h),
        ligne_grande: hauteur_ligne(grande.h),
    };
    POLICES.with(|p| p.set(Some(polices)));
}

/// Polices courantes (police de stock si la fenêtre est fermée).
pub(super) fn polices() -> Polices {
    POLICES.with(|p| p.get()).unwrap_or_else(|| {
        let s = police_stock();
        Polices {
            normale: s,
            soulignee: s,
            titre: s,
            marque: s,
            grande: s,
            ligne: px(16),
            ligne_titre: px(27),
            ligne_grande: px(38),
        }
    })
}

/// Police normale des contrôles (WM_SETFONT).
pub(super) fn police() -> HFONT {
    polices().normale.h
}

/// Détruit les polices créées (fermeture de la fenêtre).
pub(super) unsafe fn liberer_polices() {
    if let Some(p) = POLICES.with(|c| c.take()) {
        for police in [p.normale, p.soulignee, p.titre, p.marque, p.grande] {
            if police.possedee {
                let _ = DeleteObject(objet(police.h.0));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Ressources du thème
// ---------------------------------------------------------------------------

/// Palette et pinceaux d'un thème (et de la couleur d'accentuation, v0.8.3).
#[derive(Clone, Copy)]
pub(super) struct Ressources {
    pub(super) theme: Theme,
    /// Couleur d'accentuation choisie (`None` : celle du thème).
    pub(super) accent: Option<Couleur>,
    pub(super) palette: Palette,
    contenu: HBRUSH,
    champ: HBRUSH,
}

/// Fond demandé à [`pinceau`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Fond {
    Contenu,
    Champ,
}

/// Crée la palette et les pinceaux de `theme` recolorée avec `accent`
/// (`None` si un pinceau n'a pas pu être créé : rien n'est laissé alloué).
/// Les pinceaux ne dépendent que des fonds (l'accent n'en crée aucun).
pub(super) unsafe fn creer_ressources(theme: Theme, accent: Option<Couleur>) -> Option<Ressources> {
    let palette = apparence::palette_accentuee(theme, accent);
    let pinceaux = [
        CreateSolidBrush(cref(palette.fond_contenu)),
        CreateSolidBrush(cref(palette.fond_champ)),
    ];
    if pinceaux.iter().any(|p| p.0.is_null()) {
        for p in pinceaux.iter().filter(|p| !p.0.is_null()) {
            let _ = DeleteObject(objet(p.0));
        }
        return None;
    }
    Some(Ressources { theme, accent, palette, contenu: pinceaux[0], champ: pinceaux[1] })
}

unsafe fn detruire_ressources(r: Ressources) {
    for p in [r.contenu, r.champ] {
        let _ = DeleteObject(objet(p.0));
    }
}

/// Installe `r` et détruit les ressources précédentes (APRÈS l'installation).
pub(super) unsafe fn installer_ressources(r: Ressources) {
    if let Some(ancienne) = RESSOURCES.with(|c| c.replace(Some(r))) {
        detruire_ressources(ancienne);
    }
}

/// Détruit les ressources du thème (fermeture de la fenêtre).
pub(super) unsafe fn liberer_ressources() {
    if let Some(ancienne) = RESSOURCES.with(|c| c.take()) {
        detruire_ressources(ancienne);
    }
}

/// Thème installé (None si aucun).
pub(super) fn theme_courant() -> Option<Theme> {
    RESSOURCES.with(|c| c.get()).map(|r| r.theme)
}

/// Thème et couleur d'accentuation installés (None si aucun).
pub(super) fn apparence_courante() -> Option<(Theme, Option<Couleur>)> {
    RESSOURCES.with(|c| c.get()).map(|r| (r.theme, r.accent))
}

/// Palette courante (claire si aucune ressource n'a pu être créée).
pub(super) fn palette() -> Palette {
    RESSOURCES
        .with(|c| c.get())
        .map(|r| r.palette)
        .unwrap_or_else(|| apparence::palette(Theme::Clair))
}

/// Pinceau d'un fond (pinceau système si les ressources manquent ; un
/// pinceau système ne doit jamais être détruit, ce qui n'est pas fait ici).
pub(super) fn pinceau(fond: Fond) -> HBRUSH {
    match RESSOURCES.with(|c| c.get()) {
        Some(r) => match fond {
            Fond::Contenu => r.contenu,
            Fond::Champ => r.champ,
        },
        None => unsafe { GetSysColorBrush(COLOR_WINDOW) },
    }
}

/// Vrai si le thème courant est sombre.
pub(super) fn sombre() -> bool {
    theme_courant() == Some(Theme::Sombre)
}

// ---------------------------------------------------------------------------
// Double tampon et toiles
// ---------------------------------------------------------------------------

/// DIB 32 bpp « top-down » sélectionnée dans un DC mémoire (double tampon,
/// source des toiles vectorielles). Tout est libéré au Drop.
pub(super) struct Dib {
    pub(super) hdc: HDC,
    bitmap: HBITMAP,
    ancien: HGDIOBJ,
    bits: *mut u8,
    pub(super) largeur: i32,
    pub(super) hauteur: i32,
}

impl Dib {
    /// Nouvelle image `largeur` x `hauteur` (None si taille nulle ou échec GDI).
    pub(super) unsafe fn new(largeur: i32, hauteur: i32) -> Option<Dib> {
        if largeur <= 0 || hauteur <= 0 {
            return None;
        }
        let hdc = CreateCompatibleDC(None);
        if hdc.0.is_null() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: largeur,
                biHeight: -hauteur,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bitmap = match CreateDIBSection(Some(hdc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(b) if !b.0.is_null() && !bits.is_null() => b,
            Ok(b) => {
                if !b.0.is_null() {
                    let _ = DeleteObject(objet(b.0));
                }
                let _ = DeleteDC(hdc);
                return None;
            }
            Err(_) => {
                let _ = DeleteDC(hdc);
                return None;
            }
        };
        let ancien = SelectObject(hdc, objet(bitmap.0));
        Some(Dib { hdc, bitmap, ancien, bits: bits as *mut u8, largeur, hauteur })
    }

    /// Copie la toile (mêmes dimensions) dans les pixels de l'image.
    unsafe fn charger(&mut self, toile: &Toile) {
        let n = self.largeur as usize * self.hauteur as usize * 4;
        if toile.octets().len() != n {
            return;
        }
        let _ = GdiFlush();
        std::ptr::copy_nonoverlapping(toile.octets().as_ptr(), self.bits, n);
    }

    /// Copie l'image (opaque) dans `cible` en `(x, y)`.
    pub(super) unsafe fn copier(&self, cible: HDC, x: i32, y: i32) {
        let _ = BitBlt(cible, x, y, self.largeur, self.hauteur, Some(self.hdc), 0, 0, SRCCOPY);
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.hdc, self.ancien);
            let _ = DeleteObject(objet(self.bitmap.0));
            let _ = DeleteDC(self.hdc);
        }
    }
}

/// Compose une toile (BGRA prémultiplié) sur `hdc` en `(x, y)`.
pub(super) unsafe fn peindre_toile(hdc: HDC, toile: &Toile, x: i32, y: i32) {
    let (l, h) = (toile.largeur() as i32, toile.hauteur() as i32);
    let Some(mut dib) = Dib::new(l, h) else { return };
    dib.charger(toile);
    let melange = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let _ = GdiAlphaBlend(hdc, x, y, l, h, dib.hdc, 0, 0, l, h, melange);
}

/// Remplit un rectangle (pinceau DC : aucun objet créé).
pub(super) unsafe fn remplir(hdc: HDC, r: Rect, c: Couleur) {
    if r.largeur() <= 0 || r.hauteur() <= 0 {
        return;
    }
    let _ = SetDCBrushColor(hdc, cref(c));
    let _ = FillRect(hdc, &rect_win(r), HBRUSH(GetStockObject(DC_BRUSH).0));
}

/// Rectangle arrondi plein antialiasé.
pub(super) unsafe fn arrondi(hdc: HDC, r: Rect, rayon: i32, c: CouleurA) {
    if r.largeur() <= 0 || r.hauteur() <= 0 {
        return;
    }
    let mut t = Toile::new(r.largeur() as u32, r.hauteur() as u32);
    t.remplir(&[forme_arrondie(r.largeur(), r.hauteur(), 0.0, rayon as f32)], c);
    peindre_toile(hdc, &t, r.gauche, r.haut);
}

/// Contour arrondi antialiasé d'`epaisseur` px, à l'intérieur de `r`.
pub(super) unsafe fn anneau(hdc: HDC, r: Rect, rayon: i32, epaisseur: i32, c: CouleurA) {
    if r.largeur() <= 0 || r.hauteur() <= 0 {
        return;
    }
    let mut t = Toile::new(r.largeur() as u32, r.hauteur() as u32);
    t.remplir(&[contour_arrondi(r.largeur(), r.hauteur(), rayon as f32, epaisseur as f32)], c);
    peindre_toile(hdc, &t, r.gauche, r.haut);
}

/// Rectangle arrondi couvrant `[retrait, l - retrait] x [retrait, h - retrait]`.
pub(super) fn forme_arrondie(l: i32, h: i32, retrait: f32, rayon: f32) -> Forme {
    Forme::RectArrondi {
        x0: retrait,
        y0: retrait,
        x1: l as f32 - retrait,
        y1: h as f32 - retrait,
        rayon,
    }
}

/// Bande d'`epaisseur` px le long du bord intérieur d'un rectangle arrondi.
pub(super) fn contour_arrondi(l: i32, h: i32, rayon: f32, epaisseur: f32) -> Forme {
    Forme::Contour {
        forme: Box::new(forme_arrondie(l, h, epaisseur / 2.0, (rayon - epaisseur / 2.0).max(0.0))),
        epaisseur,
    }
}

/// Partie de `forme` sous la droite `y = haut` (trait d'accent du bas d'un champ).
pub(super) fn bas_de(forme: Forme, haut: f32) -> Forme {
    Forme::Intersection(Box::new(forme), Box::new(Forme::DemiPlan { a: 0.0, b: -1.0, c: haut }))
}

/// Icône recolorée composée sur `hdc` dans le carré `zone`.
pub(super) unsafe fn icone(hdc: HDC, icone: Icone, zone: Rect, c: Couleur) {
    let t = icones::dessiner(icone, zone.largeur().max(0) as u32, CouleurA::opaque(c));
    peindre_toile(hdc, &t, zone.gauche, zone.haut);
}

// ---------------------------------------------------------------------------
// Texte
// ---------------------------------------------------------------------------

/// Écrit `texte` dans `r` (fond transparent, préfixes « & » ignorés).
pub(super) unsafe fn ecrire(hdc: HDC, texte: &str, r: Rect, c: Couleur, police: HFONT, format: DRAW_TEXT_FORMAT) {
    if texte.is_empty() || r.largeur() <= 0 {
        return;
    }
    let mut t = utf16(texte);
    let ancienne = SelectObject(hdc, objet(police.0));
    let _ = SetBkMode(hdc, TRANSPARENT);
    let _ = SetTextColor(hdc, cref(c));
    let mut rc = rect_win(r);
    let _ = DrawTextW(hdc, &mut t, &mut rc, format | DT_NOPREFIX);
    let _ = SelectObject(hdc, ancienne);
}

/// Format d'une ligne centrée verticalement.
pub(super) const UNE_LIGNE: DRAW_TEXT_FORMAT =
    DRAW_TEXT_FORMAT(DT_SINGLELINE.0 | DT_VCENTER.0 | DT_END_ELLIPSIS.0 | DT_LEFT.0);
/// Format d'une ligne centrée dans les deux sens.
pub(super) const CENTRE: DRAW_TEXT_FORMAT =
    DRAW_TEXT_FORMAT(DT_SINGLELINE.0 | DT_VCENTER.0 | DT_CENTER.0 | DT_END_ELLIPSIS.0);

/// Largeur d'un texte sur une ligne dans `police`.
pub(super) unsafe fn largeur_texte(hdc: HDC, police: HFONT, texte: &str) -> i32 {
    if texte.is_empty() {
        return 0;
    }
    let t = utf16(texte);
    let ancienne = SelectObject(hdc, objet(police.0));
    let mut taille = SIZE::default();
    let ok = GetTextExtentPoint32W(hdc, &t, &mut taille).as_bool();
    let _ = SelectObject(hdc, ancienne);
    if ok {
        taille.cx
    } else {
        texte.chars().count() as i32 * px(7)
    }
}

/// Mesureur des pages (police réelle, DC mémoire).
pub(super) struct MesureurGdi {
    hdc: HDC,
    polices: Polices,
}

impl MesureurGdi {
    pub(super) unsafe fn new() -> Option<Self> {
        let hdc = CreateCompatibleDC(None);
        if hdc.0.is_null() {
            return None;
        }
        Some(MesureurGdi { hdc, polices: polices() })
    }
}

impl Drop for MesureurGdi {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.hdc);
        }
    }
}

impl Mesureur for MesureurGdi {
    fn ligne(&self) -> i32 {
        self.polices.ligne
    }

    fn largeur(&self, texte: &str) -> i32 {
        unsafe { largeur_texte(self.hdc, self.polices.normale.h, texte) }
    }

    fn hauteur(&self, texte: &str, largeur: i32) -> i32 {
        if texte.is_empty() {
            return self.polices.ligne;
        }
        unsafe {
            let mut t = utf16(texte);
            let ancienne = SelectObject(self.hdc, objet(self.polices.normale.h.0));
            let mut rc = RECT { left: 0, top: 0, right: largeur.max(1), bottom: 0 };
            let h = DrawTextW(
                self.hdc,
                &mut t,
                &mut rc,
                DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX | DT_EXPANDTABS,
            );
            let _ = SelectObject(self.hdc, ancienne);
            (rc.bottom - rc.top).max(h).max(self.polices.ligne)
        }
    }

    fn ligne_grande(&self) -> i32 {
        self.polices.ligne_grande
    }

    fn largeur_grande(&self, texte: &str) -> i32 {
        unsafe { largeur_texte(self.hdc, self.polices.grande.h, texte) }
    }
}

/// Mesures de secours (DC indisponible) : estimation prudente de Segoe UI.
pub(super) struct MesureurSecours;

impl Mesureur for MesureurSecours {
    fn ligne(&self) -> i32 {
        px(16)
    }
    fn largeur(&self, texte: &str) -> i32 {
        texte.chars().count() as i32 * px(7)
    }
    fn hauteur(&self, texte: &str, largeur: i32) -> i32 {
        let l = self.largeur(texte);
        let lignes = (l + largeur.max(1) - 1) / largeur.max(1) + texte.matches('\n').count() as i32;
        lignes.max(1) * self.ligne()
    }
    fn ligne_grande(&self) -> i32 {
        px(38)
    }
    fn largeur_grande(&self, texte: &str) -> i32 {
        texte.chars().count() as i32 * px(18)
    }
}

/// Vrai si les indicateurs de focus clavier sont affichés dans `hwnd`
/// (`UISF_HIDEFOCUS` absent : l'utilisateur a navigué au clavier).
pub(super) unsafe fn focus_visible(hwnd: HWND) -> bool {
    (SendMessageW(hwnd, WM_QUERYUISTATE, None, None).0 as u32) & UISF_HIDEFOCUS == 0
}

/// Texte d'une fenêtre (255 caractères au plus).
pub(super) unsafe fn texte_fenetre(hwnd: HWND) -> String {
    let mut tampon = [0u16; 256];
    let n = GetWindowTextW(hwnd, &mut tampon).clamp(0, 255) as usize;
    String::from_utf16_lossy(&tampon[..n])
}

// ---------------------------------------------------------------------------
// Contrôles owner-draw
// ---------------------------------------------------------------------------

/// Bits de `GWLP_USERDATA` d'une bascule ou d'un bouton.
pub(super) const BIT_ACTIF: isize = 1;
pub(super) const BIT_TOUCHE: isize = 2;
pub(super) const BIT_SURVOL: isize = 4;

/// Toile d'un interrupteur (pilule) `l` x `h`.
fn toile_interrupteur(l: i32, h: i32, actif: bool, survol: bool, p: &Palette) -> Toile {
    let mut t = Toile::new(l as u32, h as u32);
    let (lf, hf) = (l as f32, h as f32);
    let rayon = hf / 2.0;
    let fin = trait_fin() as f32;
    if actif {
        let fond = if survol { p.accent_survol } else { p.accent };
        t.remplir(&[forme_arrondie(l, h, 0.0, rayon)], CouleurA::opaque(fond));
        let r = hf * if survol { 0.35 } else { 0.3 };
        let centre = super::vectoriel::pt(lf - rayon, rayon);
        t.remplir(&[Forme::Disque { centre, rayon: r }], CouleurA::opaque(p.pastille_on));
    } else {
        let fond = if survol { p.fond_survol } else { p.fond_champ };
        t.remplir(&[forme_arrondie(l, h, 0.0, rayon)], CouleurA::opaque(fond));
        t.remplir(&[contour_arrondi(l, h, rayon, fin)], CouleurA::opaque(p.pastille_off));
        let r = hf * if survol { 0.3 } else { 0.25 };
        let centre = super::vectoriel::pt(rayon, rayon);
        t.remplir(&[Forme::Disque { centre, rayon: r }], CouleurA::opaque(p.pastille_off));
    }
    t
}

/// Toile d'une case à cocher `c` x `c`.
fn toile_case(c: i32, actif: bool, survol: bool, p: &Palette) -> Toile {
    let mut t = Toile::new(c as u32, c as u32);
    let rayon = px(4) as f32;
    if actif {
        let fond = if survol { p.accent_survol } else { p.accent };
        t.remplir(&[forme_arrondie(c, c, 0.0, rayon)], CouleurA::opaque(fond));
        for calque in icones::formes(Icone::Coche, c as u32) {
            t.remplir(&calque.formes, CouleurA::opaque(p.texte_sur_accent).attenuee(calque.opacite));
        }
    } else {
        let fond = if survol { p.fond_survol } else { p.fond_champ };
        t.remplir(&[forme_arrondie(c, c, 0.0, rayon)], CouleurA::opaque(fond));
        t.remplir(&[contour_arrondi(c, c, rayon, trait_fin() as f32)], CouleurA::opaque(p.pastille_off));
    }
    t
}

/// Dessine une bascule (interrupteur, ou case pour « Lancer au démarrage ») :
/// dessin antialiasé, libellé, anneau de focus (navigation clavier).
pub(super) unsafe fn dessiner_bascule(d: &DRAWITEMSTRUCT) {
    let zone = rect_de(d.rcItem);
    let (l, h) = (zone.largeur(), zone.hauteur());
    let Some(tampon) = Dib::new(l, h) else { return };
    let p = palette();
    let bits = GetWindowLongPtrW(d.hwndItem, GWLP_USERDATA);
    let actif = bits & BIT_ACTIF != 0;
    let survol = bits & BIT_SURVOL != 0;
    let inactif = d.itemState.0 & ODS_DISABLED.0 != 0;
    remplir(tampon.hdc, Rect::new(0, 0, l, h), p.fond_contenu);

    let genre = if d.CtlID as i32 == ID_CASE_LANCER { Genre::Case } else { Genre::Interrupteur };
    let (dl, dh, ecart) = match genre {
        Genre::Case => (px(COTE_CASE), px(COTE_CASE), px(ECART_CASE)),
        _ => (px(LARGEUR_PILULE), px(HAUTEUR_PILULE), px(ECART_PILULE)),
    };
    let x0 = px(RETRAIT_BASCULE);
    let y0 = (h - dh) / 2;
    let toile = match genre {
        Genre::Case => toile_case(dl, actif, survol, &p),
        _ => toile_interrupteur(dl, dh, actif, survol, &p),
    };
    peindre_toile(tampon.hdc, &toile, x0, y0);

    let texte = texte_fenetre(d.hwndItem);
    let police = polices().normale.h;
    let couleur = if inactif { p.texte_desactive } else { p.texte };
    let zone_texte = Rect::new(x0 + dl + ecart, 0, l - px(RETRAIT_BASCULE), h);
    ecrire(tampon.hdc, &texte, zone_texte, couleur, police, UNE_LIGNE);

    if d.itemState.0 & ODS_FOCUS.0 != 0 && d.itemState.0 & ODS_NOFOCUSRECT.0 == 0 {
        let fin_texte = (zone_texte.gauche + largeur_texte(tampon.hdc, police, &texte) + px(4)).min(l);
        let r = Rect::new(px(1), px(2), fin_texte.max(x0 + dl + px(3)), h - px(2));
        anneau(tampon.hdc, r, px(4), px(2).max(2), CouleurA::opaque(p.focus));
    }
    tampon.copier(d.hDC, d.rcItem.left, d.rcItem.top);
}

/// Dessine un bouton (Tester / Valider / Fermer, boutons du sélecteur de
/// couleur) ; `primaire` : Valider
/// (bouton par défaut), sur fond d'accent.
pub(super) unsafe fn dessiner_bouton(d: &DRAWITEMSTRUCT, primaire: bool) {
    let zone = rect_de(d.rcItem);
    let (l, h) = (zone.largeur(), zone.hauteur());
    let Some(tampon) = Dib::new(l, h) else { return };
    let p = palette();
    let survol = GetWindowLongPtrW(d.hwndItem, GWLP_USERDATA) & BIT_SURVOL != 0;
    let presse = d.itemState.0 & ODS_SELECTED.0 != 0;
    remplir(tampon.hdc, Rect::new(0, 0, l, h), p.fond_contenu);
    let rayon = px(4);
    let corps = Rect::new(0, 0, l, h);
    let (fond, texte_c, bord) = if primaire {
        let fond = if presse {
            p.accent_presse
        } else if survol {
            p.accent_survol
        } else {
            p.accent
        };
        (fond, p.texte_sur_accent, None)
    } else {
        let fond = if presse {
            p.fond_selection
        } else if survol {
            p.fond_survol
        } else {
            p.fond_champ
        };
        (fond, p.texte, Some(if survol { p.bord_survol } else { p.bord }))
    };
    arrondi(tampon.hdc, corps, rayon, CouleurA::opaque(fond));
    if let Some(b) = bord {
        anneau(tampon.hdc, corps, rayon, trait_fin(), CouleurA::opaque(b));
    }
    let texte = texte_fenetre(d.hwndItem);
    ecrire(tampon.hdc, &texte, corps, texte_c, polices().normale.h, CENTRE);
    if d.itemState.0 & ODS_FOCUS.0 != 0 && d.itemState.0 & ODS_NOFOCUSRECT.0 == 0 {
        let couleur = if primaire { p.texte_sur_accent } else { p.focus };
        let r = corps.gonfle(-px(2), -px(2));
        anneau(tampon.hdc, r, px(3), px(2).max(2), CouleurA::opaque(couleur));
    }
    tampon.copier(d.hDC, d.rcItem.left, d.rcItem.top);
}
