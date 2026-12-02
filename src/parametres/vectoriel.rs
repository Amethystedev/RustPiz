//! Rastériseur vectoriel antialiasé maison (v0.7.0, logique pure).
//!
//! Sert aux icônes du menu latéral, au logo et aux petits dessins des
//! contrôles (interrupteurs, case à cocher, curseurs, chevron) : nets à tout
//! DPI, recolorables, sans dépendance ni API graphique (testable sur
//! n'importe quel hôte). Affichage côté Win32 : DIB 32 bpp « top-down » puis
//! `GdiAlphaBlend` (`AC_SRC_ALPHA`), d'où le format BGRA prémultiplié.
//!
//! Principe : pour chaque pixel, distance signée (négative à l'intérieur)
//! du CENTRE du pixel à la forme ; couverture = `clamp(0,5 - d, 0, 1)`
//! (exacte pour un bord droit aligné sur les axes, très proche ailleurs).
//! Un appel à [`Toile::remplir`] fait l'UNION de ses formes (couverture
//! maximale, donc aucun double fondu aux recouvrements) puis UNE
//! composition « source-over » de la couleur sur la toile.

use crate::apparence::Couleur;

/// Point en pixels (origine en haut à gauche, y vers le bas).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

/// Raccourci de construction d'un [`Point`].
pub const fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

/// Couleur avec opacité (composantes NON prémultipliées).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CouleurA {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl CouleurA {
    /// Couleur opaque.
    pub const fn opaque(c: Couleur) -> Self {
        CouleurA { r: c.r, g: c.g, b: c.b, a: 255 }
    }

    /// Couleur avec l'opacité `a` (0 à 255).
    pub const fn avec_alpha(c: Couleur, a: u8) -> Self {
        CouleurA { r: c.r, g: c.g, b: c.b, a }
    }

    /// Même couleur, opacité multipliée par `facteur` (0 à 1).
    pub fn attenuee(self, facteur: f32) -> Self {
        let a = (self.a as f32 * facteur.clamp(0.0, 1.0)).round() as u8;
        CouleurA { a, ..self }
    }
}

/// Forme élémentaire.
#[derive(Debug, Clone, PartialEq)]
pub enum Forme {
    /// Disque plein.
    Disque { centre: Point, rayon: f32 },
    /// Cercle tracé (anneau centré sur `rayon`).
    Anneau { centre: Point, rayon: f32, epaisseur: f32 },
    /// Rectangle plein à coins arrondis (`rayon` borné à la demi-taille).
    RectArrondi { x0: f32, y0: f32, x1: f32, y1: f32, rayon: f32 },
    /// Ligne brisée tracée, bouts et jonctions ronds ; `ferme` relie le
    /// dernier point au premier. Un seul point = disque de diamètre
    /// `epaisseur`.
    Trait { points: Vec<Point>, epaisseur: f32, ferme: bool },
    /// Polygone plein (règle « non nul »).
    Polygone { points: Vec<Point> },
    /// Contour d'une forme pleine (bande d'`epaisseur` centrée sur son bord).
    Contour { forme: Box<Forme>, epaisseur: f32 },
    /// Intersection de deux formes.
    Intersection(Box<Forme>, Box<Forme>),
    /// Demi-plan `a·x + b·y + c <= 0` (`(a, b)` non nul).
    DemiPlan { a: f32, b: f32, c: f32 },
}

/// Distance d'un point à un segment.
fn distance_segment(p: Point, a: Point, b: Point) -> f32 {
    let (abx, aby) = (b.x - a.x, b.y - a.y);
    let (apx, apy) = (p.x - a.x, p.y - a.y);
    let longueur2 = abx * abx + aby * aby;
    let t = if longueur2 > 0.0 {
        ((apx * abx + apy * aby) / longueur2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (dx, dy) = (apx - t * abx, apy - t * aby);
    (dx * dx + dy * dy).sqrt()
}

/// Segments d'une ligne brisée (fermée ou non).
fn segments(points: &[Point], ferme: bool) -> impl Iterator<Item = (Point, Point)> + '_ {
    let n = points.len();
    let nombre = if ferme && n > 2 { n } else { n.saturating_sub(1) };
    (0..nombre).map(move |i| (points[i], points[(i + 1) % n]))
}

/// Nombre d'enroulement de `p` autour du polygone.
fn enroulement(p: Point, points: &[Point]) -> i32 {
    let mut total = 0;
    for (a, b) in segments(points, true) {
        let cote = (b.x - a.x) * (p.y - a.y) - (p.x - a.x) * (b.y - a.y);
        if a.y <= p.y {
            if b.y > p.y && cote > 0.0 {
                total += 1;
            }
        } else if b.y <= p.y && cote < 0.0 {
            total -= 1;
        }
    }
    total
}

impl Forme {
    /// Distance signée de `p` à la forme (négative à l'intérieur).
    pub fn distance(&self, p: Point) -> f32 {
        match self {
            Forme::Disque { centre, rayon } => {
                ((p.x - centre.x).powi(2) + (p.y - centre.y).powi(2)).sqrt() - rayon
            }
            Forme::Anneau { centre, rayon, epaisseur } => {
                let d = ((p.x - centre.x).powi(2) + (p.y - centre.y).powi(2)).sqrt();
                (d - rayon).abs() - epaisseur / 2.0
            }
            Forme::RectArrondi { x0, y0, x1, y1, rayon } => {
                let (gauche, droite) = (x0.min(*x1), x0.max(*x1));
                let (haut, bas) = (y0.min(*y1), y0.max(*y1));
                let (cx, cy) = ((gauche + droite) / 2.0, (haut + bas) / 2.0);
                let (dx, dy) = ((droite - gauche) / 2.0, (bas - haut) / 2.0);
                let r = rayon.clamp(0.0, dx.min(dy));
                let qx = (p.x - cx).abs() - (dx - r);
                let qy = (p.y - cy).abs() - (dy - r);
                let exterieur = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
                exterieur + qx.max(qy).min(0.0) - r
            }
            Forme::Trait { points, epaisseur, ferme } => {
                let demi = epaisseur / 2.0;
                match points.len() {
                    0 => f32::INFINITY,
                    1 => ((p.x - points[0].x).powi(2) + (p.y - points[0].y).powi(2)).sqrt() - demi,
                    _ => {
                        segments(points, *ferme)
                            .map(|(a, b)| distance_segment(p, a, b))
                            .fold(f32::INFINITY, f32::min)
                            - demi
                    }
                }
            }
            Forme::Polygone { points } => {
                if points.len() < 3 {
                    return f32::INFINITY;
                }
                let d = segments(points, true)
                    .map(|(a, b)| distance_segment(p, a, b))
                    .fold(f32::INFINITY, f32::min);
                if enroulement(p, points) != 0 {
                    -d
                } else {
                    d
                }
            }
            Forme::Contour { forme, epaisseur } => forme.distance(p).abs() - epaisseur / 2.0,
            Forme::Intersection(a, b) => a.distance(p).max(b.distance(p)),
            Forme::DemiPlan { a, b, c } => {
                let norme = (a * a + b * b).sqrt();
                if norme > 0.0 {
                    (a * p.x + b * p.y + c) / norme
                } else {
                    f32::INFINITY
                }
            }
        }
    }

    /// Couverture (0 à 1) du pixel de centre `p`.
    pub fn couverture(&self, p: Point) -> f32 {
        (0.5 - self.distance(p)).clamp(0.0, 1.0)
    }
}

/// Image BGRA prémultipliée, lignes de haut en bas (format d'une DIB 32 bpp
/// « top-down » attendu par `GdiAlphaBlend`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toile {
    largeur: u32,
    hauteur: u32,
    octets: Vec<u8>,
}

impl Toile {
    /// Toile transparente (taille nulle tolérée : aucun pixel).
    pub fn new(largeur: u32, hauteur: u32) -> Self {
        let taille = largeur as usize * hauteur as usize * 4;
        Toile { largeur, hauteur, octets: vec![0; taille] }
    }

    /// Toile calculée pixel par pixel (v0.8.3 : dégradés de la roue des
    /// couleurs) : `pixel(x, y)` renvoie la couleur NON prémultipliée et
    /// l'opacité (0 à 1) du pixel, prémultipliée ici.
    pub fn depuis_pixels(largeur: u32, hauteur: u32, mut pixel: impl FnMut(u32, u32) -> (CouleurA, f32)) -> Self {
        let mut t = Toile::new(largeur, hauteur);
        for y in 0..hauteur {
            for x in 0..largeur {
                let (c, couverture) = pixel(x, y);
                let a = (c.a as f32 / 255.0) * couverture.clamp(0.0, 1.0);
                if a <= 0.0 {
                    continue;
                }
                let i = (y as usize * largeur as usize + x as usize) * 4;
                let pre = |v: u8| (v as f32 * a).round().clamp(0.0, 255.0) as u8;
                t.octets[i] = pre(c.b);
                t.octets[i + 1] = pre(c.g);
                t.octets[i + 2] = pre(c.r);
                t.octets[i + 3] = (255.0 * a).round().clamp(0.0, 255.0) as u8;
            }
        }
        t
    }

    pub fn largeur(&self) -> u32 {
        self.largeur
    }

    pub fn hauteur(&self) -> u32 {
        self.hauteur
    }

    /// Pixels BGRA prémultipliés, ligne par ligne de haut en bas.
    pub fn octets(&self) -> &[u8] {
        &self.octets
    }

    /// Pixel `(x, y)` en BGRA prémultiplié (`None` hors de la toile ; tests).
    #[cfg(test)]
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.largeur || y >= self.hauteur {
            return None;
        }
        let i = (y as usize * self.largeur as usize + x as usize) * 4;
        Some([self.octets[i], self.octets[i + 1], self.octets[i + 2], self.octets[i + 3]])
    }

    /// Compose l'UNION des `formes` remplie de `couleur` (source-over).
    pub fn remplir(&mut self, formes: &[Forme], couleur: CouleurA) {
        if formes.is_empty() || couleur.a == 0 {
            return;
        }
        let alpha = couleur.a as f32 / 255.0;
        for y in 0..self.hauteur {
            for x in 0..self.largeur {
                let centre = pt(x as f32 + 0.5, y as f32 + 0.5);
                let mut couverture = 0.0f32;
                for forme in formes {
                    couverture = couverture.max(forme.couverture(centre));
                    if couverture >= 1.0 {
                        break;
                    }
                }
                if couverture <= 0.0 {
                    continue;
                }
                let sa = alpha * couverture;
                let i = (y as usize * self.largeur as usize + x as usize) * 4;
                let reste = 1.0 - sa;
                let source = [couleur.b, couleur.g, couleur.r];
                for (k, s) in source.iter().enumerate() {
                    let v = *s as f32 * sa + self.octets[i + k] as f32 * reste;
                    self.octets[i + k] = v.round().clamp(0.0, 255.0) as u8;
                }
                let a = 255.0 * sa + self.octets[i + 3] as f32 * reste;
                self.octets[i + 3] = a.round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    /// Somme des opacités (0 à 1) de tous les pixels : « aire » couverte (tests).
    #[cfg(test)]
    pub fn aire(&self) -> f32 {
        self.octets.iter().skip(3).step_by(4).map(|a| *a as f32 / 255.0).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLANC: CouleurA = CouleurA { r: 255, g: 255, b: 255, a: 255 };

    fn toile_avec(taille: u32, formes: &[Forme]) -> Toile {
        let mut t = Toile::new(taille, taille);
        t.remplir(formes, BLANC);
        t
    }

    #[test]
    fn taille_nulle_toleree() {
        let mut t = Toile::new(0, 0);
        t.remplir(&[Forme::Disque { centre: pt(0.0, 0.0), rayon: 5.0 }], BLANC);
        assert!(t.octets().is_empty());
        assert_eq!(t.pixel(0, 0), None);
        let mut t = Toile::new(0, 7);
        t.remplir(&[Forme::Disque { centre: pt(0.0, 0.0), rayon: 5.0 }], BLANC);
        assert_eq!(t.aire(), 0.0);
    }

    #[test]
    fn couverture_bord_droit() {
        let r = Forme::RectArrondi { x0: 2.0, y0: 2.0, x1: 6.0, y1: 6.0, rayon: 0.0 };
        assert_eq!(r.couverture(pt(4.0, 4.0)), 1.0);
        assert_eq!(r.couverture(pt(9.5, 4.0)), 0.0);
        // Pixel à cheval sur le bord : moitié couvert.
        assert!((r.couverture(pt(6.0, 4.0)) - 0.5).abs() < 1e-6);
        // Rectangle aligné sur la grille : pixels pleins ou vides.
        let t = toile_avec(8, &[r]);
        assert_eq!(t.pixel(2, 2), Some([255, 255, 255, 255]));
        assert_eq!(t.pixel(5, 5), Some([255, 255, 255, 255]));
        assert_eq!(t.pixel(6, 5), Some([0, 0, 0, 0]));
        assert!((t.aire() - 16.0).abs() < 1e-3);
    }

    #[test]
    fn aires_approchees() {
        // Disque de rayon 10 : aire π·r².
        let t = toile_avec(32, &[Forme::Disque { centre: pt(16.0, 16.0), rayon: 10.0 }]);
        let attendu = std::f32::consts::PI * 100.0;
        assert!((t.aire() - attendu).abs() < attendu * 0.01, "{}", t.aire());
        // Anneau : 2π·r·e.
        let t = toile_avec(
            32,
            &[Forme::Anneau { centre: pt(16.0, 16.0), rayon: 10.0, epaisseur: 2.0 }],
        );
        let attendu = 2.0 * std::f32::consts::PI * 10.0 * 2.0;
        assert!((t.aire() - attendu).abs() < attendu * 0.02, "{}", t.aire());
        // Trait horizontal de 10 px, épaisseur 2, bouts ronds : 20 + π.
        let t = toile_avec(
            32,
            &[Forme::Trait {
                points: vec![pt(10.0, 16.0), pt(20.0, 16.0)],
                epaisseur: 2.0,
                ferme: false,
            }],
        );
        let attendu = 20.0 + std::f32::consts::PI;
        assert!((t.aire() - attendu).abs() < attendu * 0.03, "{}", t.aire());
        // Rectangle arrondi 20x10 rayon 3 : 200 - (4 - π)·9.
        let t = toile_avec(
            32,
            &[Forme::RectArrondi { x0: 6.0, y0: 11.0, x1: 26.0, y1: 21.0, rayon: 3.0 }],
        );
        let attendu = 200.0 - (4.0 - std::f32::consts::PI) * 9.0;
        assert!((t.aire() - attendu).abs() < attendu * 0.01, "{}", t.aire());
        // Polygone (triangle rectangle 10x10) : 50.
        let t = toile_avec(
            32,
            &[Forme::Polygone { points: vec![pt(5.0, 5.0), pt(15.0, 5.0), pt(5.0, 15.0)] }],
        );
        assert!((t.aire() - 50.0).abs() < 1.0, "{}", t.aire());
    }

    #[test]
    fn polygone_non_nul_et_degenere() {
        // Étoile à 5 branches tracée d'un trait : le centre est intérieur
        // (enroulement 2) avec la règle « non nul ».
        let etoile: Vec<Point> = (0..5)
            .map(|k| {
                let a = -std::f32::consts::FRAC_PI_2 + k as f32 * 4.0 * std::f32::consts::PI / 5.0;
                pt(16.0 + 12.0 * a.cos(), 16.0 + 12.0 * a.sin())
            })
            .collect();
        let p = Forme::Polygone { points: etoile };
        assert_eq!(p.couverture(pt(16.0, 16.0)), 1.0);
        assert_eq!(Forme::Polygone { points: vec![pt(0.0, 0.0), pt(5.0, 5.0)] }.couverture(pt(1.0, 1.0)), 0.0);
        assert_eq!(Forme::Trait { points: vec![], epaisseur: 2.0, ferme: false }.couverture(pt(0.0, 0.0)), 0.0);
        // Un seul point : disque.
        let point = Forme::Trait { points: vec![pt(4.0, 4.0)], epaisseur: 4.0, ferme: false };
        assert_eq!(point.couverture(pt(4.0, 4.0)), 1.0);
        assert_eq!(point.couverture(pt(8.0, 4.0)), 0.0);
    }

    #[test]
    fn premultiplication() {
        let mut t = Toile::new(4, 4);
        let c = CouleurA { r: 200, g: 100, b: 50, a: 128 };
        t.remplir(&[Forme::RectArrondi { x0: 0.0, y0: 0.0, x1: 4.0, y1: 4.0, rayon: 0.0 }], c);
        let p = t.pixel(1, 1).expect("pixel");
        // BGRA, composantes multipliées par alpha (128/255).
        assert_eq!(p[3], 128);
        assert_eq!(p[0], (50.0f32 * 128.0 / 255.0).round() as u8);
        assert_eq!(p[1], (100.0f32 * 128.0 / 255.0).round() as u8);
        assert_eq!(p[2], (200.0f32 * 128.0 / 255.0).round() as u8);
        for o in t.octets().chunks(4) {
            assert!(o[0] <= o[3] && o[1] <= o[3] && o[2] <= o[3]);
        }
        // Source-over : opaque par-dessus remplace.
        t.remplir(
            &[Forme::RectArrondi { x0: 0.0, y0: 0.0, x1: 4.0, y1: 4.0, rayon: 0.0 }],
            CouleurA { r: 0, g: 0, b: 255, a: 255 },
        );
        assert_eq!(t.pixel(2, 2), Some([255, 0, 0, 255]));
    }

    #[test]
    fn union_sans_double_fondu() {
        // Deux disques qui se recouvrent, en une passe à 50 % : la zone
        // commune n'est pas plus opaque que le reste.
        let formes = [
            Forme::Disque { centre: pt(10.0, 16.0), rayon: 6.0 },
            Forme::Disque { centre: pt(16.0, 16.0), rayon: 6.0 },
        ];
        let mut t = Toile::new(32, 32);
        t.remplir(&formes, CouleurA { r: 255, g: 255, b: 255, a: 128 });
        assert_eq!(t.pixel(13, 16).map(|p| p[3]), Some(128));
        assert_eq!(t.pixel(8, 16).map(|p| p[3]), Some(128));
        // En deux passes, la zone commune se cumule.
        let mut t2 = Toile::new(32, 32);
        for f in &formes {
            t2.remplir(std::slice::from_ref(f), CouleurA { r: 255, g: 255, b: 255, a: 128 });
        }
        assert!(t2.pixel(13, 16).map(|p| p[3]).unwrap_or(0) > 180);
    }

    #[test]
    fn contour_intersection_demi_plan() {
        let carre = Forme::RectArrondi { x0: 4.0, y0: 4.0, x1: 20.0, y1: 20.0, rayon: 0.0 };
        let contour = Forme::Contour { forme: Box::new(carre.clone()), epaisseur: 2.0 };
        assert_eq!(contour.couverture(pt(12.0, 12.0)), 0.0);
        assert_eq!(contour.couverture(pt(4.0, 12.0)), 1.0);
        let demi = Forme::DemiPlan { a: 1.0, b: 0.0, c: -12.0 }; // x <= 12
        let moitie = Forme::Intersection(Box::new(carre), Box::new(demi));
        let t = toile_avec(24, &[moitie]);
        assert!((t.aire() - 128.0).abs() < 1e-3, "{}", t.aire());
        assert_eq!(Forme::DemiPlan { a: 0.0, b: 0.0, c: 1.0 }.couverture(pt(1.0, 1.0)), 0.0);
    }

    #[test]
    fn attenuation() {
        let c = CouleurA::opaque(Couleur::hex(0x0078D4));
        assert_eq!(c.a, 255);
        assert_eq!(c.attenuee(0.5).a, 128);
        assert_eq!(c.attenuee(2.0).a, 255);
        assert_eq!(CouleurA::avec_alpha(Couleur::hex(0), 7).a, 7);
    }

    #[test]
    fn toile_par_pixels() {
        let t = Toile::depuis_pixels(3, 2, |x, y| {
            (CouleurA { r: 200, g: 100, b: 50, a: 255 }, if (x, y) == (1, 1) { 0.5 } else if x == 0 { 1.0 } else { 0.0 })
        });
        assert_eq!(t.pixel(0, 0), Some([50, 100, 200, 255]));
        assert_eq!(t.pixel(2, 0), Some([0, 0, 0, 0]));
        assert_eq!(t.pixel(1, 1), Some([25, 50, 100, 128]));
        assert_eq!(Toile::depuis_pixels(0, 5, |_, _| (CouleurA { r: 0, g: 0, b: 0, a: 255 }, 1.0)).octets().len(), 0);
    }
}
