//! Icônes au trait du menu latéral et logo de RustPiz (v0.7.0, logique
//! pure), dessinées par le rastériseur maison [`super::vectoriel`].
//!
//! Choix : dessin vectoriel antialiasé fait maison plutôt que la police
//! Segoe Fluent Icons (épaisseur du trait réglable, logo dessiné avec le
//! même moteur, résultat testable hors de Windows) ou GDI+ (FFI, non
//! testable). Les icônes sont décrites sur une grille de 24 unités (trait
//! de 1,75 unité, bouts ronds), mises à l'échelle de la taille demandée :
//! nettes à tout DPI et recolorables (une seule couleur, opacités relatives
//! par calque : gris / accent, clair / sombre).

use super::vectoriel::{pt, CouleurA, Forme, Point, Toile};
use crate::apparence::Couleur;

/// Icônes disponibles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icone {
    /// Calques superposés (transparence).
    Transparence,
    /// Fenêtre aux bords ondulés (Jelly).
    Jelly,
    /// Étincelles (effets d'ouverture / fermeture).
    Effets,
    /// Écran avec sa barre des tâches.
    Barre,
    /// Aperçu au-dessus de la barre (miniatures).
    Miniatures,
    /// Engrenage (options).
    Options,
    /// « i » cerclé (à propos).
    APropos,
    /// Chevron vers le bas (listes déroulantes).
    Chevron,
    /// Coche (case à cocher).
    Coche,
}

impl Icone {
    /// Toutes les icônes (tests).
    #[cfg(test)]
    pub const TOUTES: [Icone; 9] = [
        Icone::Transparence,
        Icone::Jelly,
        Icone::Effets,
        Icone::Barre,
        Icone::Miniatures,
        Icone::Options,
        Icone::APropos,
        Icone::Chevron,
        Icone::Coche,
    ];
}

/// Groupe de formes peint en une passe avec une opacité relative.
#[derive(Debug, Clone, PartialEq)]
pub struct Calque {
    pub formes: Vec<Forme>,
    /// Opacité relative (0 à 1) appliquée à la couleur de l'icône.
    pub opacite: f32,
}

/// Taille de la grille de dessin des icônes.
const GRILLE: f32 = 24.0;
/// Épaisseur du trait sur la grille.
const TRAIT: f32 = 1.75;
/// Épaisseur minimale du trait en pixels (lisibilité aux petites tailles).
const TRAIT_MIN_PX: f32 = 1.25;

/// Convertisseur grille -> pixels.
#[derive(Clone, Copy)]
struct Echelle {
    s: f32,
    trait_px: f32,
}

impl Echelle {
    fn new(taille_px: u32) -> Self {
        let s = taille_px as f32 / GRILLE;
        Echelle { s, trait_px: (TRAIT * s).max(TRAIT_MIN_PX) }
    }

    fn p(&self, x: f32, y: f32) -> Point {
        pt(x * self.s, y * self.s)
    }

    fn v(&self, v: f32) -> f32 {
        v * self.s
    }

    /// Ligne brisée au trait standard.
    fn trait_(&self, points: &[(f32, f32)], ferme: bool) -> Forme {
        Forme::Trait {
            points: points.iter().map(|&(x, y)| self.p(x, y)).collect(),
            epaisseur: self.trait_px,
            ferme,
        }
    }

    /// Contour d'un rectangle arrondi au trait standard.
    fn cadre(&self, x0: f32, y0: f32, x1: f32, y1: f32, rayon: f32) -> Forme {
        Forme::Contour { forme: Box::new(self.rect(x0, y0, x1, y1, rayon)), epaisseur: self.trait_px }
    }

    /// Rectangle arrondi plein.
    fn rect(&self, x0: f32, y0: f32, x1: f32, y1: f32, rayon: f32) -> Forme {
        Forme::RectArrondi {
            x0: self.v(x0),
            y0: self.v(y0),
            x1: self.v(x1),
            y1: self.v(y1),
            rayon: self.v(rayon),
        }
    }

    fn disque(&self, x: f32, y: f32, rayon: f32) -> Forme {
        Forme::Disque { centre: self.p(x, y), rayon: self.v(rayon) }
    }

    fn anneau(&self, x: f32, y: f32, rayon: f32) -> Forme {
        Forme::Anneau { centre: self.p(x, y), rayon: self.v(rayon), epaisseur: self.trait_px }
    }
}

fn calque(formes: Vec<Forme>, opacite: f32) -> Calque {
    Calque { formes, opacite }
}

/// Points d'une courbe de Bézier quadratique (extrémités comprises sauf
/// `a`, pour enchaîner les morceaux).
fn bezier2(a: (f32, f32), c: (f32, f32), b: (f32, f32), pas: usize, sortie: &mut Vec<(f32, f32)>) {
    for k in 1..=pas {
        let t = k as f32 / pas as f32;
        let u = 1.0 - t;
        sortie.push((
            u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0,
            u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1,
        ));
    }
}

/// Étoile à quatre branches aux côtés incurvés (centre, rayon des pointes,
/// rayon du creux), en points de grille.
fn etoile4(cx: f32, cy: f32, r: f32, creux: f32) -> Vec<(f32, f32)> {
    let pointes = [(cx, cy - r), (cx + r, cy), (cx, cy + r), (cx - r, cy)];
    let mut points = vec![pointes[0]];
    for i in 0..4 {
        let a = pointes[i];
        let b = pointes[(i + 1) % 4];
        // Point de contrôle vers le centre, sur la bissectrice.
        let mx = (a.0 + b.0) / 2.0 - cx;
        let my = (a.1 + b.1) / 2.0 - cy;
        let n = (mx * mx + my * my).sqrt().max(1e-3);
        let c = (cx + mx / n * creux, cy + my / n * creux);
        bezier2(a, c, b, 8, &mut points);
    }
    points.pop(); // la dernière pointe = la première (trait fermé)
    points
}

/// Calques de l'icône pour une toile de `taille_px` x `taille_px`.
pub fn formes(icone: Icone, taille_px: u32) -> Vec<Calque> {
    let e = Echelle::new(taille_px);
    match icone {
        Icone::Transparence => vec![
            // Calque arrière (tracé), calque avant translucide par-dessus.
            calque(vec![e.cadre(3.5, 3.5, 14.5, 14.5, 2.5)], 1.0),
            calque(vec![e.rect(9.5, 9.5, 20.5, 20.5, 2.5)], 0.35),
            calque(vec![e.cadre(9.5, 9.5, 20.5, 20.5, 2.5)], 1.0),
        ],
        Icone::Jelly => {
            // Fenêtre qui tremble comme une gelée : côtés ondulés en miroir
            // (plus large en haut, plus étroite en bas), barre de titre,
            // petits traits de vibration de part et d'autre.
            let n = 20;
            let (g, d, h, b) = (6.5f32, 17.5f32, 4.5f32, 19.5f32);
            let onde = |v: f32| 1.3 * (v * std::f32::consts::TAU).sin();
            let mut points = vec![(g - onde(0.0), h)];
            for k in 0..=n {
                let v = k as f32 / n as f32;
                points.push((d + onde(v), h + (b - h) * v));
            }
            for k in 0..n {
                let v = 1.0 - k as f32 / n as f32;
                points.push((g - onde(v), h + (b - h) * v));
            }
            let vt = (8.5 - h) / (b - h);
            let titre = [(g - onde(vt), 8.5), (d + onde(vt), 8.5)];
            vec![calque(
                vec![
                    e.trait_(&points, true),
                    e.trait_(&titre, false),
                    e.trait_(&[(2.5, 13.0), (2.5, 17.0)], false),
                    e.trait_(&[(21.5, 13.0), (21.5, 17.0)], false),
                ],
                1.0,
            )]
        }
        Icone::Effets => vec![calque(
            vec![
                e.trait_(&etoile4(10.0, 13.5, 7.5, 1.6), true),
                Forme::Polygone {
                    points: etoile4(18.0, 6.0, 3.6, 0.6).iter().map(|&(x, y)| e.p(x, y)).collect(),
                },
                e.disque(19.0, 18.5, 1.3),
            ],
            1.0,
        )],
        Icone::Barre => vec![calque(
            vec![
                e.cadre(2.5, 3.5, 21.5, 20.5, 2.5),
                e.trait_(&[(2.5, 15.5), (21.5, 15.5)], false),
                e.rect(7.4, 17.0, 9.6, 19.2, 0.4),
                e.rect(10.9, 17.0, 13.1, 19.2, 0.4),
                e.rect(14.4, 17.0, 16.6, 19.2, 0.4),
            ],
            1.0,
        )],
        Icone::Miniatures => vec![
            calque(
                vec![
                    // Aperçu de fenêtre que l'on agrandit (flèche vers
                    // l'extérieur depuis son coin).
                    e.cadre(2.5, 3.5, 15.5, 13.5, 2.0),
                    e.trait_(&[(14.5, 14.5), (20.5, 20.5)], false),
                    e.trait_(&[(16.0, 20.5), (20.5, 20.5), (20.5, 16.0)], false),
                ],
                1.0,
            ),
            // Contenu de l'aperçu, estompé.
            calque(vec![e.rect(5.0, 6.0, 13.0, 11.0, 0.8)], 0.45),
        ],
        Icone::Options => {
            // Engrenage à 8 dents (profil trapézoïdal) + anneau central.
            let (cx, cy) = (12.0f32, 12.0f32);
            let (exterieur, interieur) = (9.6f32, 7.2f32);
            let dents = 8;
            let mut points = Vec::new();
            for k in 0..dents {
                let base = k as f32 * std::f32::consts::TAU / dents as f32;
                let pas = std::f32::consts::TAU / dents as f32;
                // Creux, flanc montant, sommet, flanc descendant.
                for (decalage, rayon) in [
                    (-0.50, interieur),
                    (-0.22, interieur),
                    (-0.13, exterieur),
                    (0.13, exterieur),
                    (0.22, interieur),
                ] {
                    let a = base + decalage * pas;
                    points.push((cx + rayon * a.cos(), cy + rayon * a.sin()));
                }
            }
            vec![calque(vec![e.trait_(&points, true), e.anneau(cx, cy, 3.0)], 1.0)]
        }
        Icone::APropos => vec![calque(
            vec![
                e.anneau(12.0, 12.0, 9.0),
                e.disque(12.0, 7.9, 1.25),
                e.trait_(&[(12.0, 11.2), (12.0, 16.6)], false),
            ],
            1.0,
        )],
        Icone::Chevron => vec![calque(vec![e.trait_(&[(6.5, 9.5), (12.0, 15.0), (17.5, 9.5)], false)], 1.0)],
        Icone::Coche => vec![calque(vec![e.trait_(&[(5.0, 12.5), (9.8, 17.3), (19.0, 7.0)], false)], 1.0)],
    }
}

/// Dessine `icone` dans une toile carrée de `taille` pixels, de la couleur
/// `couleur` (son opacité multiplie celle de chaque calque).
pub fn dessiner(icone: Icone, taille: u32, couleur: CouleurA) -> Toile {
    let mut toile = Toile::new(taille, taille);
    for c in formes(icone, taille) {
        toile.remplir(&c.formes, couleur.attenuee(c.opacite));
    }
    toile
}

/// Bleu Windows 11 du logo.
pub const BLEU_LOGO: Couleur = Couleur::hex(0x0078D4);
/// Opacité de la partie translucide du logo (comme `assets/icon.ico`).
pub const ALPHA_LOGO: u8 = 110;

/// Grille de dessin du logo (celle de l'icône 32 px).
const GRILLE_LOGO: f32 = 32.0;

/// Dessine le logo de RustPiz (géométrie de `assets/icon.ico` 32 px) :
/// quatre carrés bleus de 11 unités en [4, 15) et [17, 28), translucides
/// (alpha 110), dont la partie gauche (`x < y + 6` en pixels de la grille,
/// soit la diagonale `X - Y = 5,5` entre centres) est opaque.
pub fn dessiner_logo(taille: u32) -> Toile {
    let mut toile = Toile::new(taille, taille);
    let s = taille as f32 / GRILLE_LOGO;
    // Bords des carrés calés sur les pixels dès 16 px (logo net).
    let cale = |v: f32| if taille >= 16 { (v * s).round() } else { v * s };
    let mut carres = Vec::new();
    for (y0, y1) in [(4.0, 15.0), (17.0, 28.0)] {
        for (x0, x1) in [(4.0, 15.0), (17.0, 28.0)] {
            carres.push(Forme::RectArrondi { x0: cale(x0), y0: cale(y0), x1: cale(x1), y1: cale(y1), rayon: 0.0 });
        }
    }
    toile.remplir(&carres, CouleurA::avec_alpha(BLEU_LOGO, ALPHA_LOGO));
    // Partie opaque : x - y - 5,5·s <= 0 (coordonnées en pixels).
    let decoupe: Vec<Forme> = carres
        .into_iter()
        .map(|c| decouper_demi_plan(c, 1.0, -1.0, -5.5 * s))
        .collect();
    toile.remplir(&decoupe, CouleurA::opaque(BLEU_LOGO));
    toile
}

/// Partie de `forme` dans le demi-plan `a·x + b·y + c <= 0`.
pub fn decouper_demi_plan(forme: Forme, a: f32, b: f32, c: f32) -> Forme {
    Forme::Intersection(Box::new(forme), Box::new(Forme::DemiPlan { a, b, c }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLANC: CouleurA = CouleurA { r: 255, g: 255, b: 255, a: 255 };

    #[test]
    fn icones_non_vides_avec_marge() {
        for icone in Icone::TOUTES {
            for taille in [16u32, 20, 24, 32, 40] {
                let t = dessiner(icone, taille, BLANC);
                let aire = t.aire();
                let total = (taille * taille) as f32;
                assert!(aire > total * 0.04, "{icone:?} {taille} trop vide ({aire})");
                assert!(aire < total * 0.6, "{icone:?} {taille} trop plein ({aire})");
                // Aucun pixel sur le bord extérieur : l'icône n'est pas rognée.
                for i in 0..taille {
                    for (x, y) in [(i, 0), (i, taille - 1), (0, i), (taille - 1, i)] {
                        let a = t.pixel(x, y).map(|p| p[3]).unwrap_or(255);
                        assert!(a <= 8, "{icone:?} {taille} bord ({x}, {y}) = {a}");
                    }
                }
            }
        }
    }

    #[test]
    fn icones_distinctes() {
        let toiles: Vec<Toile> = Icone::TOUTES.iter().map(|i| dessiner(*i, 24, BLANC)).collect();
        for i in 0..toiles.len() {
            for j in i + 1..toiles.len() {
                assert_ne!(toiles[i], toiles[j], "{:?} = {:?}", Icone::TOUTES[i], Icone::TOUTES[j]);
            }
        }
    }

    #[test]
    fn recoloration() {
        let accent = CouleurA::opaque(Couleur::hex(0x4CC2FF));
        let gris = CouleurA::opaque(Couleur::hex(0xA8A8A8));
        for icone in Icone::TOUTES {
            let a = dessiner(icone, 20, accent);
            let g = dessiner(icone, 20, gris);
            // Même couverture, couleur différente.
            for (pa, pg) in a.octets().chunks(4).zip(g.octets().chunks(4)) {
                assert_eq!(pa[3], pg[3]);
                if pa[3] == 255 {
                    assert_eq!(&pa[..3], &[0xFF, 0xC2, 0x4C]);
                    assert_eq!(&pg[..3], &[0xA8, 0xA8, 0xA8]);
                }
            }
        }
        // Opacité de la couleur : divise la couverture.
        let moitie = dessiner(Icone::Options, 24, BLANC.attenuee(0.5));
        let plein = dessiner(Icone::Options, 24, BLANC);
        assert!((moitie.aire() * 2.0 - plein.aire()).abs() < plein.aire() * 0.02);
    }

    #[test]
    fn trait_lisible_aux_petites_tailles() {
        // Au moins un pixel (presque) plein par icône au trait à 16 px.
        for icone in Icone::TOUTES {
            let t = dessiner(icone, 16, BLANC);
            let max = t.octets().iter().skip(3).step_by(4).copied().max().unwrap_or(0);
            assert!(max >= 200, "{icone:?} : {max}");
        }
    }

    #[test]
    fn logo_geometrie_icone_32() {
        let t = dessiner_logo(32);
        let alpha = |x: u32, y: u32| t.pixel(x, y).map(|p| p[3]).unwrap_or(0);
        // Hors des carrés : transparent (marges et gouttière 15-16).
        for (x, y) in [(0, 0), (3, 10), (15, 10), (16, 10), (10, 15), (10, 16), (28, 28), (31, 31)] {
            assert_eq!(alpha(x, y), 0, "({x}, {y})");
        }
        // Carré haut-gauche : opaque à gauche de la diagonale, alpha 110 à droite.
        assert_eq!(alpha(4, 4), 255);
        assert_eq!(alpha(4, 14), 255);
        assert_eq!(alpha(14, 14), 255);
        assert_eq!(alpha(14, 4), ALPHA_LOGO);
        // Carré haut-droit : presque entièrement translucide.
        assert_eq!(alpha(27, 4), ALPHA_LOGO);
        assert_eq!(alpha(17, 14), 255);
        // Carré bas-droit : coin bas-gauche opaque, coin haut-droit translucide.
        assert_eq!(alpha(17, 27), 255);
        assert_eq!(alpha(27, 17), ALPHA_LOGO);
        assert_eq!(alpha(27, 27), 255);
        // Couleur : bleu Windows 11 (BGRA prémultiplié, opaque).
        assert_eq!(t.pixel(4, 4), Some([0xD4, 0x78, 0x00, 0xFF]));
        // Pixels francs de part et d'autre de la diagonale (à 1 px près),
        // comme dans assets/icon.ico (x < y + 6 opaque).
        for y in 4..15u32 {
            for x in 4..15u32 {
                let a = alpha(x, y);
                if x + 1 < y + 6 {
                    assert_eq!(a, 255, "({x}, {y})");
                } else if x > y + 6 {
                    assert_eq!(a, ALPHA_LOGO, "({x}, {y})");
                }
            }
        }
    }

    #[test]
    fn logo_toutes_tailles() {
        for taille in [16u32, 20, 28, 40, 64] {
            let t = dessiner_logo(taille);
            let total = (taille * taille) as f32;
            // Quatre carrés de 11/32 : ~47 % de la surface, en partie translucide.
            let aire = t.aire();
            assert!(aire > total * 0.25 && aire < total * 0.5, "{taille} : {aire}");
        }
        assert_eq!(dessiner_logo(0).octets().len(), 0);
    }
}
