//! Couleur d'accentuation de la fenêtre de paramètres (v0.8.3, logique pure).
//!
//! Module sans aucun type Win32 (testable sur n'importe quel hôte) :
//! - code hexadécimal : [`parser_hex`] (`#RRGGBB` ou `#RGB`, `#` facultatif,
//!   espaces autour tolérés, casse ignorée) et [`formater_hex`] (`#RRGGBB`) ;
//! - teinte / saturation / valeur ([`Tsv`]) <-> RVB, avec conservation de la
//!   teinte et de la saturation quand la couleur ne les détermine pas (gris,
//!   noir) : la roue ne « saute » pas ;
//! - favoris ([`Favoris`], [`MAX_FAVORIS`] au plus, sans doublon, ordre
//!   d'ajout) ;
//! - lecture TOLÉRANTE des clés `couleur_accent` et `couleurs_favorites` de
//!   `config.toml` ([`lire_accent`], [`lire_favoris`]) : une valeur invalide
//!   (mauvais type, code illisible) ne rend jamais le fichier invalide, elle
//!   est remplacée par le défaut (couleur du thème, aucun favori) et
//!   signalée dans le journal par `Config::valider`.

use serde::{Deserialize, Deserializer};

use crate::apparence::Couleur;

/// Nombre maximal de couleurs favorites (2 rangées de 6 dans la fenêtre).
pub const MAX_FAVORIS: usize = 12;

/// Couleur depuis un code hexadécimal : `#RRGGBB` ou `#RGB` (chaque chiffre
/// doublé), `#` facultatif, espaces de début et de fin ignorés, majuscules
/// ou minuscules. `None` pour tout autre texte (vide compris).
pub fn parser_hex(texte: &str) -> Option<Couleur> {
    let t = texte.trim();
    let t = t.strip_prefix('#').unwrap_or(t);
    if !t.bytes().all(|o| o.is_ascii_hexdigit()) {
        return None;
    }
    match t.len() {
        6 => u32::from_str_radix(t, 16).ok().map(Couleur::hex),
        3 => {
            let v = u32::from_str_radix(t, 16).ok()?;
            let (r, g, b) = ((v >> 8) & 0xF, (v >> 4) & 0xF, v & 0xF);
            Some(Couleur { r: (r * 17) as u8, g: (g * 17) as u8, b: (b * 17) as u8 })
        }
        _ => None,
    }
}

/// Code `#RRGGBB` (majuscules) d'une couleur.
pub fn formater_hex(c: Couleur) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b)
}

/// Teinte (degrés, 0 inclus à 360 exclu), saturation et valeur (0 à 1).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Tsv {
    pub teinte: f64,
    pub saturation: f64,
    pub valeur: f64,
}

impl Tsv {
    /// Valeurs ramenées dans leurs bornes (teinte modulo 360, non finie = 0).
    pub fn bornee(self) -> Tsv {
        let fini = |x: f64| if x.is_finite() { x } else { 0.0 };
        Tsv {
            teinte: fini(self.teinte).rem_euclid(360.0) % 360.0,
            saturation: fini(self.saturation).clamp(0.0, 1.0),
            valeur: fini(self.valeur).clamp(0.0, 1.0),
        }
    }

    /// Couleur RVB (arrondie au plus proche).
    pub fn rvb(self) -> Couleur {
        let t = self.bornee();
        let c = t.valeur * t.saturation;
        let h = t.teinte / 60.0;
        let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
        let (r, g, b) = match h as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = t.valeur - c;
        let canal = |v: f64| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
        Couleur { r: canal(r), g: canal(g), b: canal(b) }
    }

    /// Teinte, saturation, valeur de `c`. La teinte d'un gris (et la
    /// saturation du noir) ne sont pas déterminées : celles de `precedent`
    /// sont conservées (0 sans précédent).
    pub fn depuis_rvb(c: Couleur, precedent: Option<Tsv>) -> Tsv {
        let (r, g, b) = (c.r as f64 / 255.0, c.g as f64 / 255.0, c.b as f64 / 255.0);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        let avant = precedent.map(Tsv::bornee).unwrap_or_default();
        let valeur = max;
        let saturation = if max > 0.0 { delta / max } else { avant.saturation };
        let teinte = if delta <= 0.0 {
            avant.teinte
        } else if max == r {
            60.0 * ((g - b) / delta).rem_euclid(6.0)
        } else if max == g {
            60.0 * ((b - r) / delta + 2.0)
        } else {
            60.0 * ((r - g) / delta + 4.0)
        };
        Tsv { teinte, saturation, valeur }.bornee()
    }
}

/// Résultat de [`Favoris::ajouter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ajout {
    /// Ajoutée en dernière position.
    Ajoutee,
    /// Déjà présente (rien n'a changé).
    DejaPresente,
    /// [`MAX_FAVORIS`] atteint (rien n'a changé).
    Plein,
}

/// Couleurs favorites (au plus [`MAX_FAVORIS`], sans doublon, ordre
/// d'ajout). Type `Copy` : rangé dans une `Cell` par la fenêtre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Favoris {
    couleurs: [Couleur; MAX_FAVORIS],
    n: usize,
}

impl Favoris {
    pub fn len(&self) -> usize {
        self.n
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    pub fn est_plein(&self) -> bool {
        self.n >= MAX_FAVORIS
    }

    /// Couleur `i` (`None` hors de la liste).
    pub fn get(&self, i: usize) -> Option<Couleur> {
        self.couleurs[..self.n].get(i).copied()
    }

    /// Couleurs dans l'ordre.
    pub fn couleurs(&self) -> &[Couleur] {
        &self.couleurs[..self.n]
    }

    /// Position de `c` dans la liste.
    pub fn position(&self, c: Couleur) -> Option<usize> {
        self.couleurs().iter().position(|x| *x == c)
    }

    /// Ajoute `c` à la fin (sans doublon, dans la limite).
    pub fn ajouter(&mut self, c: Couleur) -> Ajout {
        if self.position(c).is_some() {
            Ajout::DejaPresente
        } else if self.est_plein() {
            Ajout::Plein
        } else {
            self.couleurs[self.n] = c;
            self.n += 1;
            Ajout::Ajoutee
        }
    }

    /// Retire la couleur `i` (les suivantes remontent) ; `None` hors liste.
    pub fn retirer(&mut self, i: usize) -> Option<Couleur> {
        if i >= self.n {
            return None;
        }
        let c = self.couleurs[i];
        self.couleurs.copy_within(i + 1..self.n, i);
        self.n -= 1;
        self.couleurs[self.n] = Couleur::default();
        Some(c)
    }

    /// Favoris depuis des textes : codes invalides et doublons ignorés,
    /// [`MAX_FAVORIS`] premiers gardés. Renvoie aussi le nombre de textes
    /// ignorés.
    pub fn depuis_textes<'a>(textes: impl IntoIterator<Item = &'a str>) -> (Favoris, usize) {
        let mut f = Favoris::default();
        let mut ignores = 0;
        for t in textes {
            match parser_hex(t) {
                Some(c) if f.ajouter(c) == Ajout::Ajoutee => {}
                _ => ignores += 1,
            }
        }
        (f, ignores)
    }

    /// Valeur TOML (tableau de chaînes `"#RRGGBB"`, sur une ligne).
    pub fn toml(&self) -> String {
        let elements: Vec<String> = self.couleurs().iter().map(|c| format!("\"{}\"", formater_hex(*c))).collect();
        format!("[{}]", elements.join(", "))
    }
}

/// Valeur lue de la clé `couleur_accent`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ValeurAccent {
    /// Absente ou vide : couleur du thème.
    #[default]
    Defaut,
    /// Couleur choisie.
    Couleur(Couleur),
    /// Valeur inutilisable (texte décrivant ce qui a été lu, pour le
    /// journal) : traitée comme [`ValeurAccent::Defaut`].
    Invalide(String),
}

impl ValeurAccent {
    /// Couleur choisie (`None` : couleur du thème).
    pub fn couleur(&self) -> Option<Couleur> {
        match self {
            ValeurAccent::Couleur(c) => Some(*c),
            _ => None,
        }
    }

    /// Valeur correspondant à un choix (`None` : couleur du thème).
    pub fn depuis(c: Option<Couleur>) -> Self {
        c.map_or(ValeurAccent::Defaut, ValeurAccent::Couleur)
    }

    /// Valeur TOML écrite (`""` pour la couleur du thème).
    pub fn toml(&self) -> String {
        match self.couleur() {
            Some(c) => format!("\"{}\"", formater_hex(c)),
            None => "\"\"".to_string(),
        }
    }
}

/// Interprète une valeur TOML de `couleur_accent` (jamais d'erreur).
pub fn interpreter_accent(v: &toml::Value) -> ValeurAccent {
    match v.as_str() {
        Some(s) if s.trim().is_empty() => ValeurAccent::Defaut,
        Some(s) => parser_hex(s).map_or_else(|| ValeurAccent::Invalide(format!("\"{s}\"")), ValeurAccent::Couleur),
        None => ValeurAccent::Invalide(format!("{} (pas une chaîne)", v.type_str())),
    }
}

/// Lecture tolérante de `couleur_accent` (serde `deserialize_with`) : toute
/// valeur TOML est acceptée ; seule une erreur de syntaxe du fichier
/// lui-même peut échouer (comme pour toute autre clé).
pub fn lire_accent<'de, D: Deserializer<'de>>(d: D) -> Result<ValeurAccent, D::Error> {
    Ok(interpreter_accent(&toml::Value::deserialize(d)?))
}

/// Favoris lus dans `config.toml` et nombre d'entrées ignorées.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FavorisLus {
    pub favoris: Favoris,
    /// Entrées ignorées (code invalide, doublon, au-delà du maximum, valeur
    /// qui n'est pas un tableau : 1).
    pub ignorees: usize,
}

/// Interprète une valeur TOML de `couleurs_favorites` (jamais d'erreur).
pub fn interpreter_favoris(v: &toml::Value) -> FavorisLus {
    match v.as_array() {
        Some(liste) => {
            let mut ignorees = liste.iter().filter(|x| !x.is_str()).count();
            let (favoris, n) = Favoris::depuis_textes(liste.iter().filter_map(toml::Value::as_str));
            ignorees += n;
            FavorisLus { favoris, ignorees }
        }
        None => FavorisLus { favoris: Favoris::default(), ignorees: 1 },
    }
}

/// Lecture tolérante de `couleurs_favorites` (serde `deserialize_with`).
pub fn lire_favoris<'de, D: Deserializer<'de>>(d: D) -> Result<FavorisLus, D::Error> {
    Ok(interpreter_favoris(&toml::Value::deserialize(d)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Enveloppe {
        #[serde(deserialize_with = "lire_accent")]
        accent: ValeurAccent,
        #[serde(deserialize_with = "lire_favoris")]
        favoris: FavorisLus,
        autre: u8,
    }

    fn lire(src: &str) -> Enveloppe {
        toml::from_str(src).expect("jamais d'erreur pour ces clés")
    }

    #[test]
    fn hex_valides() {
        assert_eq!(parser_hex("#4CC2FF"), Some(Couleur::hex(0x4CC2FF)));
        assert_eq!(parser_hex("4cc2ff"), Some(Couleur::hex(0x4CC2FF)));
        assert_eq!(parser_hex("  #0078d4 "), Some(Couleur::hex(0x0078D4)));
        assert_eq!(parser_hex("#FFF"), Some(Couleur::hex(0xFFFFFF)));
        assert_eq!(parser_hex("abc"), Some(Couleur::hex(0xAABBCC)));
        assert_eq!(parser_hex("#000"), Some(Couleur::hex(0)));
        assert_eq!(parser_hex("#1a2"), Some(Couleur::hex(0x11AA22)));
    }

    #[test]
    fn hex_invalides() {
        for t in [
            "", "#", "##123456", "#12", "#1234", "#12345", "#1234567", "#GGGGGG", "12 34 56", "#-12345",
            "+123456", "0x1234", "#ÉÉÉ", "#１２３", "rouge", "# 123456",
        ] {
            assert_eq!(parser_hex(t), None, "{t:?}");
        }
    }

    #[test]
    fn hex_aller_retour() {
        assert_eq!(formater_hex(Couleur::hex(0x0a0B0c)), "#0A0B0C");
        for v in [0u32, 0xFFFFFF, 0x4CC2FF, 0x0078D4, 0x123456, 0xFEDCBA] {
            let c = Couleur::hex(v);
            assert_eq!(parser_hex(&formater_hex(c)), Some(c));
        }
    }

    #[test]
    fn tsv_valeurs_connues() {
        let t = Tsv::depuis_rvb(Couleur::hex(0xFF0000), None);
        assert_eq!((t.teinte, t.saturation, t.valeur), (0.0, 1.0, 1.0));
        let t = Tsv::depuis_rvb(Couleur::hex(0x00FF00), None);
        assert!((t.teinte - 120.0).abs() < 1e-9);
        let t = Tsv::depuis_rvb(Couleur::hex(0x0000FF), None);
        assert!((t.teinte - 240.0).abs() < 1e-9);
        let t = Tsv::depuis_rvb(Couleur::hex(0xFF00FF), None);
        assert!((t.teinte - 300.0).abs() < 1e-9);
        assert_eq!(Tsv { teinte: 60.0, saturation: 1.0, valeur: 1.0 }.rvb(), Couleur::hex(0xFFFF00));
        assert_eq!(Tsv { teinte: 0.0, saturation: 0.0, valeur: 0.5 }.rvb(), Couleur::hex(0x808080));
        assert_eq!(Tsv { teinte: 200.0, saturation: 0.7, valeur: 0.0 }.rvb(), Couleur::hex(0));
        // Bornes : teinte modulo 360, valeurs non finies ramenées à 0.
        assert_eq!(Tsv { teinte: 360.0, saturation: 1.0, valeur: 1.0 }.rvb(), Couleur::hex(0xFF0000));
        assert_eq!(Tsv { teinte: -120.0, saturation: 1.0, valeur: 1.0 }.rvb(), Couleur::hex(0x0000FF));
        let b = Tsv { teinte: f64::NAN, saturation: 7.0, valeur: -1.0 }.bornee();
        assert_eq!((b.teinte, b.saturation, b.valeur), (0.0, 1.0, 0.0));
        assert!(Tsv { teinte: 359.9999999999, saturation: 1.0, valeur: 1.0 }.bornee().teinte < 360.0);
    }

    #[test]
    fn tsv_aller_retour_exact() {
        // Toute couleur 8 bits (pas de 3) revient identique après TSV.
        for r in (0..=255).step_by(3) {
            for g in (0..=255).step_by(5) {
                for b in (0..=255).step_by(7) {
                    let c = Couleur { r: r as u8, g: g as u8, b: b as u8 };
                    assert_eq!(Tsv::depuis_rvb(c, None).rvb(), c, "{c:?}");
                }
            }
        }
    }

    #[test]
    fn tsv_teinte_conservee_pour_les_gris() {
        let avant = Tsv { teinte: 210.0, saturation: 0.8, valeur: 0.9 };
        let gris = Tsv::depuis_rvb(Couleur::hex(0x777777), Some(avant));
        assert_eq!(gris.teinte, 210.0);
        assert_eq!(gris.saturation, 0.0);
        let noir = Tsv::depuis_rvb(Couleur::hex(0), Some(avant));
        assert_eq!((noir.teinte, noir.saturation, noir.valeur), (210.0, 0.8, 0.0));
    }

    #[test]
    fn favoris_ajout_retrait() {
        let mut f = Favoris::default();
        assert!(f.is_empty());
        for i in 0..MAX_FAVORIS as u32 {
            assert_eq!(f.ajouter(Couleur::hex(i * 1000)), Ajout::Ajoutee);
        }
        assert!(f.est_plein());
        assert_eq!(f.ajouter(Couleur::hex(0xABCDEF)), Ajout::Plein);
        assert_eq!(f.ajouter(Couleur::hex(1000)), Ajout::DejaPresente);
        assert_eq!(f.retirer(1), Some(Couleur::hex(1000)));
        assert_eq!(f.len(), MAX_FAVORIS - 1);
        assert_eq!(f.get(1), Some(Couleur::hex(2000)));
        assert_eq!(f.position(Couleur::hex(2000)), Some(1));
        assert_eq!(f.retirer(MAX_FAVORIS), None);
        assert_eq!(f.get(MAX_FAVORIS - 1), None);
        assert_eq!(f.ajouter(Couleur::hex(0xABCDEF)), Ajout::Ajoutee);
        assert_eq!(f.get(MAX_FAVORIS - 1), Some(Couleur::hex(0xABCDEF)));
        // Retrait du dernier et égalité structurelle (cases libres remises à 0).
        let mut a = Favoris::default();
        a.ajouter(Couleur::hex(1));
        a.ajouter(Couleur::hex(2));
        a.retirer(1);
        let mut b = Favoris::default();
        b.ajouter(Couleur::hex(1));
        assert_eq!(a, b);
    }

    #[test]
    fn favoris_textes_et_toml() {
        let (f, ignores) = Favoris::depuis_textes(["#FF0000", "bleu", "#ff0000", "0F0", ""]);
        assert_eq!(f.couleurs(), &[Couleur::hex(0xFF0000), Couleur::hex(0x00FF00)]);
        assert_eq!(ignores, 3);
        assert_eq!(f.toml(), "[\"#FF0000\", \"#00FF00\"]");
        assert_eq!(Favoris::default().toml(), "[]");
        let textes: Vec<String> = (0..20).map(|i| format!("#{:06X}", i)).collect();
        let (f, ignores) = Favoris::depuis_textes(textes.iter().map(String::as_str));
        assert_eq!((f.len(), ignores), (MAX_FAVORIS, 20 - MAX_FAVORIS));
    }

    #[test]
    fn lecture_tolerante() {
        let e = lire("accent = \"#4CC2FF\"\nfavoris = [\"#FFF\", \"#000000\"]\nautre = 3\n");
        assert_eq!(e.accent, ValeurAccent::Couleur(Couleur::hex(0x4CC2FF)));
        assert_eq!(e.favoris.favoris.couleurs(), &[Couleur::hex(0xFFFFFF), Couleur::hex(0)]);
        assert_eq!((e.favoris.ignorees, e.autre), (0, 3));
        // Absentes ou vides : défauts.
        let e = lire("autre = 1\n");
        assert_eq!((e.accent, e.favoris), (ValeurAccent::Defaut, FavorisLus::default()));
        assert_eq!(lire("accent = \"  \"\n").accent, ValeurAccent::Defaut);
        // Invalides : jamais d'erreur, repli signalable.
        for src in [
            "accent = \"violet\"\n",
            "accent = 12\n",
            "accent = true\n",
            "accent = [\"#FFF\"]\n",
            "accent = { r = 1 }\n",
            "accent = 1979-05-27\n",
        ] {
            let e = lire(src);
            assert!(matches!(e.accent, ValeurAccent::Invalide(_)), "{src}");
            assert_eq!(e.accent.couleur(), None);
        }
        let e = lire("favoris = \"#FFF\"\n");
        assert_eq!((e.favoris.favoris.len(), e.favoris.ignorees), (0, 1));
        let e = lire("favoris = [\"#FFF\", 3, true, \"x\", \"#fff\"]\n");
        assert_eq!((e.favoris.favoris.len(), e.favoris.ignorees), (1, 4));
        // Une autre clé mal typée reste une erreur (comportement inchangé).
        assert!(toml::from_str::<Enveloppe>("autre = \"x\"\n").is_err());
    }

    #[test]
    fn valeur_accent_toml() {
        assert_eq!(ValeurAccent::depuis(None).toml(), "\"\"");
        assert_eq!(ValeurAccent::depuis(Some(Couleur::hex(0x0078D4))).toml(), "\"#0078D4\"");
        assert_eq!(ValeurAccent::Invalide("x".into()).toml(), "\"\"");
        assert_eq!(ValeurAccent::depuis(Some(Couleur::hex(1))).couleur(), Some(Couleur::hex(1)));
    }
}
