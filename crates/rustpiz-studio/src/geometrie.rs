//! Rectangles entiers et mise à l'échelle DPI (logique pure).

/// Rectangle `[gauche, droite) x [haut, bas)` en pixels physiques.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub gauche: i32,
    pub haut: i32,
    pub droite: i32,
    pub bas: i32,
}

impl Rect {
    pub const fn new(gauche: i32, haut: i32, droite: i32, bas: i32) -> Self {
        Rect { gauche, haut, droite, bas }
    }

    /// Rectangle d'origine `(x, y)` et de taille `l x h` (tailles négatives
    /// ramenées à 0).
    pub fn taille(x: i32, y: i32, l: i32, h: i32) -> Self {
        Rect::new(x, y, x.saturating_add(l.max(0)), y.saturating_add(h.max(0)))
    }

    pub fn largeur(&self) -> i32 {
        (self.droite - self.gauche).max(0)
    }

    pub fn hauteur(&self) -> i32 {
        (self.bas - self.haut).max(0)
    }

    /// Vrai si le rectangle n'a aucun pixel.
    pub fn est_vide(&self) -> bool {
        self.largeur() == 0 || self.hauteur() == 0
    }

    /// Vrai si le point `(x, y)` est dans le rectangle.
    pub fn contient(&self, x: i32, y: i32) -> bool {
        x >= self.gauche && x < self.droite && y >= self.haut && y < self.bas
    }

    /// Partie commune (vide si aucune).
    pub fn intersection(&self, autre: &Rect) -> Rect {
        let r = Rect::new(
            self.gauche.max(autre.gauche),
            self.haut.max(autre.haut),
            self.droite.min(autre.droite),
            self.bas.min(autre.bas),
        );
        if r.droite <= r.gauche || r.bas <= r.haut {
            Rect::new(r.gauche, r.haut, r.gauche, r.haut)
        } else {
            r
        }
    }

    /// Vrai si `autre` est entièrement dans ce rectangle.
    pub fn englobe(&self, autre: &Rect) -> bool {
        autre.gauche >= self.gauche && autre.droite <= self.droite && autre.haut >= self.haut && autre.bas <= self.bas
    }
}

/// Facteur d'échelle DPI (1 = 96 DPI), borné à [0,5 ; 8] (DPI nul ou
/// aberrant : 1).
pub fn facteur_dpi(dpi: u32) -> f32 {
    if dpi == 0 {
        return 1.0;
    }
    (dpi as f32 / 96.0).clamp(0.5, 8.0)
}

/// Longueur logique (96 DPI) mise à l'échelle, arrondie, au moins 1 si la
/// longueur logique est positive.
pub fn dpi(logique: f32, facteur: f32) -> i32 {
    let v = (logique * facteur).round();
    if !v.is_finite() {
        return 0;
    }
    let v = v.clamp(-1.0e6, 1.0e6) as i32;
    if logique > 0.0 {
        v.max(1)
    } else {
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangles() {
        let r = Rect::taille(10, 20, 30, 40);
        assert_eq!((r.largeur(), r.hauteur()), (30, 40));
        assert!(r.contient(10, 20) && !r.contient(40, 20) && !r.contient(10, 60));
        assert!(Rect::taille(0, 0, -5, 3).est_vide());
        let a = Rect::new(0, 0, 10, 10);
        assert_eq!(a.intersection(&Rect::new(5, 5, 20, 20)), Rect::new(5, 5, 10, 10));
        assert!(a.intersection(&Rect::new(20, 20, 30, 30)).est_vide());
        assert!(a.englobe(&Rect::new(1, 1, 9, 9)) && !a.englobe(&Rect::new(1, 1, 11, 9)));
        assert_eq!(Rect::new(5, 5, 0, 0).largeur(), 0);
    }

    #[test]
    fn echelle_dpi() {
        assert_eq!(facteur_dpi(96), 1.0);
        assert_eq!(facteur_dpi(144), 1.5);
        assert_eq!(facteur_dpi(0), 1.0);
        assert_eq!(facteur_dpi(10_000), 8.0);
        assert_eq!(dpi(28.0, 1.25), 35);
        assert_eq!(dpi(0.2, 1.0), 1);
        assert_eq!(dpi(0.0, 2.0), 0);
        assert_eq!(dpi(f32::NAN, 1.0), 0);
        assert_eq!(dpi(1e30, 1.0), 1_000_000);
    }
}
