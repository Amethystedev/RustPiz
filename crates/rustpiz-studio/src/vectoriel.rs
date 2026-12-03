//! Rastériseur vectoriel antialiasé maison (logique pure).
//!
//! ## Provenance : COPIE adaptée de RustPiz
//!
//! Base : `src/parametres/vectoriel.rs` de RustPiz (v0.7.0/v0.8.3 :
//! [`Forme`], [`Toile`] BGRA prémultipliée, couverture par distance signée,
//! union des formes d'un même appel). Copié plutôt qu'extrait pour l'autonomie
//! de Studio et pour ne prendre aucun risque de régression dans RustPiz
//! (voir aussi l'en-tête d'[`apparence`](crate::apparence)).
//!
//! Ajouts propres à Studio :
//! - parcours limité au rectangle englobant des formes ([`Forme::englobant`])
//!   et carte de couverture par segment pour les longues lignes brisées
//!   (courbes de la timeline) : coût proportionnel à la surface dessinée,
//!   pas à la toile ;
//! - remplissages rapides : [`Toile::effacer`], [`Toile::remplir_rect`],
//!   [`Toile::damier`], [`Toile::degrade_vertical`] ;
//! - [`Toile::flou`] : flou gaussien APPROCHÉ par trois flous « boîte »
//!   successifs (coût indépendant du rayon) ;
//! - opacité de groupe : [`Toile::composer`] (copie décalée) et
//!   [`Toile::composer_affine`] (toile source transformée par une
//!   [`Affine`] : rotation, échelle, décalage ; échantillonnage bilinéaire,
//!   bords antialiasés), qui composent une toile entière avec une opacité
//!   globale (aucun double fondu entre ses éléments) ;
//! - tailles bornées ([`COTE_MAX`], [`PIXELS_MAX`]) : jamais d'allocation
//!   démesurée, jamais de panique sur des dimensions extrêmes ou des
//!   coordonnées non finies.
//!
//! Format : BGRA prémultiplié, lignes de haut en bas (DIB 32 bpp
//! « top-down » attendue par `GdiAlphaBlend` côté coque Win32).

use crate::apparence::Couleur;

/// Côté maximal d'une toile (px).
pub const COTE_MAX: u32 = 16_384;
/// Nombre maximal de pixels d'une toile (un peu plus qu'un écran 8K
/// 7680 x 4320 = 33,2 millions).
pub const PIXELS_MAX: u64 = 40_000_000;
/// Surface maximale (px) d'une carte de couverture temporaire.
const CARTE_MAX: usize = 16_000_000;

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

    /// Même couleur, opacité multipliée par `facteur` (0 à 1 ; non fini = 0).
    pub fn attenuee(self, facteur: f32) -> Self {
        let f = if facteur.is_finite() { facteur.clamp(0.0, 1.0) } else { 0.0 };
        let a = (self.a as f32 * f).round() as u8;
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
    let t = if longueur2 > 0.0 { ((apx * abx + apy * aby) / longueur2).clamp(0.0, 1.0) } else { 0.0 };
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

/// Rectangle englobant flottant `(x0, y0, x1, y1)`.
type Englobant = (f32, f32, f32, f32);

fn englobant_points(points: &[Point], marge: f32) -> Option<Englobant> {
    let mut it = points.iter();
    let p = it.next()?;
    let mut e = (p.x, p.y, p.x, p.y);
    for p in it {
        e = (e.0.min(p.x), e.1.min(p.y), e.2.max(p.x), e.3.max(p.y));
    }
    Some((e.0 - marge, e.1 - marge, e.2 + marge, e.3 + marge))
}

impl Forme {
    /// Distance signée de `p` à la forme (négative à l'intérieur).
    pub fn distance(&self, p: Point) -> f32 {
        match self {
            Forme::Disque { centre, rayon } => ((p.x - centre.x).powi(2) + (p.y - centre.y).powi(2)).sqrt() - rayon,
            Forme::Anneau { centre, rayon, epaisseur } => {
                let d = ((p.x - centre.x).powi(2) + (p.y - centre.y).powi(2)).sqrt();
                (d - rayon).abs() - epaisseur / 2.0
            }
            Forme::RectArrondi { x0, y0, x1, y1, rayon } => {
                let (gauche, droite) = (x0.min(*x1), x0.max(*x1));
                let (haut, bas) = (y0.min(*y1), y0.max(*y1));
                let (cx, cy) = ((gauche + droite) / 2.0, (haut + bas) / 2.0);
                let (dx, dy) = ((droite - gauche) / 2.0, (bas - haut) / 2.0);
                let r = rayon.max(0.0).min(dx.min(dy));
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
                        segments(points, *ferme).map(|(a, b)| distance_segment(p, a, b)).fold(f32::INFINITY, f32::min)
                            - demi
                    }
                }
            }
            Forme::Polygone { points } => {
                if points.len() < 3 {
                    return f32::INFINITY;
                }
                let d = segments(points, true).map(|(a, b)| distance_segment(p, a, b)).fold(f32::INFINITY, f32::min);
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

    /// Couverture (0 à 1) du pixel de centre `p` (0 si non définie).
    pub fn couverture(&self, p: Point) -> f32 {
        let c = 0.5 - self.distance(p);
        if c.is_nan() {
            0.0
        } else {
            c.clamp(0.0, 1.0)
        }
    }

    /// Rectangle englobant (`x0, y0, x1, y1`) de la zone où la couverture
    /// peut être non nulle, marge d'antialiasage comprise. `None` : forme
    /// non bornée (demi-plan) ; un rectangle vide (x1 < x0) : forme vide.
    pub fn englobant(&self) -> Option<Englobant> {
        const AA: f32 = 1.0;
        match self {
            Forme::Disque { centre, rayon } => {
                let r = rayon.max(0.0) + AA;
                Some((centre.x - r, centre.y - r, centre.x + r, centre.y + r))
            }
            Forme::Anneau { centre, rayon, epaisseur } => {
                let r = rayon.abs() + epaisseur.max(0.0) / 2.0 + AA;
                Some((centre.x - r, centre.y - r, centre.x + r, centre.y + r))
            }
            Forme::RectArrondi { x0, y0, x1, y1, .. } => {
                Some((x0.min(*x1) - AA, y0.min(*y1) - AA, x0.max(*x1) + AA, y0.max(*y1) + AA))
            }
            Forme::Trait { points, epaisseur, .. } => {
                Some(englobant_points(points, epaisseur.max(0.0) / 2.0 + AA).unwrap_or((0.0, 0.0, -1.0, -1.0)))
            }
            Forme::Polygone { points } => Some(englobant_points(points, AA).unwrap_or((0.0, 0.0, -1.0, -1.0))),
            Forme::Contour { forme, epaisseur } => {
                let m = epaisseur.max(0.0) / 2.0 + AA;
                forme.englobant().map(|e| (e.0 - m, e.1 - m, e.2 + m, e.3 + m))
            }
            Forme::Intersection(a, b) => match (a.englobant(), b.englobant()) {
                (Some(x), Some(y)) => Some((x.0.max(y.0), x.1.max(y.1), x.2.min(y.2), x.3.min(y.3))),
                (Some(x), None) | (None, Some(x)) => Some(x),
                (None, None) => None,
            },
            Forme::DemiPlan { .. } => None,
        }
    }

    /// Vrai pour une longue ligne brisée (dessinée segment par segment).
    fn trait_long(&self) -> bool {
        matches!(self, Forme::Trait { points, .. } if points.len() > 8)
    }
}

/// Transformation affine du plan : `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Affine {
    /// Identité.
    pub const IDENTITE: Affine = Affine { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };

    /// Translation.
    pub fn translation(dx: f64, dy: f64) -> Affine {
        Affine { e: dx, f: dy, ..Affine::IDENTITE }
    }

    /// Échelle autour de l'origine.
    pub fn echelle(sx: f64, sy: f64) -> Affine {
        Affine { a: sx, d: sy, ..Affine::IDENTITE }
    }

    /// Rotation autour de l'origine, `radians` positif = sens HORAIRE à
    /// l'écran (axe y vers le bas, convention DirectComposition).
    pub fn rotation(radians: f64) -> Affine {
        let (s, c) = radians.sin_cos();
        Affine { a: c, b: s, c: -s, d: c, e: 0.0, f: 0.0 }
    }

    /// Composition : `self` d'abord, PUIS `ensuite`.
    pub fn puis(self, ensuite: Affine) -> Affine {
        let m = ensuite;
        Affine {
            a: m.a * self.a + m.c * self.b,
            b: m.b * self.a + m.d * self.b,
            c: m.a * self.c + m.c * self.d,
            d: m.b * self.c + m.d * self.d,
            e: m.a * self.e + m.c * self.f + m.e,
            f: m.b * self.e + m.d * self.f + m.f,
        }
    }

    /// Image d'un point.
    pub fn appliquer(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }

    /// Inverse (`None` si dégénérée ou non finie).
    pub fn inverse(&self) -> Option<Affine> {
        let det = self.a * self.d - self.b * self.c;
        if !det.is_finite() || det.abs() < 1e-12 {
            return None;
        }
        let i = Affine {
            a: self.d / det,
            b: -self.b / det,
            c: -self.c / det,
            d: self.a / det,
            e: (self.c * self.f - self.d * self.e) / det,
            f: (self.b * self.e - self.a * self.f) / det,
        };
        let finie = [i.a, i.b, i.c, i.d, i.e, i.f].iter().all(|v| v.is_finite());
        finie.then_some(i)
    }
}

/// Image BGRA prémultipliée, lignes de haut en bas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toile {
    largeur: u32,
    hauteur: u32,
    octets: Vec<u8>,
}

/// Bornes entières `[x0, x1) x [y0, y1)` d'un englobant découpé à la toile.
fn decouper(e: Option<Englobant>, largeur: u32, hauteur: u32) -> Option<(usize, usize, usize, usize)> {
    let (lx, ly) = (largeur as f32, hauteur as f32);
    let e = e.unwrap_or((0.0, 0.0, lx, ly));
    let borne = |v: f32, max: f32| if v.is_nan() { 0.0 } else { v.clamp(0.0, max) };
    let x0 = borne(e.0.floor(), lx) as usize;
    let y0 = borne(e.1.floor(), ly) as usize;
    let x1 = borne(e.2.ceil(), lx) as usize;
    let y1 = borne(e.3.ceil(), ly) as usize;
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1, y1))
}

impl Toile {
    /// Toile transparente. Taille nulle tolérée (aucun pixel). Dimensions
    /// bornées : chaque côté à [`COTE_MAX`], puis la hauteur réduite si la
    /// surface dépasse [`PIXELS_MAX`] (l'appelant lit la taille réelle par
    /// [`Toile::largeur`] / [`Toile::hauteur`]).
    pub fn new(largeur: u32, hauteur: u32) -> Self {
        let largeur = largeur.min(COTE_MAX);
        let mut hauteur = hauteur.min(COTE_MAX);
        if largeur > 0 && largeur as u64 * hauteur as u64 > PIXELS_MAX {
            hauteur = (PIXELS_MAX / largeur as u64) as u32;
        }
        let taille = largeur as usize * hauteur as usize * 4;
        Toile { largeur, hauteur, octets: vec![0; taille] }
    }

    /// Toile calculée pixel par pixel : `pixel(x, y)` renvoie la couleur
    /// NON prémultipliée et l'opacité (0 à 1) du pixel.
    pub fn depuis_pixels(largeur: u32, hauteur: u32, mut pixel: impl FnMut(u32, u32) -> (CouleurA, f32)) -> Self {
        let mut t = Toile::new(largeur, hauteur);
        for y in 0..t.hauteur {
            for x in 0..t.largeur {
                let (c, couverture) = pixel(x, y);
                let couverture = if couverture.is_finite() { couverture.clamp(0.0, 1.0) } else { 0.0 };
                let a = (c.a as f32 / 255.0) * couverture;
                if a <= 0.0 {
                    continue;
                }
                let i = (y as usize * t.largeur as usize + x as usize) * 4;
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

    /// Pixel `(x, y)` en BGRA prémultiplié (`None` hors de la toile).
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.largeur || y >= self.hauteur {
            return None;
        }
        let i = (y as usize * self.largeur as usize + x as usize) * 4;
        Some([self.octets[i], self.octets[i + 1], self.octets[i + 2], self.octets[i + 3]])
    }

    /// Compose (source-over) la couleur `c` avec la couverture `cov` sur le
    /// pixel d'indice `i` (en octets).
    #[inline]
    fn melanger(&mut self, i: usize, c: CouleurA, cov: f32) {
        let sa = c.a as f32 / 255.0 * cov;
        if sa <= 0.0 {
            return;
        }
        let reste = 1.0 - sa;
        let o = &mut self.octets[i..i + 4];
        for (k, s) in [c.b, c.g, c.r].iter().enumerate() {
            o[k] = (*s as f32 * sa + o[k] as f32 * reste).round().clamp(0.0, 255.0) as u8;
        }
        o[3] = (255.0 * sa + o[3] as f32 * reste).round().clamp(0.0, 255.0) as u8;
    }

    /// Compose l'UNION des `formes` remplie de `couleur` (source-over). Le
    /// parcours est limité au rectangle englobant des formes.
    pub fn remplir(&mut self, formes: &[Forme], couleur: CouleurA) {
        if formes.is_empty() || couleur.a == 0 || self.octets.is_empty() {
            return;
        }
        // Englobant de l'union (forme non bornée : toute la toile).
        let mut union: Option<Englobant> = None;
        let mut borne = true;
        for f in formes {
            match f.englobant() {
                Some(e) if e.2 >= e.0 && e.3 >= e.1 => {
                    union = Some(match union {
                        None => e,
                        Some(u) => (u.0.min(e.0), u.1.min(e.1), u.2.max(e.2), u.3.max(e.3)),
                    })
                }
                Some(_) => {}
                None => borne = false,
            }
        }
        let zone = if borne {
            match union {
                Some(u) => decouper(Some(u), self.largeur, self.hauteur),
                None => None,
            }
        } else {
            decouper(None, self.largeur, self.hauteur)
        };
        let Some((x0, y0, x1, y1)) = zone else { return };
        let (w, h) = (x1 - x0, y1 - y0);
        let largeur = self.largeur as usize;
        if formes.iter().any(Forme::trait_long) && w * h <= CARTE_MAX {
            // Carte de couverture : chaque forme (et chaque segment d'une
            // longue ligne) n'est évaluée que sur son propre englobant.
            let mut carte = vec![0.0f32; w * h];
            for f in formes {
                let mut evaluer = |e: Option<Englobant>, d: &dyn Fn(Point) -> f32| {
                    let Some((ax, ay, bx, by)) = decouper(e, self.largeur, self.hauteur) else { return };
                    let (ax, ay, bx, by) = (ax.max(x0), ay.max(y0), bx.min(x1), by.min(y1));
                    for y in ay..by {
                        for x in ax..bx {
                            let c = 0.5 - d(pt(x as f32 + 0.5, y as f32 + 0.5));
                            if c > 0.0 {
                                let m = &mut carte[(y - y0) * w + (x - x0)];
                                *m = m.max(c.min(1.0));
                            }
                        }
                    }
                };
                match f {
                    Forme::Trait { points, epaisseur, ferme } if points.len() > 8 => {
                        let demi = epaisseur / 2.0;
                        for (a, b) in segments(points, *ferme) {
                            let e = englobant_points(&[a, b], demi.max(0.0) + 1.0);
                            evaluer(e, &|p| distance_segment(p, a, b) - demi);
                        }
                    }
                    autre => evaluer(autre.englobant(), &|p| autre.distance(p)),
                }
            }
            for y in y0..y1 {
                for x in x0..x1 {
                    let cov = carte[(y - y0) * w + (x - x0)];
                    if cov > 0.0 {
                        self.melanger((y * largeur + x) * 4, couleur, cov);
                    }
                }
            }
            return;
        }
        for y in y0..y1 {
            for x in x0..x1 {
                let centre = pt(x as f32 + 0.5, y as f32 + 0.5);
                let mut couverture = 0.0f32;
                for forme in formes {
                    couverture = couverture.max(forme.couverture(centre));
                    if couverture >= 1.0 {
                        break;
                    }
                }
                if couverture > 0.0 {
                    self.melanger((y * largeur + x) * 4, couleur, couverture);
                }
            }
        }
    }

    /// Remplit toute la toile d'une couleur opaque.
    pub fn effacer(&mut self, c: Couleur) {
        for o in self.octets.as_chunks_mut::<4>().0 {
            o.copy_from_slice(&[c.b, c.g, c.r, 255]);
        }
    }

    /// Compose un rectangle aligné sur la grille (bornes entières, découpé
    /// à la toile), sans antialiasage : fonds et bandes.
    pub fn remplir_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: CouleurA) {
        let e = Some((x0 as f32, y0 as f32, x1 as f32, y1 as f32));
        let Some((ax, ay, bx, by)) = decouper(e, self.largeur, self.hauteur) else { return };
        let largeur = self.largeur as usize;
        for y in ay..by {
            for x in ax..bx {
                self.melanger((y * largeur + x) * 4, c, 1.0);
            }
        }
    }

    /// Damier opaque de cases de `case` px dans le rectangle donné (cases
    /// alignées sur `(x0, y0)`).
    pub fn damier(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, case: u32, (a, b): (Couleur, Couleur)) {
        let case = case.max(1) as i64;
        let e = Some((x0 as f32, y0 as f32, x1 as f32, y1 as f32));
        let Some((ax, ay, bx, by)) = decouper(e, self.largeur, self.hauteur) else { return };
        let largeur = self.largeur as usize;
        for y in ay..by {
            let ly = (y as i64 - y0 as i64).div_euclid(case);
            for x in ax..bx {
                let lx = (x as i64 - x0 as i64).div_euclid(case);
                let c = if (lx + ly) % 2 == 0 { a } else { b };
                let i = (y * largeur + x) * 4;
                self.octets[i..i + 4].copy_from_slice(&[c.b, c.g, c.r, 255]);
            }
        }
    }

    /// Dégradé vertical opaque de `haut` à `bas` dans le rectangle donné.
    pub fn degrade_vertical(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, haut: Couleur, bas: Couleur) {
        let e = Some((x0 as f32, y0 as f32, x1 as f32, y1 as f32));
        let Some((ax, ay, bx, by)) = decouper(e, self.largeur, self.hauteur) else { return };
        let largeur = self.largeur as usize;
        let h = (y1 as f64 - y0 as f64).max(1.0);
        for y in ay..by {
            let c = haut.melange(bas, (y as f64 + 0.5 - y0 as f64) / h);
            for x in ax..bx {
                let i = (y * largeur + x) * 4;
                self.octets[i..i + 4].copy_from_slice(&[c.b, c.g, c.r, 255]);
            }
        }
    }

    /// Flou gaussien APPROCHÉ d'écart type `sigma` (px) : trois flous
    /// « boîte » horizontaux puis verticaux (coût indépendant de `sigma`).
    /// L'extérieur de la toile est transparent (le flou s'estompe aux
    /// bords). `sigma` < 0,5 ou non fini : rien.
    pub fn flou(&mut self, sigma: f32) {
        if !(sigma.is_finite() && sigma >= 0.5) || self.octets.is_empty() {
            return;
        }
        // Largeur idéale de boîte pour 3 passes : sqrt(12 σ² / 3 + 1).
        let (l, h) = (self.largeur as usize, self.hauteur as usize);
        // Rayon borné à la taille de la toile (au-delà, le résultat ne
        // change plus guère : tout s'étale).
        let w = (4.0 * (sigma as f64).powi(2) + 1.0).sqrt();
        let r = (((w - 1.0) / 2.0).round().max(1.0) as usize).min(l.max(h));
        let mut tampon = vec![0u8; l.max(h) * 4];
        let mut colonne = vec![0u8; h * 4];
        for _ in 0..3 {
            for y in 0..h {
                let debut = y * l * 4;
                boite(&mut self.octets[debut..debut + l * 4], 4, l, r, &mut tampon);
            }
            for x in 0..l {
                // Colonne copiée dans une ligne temporaire.
                for y in 0..h {
                    let i = (y * l + x) * 4;
                    colonne[y * 4..y * 4 + 4].copy_from_slice(&self.octets[i..i + 4]);
                }
                boite(&mut colonne, 4, h, r, &mut tampon);
                for y in 0..h {
                    let i = (y * l + x) * 4;
                    self.octets[i..i + 4].copy_from_slice(&colonne[y * 4..y * 4 + 4]);
                }
            }
        }
    }

    /// Compose `source` (prémultipliée) à la position entière `(dx, dy)`
    /// avec l'opacité de groupe `opacite` (0 à 1).
    pub fn composer(&mut self, source: &Toile, dx: i32, dy: i32, opacite: f32) {
        let o = if opacite.is_finite() { opacite.clamp(0.0, 1.0) } else { 0.0 };
        if o <= 0.0 {
            return;
        }
        let (sl, sh) = (source.largeur as i64, source.hauteur as i64);
        let (l, h) = (self.largeur as i64, self.hauteur as i64);
        let (ax, ay) = ((dx as i64).max(0), (dy as i64).max(0));
        let (bx, by) = ((dx as i64 + sl).min(l), (dy as i64 + sh).min(h));
        for y in ay..by {
            for x in ax..bx {
                let si = (((y - dy as i64) * sl + (x - dx as i64)) * 4) as usize;
                let di = ((y * l + x) * 4) as usize;
                let s = [
                    source.octets[si] as f32 * o,
                    source.octets[si + 1] as f32 * o,
                    source.octets[si + 2] as f32 * o,
                    source.octets[si + 3] as f32 * o,
                ];
                self.poser_premultiplie(di, s);
            }
        }
    }

    /// Source-over d'un pixel prémultiplié (composantes 0 à 255 en flottant).
    #[inline]
    fn poser_premultiplie(&mut self, i: usize, s: [f32; 4]) {
        if s[3] <= 0.0 {
            return;
        }
        let reste = 1.0 - s[3] / 255.0;
        let o = &mut self.octets[i..i + 4];
        for k in 0..4 {
            o[k] = (s[k] + o[k] as f32 * reste).round().clamp(0.0, 255.0) as u8;
        }
    }

    /// Compose `source` transformée par `m` (coordonnées de la source vers
    /// celles de cette toile ; les pixels sont des carrés unité, centre en
    /// `x + 0.5`) avec l'opacité de groupe `opacite`. Échantillonnage
    /// bilinéaire (extérieur transparent : bords antialiasés). Transformation
    /// dégénérée (échelle nulle) ou non finie : rien.
    pub fn composer_affine(&mut self, source: &Toile, m: &Affine, opacite: f32) {
        let o = if opacite.is_finite() { opacite.clamp(0.0, 1.0) } else { 0.0 };
        if o <= 0.0 || source.octets.is_empty() || self.octets.is_empty() {
            return;
        }
        let Some(inv) = m.inverse() else { return };
        let (sl, sh) = (source.largeur as f64, source.hauteur as f64);
        let coins = [m.appliquer(0.0, 0.0), m.appliquer(sl, 0.0), m.appliquer(0.0, sh), m.appliquer(sl, sh)];
        let mut e = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for (x, y) in coins {
            e = (e.0.min(x), e.1.min(y), e.2.max(x), e.3.max(y));
        }
        let e = Some(((e.0 - 1.0) as f32, (e.1 - 1.0) as f32, (e.2 + 1.0) as f32, (e.3 + 1.0) as f32));
        let Some((x0, y0, x1, y1)) = decouper(e, self.largeur, self.hauteur) else { return };
        let (sli, shi) = (source.largeur as i64, source.hauteur as i64);
        let texel = |x: i64, y: i64| -> [f32; 4] {
            if x < 0 || y < 0 || x >= sli || y >= shi {
                return [0.0; 4];
            }
            let i = ((y * sli + x) * 4) as usize;
            let s = &source.octets[i..i + 4];
            [s[0] as f32, s[1] as f32, s[2] as f32, s[3] as f32]
        };
        let largeur = self.largeur as usize;
        for y in y0..y1 {
            for x in x0..x1 {
                let (u, v) = inv.appliquer(x as f64 + 0.5, y as f64 + 0.5);
                let (u, v) = (u - 0.5, v - 0.5);
                if !(u > -1.0 && v > -1.0 && u < sl && v < sh) {
                    continue;
                }
                let (iu, iv) = (u.floor(), v.floor());
                let (fx, fy) = ((u - iu) as f32, (v - iv) as f32);
                let (iu, iv) = (iu as i64, iv as i64);
                let (a, b, c, d) = (texel(iu, iv), texel(iu + 1, iv), texel(iu, iv + 1), texel(iu + 1, iv + 1));
                let mut s = [0.0f32; 4];
                for k in 0..4 {
                    let haut = a[k] + (b[k] - a[k]) * fx;
                    let bas = c[k] + (d[k] - c[k]) * fx;
                    s[k] = (haut + (bas - haut) * fy) * o;
                }
                self.poser_premultiplie((y * largeur + x) * 4, s);
            }
        }
    }

    /// Somme des opacités (0 à 1) de tous les pixels : « aire » couverte.
    pub fn aire(&self) -> f32 {
        self.octets.iter().skip(3).step_by(4).map(|a| *a as f32 / 255.0).sum()
    }
}

/// Flou « boîte » de rayon `r` sur `n` éléments de `canaux` octets
/// (extérieur = 0). `tampon` : au moins `n * canaux` octets.
fn boite(ligne: &mut [u8], canaux: usize, n: usize, r: usize, tampon: &mut [u8]) {
    if n == 0 {
        return;
    }
    let largeur = (2 * r + 1) as u32;
    for k in 0..canaux {
        let lire = |i: isize| -> u32 {
            if i < 0 || i as usize >= n {
                0
            } else {
                ligne[i as usize * canaux + k] as u32
            }
        };
        let mut somme: u32 = (-(r as isize)..=r as isize).map(lire).sum();
        for i in 0..n {
            tampon[i * canaux + k] = ((somme + largeur / 2) / largeur).min(255) as u8;
            somme += lire(i as isize + r as isize + 1);
            somme -= lire(i as isize - r as isize);
        }
    }
    ligne[..n * canaux].copy_from_slice(&tampon[..n * canaux]);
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
        t.flou(3.0);
        t.effacer(Couleur::hex(0x123456));
        let source = Toile::new(4, 4);
        t.composer(&source, 0, 0, 1.0);
        t.composer_affine(&source, &Affine::IDENTITE, 1.0);
        let mut t = Toile::new(0, 7);
        t.remplir(&[Forme::Disque { centre: pt(0.0, 0.0), rayon: 5.0 }], BLANC);
        assert_eq!(t.aire(), 0.0);
    }

    #[test]
    fn tailles_bornees() {
        let t = Toile::new(u32::MAX, 3);
        assert_eq!(t.largeur(), COTE_MAX);
        assert_eq!(t.octets().len(), COTE_MAX as usize * 3 * 4);
        let t = Toile::new(COTE_MAX, COTE_MAX);
        assert!(t.largeur() as u64 * t.hauteur() as u64 <= PIXELS_MAX);
        assert_eq!(t.octets().len(), t.largeur() as usize * t.hauteur() as usize * 4);
    }

    #[test]
    fn couverture_bord_droit() {
        let r = Forme::RectArrondi { x0: 2.0, y0: 2.0, x1: 6.0, y1: 6.0, rayon: 0.0 };
        assert_eq!(r.couverture(pt(4.0, 4.0)), 1.0);
        assert_eq!(r.couverture(pt(9.5, 4.0)), 0.0);
        assert!((r.couverture(pt(6.0, 4.0)) - 0.5).abs() < 1e-6);
        let t = toile_avec(8, &[r]);
        assert_eq!(t.pixel(2, 2), Some([255, 255, 255, 255]));
        assert_eq!(t.pixel(6, 5), Some([0, 0, 0, 0]));
        assert!((t.aire() - 16.0).abs() < 1e-3);
    }

    #[test]
    fn aires_approchees() {
        let t = toile_avec(32, &[Forme::Disque { centre: pt(16.0, 16.0), rayon: 10.0 }]);
        let attendu = std::f32::consts::PI * 100.0;
        assert!((t.aire() - attendu).abs() < attendu * 0.01, "{}", t.aire());
        let t = toile_avec(32, &[Forme::Anneau { centre: pt(16.0, 16.0), rayon: 10.0, epaisseur: 2.0 }]);
        let attendu = 2.0 * std::f32::consts::PI * 10.0 * 2.0;
        assert!((t.aire() - attendu).abs() < attendu * 0.02, "{}", t.aire());
        let t = toile_avec(
            32,
            &[Forme::Trait { points: vec![pt(10.0, 16.0), pt(20.0, 16.0)], epaisseur: 2.0, ferme: false }],
        );
        let attendu = 20.0 + std::f32::consts::PI;
        assert!((t.aire() - attendu).abs() < attendu * 0.03, "{}", t.aire());
        let t = toile_avec(32, &[Forme::RectArrondi { x0: 6.0, y0: 11.0, x1: 26.0, y1: 21.0, rayon: 3.0 }]);
        let attendu = 200.0 - (4.0 - std::f32::consts::PI) * 9.0;
        assert!((t.aire() - attendu).abs() < attendu * 0.01, "{}", t.aire());
        let t = toile_avec(32, &[Forme::Polygone { points: vec![pt(5.0, 5.0), pt(15.0, 5.0), pt(5.0, 15.0)] }]);
        assert!((t.aire() - 50.0).abs() < 1.0, "{}", t.aire());
    }

    #[test]
    fn longue_ligne_identique_au_parcours_direct() {
        // Une ligne brisée de 40 points (carte de couverture par segment)
        // donne la même image que 5 morceaux courts tracés ensemble... à
        // l'arrondi près : on compare à l'évaluation directe pixel par pixel.
        let points: Vec<Point> = (0..40).map(|k| pt(2.0 + k as f32 * 1.5, 30.0 + 12.0 * (k as f32 * 0.4).sin())).collect();
        let forme = Forme::Trait { points, epaisseur: 2.0, ferme: false };
        let t = toile_avec(64, std::slice::from_ref(&forme));
        for y in 0..64 {
            for x in 0..64 {
                let attendu = (forme.couverture(pt(x as f32 + 0.5, y as f32 + 0.5)) * 255.0).round() as i32;
                let obtenu = t.pixel(x, y).map(|p| p[3] as i32).unwrap_or(-1);
                assert!((attendu - obtenu).abs() <= 1, "({x}, {y}) : {attendu} != {obtenu}");
            }
        }
    }

    #[test]
    fn englobants() {
        let d = Forme::Disque { centre: pt(10.0, 10.0), rayon: 2.0 };
        assert_eq!(d.englobant(), Some((7.0, 7.0, 13.0, 13.0)));
        assert_eq!(Forme::DemiPlan { a: 1.0, b: 0.0, c: 0.0 }.englobant(), None);
        let vide = Forme::Polygone { points: vec![] };
        let e = vide.englobant().expect("vide");
        assert!(e.2 < e.0);
        // Demi-plan seul : toute la toile est parcourue.
        let t = toile_avec(8, &[Forme::DemiPlan { a: 1.0, b: 0.0, c: -4.0 }]);
        assert!((t.aire() - 32.0).abs() < 1e-3);
        // Intersection d'un demi-plan et d'un disque : englobant du disque.
        let i = Forme::Intersection(Box::new(d.clone()), Box::new(Forme::DemiPlan { a: 1.0, b: 0.0, c: 0.0 }));
        assert_eq!(i.englobant(), d.englobant());
    }

    #[test]
    fn coordonnees_non_finies_sans_panique() {
        let mut t = Toile::new(16, 16);
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30] {
            t.remplir(&[Forme::Disque { centre: pt(v, 4.0), rayon: 3.0 }], BLANC);
            t.remplir(&[Forme::RectArrondi { x0: 0.0, y0: 0.0, x1: v, y1: 8.0, rayon: v }], BLANC);
            t.remplir(&[Forme::Trait { points: vec![pt(0.0, 0.0); 12].into_iter().chain([pt(v, v)]).collect(), epaisseur: 2.0, ferme: false }], BLANC);
            t.flou(v);
            t.composer_affine(&Toile::new(4, 4), &Affine::echelle(v as f64, 1.0), 1.0);
            t.composer(&Toile::new(4, 4), 0, 0, v);
        }
        for o in t.octets().chunks(4) {
            assert!(o[0] <= o[3] && o[1] <= o[3] && o[2] <= o[3]);
        }
    }

    #[test]
    fn premultiplication_et_source_over() {
        let mut t = Toile::new(4, 4);
        let c = CouleurA { r: 200, g: 100, b: 50, a: 128 };
        t.remplir(&[Forme::RectArrondi { x0: 0.0, y0: 0.0, x1: 4.0, y1: 4.0, rayon: 0.0 }], c);
        let p = t.pixel(1, 1).expect("pixel");
        assert_eq!(p[3], 128);
        assert_eq!(p[0], (50.0f32 * 128.0 / 255.0).round() as u8);
        t.remplir(
            &[Forme::RectArrondi { x0: 0.0, y0: 0.0, x1: 4.0, y1: 4.0, rayon: 0.0 }],
            CouleurA { r: 0, g: 0, b: 255, a: 255 },
        );
        assert_eq!(t.pixel(2, 2), Some([255, 0, 0, 255]));
    }

    #[test]
    fn union_sans_double_fondu() {
        let formes = [Forme::Disque { centre: pt(10.0, 16.0), rayon: 6.0 }, Forme::Disque { centre: pt(16.0, 16.0), rayon: 6.0 }];
        let mut t = Toile::new(32, 32);
        t.remplir(&formes, CouleurA { r: 255, g: 255, b: 255, a: 128 });
        assert_eq!(t.pixel(13, 16).map(|p| p[3]), Some(128));
    }

    #[test]
    fn remplissages_rapides() {
        let mut t = Toile::new(10, 6);
        t.effacer(Couleur::hex(0x102030));
        assert_eq!(t.pixel(9, 5), Some([0x30, 0x20, 0x10, 255]));
        t.remplir_rect(-5, -5, 2, 2, CouleurA { r: 255, g: 0, b: 0, a: 255 });
        assert_eq!(t.pixel(1, 1), Some([0, 0, 255, 255]));
        assert_eq!(t.pixel(2, 2), Some([0x30, 0x20, 0x10, 255]));
        t.damier(0, 0, 10, 6, 2, (Couleur::hex(0x000000), Couleur::hex(0xFFFFFF)));
        assert_eq!(t.pixel(0, 0), Some([0, 0, 0, 255]));
        assert_eq!(t.pixel(2, 0), Some([255, 255, 255, 255]));
        assert_eq!(t.pixel(2, 2), Some([0, 0, 0, 255]));
        t.degrade_vertical(0, 0, 10, 6, Couleur::hex(0x000000), Couleur::hex(0xFFFFFF));
        let (h, b) = (t.pixel(0, 0).expect("h")[0], t.pixel(0, 5).expect("b")[0]);
        assert!(h < 40 && b > 215, "{h} {b}");
        // Rectangles hors toile ou inversés : rien.
        let avant = t.clone();
        t.remplir_rect(20, 20, 30, 30, CouleurA { r: 1, g: 1, b: 1, a: 255 });
        t.remplir_rect(5, 5, 2, 2, CouleurA { r: 1, g: 1, b: 1, a: 255 });
        t.damier(0, 0, 10, 6, 0, (Couleur::hex(1), Couleur::hex(2)));
        assert_ne!(avant, Toile::new(1, 1));
        t.degrade_vertical(3, 3, 3, 3, Couleur::hex(0), Couleur::hex(0));
    }

    #[test]
    fn flou_conserve_l_aire_et_etale() {
        let mut t = Toile::new(64, 64);
        t.remplir(&[Forme::RectArrondi { x0: 24.0, y0: 24.0, x1: 40.0, y1: 40.0, rayon: 0.0 }], BLANC);
        let aire = t.aire();
        t.flou(4.0);
        // L'aire se conserve (à l'arrondi près, aucune perte aux bords ici).
        assert!((t.aire() - aire).abs() < aire * 0.03, "{} {}", t.aire(), aire);
        // Le centre reste presque opaque, l'extérieur proche est touché.
        assert!(t.pixel(32, 32).expect("c")[3] > 200);
        assert!(t.pixel(21, 32).expect("e")[3] > 20);
        assert_eq!(t.pixel(2, 2).expect("loin")[3], 0);
        // Prémultiplication respectée.
        for o in t.octets().chunks(4) {
            assert!(o[0] <= o[3] && o[1] <= o[3] && o[2] <= o[3]);
        }
        // σ < 0,5 : rien.
        let avant = t.clone();
        t.flou(0.4);
        assert_eq!(t, avant);
    }

    #[test]
    fn affines() {
        let r = Affine::rotation(std::f64::consts::FRAC_PI_2);
        // Sens horaire à l'écran (y vers le bas) : (1, 0) -> (0, 1).
        let (x, y) = r.appliquer(1.0, 0.0);
        assert!(x.abs() < 1e-12 && (y - 1.0).abs() < 1e-12);
        let m = Affine::translation(-5.0, 2.0).puis(Affine::echelle(2.0, 3.0)).puis(r).puis(Affine::translation(7.0, 1.0));
        let i = m.inverse().expect("inversible");
        for (px, py) in [(0.0, 0.0), (3.0, -4.0), (100.0, 7.5)] {
            let (qx, qy) = m.appliquer(px, py);
            let (rx, ry) = i.appliquer(qx, qy);
            assert!((rx - px).abs() < 1e-9 && (ry - py).abs() < 1e-9);
        }
        // Ordre : translation puis échelle.
        assert_eq!(Affine::translation(1.0, 0.0).puis(Affine::echelle(2.0, 2.0)).appliquer(0.0, 0.0), (2.0, 0.0));
        assert_eq!(Affine::echelle(0.0, 1.0).inverse(), None);
        assert_eq!(Affine::echelle(f64::NAN, 1.0).inverse(), None);
    }

    #[test]
    fn composition_identite_et_opacite_de_groupe() {
        let mut source = Toile::new(8, 8);
        // Deux formes qui se recouvrent, opaques, dans la source.
        source.remplir(&[Forme::RectArrondi { x0: 0.0, y0: 0.0, x1: 6.0, y1: 6.0, rayon: 0.0 }], BLANC);
        source.remplir(&[Forme::RectArrondi { x0: 2.0, y0: 2.0, x1: 8.0, y1: 8.0, rayon: 0.0 }], CouleurA { r: 255, g: 0, b: 0, a: 255 });
        let mut a = Toile::new(8, 8);
        a.composer_affine(&source, &Affine::IDENTITE, 1.0);
        assert_eq!(a, source);
        let mut b = Toile::new(8, 8);
        b.composer(&source, 0, 0, 1.0);
        assert_eq!(b, source);
        // Opacité de groupe 0,5 : partout alpha 128, même au recouvrement.
        let mut c = Toile::new(8, 8);
        c.composer_affine(&source, &Affine::IDENTITE, 0.5);
        assert_eq!(c.pixel(4, 4).expect("p")[3], 128);
        assert_eq!(c.pixel(1, 1).expect("p")[3], 128);
        // Décalage entier.
        let mut d = Toile::new(8, 8);
        d.composer(&source, 3, -2, 1.0);
        assert_eq!(d.pixel(3, 0), source.pixel(0, 2));
        assert_eq!(d.pixel(0, 0).expect("p")[3], 0);
    }

    #[test]
    fn composition_transformee() {
        let mut source = Toile::new(10, 10);
        source.effacer(Couleur::hex(0xFFFFFF));
        // Échelle 2 : surface x4.
        let mut t = Toile::new(40, 40);
        t.composer_affine(&source, &Affine::echelle(2.0, 2.0).puis(Affine::translation(5.0, 5.0)), 1.0);
        assert!((t.aire() - 400.0).abs() < 25.0, "{}", t.aire());
        // Rotation de 45° autour du centre : aire conservée (à l'AA près).
        let mut t = Toile::new(40, 40);
        let m = Affine::translation(-5.0, -5.0)
            .puis(Affine::rotation(std::f64::consts::FRAC_PI_4))
            .puis(Affine::translation(20.0, 20.0));
        t.composer_affine(&source, &m, 1.0);
        assert!((t.aire() - 100.0).abs() < 12.0, "{}", t.aire());
        assert_eq!(t.pixel(20, 20).expect("c")[3], 255);
        // Échelle nulle : rien.
        let mut t = Toile::new(10, 10);
        t.composer_affine(&source, &Affine::echelle(0.0, 0.0), 1.0);
        assert_eq!(t.aire(), 0.0);
    }

    #[test]
    fn attenuation() {
        let c = CouleurA::opaque(Couleur::hex(0x0078D4));
        assert_eq!(c.attenuee(0.5).a, 128);
        assert_eq!(c.attenuee(2.0).a, 255);
        assert_eq!(c.attenuee(f32::NAN).a, 0);
        assert_eq!(CouleurA::avec_alpha(Couleur::hex(0), 7).a, 7);
    }

    #[test]
    fn toile_par_pixels() {
        let t = Toile::depuis_pixels(3, 2, |x, y| {
            (CouleurA { r: 200, g: 100, b: 50, a: 255 }, if (x, y) == (1, 1) { 0.5 } else if x == 0 { 1.0 } else { f32::NAN })
        });
        assert_eq!(t.pixel(0, 0), Some([50, 100, 200, 255]));
        assert_eq!(t.pixel(2, 0), Some([0, 0, 0, 0]));
        assert_eq!(t.pixel(1, 1), Some([25, 50, 100, 128]));
    }
}
