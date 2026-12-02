//! Sélecteur de la couleur d'accentuation (v0.8.3, logique pure) : état du
//! choix, géométrie INTÉRIEURE des contrôles maison (roue teinte /
//! saturation, barre de luminosité, grille des favoris), conversions point
//! <-> couleur, touches du clavier et rendu antialiasé des dégradés
//! ([`Toile`], composée par `GdiAlphaBlend` côté Win32).
//!
//! Roue : la teinte est l'angle (0° = rouge à droite, sens trigonométrique :
//! 120° = vert en haut à gauche, 240° = bleu en bas à gauche), la saturation
//! la distance au centre (0 au centre, 1 au bord), à la luminosité (valeur)
//! courante. Barre : luminosité de 1 (en haut) à 0 (en bas), aux teinte et
//! saturation courantes. Le placement des contrôles dans la page est fait
//! par `mise_en_page` (mêmes constantes).

use super::disposition::{echelle, Rect};
use super::vectoriel::{CouleurA, Forme, Toile};
use crate::accent::{Tsv, MAX_FAVORIS};
use crate::apparence::Couleur;

// Dimensions logiques (96 DPI).
/// Diamètre de la roue.
pub const DIAMETRE_ROUE: i32 = 132;
/// Largeur du dégradé de la barre de luminosité.
pub const LARGEUR_BARRE_VALEUR: i32 = 16;
/// Marge intérieure des contrôles : anneau de focus et repères (rayon
/// extérieur 6 px) qui débordent du disque ou du dégradé.
pub const MARGE_FOCUS: i32 = 7;
/// Côté d'une case de favori et écart entre deux cases.
pub const COTE_FAVORI: i32 = 24;
pub const ECART_FAVORIS: i32 = 6;
/// Grille des favoris : 6 colonnes, 2 rangées (= `MAX_FAVORIS`).
pub const COLONNES_FAVORIS: usize = 6;
pub const RANGEES_FAVORIS: usize = MAX_FAVORIS.div_ceil(COLONNES_FAVORIS);

/// Pas du clavier : teinte (degrés), saturation et luminosité (0 à 1).
pub const PAS_TEINTE: f64 = 5.0;
pub const GRAND_PAS_TEINTE: f64 = 30.0;
pub const PAS_SATURATION: f64 = 0.05;
pub const PAS_VALEUR: f64 = 0.05;
pub const GRAND_PAS_VALEUR: f64 = 0.2;

/// État du choix de couleur pendant l'ouverture de la fenêtre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EtatSelecteur {
    /// Position dans la roue et la barre (conservée pour les gris).
    pub tsv: Tsv,
    /// Couleur choisie (celle qui sera enregistrée).
    pub couleur: Couleur,
    /// Vrai : « couleur du thème » (clé vide, suit le thème clair/sombre).
    pub par_defaut: bool,
}

impl EtatSelecteur {
    /// État d'ouverture : couleur enregistrée, sinon couleur du thème.
    pub fn initial(choisie: Option<Couleur>, defaut_theme: Couleur) -> Self {
        let couleur = choisie.unwrap_or(defaut_theme);
        EtatSelecteur { tsv: Tsv::depuis_rvb(couleur, None), couleur, par_defaut: choisie.is_none() }
    }

    /// Nouvelle position (roue, barre, clavier). La couleur suit ; le choix
    /// ne quitte « couleur du thème » que si la couleur change réellement.
    pub fn avec_tsv(self, tsv: Tsv) -> Self {
        let tsv = tsv.bornee();
        let couleur = tsv.rvb();
        EtatSelecteur { tsv, couleur, par_defaut: self.par_defaut && couleur == self.couleur }
    }

    /// Couleur exacte (code hexadécimal, favori) : la position suit, teinte
    /// et saturation conservées si la couleur ne les détermine pas.
    pub fn avec_couleur(self, couleur: Couleur) -> Self {
        EtatSelecteur {
            tsv: Tsv::depuis_rvb(couleur, Some(self.tsv)),
            couleur,
            par_defaut: self.par_defaut && couleur == self.couleur,
        }
    }

    /// « Réinitialiser » : couleur du thème.
    pub fn reinitialise(defaut_theme: Couleur) -> Self {
        Self::initial(None, defaut_theme)
    }

    /// Le thème de la fenêtre a changé : un choix « couleur du thème » suit
    /// le nouvel accent par défaut ; une couleur choisie ne bouge pas.
    pub fn apres_changement_de_theme(self, defaut_theme: Couleur) -> Self {
        if self.par_defaut {
            Self::reinitialise(defaut_theme)
        } else {
            self
        }
    }

    /// Valeur à enregistrer (`None` : couleur du thème).
    pub fn choix(self) -> Option<Couleur> {
        (!self.par_defaut).then_some(self.couleur)
    }
}

/// Touche de navigation reçue par un contrôle du sélecteur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touche {
    Gauche,
    Droite,
    Haut,
    Bas,
    PagePrecedente,
    PageSuivante,
    Debut,
    Fin,
}

/// Roue au clavier : Gauche/Droite = teinte -/+ 5° (Page préc./suiv. :
/// +/- 30°), Haut/Bas = saturation +/- 5 %, Début = saturation 0 (centre),
/// Fin = saturation 100 % (bord).
pub fn touche_roue(t: Tsv, k: Touche) -> Tsv {
    let mut t = t.bornee();
    match k {
        Touche::Gauche => t.teinte -= PAS_TEINTE,
        Touche::Droite => t.teinte += PAS_TEINTE,
        Touche::PagePrecedente => t.teinte += GRAND_PAS_TEINTE,
        Touche::PageSuivante => t.teinte -= GRAND_PAS_TEINTE,
        Touche::Haut => t.saturation += PAS_SATURATION,
        Touche::Bas => t.saturation -= PAS_SATURATION,
        Touche::Debut => t.saturation = 0.0,
        Touche::Fin => t.saturation = 1.0,
    }
    t.bornee()
}

/// Barre au clavier : Haut/Droite = +5 %, Bas/Gauche = -5 %, Page
/// préc./suiv. = +/- 20 %, Début = 100 %, Fin = 0 %.
pub fn touche_valeur(t: Tsv, k: Touche) -> Tsv {
    let mut t = t.bornee();
    match k {
        Touche::Haut | Touche::Droite => t.valeur += PAS_VALEUR,
        Touche::Bas | Touche::Gauche => t.valeur -= PAS_VALEUR,
        Touche::PagePrecedente => t.valeur += GRAND_PAS_VALEUR,
        Touche::PageSuivante => t.valeur -= GRAND_PAS_VALEUR,
        Touche::Debut => t.valeur = 1.0,
        Touche::Fin => t.valeur = 0.0,
    }
    t.bornee()
}

/// Curseur clavier de la grille des favoris (`n` cases remplies) :
/// flèches dans la grille (sans sortir des cases remplies), Début/Fin et
/// Page préc./suiv. = première/dernière.
pub fn deplacer_curseur_favori(index: usize, n: usize, k: Touche) -> usize {
    if n == 0 {
        return 0;
    }
    let i = index.min(n - 1);
    match k {
        Touche::Gauche => i.saturating_sub(1),
        Touche::Droite => (i + 1).min(n - 1),
        Touche::Haut => i.checked_sub(COLONNES_FAVORIS).unwrap_or(i),
        Touche::Bas => {
            if i + COLONNES_FAVORIS < n {
                i + COLONNES_FAVORIS
            } else {
                i
            }
        }
        Touche::Debut | Touche::PagePrecedente => 0,
        Touche::Fin | Touche::PageSuivante => n - 1,
    }
}

/// Disque de la roue dans un contrôle (pixels relatifs au contrôle).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Disque {
    pub cx: f32,
    pub cy: f32,
    pub rayon: f32,
}

/// Disque de la roue dans un contrôle `l` x `h` : centré, marge de focus
/// autour.
pub fn disque_roue(l: i32, h: i32, dpi: u32) -> Disque {
    let marge = echelle(MARGE_FOCUS, dpi) as f32;
    let cote = (l.min(h) as f32 - 2.0 * marge).max(2.0);
    Disque { cx: l as f32 / 2.0, cy: h as f32 / 2.0, rayon: cote / 2.0 }
}

impl Disque {
    /// Teinte et saturation au point `(x, y)` (hors du disque : ramené au
    /// bord) ; la luminosité et, au centre exact, la teinte de `precedent`
    /// sont conservées.
    pub fn tsv_au_point(&self, x: f32, y: f32, precedent: Tsv) -> Tsv {
        let (dx, dy) = (x - self.cx, y - self.cy);
        let d = (dx * dx + dy * dy).sqrt();
        let teinte = if d < 0.5 { precedent.teinte } else { (-dy as f64).atan2(dx as f64).to_degrees() };
        Tsv { teinte, saturation: (d / self.rayon.max(1.0)) as f64, valeur: precedent.valeur }.bornee()
    }

    /// Point de la roue d'une teinte et d'une saturation.
    pub fn point_de(&self, t: Tsv) -> (f32, f32) {
        let t = t.bornee();
        let angle = t.teinte.to_radians();
        let r = t.saturation * self.rayon as f64;
        (self.cx + (r * angle.cos()) as f32, self.cy - (r * angle.sin()) as f32)
    }
}

/// Rendu de la roue (contrôle `l` x `h`) à la luminosité `valeur` : chaque
/// pixel prend la couleur de son centre, le bord du disque est antialiasé.
pub fn rendre_roue(l: u32, h: u32, disque: &Disque, valeur: f64) -> Toile {
    let valeur = valeur.clamp(0.0, 1.0);
    Toile::depuis_pixels(l, h, |x, y| {
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let (dx, dy) = (px - disque.cx, py - disque.cy);
        let d = (dx * dx + dy * dy).sqrt();
        let couverture = (disque.rayon - d + 0.5).clamp(0.0, 1.0);
        if couverture <= 0.0 {
            return (CouleurA { r: 0, g: 0, b: 0, a: 0 }, 0.0);
        }
        let teinte = (-dy as f64).atan2(dx as f64).to_degrees();
        let saturation = (d / disque.rayon.max(1.0)) as f64;
        (CouleurA::opaque(Tsv { teinte, saturation, valeur }.bornee().rvb()), couverture)
    })
}

/// Zone du dégradé de la barre de luminosité dans un contrôle `l` x `h`
/// (marge de focus autour, largeur du dégradé centrée).
pub fn zone_barre(l: i32, h: i32, dpi: u32) -> Rect {
    let marge = echelle(MARGE_FOCUS, dpi);
    let largeur = echelle(LARGEUR_BARRE_VALEUR, dpi).min(l - 2 * marge).max(1);
    let gauche = (l - largeur) / 2;
    Rect::new(gauche, marge, gauche + largeur, (h - marge).max(marge + 1))
}

/// Luminosité au point d'ordonnée `y` (1 en haut, 0 en bas, bornée).
pub fn valeur_au_point(zone: Rect, y: i32) -> f64 {
    let h = (zone.hauteur() - 1).max(1) as f64;
    (1.0 - (y - zone.haut) as f64 / h).clamp(0.0, 1.0)
}

/// Ordonnée du repère d'une luminosité.
pub fn y_de_valeur(zone: Rect, valeur: f64) -> i32 {
    let h = (zone.hauteur() - 1).max(1) as f64;
    zone.haut + ((1.0 - valeur.clamp(0.0, 1.0)) * h).round() as i32
}

/// Rendu du dégradé de luminosité (contrôle `l` x `h`, coins arrondis de
/// `rayon` px) aux teinte et saturation de `t`.
pub fn rendre_barre(l: u32, h: u32, zone: Rect, t: Tsv, rayon: f32) -> Toile {
    let forme = Forme::RectArrondi {
        x0: zone.gauche as f32,
        y0: zone.haut as f32,
        x1: zone.droite as f32,
        y1: zone.bas as f32,
        rayon,
    };
    let t = t.bornee();
    Toile::depuis_pixels(l, h, |x, y| {
        let centre = super::vectoriel::pt(x as f32 + 0.5, y as f32 + 0.5);
        let couverture = forme.couverture(centre);
        if couverture <= 0.0 {
            return (CouleurA { r: 0, g: 0, b: 0, a: 0 }, 0.0);
        }
        let valeur = valeur_au_point(zone, y as i32);
        (CouleurA::opaque(Tsv { valeur, ..t }.rvb()), couverture)
    })
}

/// Largeur et hauteur du contrôle des favoris (grille + marges de focus).
pub fn taille_grille(dpi: u32) -> (i32, i32) {
    let e = |v| echelle(v, dpi);
    let l = COLONNES_FAVORIS as i32 * e(COTE_FAVORI) + (COLONNES_FAVORIS as i32 - 1) * e(ECART_FAVORIS);
    let h = RANGEES_FAVORIS as i32 * e(COTE_FAVORI) + (RANGEES_FAVORIS as i32 - 1) * e(ECART_FAVORIS);
    (l + 2 * e(MARGE_FOCUS), h + 2 * e(MARGE_FOCUS))
}

/// Cases de la grille des favoris (relatives au contrôle), dans l'ordre.
pub fn cases_favoris(dpi: u32) -> [Rect; MAX_FAVORIS] {
    let e = |v| echelle(v, dpi);
    let (c, ecart, marge) = (e(COTE_FAVORI), e(ECART_FAVORIS), e(MARGE_FOCUS));
    let mut cases = [Rect::default(); MAX_FAVORIS];
    for (i, case) in cases.iter_mut().enumerate() {
        let (col, rang) = ((i % COLONNES_FAVORIS) as i32, (i / COLONNES_FAVORIS) as i32);
        let x = marge + col * (c + ecart);
        let y = marge + rang * (c + ecart);
        *case = Rect::new(x, y, x + c, y + c);
    }
    cases
}

/// Favori (parmi les `n` cases remplies) sous le point `(x, y)`.
pub fn favori_au_point(dpi: u32, n: usize, x: i32, y: i32) -> Option<usize> {
    cases_favoris(dpi).iter().take(n.min(MAX_FAVORIS)).position(|r| r.contient(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DPIS: [u32; 4] = [96, 120, 144, 192];

    fn tsv(teinte: f64, saturation: f64, valeur: f64) -> Tsv {
        Tsv { teinte, saturation, valeur }
    }

    #[test]
    fn etat_initial_et_choix() {
        let defaut = Couleur::hex(0x4CC2FF);
        let e = EtatSelecteur::initial(None, defaut);
        assert!(e.par_defaut);
        assert_eq!((e.couleur, e.choix()), (defaut, None));
        let c = Couleur::hex(0xE81123);
        let e = EtatSelecteur::initial(Some(c), defaut);
        assert!(!e.par_defaut);
        assert_eq!(e.choix(), Some(c));
        assert_eq!(e.tsv.rvb(), c);
    }

    #[test]
    fn etat_transitions() {
        let defaut = Couleur::hex(0x4CC2FF);
        let e = EtatSelecteur::initial(None, defaut);
        // Même position : reste « couleur du thème ».
        assert!(e.avec_tsv(e.tsv).par_defaut);
        assert!(e.avec_couleur(defaut).par_defaut);
        // Couleur différente : personnalisée.
        let f = e.avec_tsv(touche_roue(e.tsv, Touche::Droite));
        assert!(!f.par_defaut && f.couleur != defaut);
        assert_eq!(f.choix(), Some(f.couleur));
        let g = f.avec_couleur(Couleur::hex(0x777777));
        assert_eq!(g.couleur, Couleur::hex(0x777777));
        // Gris : teinte conservée (la roue ne saute pas).
        assert_eq!(g.tsv.teinte, f.tsv.teinte);
        // Réinitialiser et changement de thème.
        let clair = Couleur::hex(0x0078D4);
        assert_eq!(g.apres_changement_de_theme(clair), g);
        let r = EtatSelecteur::reinitialise(defaut);
        assert!(r.par_defaut);
        let r2 = r.apres_changement_de_theme(clair);
        assert!(r2.par_defaut && r2.couleur == clair && r2.choix().is_none());
    }

    #[test]
    fn clavier_roue_et_barre() {
        let t = tsv(355.0, 0.98, 0.5);
        let d = touche_roue(t, Touche::Droite);
        assert!((d.teinte - 0.0).abs() < 1e-9, "{}", d.teinte);
        assert!((touche_roue(tsv(2.0, 0.5, 0.5), Touche::Gauche).teinte - 357.0).abs() < 1e-9);
        assert_eq!(touche_roue(t, Touche::Haut).saturation, 1.0);
        assert_eq!(touche_roue(tsv(0.0, 0.02, 1.0), Touche::Bas).saturation, 0.0);
        assert_eq!(touche_roue(t, Touche::Debut).saturation, 0.0);
        assert_eq!(touche_roue(t, Touche::Fin).saturation, 1.0);
        assert!((touche_roue(tsv(10.0, 1.0, 1.0), Touche::PagePrecedente).teinte - 40.0).abs() < 1e-9);
        // La valeur ne change pas dans la roue, ni teinte/saturation dans la barre.
        for k in [Touche::Gauche, Touche::Droite, Touche::Haut, Touche::Bas, Touche::PageSuivante] {
            assert_eq!(touche_roue(t, k).valeur, 0.5);
            let v = touche_valeur(t, k);
            assert_eq!((v.teinte, v.saturation), (355.0, 0.98));
        }
        assert!((touche_valeur(t, Touche::Haut).valeur - 0.55).abs() < 1e-9);
        assert!((touche_valeur(t, Touche::Gauche).valeur - 0.45).abs() < 1e-9);
        assert_eq!(touche_valeur(tsv(0.0, 0.0, 0.9), Touche::PagePrecedente).valeur, 1.0);
        assert_eq!(touche_valeur(t, Touche::Fin).valeur, 0.0);
        assert_eq!(touche_valeur(t, Touche::Debut).valeur, 1.0);
    }

    #[test]
    fn clavier_favoris() {
        assert_eq!(deplacer_curseur_favori(3, 0, Touche::Droite), 0);
        assert_eq!(deplacer_curseur_favori(0, 5, Touche::Gauche), 0);
        assert_eq!(deplacer_curseur_favori(4, 5, Touche::Droite), 4);
        assert_eq!(deplacer_curseur_favori(1, 12, Touche::Bas), 7);
        assert_eq!(deplacer_curseur_favori(1, 7, Touche::Bas), 1);
        assert_eq!(deplacer_curseur_favori(7, 12, Touche::Haut), 1);
        assert_eq!(deplacer_curseur_favori(2, 12, Touche::Haut), 2);
        assert_eq!(deplacer_curseur_favori(9, 4, Touche::Gauche), 2);
        assert_eq!(deplacer_curseur_favori(5, 9, Touche::Fin), 8);
        assert_eq!(deplacer_curseur_favori(5, 9, Touche::PagePrecedente), 0);
    }

    #[test]
    fn roue_point_et_couleur() {
        for dpi in DPIS {
            let c = echelle(DIAMETRE_ROUE + 2 * MARGE_FOCUS, dpi);
            let d = disque_roue(c, c, dpi);
            assert!((d.rayon * 2.0 - echelle(DIAMETRE_ROUE, dpi) as f32).abs() <= 1.0);
            let base = tsv(123.0, 0.4, 0.7);
            // Centre : teinte conservée, saturation nulle.
            let t = d.tsv_au_point(d.cx, d.cy, base);
            assert_eq!((t.teinte, t.saturation, t.valeur), (123.0, 0.0, 0.7));
            // Droite = rouge (0°), haut = 90°, gauche = 180°, bas = 270°.
            let t = d.tsv_au_point(d.cx + d.rayon, d.cy, base);
            assert!(t.teinte.abs() < 1e-6 && (t.saturation - 1.0).abs() < 1e-6);
            assert!((d.tsv_au_point(d.cx, d.cy - d.rayon / 2.0, base).teinte - 90.0).abs() < 1e-6);
            assert!((d.tsv_au_point(d.cx - 10.0, d.cy, base).teinte - 180.0).abs() < 1e-6);
            assert!((d.tsv_au_point(d.cx, d.cy + 10.0, base).teinte - 270.0).abs() < 1e-6);
            // Hors du disque : bord.
            assert_eq!(d.tsv_au_point(d.cx + 5.0 * d.rayon, d.cy, base).saturation, 1.0);
            // Aller-retour point <-> couleur.
            for (h, s) in [(0.0, 1.0), (45.0, 0.5), (200.0, 0.8), (300.0, 0.2)] {
                let (x, y) = d.point_de(tsv(h, s, 0.6));
                let t = d.tsv_au_point(x, y, base);
                assert!((t.teinte - h).abs() < 1e-3 && (t.saturation - s).abs() < 1e-3, "{h} {s} -> {t:?}");
                assert_eq!(t.valeur, 0.7);
            }
        }
    }

    #[test]
    fn rendu_roue() {
        let c = 140;
        let d = disque_roue(c, c, 96);
        let t = rendre_roue(c as u32, c as u32, &d, 1.0);
        assert_eq!((t.largeur(), t.hauteur()), (140, 140));
        // Coins transparents, centre blanc (saturation 0), bord droit rouge.
        assert_eq!(t.pixel(0, 0), Some([0, 0, 0, 0]));
        assert_eq!(t.pixel(70, 70).map(|p| p[3]), Some(255));
        let p = t.pixel(70, 70).expect("centre");
        assert!(p[0] > 245 && p[1] > 245 && p[2] > 245, "{p:?}");
        let x = (d.cx + d.rayon - 2.0) as u32;
        let p = t.pixel(x, 69).expect("bord droit");
        assert!(p[2] > 240 && p[1] < 40 && p[0] < 40, "{p:?}");
        // Haut-gauche (120°) vert-ish : g dominant. Bas-gauche (240°) bleu.
        let (gx, gy) = d.point_de(tsv(120.0, 0.9, 1.0));
        let p = t.pixel(gx as u32, gy as u32).expect("vert");
        assert!(p[1] > p[0] && p[1] > p[2], "{p:?}");
        let (bx, by) = d.point_de(tsv(240.0, 0.9, 1.0));
        let p = t.pixel(bx as u32, by as u32).expect("bleu");
        assert!(p[0] > p[1] && p[0] > p[2], "{p:?}");
        // Bord antialiasé : des pixels partiellement couverts existent.
        assert!(t.octets().chunks(4).any(|p| p[3] > 0 && p[3] < 255));
        // Aire ≈ π r².
        let aire: f32 = t.octets().iter().skip(3).step_by(4).map(|a| *a as f32 / 255.0).sum();
        let attendu = std::f32::consts::PI * d.rayon * d.rayon;
        assert!((aire - attendu).abs() < attendu * 0.01, "{aire} {attendu}");
        // Luminosité 0 : disque noir opaque.
        let noir = rendre_roue(c as u32, c as u32, &d, 0.0);
        assert_eq!(noir.pixel(70, 70), Some([0, 0, 0, 255]));
    }

    #[test]
    fn barre_valeur() {
        for dpi in DPIS {
            // Même largeur de contrôle que `mise_en_page` (parties arrondies séparément).
            let l = echelle(LARGEUR_BARRE_VALEUR, dpi) + 2 * echelle(MARGE_FOCUS, dpi);
            let h = echelle(140, dpi);
            let z = zone_barre(l, h, dpi);
            assert!(z.gauche >= 0 && z.droite <= l && z.haut >= 0 && z.bas <= h);
            assert_eq!(z.largeur(), echelle(LARGEUR_BARRE_VALEUR, dpi));
            assert_eq!(valeur_au_point(z, z.haut), 1.0);
            assert_eq!(valeur_au_point(z, z.bas - 1), 0.0);
            assert_eq!(valeur_au_point(z, -50), 1.0);
            assert_eq!(valeur_au_point(z, h + 50), 0.0);
            for v in [0.0, 0.25, 0.5, 1.0] {
                let y = y_de_valeur(z, v);
                assert!((valeur_au_point(z, y) - v).abs() < 0.01, "{dpi} {v}");
            }
        }
        let z = zone_barre(24, 140, 96);
        let t = rendre_barre(24, 140, z, tsv(0.0, 1.0, 0.3), 4.0);
        // Haut : rouge vif ; bas : noir ; hors zone : transparent.
        let haut = t.pixel(12, (z.haut + 6) as u32).expect("haut");
        assert!(haut[2] > 230 && haut[0] < 10, "{haut:?}");
        let bas = t.pixel(12, (z.bas - 6) as u32).expect("bas");
        assert!(bas[2] < 20, "{bas:?}");
        assert_eq!(t.pixel(0, 70), Some([0, 0, 0, 0]));
    }

    #[test]
    fn grille_favoris() {
        for dpi in DPIS {
            let (l, h) = taille_grille(dpi);
            let cases = cases_favoris(dpi);
            let controle = Rect::new(0, 0, l, h);
            for (i, a) in cases.iter().enumerate() {
                assert!(controle.englobe(a), "{dpi} {i}");
                assert_eq!(a.largeur(), echelle(COTE_FAVORI, dpi));
                for b in &cases[i + 1..] {
                    assert!(!a.intersecte(b));
                }
            }
            // Marge de focus autour de la grille.
            assert!(cases[0].gauche >= echelle(MARGE_FOCUS, dpi));
            assert!(cases[MAX_FAVORIS - 1].bas <= h - echelle(MARGE_FOCUS, dpi));
            let centre = |r: Rect| ((r.gauche + r.droite) / 2, (r.haut + r.bas) / 2);
            let (x, y) = centre(cases[7]);
            assert_eq!(favori_au_point(dpi, 12, x, y), Some(7));
            assert_eq!(favori_au_point(dpi, 7, x, y), None);
            assert_eq!(favori_au_point(dpi, 12, 0, 0), None);
        }
        assert_eq!(COLONNES_FAVORIS * RANGEES_FAVORIS, MAX_FAVORIS);
    }
}
