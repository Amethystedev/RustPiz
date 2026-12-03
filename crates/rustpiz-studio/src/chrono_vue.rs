//! Géométrie de la timeline (logique pure).
//!
//! ```text
//! +-------------+-----------------------------------------------+
//! | coin        | règle : graduations, poignée de la tête       |
//! +-------------+-----------------------------------------------+
//! | Échelle     |  courbe, images clés  ◆───◆                   |
//! | Opacité     |  ...                      |  (tête de lecture)  |
//! | ...         |                                               |
//! +-------------+-----------------------------------------------+
//!   étiquettes     pistes (défilement horizontal = temps,
//!                   vertical = pistes)
//! ```
//!
//! Toutes les positions sont en PIXELS PHYSIQUES dans le repère de la zone
//! donnée par la coque (DPI appliqué par [`facteur`](DispositionChrono::facteur)).
//! Axe des temps : millisecondes de la chronologie (fermeture), zoom en
//! pixels par milliseconde, défilement horizontal = premier instant visible.
//! Axe des valeurs : une plage d'affichage par piste ([`plage_affichage`]),
//! FIGÉE pendant un glisser (sinon la plage suivrait la souris).

use rustpiz_rpfx::Cible;

use crate::edition::{Document, SelImage};
use crate::evaluation::{self, ImageMs};
use crate::geometrie::{dpi, Rect};
use crate::texte::nombre_fr;

/// Largeur de la colonne des étiquettes (px logiques).
pub const LARGEUR_ETIQUETTES: f32 = 168.0;
/// Hauteur de la règle (px logiques).
pub const HAUTEUR_REGLE: f32 = 30.0;
/// Hauteur d'une piste (px logiques).
pub const HAUTEUR_PISTE: f32 = 56.0;
/// Marges horizontales de l'axe des temps (px logiques) : l'image à 0 ms
/// et celle de la fin restent entièrement visibles et cliquables.
pub const MARGE_TEMPS_GAUCHE: f32 = 14.0;
pub const MARGE_TEMPS_DROITE: f32 = 18.0;
/// Marge verticale intérieure d'une piste (px logiques).
pub const MARGE_VALEUR: f32 = 10.0;
/// Rayon d'une image clé (px logiques).
pub const RAYON_IMAGE: f32 = 5.5;
/// Tolérance de clic autour d'une image clé ou de la tête (px logiques).
pub const TOLERANCE: f32 = 4.0;
/// Zoom maximal (px logiques par ms).
pub const ZOOM_MAX: f64 = 20.0;
/// Espace minimal entre deux graduations numérotées (px logiques).
pub const ESPACE_GRADUATIONS: f64 = 64.0;

/// Zones de la timeline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DispositionChrono {
    pub zone: Rect,
    pub facteur: f32,
    pub coin: Rect,
    pub regle: Rect,
    pub etiquettes: Rect,
    pub pistes: Rect,
    pub hauteur_piste: i32,
    /// Abscisses de l'axe des temps (avec marges) dans la zone des pistes.
    pub temps_x0: i32,
    pub temps_x1: i32,
}

impl DispositionChrono {
    /// Disposition pour une zone et un facteur DPI (1 = 96 DPI). Les zones
    /// trop petites donnent des rectangles réduits ou vides, jamais de
    /// panique.
    pub fn calculer(zone: Rect, facteur: f32) -> DispositionChrono {
        let f = if facteur.is_finite() && facteur > 0.0 { facteur.clamp(0.5, 8.0) } else { 1.0 };
        let l = zone.largeur();
        let h = zone.hauteur();
        let etiquettes_l = dpi(LARGEUR_ETIQUETTES, f).min(l / 3);
        let regle_h = dpi(HAUTEUR_REGLE, f).min(h / 2);
        let (g, hh) = (zone.gauche, zone.haut);
        let x_sep = g + etiquettes_l;
        let y_sep = hh + regle_h;
        let pistes = Rect::new(x_sep, y_sep, g + l, hh + h);
        let mg = dpi(MARGE_TEMPS_GAUCHE, f).min(pistes.largeur() / 4);
        let md = dpi(MARGE_TEMPS_DROITE, f).min(pistes.largeur() / 4);
        DispositionChrono {
            zone: Rect::new(g, hh, g + l, hh + h),
            facteur: f,
            coin: Rect::new(g, hh, x_sep, y_sep),
            regle: Rect::new(x_sep, hh, g + l, y_sep),
            etiquettes: Rect::new(g, y_sep, x_sep, hh + h),
            pistes,
            hauteur_piste: dpi(HAUTEUR_PISTE, f).max(8),
            temps_x0: pistes.gauche + mg,
            temps_x1: (pistes.droite - md).max(pistes.gauche + mg),
        }
    }

    /// Longueur logique mise à l'échelle (px physiques).
    pub fn px(&self, logique: f32) -> f64 {
        logique as f64 * self.facteur as f64
    }
}

/// Graduation de la règle.
#[derive(Debug, Clone, PartialEq)]
pub struct Graduation {
    pub t_ms: f64,
    pub x: f64,
    pub majeure: bool,
    pub libelle: Option<String>,
}

/// Pas de graduation (majeure, mineure) en ms.
const PAS: [(f64, f64); 12] = [
    (2.0, 1.0),
    (5.0, 1.0),
    (10.0, 2.0),
    (20.0, 5.0),
    (25.0, 5.0),
    (50.0, 10.0),
    (100.0, 20.0),
    (200.0, 50.0),
    (250.0, 50.0),
    (500.0, 100.0),
    (1000.0, 200.0),
    (2000.0, 500.0),
];

/// Axe des temps : zoom et défilement horizontal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VueTemps {
    duree_ms: f64,
    /// Premier instant visible (ms) à l'abscisse `x0`.
    debut_ms: f64,
    px_par_ms: f64,
    x0: f64,
    largeur: f64,
    facteur: f64,
}

impl VueTemps {
    /// Vue qui montre toute la durée.
    pub fn new(disp: &DispositionChrono, duree_ms: f64) -> VueTemps {
        let mut v = VueTemps {
            duree_ms: duree_positive(duree_ms),
            debut_ms: 0.0,
            px_par_ms: 1.0,
            x0: disp.temps_x0 as f64,
            largeur: (disp.temps_x1 - disp.temps_x0).max(0) as f64,
            facteur: disp.facteur as f64,
        };
        v.px_par_ms = v.zoom_min();
        v
    }

    /// Nouvelle taille ou nouvelle durée : le zoom relatif est conservé
    /// autant que possible, puis tout est borné.
    pub fn adapter(&mut self, disp: &DispositionChrono, duree_ms: f64) {
        let tout_visible = self.px_par_ms <= self.zoom_min() * (1.0 + 1e-9);
        self.duree_ms = duree_positive(duree_ms);
        self.x0 = disp.temps_x0 as f64;
        self.largeur = (disp.temps_x1 - disp.temps_x0).max(0) as f64;
        self.facteur = disp.facteur as f64;
        if tout_visible {
            self.px_par_ms = self.zoom_min();
        }
        self.borner();
    }

    pub fn duree_ms(&self) -> f64 {
        self.duree_ms
    }

    pub fn px_par_ms(&self) -> f64 {
        self.px_par_ms
    }

    pub fn debut_ms(&self) -> f64 {
        self.debut_ms
    }

    /// Zoom minimal : toute la durée tient dans la largeur.
    pub fn zoom_min(&self) -> f64 {
        if self.duree_ms > 0.0 && self.largeur > 0.0 {
            (self.largeur / self.duree_ms).min(self.zoom_max())
        } else {
            1.0
        }
    }

    /// Zoom maximal (px physiques par ms).
    pub fn zoom_max(&self) -> f64 {
        ZOOM_MAX * self.facteur
    }

    /// Instants visibles (début, fin).
    pub fn visible(&self) -> (f64, f64) {
        (self.debut_ms, self.debut_ms + self.largeur / self.px_par_ms)
    }

    pub fn temps_vers_x(&self, t_ms: f64) -> f64 {
        self.x0 + (t_ms - self.debut_ms) * self.px_par_ms
    }

    pub fn x_vers_temps(&self, x: f64) -> f64 {
        self.debut_ms + (x - self.x0) / self.px_par_ms
    }

    fn borner(&mut self) {
        let (zmin, zmax) = (self.zoom_min(), self.zoom_max().max(self.zoom_min()));
        if !self.px_par_ms.is_finite() {
            self.px_par_ms = zmin;
        }
        self.px_par_ms = self.px_par_ms.clamp(zmin, zmax);
        let max_debut = (self.duree_ms - self.largeur / self.px_par_ms).max(0.0);
        if !self.debut_ms.is_finite() {
            self.debut_ms = 0.0;
        }
        self.debut_ms = self.debut_ms.clamp(0.0, max_debut);
    }

    /// Zoom multiplié par `facteur` en gardant fixe l'instant sous `ancre_x`.
    pub fn zoomer(&mut self, facteur: f64, ancre_x: f64) {
        if !(facteur.is_finite() && facteur > 0.0 && ancre_x.is_finite()) {
            return;
        }
        let t = self.x_vers_temps(ancre_x);
        self.px_par_ms *= facteur;
        self.borner();
        self.debut_ms = t - (ancre_x - self.x0) / self.px_par_ms;
        self.borner();
    }

    /// Montre toute la durée.
    pub fn tout_voir(&mut self) {
        self.px_par_ms = self.zoom_min();
        self.debut_ms = 0.0;
        self.borner();
    }

    /// Défile de `dx` pixels (positif : vers la droite, instants plus tardifs).
    pub fn defiler_px(&mut self, dx: f64) {
        if dx.is_finite() {
            self.debut_ms += dx / self.px_par_ms;
            self.borner();
        }
    }

    /// Fixe le premier instant visible.
    pub fn definir_debut(&mut self, debut_ms: f64) {
        self.debut_ms = debut_ms;
        self.borner();
    }

    /// Défile juste assez pour montrer l'instant `t_ms`.
    pub fn rendre_visible(&mut self, t_ms: f64) {
        if !t_ms.is_finite() {
            return;
        }
        let (a, b) = self.visible();
        if t_ms < a {
            self.debut_ms = t_ms;
        } else if t_ms > b {
            self.debut_ms = t_ms - self.largeur / self.px_par_ms;
        }
        self.borner();
    }

    /// Pas (majeur, mineur) des graduations pour le zoom courant.
    pub fn pas_graduations(&self) -> (f64, f64) {
        let min = ESPACE_GRADUATIONS * self.facteur;
        PAS.iter().copied().find(|(majeur, _)| majeur * self.px_par_ms >= min).unwrap_or(PAS[PAS.len() - 1])
    }

    /// Graduations visibles (de 0 à la durée). Les majeures portent un
    /// libellé (« 250 ms »), les mineures n'apparaissent que si elles sont
    /// espacées d'au moins 6 px logiques.
    pub fn graduations(&self) -> Vec<Graduation> {
        let (majeur, mineur) = self.pas_graduations();
        let pas = if mineur * self.px_par_ms >= 6.0 * self.facteur { mineur } else { majeur };
        let (a, b) = self.visible();
        let (a, b) = (a.max(0.0), b.min(self.duree_ms));
        let mut v = Vec::new();
        if pas.is_nan() || pas <= 0.0 || b < a {
            return v;
        }
        let mut k = (a / pas).floor() as i64;
        let fin = (b / pas).ceil() as i64;
        while k <= fin && v.len() < 4096 {
            let t = k as f64 * pas;
            if t >= a - 1e-9 && t <= b + 1e-9 {
                let majeure = ((t / majeur).round() * majeur - t).abs() < 1e-6;
                v.push(Graduation {
                    t_ms: t,
                    x: self.temps_vers_x(t),
                    majeure,
                    libelle: majeure.then(|| if t == 0.0 { "0".to_string() } else { format!("{} ms", nombre_fr(t, 0)) }),
                });
            }
            k += 1;
        }
        v
    }
}

fn duree_positive(d: f64) -> f64 {
    if d.is_finite() && d > 0.0 {
        d
    } else {
        1.0
    }
}

/// Étendue minimale de la plage d'affichage d'une piste.
fn etendue_min(c: Cible) -> f64 {
    match c {
        Cible::DecalageX | Cible::DecalageY => 0.25,
        Cible::Echelle | Cible::EchelleX | Cible::EchelleY => 0.5,
        Cible::Rotation => 90.0,
        Cible::Opacite => 1.0,
        Cible::Flou => 10.0,
        Cible::P(_) => 1.0,
    }
}

/// Plage de valeurs affichée pour une piste : englobe les images clés et la
/// valeur neutre, étendue minimale par type de piste, 8 % de marge, bornée
/// aux bornes du format. Opacité : toujours 0 à 1.
pub fn plage_affichage(c: Cible, images: &[ImageMs]) -> (f64, f64) {
    let (bmin, bmax) = c.bornes();
    if c == Cible::Opacite {
        return (0.0, 1.0);
    }
    let n = evaluation::neutre(c);
    let (mut lo, mut hi) = images.iter().map(|i| i.v).filter(|v| v.is_finite()).fold((n, n), |(a, b), v| (a.min(v), b.max(v)));
    let etendue = (hi - lo).max(etendue_min(c));
    let milieu = (lo + hi) / 2.0;
    if hi - lo < etendue {
        lo = milieu - etendue / 2.0;
        hi = milieu + etendue / 2.0;
    }
    let marge = (hi - lo) * 0.08;
    lo = (lo - marge).max(bmin);
    hi = (hi + marge).min(bmax);
    if hi - lo < 1e-9 {
        (bmin, bmax)
    } else {
        (lo, hi)
    }
}

/// Pas de valeur « agréable » pour une plage (≈ 1/200 de l'étendue,
/// arrondi à une puissance de 10) : arrondi des glissers.
pub fn pas_valeur(plage: (f64, f64)) -> f64 {
    let e = (plage.1 - plage.0).abs();
    if !(e.is_finite() && e > 0.0) {
        return 0.001;
    }
    10f64.powf((e / 200.0).log10().floor()).max(1e-4)
}

/// Pistes affichées (ordre du document) et défilement vertical.
#[derive(Debug, Clone, PartialEq)]
pub struct VuePistes {
    pub cibles: Vec<Cible>,
    pub plages: Vec<(f64, f64)>,
    defilement_y: i32,
}

impl VuePistes {
    pub fn depuis(doc: &Document) -> VuePistes {
        let cibles = doc.pistes();
        let plages = cibles.iter().map(|c| plage_affichage(*c, &doc.images_ms(*c))).collect();
        VuePistes { cibles, plages, defilement_y: 0 }
    }

    pub fn defilement_y(&self) -> i32 {
        self.defilement_y
    }

    /// Hauteur totale des pistes (px).
    pub fn hauteur_totale(&self, disp: &DispositionChrono) -> i32 {
        (self.cibles.len() as i32).saturating_mul(disp.hauteur_piste)
    }

    /// Défilement vertical maximal (px).
    pub fn defilement_max(&self, disp: &DispositionChrono) -> i32 {
        (self.hauteur_totale(disp) - disp.pistes.hauteur()).max(0)
    }

    /// Défile verticalement (borné).
    pub fn defiler_y(&mut self, disp: &DispositionChrono, dy: i32) {
        self.defilement_y = self.defilement_y.saturating_add(dy).clamp(0, self.defilement_max(disp));
    }

    /// Rectangle de la ligne `k` (zone des pistes, défilement appliqué ;
    /// peut déborder de la zone visible).
    pub fn ligne(&self, disp: &DispositionChrono, k: usize) -> Rect {
        let haut = disp.pistes.haut + (k as i32).saturating_mul(disp.hauteur_piste) - self.defilement_y;
        Rect::new(disp.zone.gauche, haut, disp.zone.droite, haut + disp.hauteur_piste)
    }

    /// Index de la ligne sous l'ordonnée `y` (dans la zone des pistes).
    pub fn index_a_y(&self, disp: &DispositionChrono, y: i32) -> Option<usize> {
        if y < disp.pistes.haut || y >= disp.pistes.bas {
            return None;
        }
        let k = (y - disp.pistes.haut + self.defilement_y) / disp.hauteur_piste.max(1);
        (k >= 0 && (k as usize) < self.cibles.len()).then_some(k as usize)
    }

    pub fn index_de(&self, c: Cible) -> Option<usize> {
        self.cibles.iter().position(|x| *x == c)
    }

    /// Défile juste assez pour montrer la ligne `k`.
    pub fn rendre_visible(&mut self, disp: &DispositionChrono, k: usize) {
        let haut = (k as i32).saturating_mul(disp.hauteur_piste);
        let bas = haut + disp.hauteur_piste;
        if haut < self.defilement_y {
            self.defilement_y = haut;
        } else if bas > self.defilement_y + disp.pistes.hauteur() {
            self.defilement_y = bas - disp.pistes.hauteur();
        }
        self.defilement_y = self.defilement_y.clamp(0, self.defilement_max(disp));
    }
}

/// Conversion valeur <-> ordonnée dans une ligne (valeurs croissantes vers
/// le haut).
pub fn valeur_vers_y(ligne: &Rect, plage: (f64, f64), marge: f64, v: f64) -> f64 {
    let (haut, bas) = (ligne.haut as f64 + marge, ligne.bas as f64 - marge);
    let e = plage.1 - plage.0;
    if !(e.is_finite() && e > 0.0) {
        return (haut + bas) / 2.0;
    }
    bas - (v - plage.0) / e * (bas - haut).max(1.0)
}

/// Inverse de [`valeur_vers_y`].
pub fn y_vers_valeur(ligne: &Rect, plage: (f64, f64), marge: f64, y: f64) -> f64 {
    let (haut, bas) = (ligne.haut as f64 + marge, ligne.bas as f64 - marge);
    let e = plage.1 - plage.0;
    plage.0 + (bas - y) / (bas - haut).max(1.0) * e
}

/// Élément sous le pointeur.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Touche {
    Rien,
    /// Règle, à l'instant donné (clic = déplacer la tête).
    Regle { t_ms: f64 },
    /// Tête de lecture (poignée dans la règle ou trait dans les pistes).
    TeteLecture,
    ImageCle(SelImage),
    /// Fond d'une piste (double-clic = ajouter une image clé).
    Piste { cible: Cible, t_ms: f64, v: f64 },
    /// Étiquette d'une piste.
    Etiquette(Cible),
}

/// Contrainte d'axe d'un glisser (Maj enfoncée).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Contrainte {
    Libre,
    /// Garde l'axe du plus grand déplacement depuis le début.
    Axe,
}

/// Glisser en cours.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Glisser {
    Image {
        sel: SelImage,
        /// Plage de la piste FIGÉE au début.
        plage: (f64, f64),
        /// Écart souris - centre de l'image au début (px).
        ecart: (f64, f64),
        depart_souris: (f64, f64),
        depart: (f64, f64),
        /// Rectangle de la ligne au début (défilement figé).
        ligne: Rect,
    },
    Tete,
    /// Défilement horizontal à la souris (bouton du milieu).
    Defilement { depart_x: f64, debut_ms: f64 },
}

/// Résultat d'un pas de glisser.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PositionGlisser {
    /// Demande de déplacement (bornée ensuite par `Document::deplacer_image`).
    Image { sel: SelImage, t_ms: f64, v: f64 },
    Tete { t_ms: f64 },
    Debut { debut_ms: f64 },
}

/// Direction de navigation au clavier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Gauche,
    Droite,
    Haut,
    Bas,
    Debut,
    Fin,
}

/// Géométrie complète de la timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct VueChrono {
    pub disp: DispositionChrono,
    pub temps: VueTemps,
    pub pistes: VuePistes,
}

impl VueChrono {
    pub fn new(zone: Rect, facteur: f32, doc: &Document) -> VueChrono {
        let disp = DispositionChrono::calculer(zone, facteur);
        VueChrono { disp, temps: VueTemps::new(&disp, doc.duree_ms()), pistes: VuePistes::depuis(doc) }
    }

    /// Nouvelle zone, nouveau DPI ou document modifié : zoom et défilements
    /// conservés (bornés). `figer_plages` : pendant un glisser, les plages
    /// des pistes ne sont pas recalculées.
    pub fn mettre_a_jour(&mut self, zone: Rect, facteur: f32, doc: &Document, figer_plages: bool) {
        self.disp = DispositionChrono::calculer(zone, facteur);
        self.temps.adapter(&self.disp, doc.duree_ms());
        let defil = self.pistes.defilement_y;
        let anciennes = std::mem::replace(&mut self.pistes, VuePistes::depuis(doc));
        if figer_plages {
            for (k, c) in self.pistes.cibles.clone().iter().enumerate() {
                if let Some(j) = anciennes.index_de(*c) {
                    self.pistes.plages[k] = anciennes.plages[j];
                }
            }
        }
        self.pistes.defilement_y = defil;
        self.pistes.defiler_y(&self.disp, 0);
    }

    /// Marge verticale intérieure d'une ligne (px).
    pub fn marge_valeur(&self) -> f64 {
        self.disp.px(MARGE_VALEUR).min(self.disp.hauteur_piste as f64 / 3.0)
    }

    /// Centre (px) d'une image clé.
    pub fn position_image(&self, doc: &Document, sel: SelImage) -> Option<(f64, f64)> {
        let k = self.pistes.index_de(sel.cible)?;
        let image = doc.image(sel)?;
        let ligne = self.pistes.ligne(&self.disp, k);
        Some((self.temps.temps_vers_x(image.t_ms), valeur_vers_y(&ligne, self.pistes.plages[k], self.marge_valeur(), image.v)))
    }

    /// Élément sous `(x, y)`. `tete_ms` : temps de la tête de lecture.
    pub fn toucher(&self, doc: &Document, tete_ms: f64, x: i32, y: i32) -> Touche {
        let d = &self.disp;
        if !d.zone.contient(x, y) {
            return Touche::Rien;
        }
        let (xf, yf) = (x as f64, y as f64);
        let tol = d.px(TOLERANCE);
        let x_tete = self.temps.temps_vers_x(tete_ms);
        if d.regle.contient(x, y) {
            if (xf - x_tete).abs() <= d.px(6.0) + tol {
                return Touche::TeteLecture;
            }
            return Touche::Regle { t_ms: self.temps.x_vers_temps(xf).clamp(0.0, self.temps.duree_ms()) };
        }
        let Some(k) = self.pistes.index_a_y(d, y) else { return Touche::Rien };
        let cible = self.pistes.cibles[k];
        if d.etiquettes.contient(x, y) {
            return Touche::Etiquette(cible);
        }
        if !d.pistes.contient(x, y) {
            return Touche::Rien;
        }
        let ligne = self.pistes.ligne(d, k);
        let plage = self.pistes.plages[k];
        let marge = self.marge_valeur();
        let rayon = d.px(RAYON_IMAGE) + tol;
        let mut meilleure: Option<(usize, f64)> = None;
        for (i, image) in doc.images_ms(cible).iter().enumerate() {
            let (ix, iy) = (self.temps.temps_vers_x(image.t_ms), valeur_vers_y(&ligne, plage, marge, image.v));
            let dist = ((ix - xf).powi(2) + (iy - yf).powi(2)).sqrt();
            // À distance égale, la plus TARDIVE (dessinée par-dessus).
            if dist <= rayon && meilleure.map(|(_, m)| dist <= m).unwrap_or(true) {
                meilleure = Some((i, dist));
            }
        }
        if let Some((index, _)) = meilleure {
            return Touche::ImageCle(SelImage { cible, index });
        }
        if (xf - x_tete).abs() <= tol.max(2.0) {
            return Touche::TeteLecture;
        }
        Touche::Piste {
            cible,
            t_ms: self.temps.x_vers_temps(xf).clamp(0.0, self.temps.duree_ms()),
            v: y_vers_valeur(&ligne, plage, marge, yf),
        }
    }

    /// Glisser commencé sur `touche` au point `(x, y)` (`None` : rien à
    /// glisser). Pour une image clé, la coque ouvre aussi une session
    /// d'historique (`Document::debut_glisser`).
    pub fn commencer_glisser(&self, doc: &Document, touche: Touche, x: i32, y: i32) -> Option<Glisser> {
        match touche {
            Touche::ImageCle(sel) => {
                let k = self.pistes.index_de(sel.cible)?;
                let (ix, iy) = self.position_image(doc, sel)?;
                let image = doc.image(sel)?;
                Some(Glisser::Image {
                    sel,
                    plage: self.pistes.plages[k],
                    ecart: (x as f64 - ix, y as f64 - iy),
                    depart_souris: (x as f64, y as f64),
                    depart: (image.t_ms, image.v),
                    ligne: self.pistes.ligne(&self.disp, k),
                })
            }
            Touche::TeteLecture | Touche::Regle { .. } => Some(Glisser::Tete),
            _ => None,
        }
    }

    /// Glisser de défilement (bouton du milieu).
    pub fn commencer_defilement(&self, x: i32) -> Glisser {
        Glisser::Defilement { depart_x: x as f64, debut_ms: self.temps.debut_ms() }
    }

    /// Position demandée par le glisser pour la souris en `(x, y)`. Temps
    /// arrondi à la milliseconde (au dixième au fort zoom), valeur au
    /// [`pas_valeur`] de la plage.
    pub fn suivre_glisser(&self, g: &Glisser, x: i32, y: i32, contrainte: Contrainte) -> PositionGlisser {
        let (xf, yf) = (x as f64, y as f64);
        match *g {
            Glisser::Image { sel, plage, ecart, depart_souris, depart, ligne } => {
                let pas_t = if self.temps.px_par_ms() >= 10.0 * self.disp.facteur as f64 { 0.1 } else { 1.0 };
                let mut t = (self.temps.x_vers_temps(xf - ecart.0) / pas_t).round() * pas_t;
                let pas_v = pas_valeur(plage);
                let mut v = (y_vers_valeur(&ligne, plage, self.marge_valeur(), yf - ecart.1) / pas_v).round() * pas_v;
                if contrainte == Contrainte::Axe {
                    if (xf - depart_souris.0).abs() >= (yf - depart_souris.1).abs() {
                        v = depart.1;
                    } else {
                        t = depart.0;
                    }
                }
                PositionGlisser::Image { sel, t_ms: t, v }
            }
            Glisser::Tete => PositionGlisser::Tete { t_ms: self.temps.x_vers_temps(xf).clamp(0.0, self.temps.duree_ms()) },
            Glisser::Defilement { depart_x, debut_ms } => {
                PositionGlisser::Debut { debut_ms: debut_ms - (xf - depart_x) / self.temps.px_par_ms() }
            }
        }
    }

    /// Fait défiler pour montrer l'image `sel` (piste et instant).
    pub fn rendre_visible(&mut self, doc: &Document, sel: SelImage) {
        if let (Some(k), Some(image)) = (self.pistes.index_de(sel.cible), doc.image(sel)) {
            self.pistes.rendre_visible(&self.disp, k);
            self.temps.rendre_visible(image.t_ms);
        }
    }
}

/// Image clé atteinte par une touche de navigation depuis `sel` (`None` au
/// départ : première image de la première piste). Haut/Bas : piste
/// précédente/suivante, image la plus proche en temps.
pub fn naviguer(doc: &Document, sel: Option<SelImage>, dir: Direction) -> Option<SelImage> {
    let pistes = doc.pistes();
    let premiere = pistes.first().map(|c| SelImage { cible: *c, index: 0 });
    let Some(sel) = sel.filter(|s| doc.image(*s).is_some()) else { return premiere };
    let n = doc.images_ms(sel.cible).len();
    let index = match dir {
        Direction::Gauche => sel.index.saturating_sub(1),
        Direction::Droite => (sel.index + 1).min(n.saturating_sub(1)),
        Direction::Debut => 0,
        Direction::Fin => n.saturating_sub(1),
        Direction::Haut | Direction::Bas => {
            let k = pistes.iter().position(|c| *c == sel.cible)?;
            let autre = match dir {
                Direction::Haut => k.checked_sub(1)?,
                _ => k + 1,
            };
            let cible = *pistes.get(autre)?;
            let t = doc.image(sel)?.t_ms;
            let images = doc.images_ms(cible);
            let index = images
                .iter()
                .enumerate()
                .min_by(|a, b| (a.1.t_ms - t).abs().total_cmp(&(b.1.t_ms - t).abs()))
                .map(|(i, _)| i)
                .unwrap_or(0);
            return Some(SelImage { cible, index });
        }
    };
    Some(SelImage { cible: sel.cible, index })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gabarits::Gabarit;

    fn zone() -> Rect {
        Rect::new(0, 0, 1000, 300)
    }

    #[test]
    fn disposition_a_tous_les_dpi() {
        for f in [1.0f32, 1.25, 1.5, 1.75, 2.0, 3.0] {
            let z = Rect::new(10, 20, 10 + (1000.0 * f) as i32, 20 + (300.0 * f) as i32);
            let d = DispositionChrono::calculer(z, f);
            assert!(z.englobe(&d.coin) && z.englobe(&d.regle) && z.englobe(&d.etiquettes) && z.englobe(&d.pistes));
            assert_eq!(d.regle.gauche, d.pistes.gauche);
            assert_eq!(d.etiquettes.droite, d.pistes.gauche);
            assert_eq!(d.regle.bas, d.pistes.haut);
            assert_eq!(d.etiquettes.largeur(), (168.0 * f).round() as i32);
            assert_eq!(d.hauteur_piste, (56.0 * f).round() as i32);
            assert!(d.temps_x0 > d.pistes.gauche && d.temps_x1 < d.pistes.droite);
        }
        // Zones minuscules ou vides : rien ne panique, tout reste dans la zone.
        for (l, h) in [(0, 0), (1, 1), (5, 400), (400, 5), (30, 30)] {
            let z = Rect::new(0, 0, l, h);
            let d = DispositionChrono::calculer(z, 2.0);
            assert!(z.englobe(&d.pistes), "{l}x{h}");
            assert!(d.temps_x1 >= d.temps_x0);
            let doc = Gabarit::Rebond.document();
            let v = VueChrono::new(z, 2.0, &doc);
            let _ = v.toucher(&doc, 0.0, 0, 0);
            let _ = v.temps.graduations();
        }
        assert_eq!(DispositionChrono::calculer(zone(), f32::NAN).facteur, 1.0);
    }

    #[test]
    fn temps_pixels_zoom_et_defilement() {
        let d = DispositionChrono::calculer(zone(), 1.0);
        let mut v = VueTemps::new(&d, 400.0);
        // Tout est visible : 0 ms en temps_x0, 400 ms en temps_x1.
        assert!((v.temps_vers_x(0.0) - d.temps_x0 as f64).abs() < 1e-9);
        assert!((v.temps_vers_x(400.0) - d.temps_x1 as f64).abs() < 1e-9);
        for t in [0.0, 12.5, 399.0] {
            assert!((v.x_vers_temps(v.temps_vers_x(t)) - t).abs() < 1e-9);
        }
        // Zoom autour d'une ancre : l'instant sous l'ancre ne bouge pas.
        let ancre = v.temps_vers_x(300.0);
        v.zoomer(4.0, ancre);
        assert!((v.x_vers_temps(ancre) - 300.0).abs() < 1e-6);
        assert!((v.px_par_ms() - 4.0 * v.zoom_min()).abs() < 1e-9);
        // Défilement borné.
        v.defiler_px(1e9);
        let (_, fin) = v.visible();
        assert!((fin - 400.0).abs() < 1e-6);
        v.defiler_px(-1e9);
        assert_eq!(v.debut_ms(), 0.0);
        // Zoom borné aux deux bouts.
        v.zoomer(1e9, 0.0);
        assert_eq!(v.px_par_ms(), v.zoom_max());
        v.zoomer(1e-9, 0.0);
        assert_eq!(v.px_par_ms(), v.zoom_min());
        v.zoomer(f64::NAN, 0.0);
        v.zoomer(-2.0, 0.0);
        assert_eq!(v.px_par_ms(), v.zoom_min());
        // Rendre visible.
        v.zoomer(8.0, d.temps_x0 as f64);
        v.rendre_visible(350.0);
        let (a, b) = v.visible();
        assert!(a <= 350.0 && 350.0 <= b + 1e-9);
        v.tout_voir();
        assert_eq!(v.visible().0, 0.0);
        // Adapter : nouvelle durée, tout reste visible si c'était le cas.
        v.adapter(&d, 2000.0);
        assert!((v.visible().1 - 2000.0).abs() < 1e-6);
        v.adapter(&d, f64::NAN);
        assert_eq!(v.duree_ms(), 1.0);
    }

    #[test]
    fn graduations_adaptatives() {
        let d = DispositionChrono::calculer(zone(), 1.0);
        let mut v = VueTemps::new(&d, 2000.0);
        let g = v.graduations();
        let majeures: Vec<&Graduation> = g.iter().filter(|g| g.majeure).collect();
        assert_eq!(majeures.first().map(|g| g.t_ms), Some(0.0));
        assert_eq!(majeures.first().and_then(|g| g.libelle.clone()), Some("0".to_string()));
        // Espacement des graduations numérotées >= 64 px.
        for w in majeures.windows(2) {
            assert!(w[1].x - w[0].x >= 64.0 - 1e-9, "{} {}", w[0].x, w[1].x);
        }
        assert!(majeures.iter().any(|g| g.libelle.as_deref() == Some("1000 ms")), "{majeures:?}");
        assert!(majeures.len() >= 5, "{majeures:?}");
        assert!(g.iter().all(|g| g.t_ms >= 0.0 && g.t_ms <= 2000.0));
        // Fort zoom : pas fins.
        v.zoomer(1000.0, d.temps_x0 as f64);
        assert_eq!(v.pas_graduations().0, 5.0);
        let g = v.graduations();
        assert!(g.iter().any(|g| !g.majeure));
        assert!(g.len() < 4096);
        // DPI 2 : écarts doublés.
        let d2 = DispositionChrono::calculer(Rect::new(0, 0, 2000, 600), 2.0);
        let v2 = VueTemps::new(&d2, 2000.0);
        let m2: Vec<_> = v2.graduations().into_iter().filter(|g| g.majeure).collect();
        for w in m2.windows(2) {
            assert!(w[1].x - w[0].x >= 128.0 - 1e-9);
        }
    }

    #[test]
    fn plages_et_valeurs() {
        let im = |v: f64| ImageMs { t_ms: 0.0, v, interp: rustpiz_rpfx::Interp::Lineaire };
        assert_eq!(plage_affichage(Cible::Opacite, &[im(1.0), im(0.0)]), (0.0, 1.0));
        let (a, b) = plage_affichage(Cible::Echelle, &[im(1.0), im(1.06), im(0.0)]);
        assert!(a <= 0.0 && b >= 1.06 && a >= 0.0 && b <= 4.0);
        let (a, b) = plage_affichage(Cible::Rotation, &[im(0.0)]);
        assert!((b - a) >= 90.0 && a < 0.0 && b > 0.0);
        let (a, b) = plage_affichage(Cible::P(0), &[im(f64::NAN), im(30.0)]);
        assert!(a <= 0.0 && b >= 30.0);
        let (a, b) = plage_affichage(Cible::DecalageX, &[im(2.0)]);
        assert!(b <= 2.0 && a < 2.0);
        let ligne = Rect::new(0, 100, 500, 156);
        for v in [0.0, 0.25, 1.0] {
            let y = valeur_vers_y(&ligne, (0.0, 1.0), 10.0, v);
            assert!((y_vers_valeur(&ligne, (0.0, 1.0), 10.0, y) - v).abs() < 1e-9);
        }
        assert_eq!(valeur_vers_y(&ligne, (0.0, 1.0), 10.0, 1.0), 110.0);
        assert_eq!(valeur_vers_y(&ligne, (0.0, 1.0), 10.0, 0.0), 146.0);
        assert_eq!(valeur_vers_y(&ligne, (1.0, 1.0), 10.0, 5.0), 128.0);
        assert_eq!(pas_valeur((0.0, 1.0)), 0.001);
        assert_eq!(pas_valeur((-120.0, 120.0)), 1.0);
        assert_eq!(pas_valeur((0.0, 0.0)), 0.001);
    }

    #[test]
    fn hit_testing() {
        let doc = Gabarit::Rebond.document();
        let v = VueChrono::new(zone(), 1.0, &doc);
        assert_eq!(v.pistes.cibles, vec![Cible::Echelle, Cible::Opacite]);
        // Image clé n° 2 de l'échelle (105 ms, 1,06).
        let sel = SelImage { cible: Cible::Echelle, index: 1 };
        let (x, y) = v.position_image(&doc, sel).expect("position");
        assert_eq!(v.toucher(&doc, 400.0, x as i32, y as i32), Touche::ImageCle(sel));
        assert_eq!(v.toucher(&doc, 400.0, x as i32 + 7, y as i32 + 3), Touche::ImageCle(sel));
        // Tête de lecture : poignée dans la règle et trait dans les pistes.
        let xt = v.temps.temps_vers_x(200.0) as i32;
        assert_eq!(v.toucher(&doc, 200.0, xt + 3, 10), Touche::TeteLecture);
        assert_eq!(v.toucher(&doc, 200.0, xt + 1, v.disp.pistes.haut + 40), Touche::TeteLecture);
        // Règle ailleurs.
        match v.toucher(&doc, 200.0, v.temps.temps_vers_x(300.0) as i32, 10) {
            Touche::Regle { t_ms } => assert!((t_ms - 300.0).abs() < 1.0),
            autre => panic!("{autre:?}"),
        }
        // Étiquette, fond de piste, vide sous les pistes, hors zone.
        assert_eq!(v.toucher(&doc, 0.0, 20, v.disp.pistes.haut + 70), Touche::Etiquette(Cible::Opacite));
        match v.toucher(&doc, 0.0, v.temps.temps_vers_x(300.0) as i32, v.disp.pistes.haut + 5) {
            Touche::Piste { cible, t_ms, v: valeur } => {
                assert_eq!(cible, Cible::Echelle);
                assert!((t_ms - 300.0).abs() < 1.0);
                assert!(valeur > 1.0);
            }
            autre => panic!("{autre:?}"),
        }
        assert_eq!(v.toucher(&doc, 0.0, 500, v.disp.pistes.haut + 2 * v.disp.hauteur_piste + 5), Touche::Rien);
        assert_eq!(v.toucher(&doc, 0.0, -5, 10), Touche::Rien);
        assert_eq!(v.toucher(&doc, 0.0, 5, 10), Touche::Rien);
    }

    #[test]
    fn glisser_image_et_tete() {
        let mut doc = Gabarit::Rebond.document();
        let mut v = VueChrono::new(zone(), 1.0, &doc);
        let sel = SelImage { cible: Cible::Echelle, index: 1 };
        let (x, y) = v.position_image(&doc, sel).expect("position");
        let t = v.toucher(&doc, 0.0, x as i32 + 2, y as i32);
        let g = v.commencer_glisser(&doc, t, x as i32 + 2, y as i32).expect("glisser");
        // Sans bouger : même image (à l'arrondi près).
        match v.suivre_glisser(&g, x as i32 + 2, y as i32, Contrainte::Libre) {
            PositionGlisser::Image { t_ms, v: val, .. } => {
                assert!((t_ms - 105.0).abs() <= 1.0, "{t_ms}");
                assert!((val - 1.06).abs() < 0.02, "{val}");
            }
            autre => panic!("{autre:?}"),
        }
        // 100 px à droite, 20 px plus haut, axe contraint : seul le temps bouge.
        let session = doc.debut_glisser();
        match v.suivre_glisser(&g, x as i32 + 102, y as i32 - 20, Contrainte::Axe) {
            PositionGlisser::Image { sel: s, t_ms, v: val } => {
                assert_eq!(s, sel);
                assert!(t_ms > 140.0);
                assert_eq!(val, 1.06);
                doc.deplacer_image(s, t_ms, val, Some(session)).expect("déplacé");
            }
            autre => panic!("{autre:?}"),
        }
        // Plages figées pendant le glisser.
        let plage = v.pistes.plages[0];
        doc.deplacer_image(sel, 150.0, 3.5, Some(session)).expect("haut");
        v.mettre_a_jour(zone(), 1.0, &doc, true);
        assert_eq!(v.pistes.plages[0], plage);
        v.mettre_a_jour(zone(), 1.0, &doc, false);
        assert!(v.pistes.plages[0].1 >= 3.5);
        // Tête : clic dans la règle.
        let g = v.commencer_glisser(&doc, Touche::Regle { t_ms: 10.0 }, 0, 0).expect("tête");
        assert_eq!(v.suivre_glisser(&g, -100, 0, Contrainte::Libre), PositionGlisser::Tete { t_ms: 0.0 });
        assert_eq!(v.suivre_glisser(&g, 10_000, 0, Contrainte::Libre), PositionGlisser::Tete { t_ms: 420.0 });
        assert_eq!(v.commencer_glisser(&doc, Touche::Rien, 0, 0), None);
        // Défilement au bouton du milieu.
        v.temps.zoomer(4.0, 300.0);
        let g = v.commencer_defilement(500);
        match v.suivre_glisser(&g, 400, 0, Contrainte::Libre) {
            PositionGlisser::Debut { debut_ms } => {
                v.temps.definir_debut(debut_ms);
                assert!(v.temps.debut_ms() > 0.0);
            }
            autre => panic!("{autre:?}"),
        }
    }

    #[test]
    fn defilement_vertical_des_pistes() {
        let mut doc = Gabarit::Rebond.document();
        for c in [Cible::Rotation, Cible::DecalageX, Cible::DecalageY, Cible::Flou] {
            doc.ajouter_piste(c).expect("piste");
        }
        let z = Rect::new(0, 0, 800, 150);
        let mut v = VueChrono::new(z, 1.0, &doc);
        assert_eq!(v.pistes.cibles.len(), 6);
        let max = v.pistes.defilement_max(&v.disp);
        assert_eq!(max, 6 * 56 - (150 - 30));
        v.pistes.defiler_y(&v.disp, 10_000);
        assert_eq!(v.pistes.defilement_y(), max);
        v.pistes.defiler_y(&v.disp, -10_000);
        assert_eq!(v.pistes.defilement_y(), 0);
        // Rendre visible la dernière piste.
        let sel = SelImage { cible: Cible::Flou, index: 1 };
        v.rendre_visible(&doc, sel);
        let (_, y) = v.position_image(&doc, sel).expect("position");
        assert!(y >= v.disp.pistes.haut as f64 && y < v.disp.pistes.bas as f64);
        assert_eq!(v.toucher(&doc, 0.0, 10, v.disp.pistes.bas - 3), Touche::Etiquette(Cible::Flou));
        // Mise à jour : défilement conservé puis borné.
        v.mettre_a_jour(Rect::new(0, 0, 800, 1000), 1.0, &doc, false);
        assert_eq!(v.pistes.defilement_y(), 0);
    }

    #[test]
    fn navigation_clavier() {
        let doc = Gabarit::Rebond.document();
        let e0 = SelImage { cible: Cible::Echelle, index: 0 };
        assert_eq!(naviguer(&doc, None, Direction::Droite), Some(e0));
        assert_eq!(naviguer(&doc, Some(e0), Direction::Gauche), Some(e0));
        let e1 = naviguer(&doc, Some(e0), Direction::Droite).expect("e1");
        assert_eq!(e1.index, 1);
        assert_eq!(naviguer(&doc, Some(e1), Direction::Fin).map(|s| s.index), Some(2));
        assert_eq!(naviguer(&doc, Some(SelImage { cible: Cible::Echelle, index: 2 }), Direction::Droite).map(|s| s.index), Some(2));
        // Bas : opacité, image la plus proche de 105 ms (0 ms ou 189 ms -> 189).
        let o = naviguer(&doc, Some(e1), Direction::Bas).expect("bas");
        assert_eq!(o.cible, Cible::Opacite);
        assert_eq!(o.index, 1);
        assert_eq!(naviguer(&doc, Some(o), Direction::Bas), None);
        assert_eq!(naviguer(&doc, Some(e1), Direction::Haut), None);
        assert_eq!(naviguer(&doc, Some(o), Direction::Haut).map(|s| s.cible), Some(Cible::Echelle));
        assert_eq!(naviguer(&doc, Some(o), Direction::Debut).map(|s| s.index), Some(0));
        // Sélection périmée : repart de la première.
        assert_eq!(naviguer(&doc, Some(SelImage { cible: Cible::Rotation, index: 4 }), Direction::Droite), Some(e0));
    }
}
