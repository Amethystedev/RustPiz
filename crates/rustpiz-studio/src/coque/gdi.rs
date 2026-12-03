//! Outils GDI de la coque : polices (par DPI), pinceaux et palette (par
//! thème), image en mémoire (double tampon et source des toiles BGRA
//! prémultipliées), dessin des commandes de texte des rendus purs.
//!
//! Durée de vie des objets GDI (aucune fuite) :
//! - polices : créées pour le DPI de la fenêtre ([`installer_polices`]),
//!   recréées à `WM_DPICHANGED` (les anciennes détruites APRÈS que les
//!   contrôles ont reçu les nouvelles), détruites à `WM_DESTROY` ;
//! - pinceaux du thème : créés au démarrage et à chaque changement de
//!   thème, les anciens détruits après installation des nouveaux, détruits
//!   à `WM_DESTROY` ;
//! - images en mémoire ([`Dib`]) : une par vue dessinée, gardée en cache
//!   tant que la taille ne change pas, libérée (RAII) à la destruction de la
//!   vue ; chaque `SelectObject` est annulé avant destruction.

use std::cell::Cell;

use rustpiz_studio::apparence::{palette_accentuee, Couleur, Palette, Theme};
use rustpiz_studio::geometrie::Rect;
use rustpiz_studio::texte::{AlignH, AlignV, CommandeTexte, TaillePolice};
use rustpiz_studio::vectoriel::Toile;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontIndirectW, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, FillRect,
    GdiAlphaBlend, GdiFlush, GetStockObject, GetTextMetricsW, SelectObject, SetBkMode, SetDCBrushColor, SetTextColor, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, CLEARTYPE_QUALITY, DC_BRUSH, DEFAULT_GUI_FONT, DIB_RGB_COLORS,
    DRAW_TEXT_FORMAT, DT_BOTTOM, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_TOP,
    DT_VCENTER, DT_WORDBREAK, FW_NORMAL, FW_SEMIBOLD, HBITMAP, HBRUSH, HDC, HFONT, HGDIOBJ, LOGFONTW, SRCCOPY, TEXTMETRICW,
    TRANSPARENT,
};
use windows::Win32::UI::HiDpi::SystemParametersInfoForDpi;
use windows::Win32::UI::WindowsAndMessaging::{NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS};

pub(crate) fn objet(h: impl Into<*mut core::ffi::c_void>) -> HGDIOBJ {
    HGDIOBJ(h.into())
}

pub(crate) fn cref(c: Couleur) -> COLORREF {
    COLORREF(c.colorref())
}

pub(crate) fn rect_win(r: Rect) -> RECT {
    RECT { left: r.gauche, top: r.haut, right: r.droite, bottom: r.bas }
}

pub(crate) fn rect_de(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

/// Longueur logique (96 DPI) au DPI `dpi`.
pub(crate) fn px(logique: i32, dpi: u32) -> i32 {
    let dpi = if dpi == 0 { 96 } else { dpi } as i64;
    ((logique as i64 * dpi + 48) / 96) as i32
}

// ---------------------------------------------------------------------------
// Polices
// ---------------------------------------------------------------------------

/// Polices de la fenêtre pour un DPI donné.
#[derive(Clone, Copy)]
pub(crate) struct Polices {
    pub dpi: u32,
    /// Police de l'interface (police des messages du système au DPI).
    pub interface: HFONT,
    pub interface_gras: HFONT,
    pub petite: HFONT,
    pub petite_gras: HFONT,
    pub normale: HFONT,
    pub normale_gras: HFONT,
    pub titre: HFONT,
    pub titre_gras: HFONT,
    /// Police à chasse fixe (texte du shader).
    pub code: HFONT,
    /// Hauteur d'une ligne de la police de l'interface (px).
    pub ligne: i32,
}

thread_local! {
    static POLICES: Cell<Option<Polices>> = const { Cell::new(None) };
    static PINCEAUX: Cell<Option<Pinceaux>> = const { Cell::new(None) };
}

fn police_stock() -> HFONT {
    unsafe { HFONT(GetStockObject(DEFAULT_GUI_FONT).0) }
}

/// Hauteur de ligne (`tmHeight`) d'une police.
unsafe fn hauteur_ligne(police: HFONT, defaut: i32) -> i32 {
    let hdc = CreateCompatibleDC(None);
    if hdc.0.is_null() {
        return defaut;
    }
    let ancienne = SelectObject(hdc, objet(police.0));
    let mut tm = TEXTMETRICW::default();
    let h = if GetTextMetricsW(hdc, &mut tm).as_bool() { tm.tmHeight } else { defaut };
    let _ = SelectObject(hdc, ancienne);
    let _ = DeleteDC(hdc);
    h.max(1)
}

/// Hauteur de ligne d'une police (`defaut` si elle ne peut être mesurée).
pub(crate) unsafe fn hauteur_police(police: HFONT, defaut: i32) -> i32 {
    hauteur_ligne(police, defaut)
}

/// Police décrite (Segoe UI par défaut), ou police de stock si la création
/// échoue (jamais détruite : voir [`liberer_polices`]).
unsafe fn creer(base: &LOGFONTW, hauteur_px: Option<i32>, gras: bool, visage: Option<&str>) -> HFONT {
    let mut lf = *base;
    if let Some(h) = hauteur_px {
        lf.lfHeight = -h.max(1);
    }
    lf.lfWeight = if gras { FW_SEMIBOLD.0 as i32 } else { FW_NORMAL.0 as i32 };
    lf.lfQuality = CLEARTYPE_QUALITY;
    if let Some(v) = visage {
        lf.lfFaceName = [0; 32];
        for (i, c) in v.encode_utf16().take(31).enumerate() {
            lf.lfFaceName[i] = c;
        }
    }
    let h = CreateFontIndirectW(&lf);
    if h.0.is_null() {
        police_stock()
    } else {
        h
    }
}

/// Crée les polices du DPI `dpi` et les installe ; renvoie les anciennes (à
/// détruire par [`detruire_polices`] APRÈS que les contrôles ont reçu les
/// nouvelles).
pub(crate) unsafe fn installer_polices(dpi: u32) -> Option<Polices> {
    let dpi = if dpi == 0 { 96 } else { dpi };
    let mut metriques = NONCLIENTMETRICSW { cbSize: std::mem::size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
    let base = match SystemParametersInfoForDpi(
        SPI_GETNONCLIENTMETRICS.0,
        metriques.cbSize,
        Some(&mut metriques as *mut NONCLIENTMETRICSW as *mut core::ffi::c_void),
        0,
        dpi,
    ) {
        Ok(()) => metriques.lfMessageFont,
        Err(_) => {
            // Repli : Segoe UI 9 points au DPI.
            let mut lf = LOGFONTW { lfHeight: -px(12, dpi), ..Default::default() };
            for (i, c) in "Segoe UI".encode_utf16().enumerate() {
                lf.lfFaceName[i] = c;
            }
            lf
        }
    };
    let taille = |t: TaillePolice| px(t.hauteur_logique().round() as i32, dpi);
    let interface = creer(&base, None, false, None);
    let p = Polices {
        dpi,
        interface,
        interface_gras: creer(&base, None, true, None),
        petite: creer(&base, Some(taille(TaillePolice::Petite)), false, None),
        petite_gras: creer(&base, Some(taille(TaillePolice::Petite)), true, None),
        normale: creer(&base, Some(taille(TaillePolice::Normale)), false, None),
        normale_gras: creer(&base, Some(taille(TaillePolice::Normale)), true, None),
        titre: creer(&base, Some(taille(TaillePolice::Titre)), false, None),
        titre_gras: creer(&base, Some(taille(TaillePolice::Titre)), true, None),
        code: creer(&base, Some(px(13, dpi)), false, Some("Consolas")),
        ligne: hauteur_ligne(interface, px(16, dpi)),
    };
    POLICES.with(|c| c.replace(Some(p)))
}

/// Détruit des polices (sauf la police de stock).
pub(crate) unsafe fn detruire_polices(p: Polices) {
    let stock = police_stock();
    let toutes = [
        p.interface,
        p.interface_gras,
        p.petite,
        p.petite_gras,
        p.normale,
        p.normale_gras,
        p.titre,
        p.titre_gras,
        p.code,
    ];
    for (i, h) in toutes.iter().enumerate() {
        // Une même police n'est jamais détruite deux fois.
        if h.0 != stock.0 && !toutes[..i].iter().any(|x| x.0 == h.0) {
            let _ = DeleteObject(objet(h.0));
        }
    }
}

/// Polices courantes (police de stock partout si aucune).
pub(crate) fn polices() -> Polices {
    POLICES.with(|c| c.get()).unwrap_or_else(|| {
        let s = police_stock();
        Polices {
            dpi: 96,
            interface: s,
            interface_gras: s,
            petite: s,
            petite_gras: s,
            normale: s,
            normale_gras: s,
            titre: s,
            titre_gras: s,
            code: s,
            ligne: 16,
        }
    })
}

/// Détruit les polices installées (fermeture).
pub(crate) unsafe fn liberer_polices() {
    if let Some(p) = POLICES.with(|c| c.take()) {
        detruire_polices(p);
    }
}

fn police_de(t: TaillePolice, gras: bool) -> HFONT {
    let p = polices();
    match (t, gras) {
        (TaillePolice::Petite, false) => p.petite,
        (TaillePolice::Petite, true) => p.petite_gras,
        (TaillePolice::Normale, false) => p.normale,
        (TaillePolice::Normale, true) => p.normale_gras,
        (TaillePolice::Titre, false) => p.titre,
        (TaillePolice::Titre, true) => p.titre_gras,
    }
}

// ---------------------------------------------------------------------------
// Pinceaux et palette
// ---------------------------------------------------------------------------

/// Palette et pinceaux d'un thème (et d'une couleur d'accentuation).
#[derive(Clone, Copy)]
pub(crate) struct Pinceaux {
    pub palette: Palette,
    pub barre: HBRUSH,
    pub champ: HBRUSH,
}

/// Fond demandé à [`pinceau`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fond {
    Barre,
    Champ,
}

/// Crée et installe les pinceaux d'un thème (les anciens sont détruits
/// APRÈS). Faux si la création échoue (anciens conservés).
pub(crate) unsafe fn installer_pinceaux(theme: Theme, accent: Option<Couleur>) -> bool {
    let palette = palette_accentuee(theme, accent);
    let p = [CreateSolidBrush(cref(palette.fond_barre)), CreateSolidBrush(cref(palette.fond_champ))];
    if p.iter().any(|b| b.0.is_null()) {
        for b in p.iter().filter(|b| !b.0.is_null()) {
            let _ = DeleteObject(objet(b.0));
        }
        return false;
    }
    let nouveaux = Pinceaux { palette, barre: p[0], champ: p[1] };
    if let Some(anciens) = PINCEAUX.with(|c| c.replace(Some(nouveaux))) {
        detruire_pinceaux(anciens);
    }
    true
}

unsafe fn detruire_pinceaux(p: Pinceaux) {
    for b in [p.barre, p.champ] {
        let _ = DeleteObject(objet(b.0));
    }
}

/// Détruit les pinceaux installés (fermeture).
pub(crate) unsafe fn liberer_pinceaux() {
    if let Some(p) = PINCEAUX.with(|c| c.take()) {
        detruire_pinceaux(p);
    }
}

/// Palette courante (claire par défaut).
pub(crate) fn palette() -> Palette {
    PINCEAUX.with(|c| c.get()).map(|p| p.palette).unwrap_or_else(|| palette_accentuee(Theme::Clair, None))
}

/// Pinceau d'un fond (pinceau de stock « DC » si absent : jamais détruit).
pub(crate) fn pinceau(fond: Fond) -> HBRUSH {
    match PINCEAUX.with(|c| c.get()) {
        Some(p) => match fond {
            Fond::Barre => p.barre,
            Fond::Champ => p.champ,
        },
        None => unsafe { HBRUSH(GetStockObject(DC_BRUSH).0) },
    }
}

// ---------------------------------------------------------------------------
// Images en mémoire
// ---------------------------------------------------------------------------

/// DIB 32 bpp « top-down » sélectionnée dans un DC mémoire. Tout est libéré
/// au `Drop`.
pub(crate) struct Dib {
    pub hdc: HDC,
    bitmap: HBITMAP,
    ancien: HGDIOBJ,
    bits: *mut u8,
    pub largeur: i32,
    pub hauteur: i32,
}

impl Dib {
    /// Nouvelle image (None si taille nulle, trop grande ou échec GDI).
    pub unsafe fn new(largeur: i32, hauteur: i32) -> Option<Dib> {
        if largeur <= 0 || hauteur <= 0 || largeur as i64 * hauteur as i64 > 64_000_000 {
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

    /// Image du cache `slot` aux dimensions voulues (recréée si elles
    /// changent).
    pub unsafe fn assurer(slot: &mut Option<Dib>, largeur: i32, hauteur: i32) -> Option<&mut Dib> {
        let bonne = slot.as_ref().is_some_and(|d| d.largeur == largeur && d.hauteur == hauteur);
        if !bonne {
            *slot = None;
            *slot = Dib::new(largeur, hauteur);
        }
        slot.as_mut()
    }

    /// Copie une toile en `(x, y)` (pixels BGRA écrits tels quels, sans
    /// mélange : pour un fond opaque).
    pub unsafe fn charger(&mut self, toile: &Toile, x: i32, y: i32) {
        let (tl, th) = (toile.largeur() as i32, toile.hauteur() as i32);
        let _ = GdiFlush();
        let src = toile.octets();
        for ligne in 0..th {
            let yy = y + ligne;
            if yy < 0 || yy >= self.hauteur {
                continue;
            }
            let x0 = x.max(0);
            let x1 = (x + tl).min(self.largeur);
            if x1 <= x0 {
                continue;
            }
            let n = (x1 - x0) as usize * 4;
            let s = ((ligne * tl + (x0 - x)) * 4) as usize;
            let d = ((yy * self.largeur + x0) * 4) as usize;
            if s + n <= src.len() {
                std::ptr::copy_nonoverlapping(src.as_ptr().add(s), self.bits.add(d), n);
            }
        }
    }

    /// Copie l'image (opaque) dans `cible` en `(x, y)`.
    pub unsafe fn copier(&self, cible: HDC, x: i32, y: i32) {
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

/// Compose une toile (BGRA prémultiplié, avec transparence) sur `hdc` par
/// `GdiAlphaBlend`, via l'image en cache `cache` (recréée seulement si la
/// taille change : aucune allocation GDI par image pendant la lecture).
pub(crate) unsafe fn composer_toile(hdc: HDC, toile: &Toile, x: i32, y: i32, cache: &mut Option<Dib>) {
    let (l, h) = (toile.largeur() as i32, toile.hauteur() as i32);
    let Some(dib) = Dib::assurer(cache, l, h) else { return };
    dib.charger(toile, 0, 0);
    let melange = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    let _ = GdiAlphaBlend(hdc, x, y, l, h, dib.hdc, 0, 0, l, h, melange);
}

/// Remplit un rectangle (pinceau DC : aucun objet créé).
pub(crate) unsafe fn remplir(hdc: HDC, r: Rect, c: Couleur) {
    if r.est_vide() {
        return;
    }
    let _ = SetDCBrushColor(hdc, cref(c));
    let _ = FillRect(hdc, &rect_win(r), HBRUSH(GetStockObject(DC_BRUSH).0));
}

/// Cadre de `epaisseur` px à l'intérieur de `r`.
pub(crate) unsafe fn cadre(hdc: HDC, r: Rect, epaisseur: i32, c: Couleur) {
    let e = epaisseur.max(1).min(r.largeur() / 2).min(r.hauteur() / 2);
    if e <= 0 {
        return;
    }
    remplir(hdc, Rect::new(r.gauche, r.haut, r.droite, r.haut + e), c);
    remplir(hdc, Rect::new(r.gauche, r.bas - e, r.droite, r.bas), c);
    remplir(hdc, Rect::new(r.gauche, r.haut + e, r.gauche + e, r.bas - e), c);
    remplir(hdc, Rect::new(r.droite - e, r.haut + e, r.droite, r.bas - e), c);
}

/// Écrit un texte dans `r` (police `police`, format `format`).
pub(crate) unsafe fn ecrire(hdc: HDC, texte: &str, r: Rect, couleur: Couleur, police: HFONT, format: DRAW_TEXT_FORMAT) {
    if r.est_vide() || texte.is_empty() {
        return;
    }
    let mut t: Vec<u16> = texte.encode_utf16().collect();
    let mut rc = rect_win(r);
    let ancienne = SelectObject(hdc, objet(police.0));
    let _ = SetBkMode(hdc, TRANSPARENT);
    let _ = SetTextColor(hdc, cref(couleur));
    let _ = DrawTextW(hdc, &mut t, &mut rc, format | DT_NOPREFIX);
    let _ = SelectObject(hdc, ancienne);
}

/// Format d'une ligne (centrée verticalement, points de suspension).
pub(crate) const UNE_LIGNE: DRAW_TEXT_FORMAT = DRAW_TEXT_FORMAT(DT_SINGLELINE.0 | DT_VCENTER.0 | DT_END_ELLIPSIS.0 | DT_LEFT.0);
pub(crate) const UNE_LIGNE_CENTREE: DRAW_TEXT_FORMAT = DRAW_TEXT_FORMAT(DT_SINGLELINE.0 | DT_VCENTER.0 | DT_END_ELLIPSIS.0 | DT_CENTER.0);

/// Dessine les commandes de texte d'un rendu pur, décalées de `(dx, dy)`.
pub(crate) unsafe fn dessiner_textes(hdc: HDC, textes: &[CommandeTexte], dx: i32, dy: i32) {
    const GRAND: i32 = 1 << 20;
    for c in textes {
        let police = police_de(c.taille, c.gras);
        let (x, y) = (c.x + dx, c.y + dy);
        let l = c.largeur_max.unwrap_or(GRAND).max(0);
        let (gauche, droite, fh) = match c.align_h {
            AlignH::Gauche => (x, x.saturating_add(l), DT_LEFT),
            AlignH::Centre => (x.saturating_sub(l / 2), x.saturating_add(l / 2), DT_CENTER),
            AlignH::Droite => (x.saturating_sub(l), x, DT_RIGHT),
        };
        let h = (polices().ligne * 2).max(8);
        let (haut, bas, fv) = match c.align_v {
            AlignV::Haut => (y, y + h, DT_TOP),
            AlignV::Milieu => (y - h / 2, y + h / 2, DT_VCENTER),
            AlignV::Bas => (y - h, y, DT_BOTTOM),
        };
        let format = DRAW_TEXT_FORMAT(DT_SINGLELINE.0 | DT_END_ELLIPSIS.0 | fh.0 | fv.0);
        ecrire(hdc, &c.texte, Rect::new(gauche, haut, droite, bas), c.couleur, police, format);
    }
}

/// Nombre de lignes de `texte` coupé à la largeur `largeur` avec la police
/// de l'interface (au moins 1 ; 0 pour un texte vide).
pub(crate) unsafe fn lignes(texte: &str, largeur: i32) -> i32 {
    if texte.is_empty() {
        return 0;
    }
    let p = polices();
    let hdc = CreateCompatibleDC(None);
    if hdc.0.is_null() {
        return 1;
    }
    let ancienne = SelectObject(hdc, objet(p.interface.0));
    let mut t: Vec<u16> = texte.encode_utf16().collect();
    let mut rc = RECT { left: 0, top: 0, right: largeur.max(1), bottom: 0 };
    let h = DrawTextW(hdc, &mut t, &mut rc, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
    let _ = SelectObject(hdc, ancienne);
    let _ = DeleteDC(hdc);
    ((h + p.ligne - 1) / p.ligne.max(1)).clamp(1, 40)
}

