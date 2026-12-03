//! Lecture des nombres saisis dans les champs (logique pure).
//!
//! Les champs numériques (durée, centre, marge, temps et valeur de l'image
//! clé choisie) acceptent la virgule OU le point décimal, des espaces au
//! début et à la fin, un signe. Tout le reste (exposant, « inf », « NaN »,
//! séparateurs de milliers, unités) est refusé avec un message en
//! français : jamais de valeur devinée.

use rustpiz_rpfx::manifeste::{DUREE_MAX_MS, DUREE_MIN_MS, MARGE_MAX};

use crate::texte::nombre_fr;

/// Longueur maximale d'un nombre saisi (caractères).
pub const LONGUEUR_MAX: usize = 32;

/// Message d'un nombre illisible.
pub const NOMBRE_ATTENDU: &str = "Nombre attendu (par exemple 0,5 ; virgule ou point).";

/// Nombre décimal fini (virgule ou point). `None` : texte vide ou illisible.
pub fn parser_nombre(texte: &str) -> Option<f64> {
    let t = texte.trim();
    if t.is_empty() || t.chars().count() > LONGUEUR_MAX {
        return None;
    }
    let corps = t.strip_prefix(['-', '+']).unwrap_or(t);
    let mut separateurs = 0;
    let mut chiffres = 0;
    for c in corps.chars() {
        match c {
            '0'..='9' => chiffres += 1,
            ',' | '.' => separateurs += 1,
            _ => return None,
        }
    }
    if chiffres == 0 || separateurs > 1 {
        return None;
    }
    let v: f64 = t.replace(',', ".").parse().ok()?;
    v.is_finite().then_some(v)
}

/// Durée en millisecondes (entier de 100 à 2000).
pub fn parser_duree(texte: &str) -> Result<i64, String> {
    let message = format!("Durée : nombre entier de {DUREE_MIN_MS} à {DUREE_MAX_MS} ms.");
    let t = texte.trim();
    if t.is_empty() || t.len() > 9 || !t.chars().all(|c| c.is_ascii_digit()) {
        return Err(message);
    }
    match t.parse::<i64>() {
        Ok(v) if (DUREE_MIN_MS..=DUREE_MAX_MS).contains(&v) => Ok(v),
        _ => Err(message),
    }
}

/// Centre des transformations : les deux champs vides = défaut (`None`) ;
/// sinon deux nombres de 0 à 1.
pub fn parser_centre(x: &str, y: &str) -> Result<Option<[f64; 2]>, String> {
    match (x.trim().is_empty(), y.trim().is_empty()) {
        (true, true) => return Ok(None),
        (true, false) | (false, true) => {
            return Err("Centre : renseignez X et Y, ou laissez les deux vides (centre de la fenêtre).".to_string())
        }
        _ => {}
    }
    let lire = |t: &str, nom: &str| -> Result<f64, String> {
        match parser_nombre(t) {
            Some(v) if (0.0..=1.0).contains(&v) => Ok(v),
            Some(_) => Err(format!("Centre {nom} : valeur de 0 à 1 attendue.")),
            None => Err(format!("Centre {nom} : {NOMBRE_ATTENDU}")),
        }
    };
    Ok(Some([lire(x, "X")?, lire(y, "Y")?]))
}

/// Marge (shader) : vide = aucune (`None`), sinon de 0 à 0,25.
pub fn parser_marge(texte: &str) -> Result<Option<f64>, String> {
    if texte.trim().is_empty() {
        return Ok(None);
    }
    match parser_nombre(texte) {
        Some(v) if (0.0..=MARGE_MAX).contains(&v) => Ok(Some(v)),
        Some(_) => Err(format!("Marge : de 0 à {}.", nombre_fr(MARGE_MAX, 2))),
        None => Err(format!("Marge : {NOMBRE_ATTENDU}")),
    }
}

/// Temps (ms) ou valeur d'une image clé saisis : nombre fini.
pub fn parser_temps_ou_valeur(texte: &str, nom: &str) -> Result<f64, String> {
    parser_nombre(texte).ok_or_else(|| format!("{nom} : {NOMBRE_ATTENDU}"))
}

/// Texte d'un nombre pour un champ (virgule, au plus 4 décimales).
pub fn texte_nombre(v: f64) -> String {
    nombre_fr(v, 4)
}

/// Texte du temps d'une image clé (ms, au plus 3 décimales).
pub fn texte_temps(t_ms: f64) -> String {
    nombre_fr(t_ms, 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombres() {
        assert_eq!(parser_nombre("0,5"), Some(0.5));
        assert_eq!(parser_nombre(" 0.25 "), Some(0.25));
        assert_eq!(parser_nombre("-1"), Some(-1.0));
        assert_eq!(parser_nombre("+2,"), Some(2.0));
        assert_eq!(parser_nombre(",5"), Some(0.5));
        for faux in ["", " ", "-", ",", "1,2,3", "1.2.3", "1e3", "inf", "NaN", "infinity", "1 000", "12 ms", "0x10", "--1", "1-", "٣"] {
            assert_eq!(parser_nombre(faux), None, "{faux:?}");
        }
        assert_eq!(parser_nombre(&"1".repeat(33)), None);
        assert!(parser_nombre(&"9".repeat(32)).is_some());
    }

    #[test]
    fn duree() {
        assert_eq!(parser_duree("300"), Ok(300));
        assert_eq!(parser_duree(" 2000 "), Ok(2000));
        assert_eq!(parser_duree("100"), Ok(100));
        for faux in ["99", "2001", "", "300,5", "-300", "3e2", "99999999999999", "trois"] {
            assert!(parser_duree(faux).expect_err(faux).contains("100"), "{faux}");
        }
    }

    #[test]
    fn centre_et_marge() {
        assert_eq!(parser_centre("", " "), Ok(None));
        assert_eq!(parser_centre("0,5", "1"), Ok(Some([0.5, 1.0])));
        assert!(parser_centre("0,5", "").expect_err("un seul").contains("X et Y"));
        assert!(parser_centre("1,5", "0").expect_err("borne").contains("Centre X"));
        assert!(parser_centre("0", "abc").expect_err("texte").contains("Centre Y"));
        assert_eq!(parser_marge(""), Ok(None));
        assert_eq!(parser_marge("0,1"), Ok(Some(0.1)));
        assert_eq!(parser_marge("0.25"), Ok(Some(0.25)));
        assert!(parser_marge("0,3").expect_err("borne").contains("0,25"));
        assert!(parser_marge("x").is_err());
        assert!(parser_temps_ou_valeur("12,5", "Temps").is_ok());
        assert!(parser_temps_ou_valeur("douze", "Temps").expect_err("refus").starts_with("Temps"));
        assert_eq!(texte_nombre(0.12346), "0,1235");
        assert_eq!(texte_nombre(0.5), "0,5");
        assert_eq!(texte_temps(210.0), "210");
    }
}
