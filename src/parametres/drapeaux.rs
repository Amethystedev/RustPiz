//! Petits drapeaux de la liste des langues, dessinés par l'application
//! (Windows n'affiche pas les drapeaux en emoji). Pur et testable.
//!
//! Langue sans drapeau connu (« auto », fichier externe d'une autre
//! langue) : aucun dessin, la place reste réservée.

use crate::apparence::Couleur;

use super::vectoriel::{CouleurA, Toile};

const BLANC: Couleur = Couleur::hex(0xFFFFFF);

/// Largeur et hauteur du drapeau, en pixels logiques (96 ppp).
pub const LARGEUR: i32 = 20;
pub const HAUTEUR: i32 = 14;

/// Points d'échantillonnage par pixel et par axe (bords lissés).
const ECHANTILLONS: u32 = 4;

/// Vrai si la langue `code` (« fr », « fr-CA »…) a un drapeau.
pub fn connu(code: &str) -> bool {
    couleur(code, 0.5, 0.5).is_some()
}

/// Couleur du drapeau au point (`x`, `y`), coordonnées de 0 à 1.
fn couleur(code: &str, x: f32, y: f32) -> Option<Couleur> {
    let h = Couleur::hex;
    let tiers = |v: f32, a, b, c| if v < 1.0 / 3.0 { a } else if v < 2.0 / 3.0 { b } else { c };
    Some(match code.split('-').next().unwrap_or("") {
        "fr" => tiers(x, h(0x002654), BLANC, h(0xCE1126)),
        "it" => tiers(x, h(0x009246), BLANC, h(0xCE2B37)),
        "de" => tiers(y, h(0x000000), h(0xDD0000), h(0xFFCE00)),
        "nl" => tiers(y, h(0xAE1C28), BLANC, h(0x21468B)),
        "es" => if !(0.25..0.75).contains(&y) { h(0xAA151B) } else { h(0xF1BF00) },
        "pl" => if y < 0.5 { BLANC } else { h(0xDC143C) },
        "pt" => if x < 0.4 { h(0x046A38) } else { h(0xDA291C) },
        "en" => royaume_uni(x, y),
        _ => return None,
    })
}

/// Drapeau du Royaume-Uni (diagonales centrées, lisible en petit).
fn royaume_uni(x: f32, y: f32) -> Couleur {
    let rouge = Couleur::hex(0xC8102E);
    // Écarts à la croix, rapportés à la hauteur du drapeau.
    let (dx, dy) = ((x - 0.5).abs() * 10.0 / 7.0, (y - 0.5).abs());
    if dx < 0.09 || dy < 0.09 {
        return rouge;
    }
    if dx < 0.16 || dy < 0.16 {
        return BLANC;
    }
    let diagonale = (y - x).abs().min((y - (1.0 - x)).abs());
    if diagonale < 0.06 {
        rouge
    } else if diagonale < 0.15 {
        BLANC
    } else {
        Couleur::hex(0x012169)
    }
}

/// Image du drapeau de `code` aux dimensions données ; `None` sans drapeau.
pub fn toile(code: &str, largeur: u32, hauteur: u32) -> Option<Toile> {
    if !connu(code) || largeur == 0 || hauteur == 0 {
        return None;
    }
    Some(Toile::depuis_pixels(largeur, hauteur, |px, py| {
        let (mut r, mut v, mut b) = (0u32, 0u32, 0u32);
        for i in 0..ECHANTILLONS {
            for j in 0..ECHANTILLONS {
                let position = |p: u32, k: u32, n: u32| (p as f32 + (k as f32 + 0.5) / ECHANTILLONS as f32) / n as f32;
                let c = couleur(code, position(px, i, largeur), position(py, j, hauteur)).unwrap_or(BLANC);
                r += u32::from(c.r);
                v += u32::from(c.g);
                b += u32::from(c.b);
            }
        }
        let n = ECHANTILLONS * ECHANTILLONS;
        let moyenne = Couleur { r: (r / n) as u8, g: (v / n) as u8, b: (b / n) as u8 };
        (CouleurA::opaque(moyenne), 1.0)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drapeaux_connus_et_inconnus() {
        assert!(connu("fr") && connu("en") && connu("fr-CA"));
        assert!(!connu("auto") && !connu("ja"));
        assert!(toile("auto", 20, 14).is_none());
        assert!(toile("fr", 20, 14).is_some());
        assert_eq!(couleur("fr", 0.5, 0.5), Some(BLANC));
        assert_eq!(couleur("en", 0.5, 0.5), Some(Couleur::hex(0xC8102E)));
    }
}
