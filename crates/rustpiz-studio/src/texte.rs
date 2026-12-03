//! Commandes de texte positionnées (logique pure).
//!
//! Les rendus purs ([`apercu`](crate::apercu), [`rendu_timeline`](crate::rendu_timeline))
//! ne rastérisent AUCUNE police : ils produisent une toile (formes) et une
//! liste de [`CommandeTexte`] que la coque Win32 dessine ensuite par GDI
//! (`DrawTextW`, police système, ClearType), par-dessus la toile. Les
//! largeurs de texte ne sont connues que de la coque : la logique pure
//! n'utilise qu'une ESTIMATION ([`largeur_estimee`]) pour éviter les
//! chevauchements grossiers.

use crate::apparence::Couleur;
use crate::vectoriel::Toile;

/// Résultat d'un rendu pur : la toile (BGRA prémultipliée, à poser par
/// `GdiAlphaBlend`) puis les textes à dessiner PAR-DESSUS, dans le repère
/// de la toile (origine en haut à gauche de la toile).
#[derive(Debug, Clone, PartialEq)]
pub struct ImageRendue {
    pub toile: Toile,
    pub textes: Vec<CommandeTexte>,
}

/// Taille de police (logique, 96 DPI ; la coque choisit la police).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaillePolice {
    /// Graduations, unités (~11 px à 96 DPI).
    Petite,
    /// Étiquettes (~13 px).
    Normale,
    /// Titres (~16 px).
    Titre,
}

impl TaillePolice {
    /// Hauteur approximative de la police en pixels logiques.
    pub fn hauteur_logique(self) -> f32 {
        match self {
            TaillePolice::Petite => 11.0,
            TaillePolice::Normale => 13.0,
            TaillePolice::Titre => 16.0,
        }
    }
}

/// Alignement horizontal par rapport à `x`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignH {
    Gauche,
    Centre,
    Droite,
}

/// Alignement vertical par rapport à `y`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignV {
    Haut,
    Milieu,
    Bas,
}

/// Texte à dessiner (pixels physiques de la toile).
#[derive(Debug, Clone, PartialEq)]
pub struct CommandeTexte {
    pub x: i32,
    pub y: i32,
    pub texte: String,
    pub taille: TaillePolice,
    pub gras: bool,
    pub couleur: Couleur,
    pub align_h: AlignH,
    pub align_v: AlignV,
    /// Largeur disponible (px) : la coque tronque avec « … » au-delà.
    pub largeur_max: Option<i32>,
}

impl CommandeTexte {
    /// Texte normal aligné en haut à gauche.
    pub fn new(x: i32, y: i32, texte: impl Into<String>, couleur: Couleur) -> Self {
        CommandeTexte {
            x,
            y,
            texte: texte.into(),
            taille: TaillePolice::Normale,
            gras: false,
            couleur,
            align_h: AlignH::Gauche,
            align_v: AlignV::Haut,
            largeur_max: None,
        }
    }

    pub fn taille(mut self, t: TaillePolice) -> Self {
        self.taille = t;
        self
    }

    pub fn gras(mut self) -> Self {
        self.gras = true;
        self
    }

    pub fn aligner(mut self, h: AlignH, v: AlignV) -> Self {
        self.align_h = h;
        self.align_v = v;
        self
    }

    pub fn largeur_max(mut self, l: i32) -> Self {
        self.largeur_max = Some(l.max(0));
        self
    }
}

/// Largeur ESTIMÉE (px physiques) d'un texte : 0,55 x hauteur de police par
/// caractère (Segoe UI, moyenne des minuscules/chiffres). La vraie mesure
/// est faite par la coque (`GetTextExtentPoint32W`).
pub fn largeur_estimee(texte: &str, taille: TaillePolice, facteur_dpi: f32) -> i32 {
    let n = texte.chars().count() as f32;
    (n * taille.hauteur_logique() * 0.55 * facteur_dpi).ceil() as i32
}

/// Nombre décimal à la française : virgule décimale, au plus `decimales`
/// chiffres après la virgule, zéros finaux retirés, « -0 » évité.
pub fn nombre_fr(v: f64, decimales: usize) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    let mut s = format!("{:.*}", decimales, v);
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        s = "0".to_string();
    }
    s.replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn construction() {
        let c = CommandeTexte::new(3, 4, "Échelle", Couleur::hex(0xFFFFFF))
            .taille(TaillePolice::Petite)
            .gras()
            .aligner(AlignH::Droite, AlignV::Milieu)
            .largeur_max(-3);
        assert_eq!((c.x, c.y, c.gras, c.largeur_max), (3, 4, true, Some(0)));
        assert_eq!(c.align_h, AlignH::Droite);
        assert_eq!(c.texte, "Échelle");
    }

    #[test]
    fn estimation_et_nombres() {
        assert_eq!(largeur_estimee("", TaillePolice::Normale, 1.0), 0);
        let a = largeur_estimee("abcdef", TaillePolice::Normale, 1.0);
        assert!(a > 30 && a < 60, "{a}");
        assert_eq!(largeur_estimee("abcdef", TaillePolice::Normale, 2.0), (6.0f32 * 13.0 * 0.55 * 2.0).ceil() as i32);
        assert_eq!(nombre_fr(1.0, 2), "1");
        assert_eq!(nombre_fr(1.25, 2), "1,25");
        assert_eq!(nombre_fr(-0.0001, 2), "0");
        assert_eq!(nombre_fr(1060.0, 0), "1060");
        assert_eq!(nombre_fr(0.5, 3), "0,5");
        assert_eq!(nombre_fr(f64::NAN, 2), "—");
    }
}
