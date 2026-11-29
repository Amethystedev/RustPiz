//! Apparence de la fenêtre de paramètres (v0.7.0, logique pure).
//!
//! Module sans aucun type Win32 (testable sur n'importe quel hôte) :
//! - [`ModeCouleur`] : choix de l'utilisateur (clé racine `mode_couleur` de
//!   `config.toml` : `"sombre"`, `"clair"` ou `"systeme"`, défaut
//!   `"systeme"`, valeur inconnue -> `"systeme"`) ;
//! - [`Theme`] / [`theme_effectif`] : thème réellement appliqué (le mode
//!   « système » suit la valeur `AppsUseLightTheme` de Windows, lue par
//!   l'appelant) ;
//! - [`Palette`] / [`palette`] : couleurs de chaque thème (contrastes WCAG
//!   vérifiés par les tests) ;
//! - [`est_changement_theme`] : reconnaissance du `WM_SETTINGCHANGE`
//!   « ImmersiveColorSet » (changement du thème de Windows).
//!
//! La portée du thème est la fenêtre de paramètres uniquement.

use serde::Deserialize;

/// Mode de couleur choisi dans la section « Options ».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(from = "String")]
pub enum ModeCouleur {
    /// Thème sombre, quel que soit le réglage de Windows.
    Sombre,
    /// Thème clair, quel que soit le réglage de Windows.
    Clair,
    /// Suit le mode des applications de Windows (défaut).
    #[default]
    Systeme,
}

impl From<String> for ModeCouleur {
    fn from(nom: String) -> Self {
        Self::depuis_nom(&nom)
    }
}

impl ModeCouleur {
    /// Tous les modes, dans l'ordre de la liste déroulante.
    pub const TOUS: [ModeCouleur; 3] = [ModeCouleur::Sombre, ModeCouleur::Clair, ModeCouleur::Systeme];

    /// Mode depuis son nom de configuration (espaces ignorés, insensible à
    /// la casse, accent toléré) ; nom inconnu -> [`ModeCouleur::Systeme`].
    pub fn depuis_nom(nom: &str) -> Self {
        match nom.trim().to_lowercase().as_str() {
            "sombre" => ModeCouleur::Sombre,
            "clair" => ModeCouleur::Clair,
            _ => ModeCouleur::Systeme,
        }
    }

    /// Nom écrit dans `config.toml`.
    pub fn nom_config(self) -> &'static str {
        match self {
            ModeCouleur::Sombre => "sombre",
            ModeCouleur::Clair => "clair",
            ModeCouleur::Systeme => "systeme",
        }
    }

    /// Libellé affiché dans la liste déroulante.
    pub fn libelle(self) -> &'static str {
        match self {
            ModeCouleur::Sombre => "Mode sombre",
            ModeCouleur::Clair => "Mode clair",
            ModeCouleur::Systeme => "Mode du système",
        }
    }

    /// Position dans [`ModeCouleur::TOUS`].
    pub fn index(self) -> usize {
        match self {
            ModeCouleur::Sombre => 0,
            ModeCouleur::Clair => 1,
            ModeCouleur::Systeme => 2,
        }
    }

    /// Mode à la position `index` de [`ModeCouleur::TOUS`].
    pub fn depuis_index(index: usize) -> Option<Self> {
        Self::TOUS.get(index).copied()
    }
}

/// Thème effectivement appliqué à la fenêtre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Clair,
    Sombre,
}

/// Thème à appliquer. `systeme_clair` : valeur `AppsUseLightTheme` de
/// Windows (`None` si illisible : thème clair, comme Windows par défaut).
pub fn theme_effectif(mode: ModeCouleur, systeme_clair: Option<bool>) -> Theme {
    match mode {
        ModeCouleur::Sombre => Theme::Sombre,
        ModeCouleur::Clair => Theme::Clair,
        ModeCouleur::Systeme => match systeme_clair {
            Some(false) => Theme::Sombre,
            Some(true) | None => Theme::Clair,
        },
    }
}

/// Vrai si la chaîne d'un `WM_SETTINGCHANGE` annonce un changement du thème
/// de Windows (clair/sombre, couleur d'accent).
pub fn est_changement_theme(zone: &str) -> bool {
    zone == "ImmersiveColorSet"
}

/// Couleur opaque sRGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Couleur {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Couleur {
    /// Couleur depuis `0xRRGGBB`.
    pub const fn hex(valeur: u32) -> Self {
        Couleur {
            r: ((valeur >> 16) & 0xFF) as u8,
            g: ((valeur >> 8) & 0xFF) as u8,
            b: (valeur & 0xFF) as u8,
        }
    }

    /// Valeur au format `COLORREF` de Win32 (`0x00BBGGRR`).
    pub const fn colorref(self) -> u32 {
        self.r as u32 | (self.g as u32) << 8 | (self.b as u32) << 16
    }

    /// Luminance relative WCAG 2.x (0 = noir, 1 = blanc). Sert aux tests
    /// de contraste de la palette.
    #[cfg(test)]
    pub fn luminance(self) -> f64 {
        fn canal(c: u8) -> f64 {
            let c = c as f64 / 255.0;
            if c <= 0.039_28 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * canal(self.r) + 0.7152 * canal(self.g) + 0.0722 * canal(self.b)
    }
}

/// Rapport de contraste WCAG entre deux couleurs (1 à 21). Sert aux tests
/// de la palette.
#[cfg(test)]
pub fn contraste(a: Couleur, b: Couleur) -> f64 {
    let (la, lb) = (a.luminance(), b.luminance());
    let (clair, sombre) = if la >= lb { (la, lb) } else { (lb, la) };
    (clair + 0.05) / (sombre + 0.05)
}

/// Couleurs d'un thème de la fenêtre de paramètres.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Fond de la colonne de gauche (menu).
    pub fond_barre: Couleur,
    /// Fond de la zone de contenu.
    pub fond_contenu: Couleur,
    /// Fond des champs, listes et listes déroulantes.
    pub fond_champ: Couleur,
    /// Fond d'une entrée de menu ou d'un contrôle survolé.
    pub fond_survol: Couleur,
    /// Fond de l'entrée de menu sélectionnée.
    pub fond_selection: Couleur,
    /// Bord des champs et contrôles.
    pub bord: Couleur,
    /// Bord d'un contrôle survolé.
    pub bord_survol: Couleur,
    /// Filets de séparation.
    pub separateur: Couleur,
    /// Anneau de focus (navigation clavier).
    pub focus: Couleur,
    /// Texte principal.
    pub texte: Couleur,
    /// Texte secondaire (aides, notes, entrées de menu non sélectionnées).
    pub texte_secondaire: Couleur,
    /// Texte d'un contrôle désactivé.
    pub texte_desactive: Couleur,
    /// Couleur d'accent (interrupteurs activés, curseurs, focus des champs).
    pub accent: Couleur,
    /// Accent survolé.
    pub accent_survol: Couleur,
    /// Texte posé sur un fond d'accent (bouton primaire).
    pub texte_sur_accent: Couleur,
    /// Texte en couleur d'accent (entrée sélectionnée, liens).
    pub accent_texte: Couleur,
    /// Messages d'erreur.
    pub erreur: Couleur,
    /// Messages d'état (avertissements).
    pub etat: Couleur,
    /// Pastille d'un interrupteur désactivé.
    pub pastille_off: Couleur,
    /// Pastille d'un interrupteur activé (sur l'accent).
    pub pastille_on: Couleur,
}

/// Palette sombre (accent : bleu Windows 11 #0078D4 éclairci pour rester
/// lisible sur fond sombre).
const SOMBRE: Palette = Palette {
    fond_barre: Couleur::hex(0x2A2A2A),
    fond_contenu: Couleur::hex(0x161616),
    fond_champ: Couleur::hex(0x1F1F1F),
    fond_survol: Couleur::hex(0x363636),
    fond_selection: Couleur::hex(0x333333),
    bord: Couleur::hex(0x4A4A4A),
    bord_survol: Couleur::hex(0x6A6A6A),
    separateur: Couleur::hex(0x333333),
    focus: Couleur::hex(0xFFFFFF),
    texte: Couleur::hex(0xF0F0F0),
    texte_secondaire: Couleur::hex(0xA8A8A8),
    texte_desactive: Couleur::hex(0x6E6E6E),
    accent: Couleur::hex(0x4CC2FF),
    accent_survol: Couleur::hex(0x47B1E8),
    texte_sur_accent: Couleur::hex(0x000000),
    accent_texte: Couleur::hex(0x4CC2FF),
    erreur: Couleur::hex(0xFF6B5E),
    etat: Couleur::hex(0xF0B44C),
    pastille_off: Couleur::hex(0xCFCFCF),
    pastille_on: Couleur::hex(0x000000),
};

/// Palette claire (accent : bleu Windows 11 #0078D4).
const CLAIR: Palette = Palette {
    fond_barre: Couleur::hex(0xF0F0F0),
    fond_contenu: Couleur::hex(0xFBFBFB),
    fond_champ: Couleur::hex(0xFFFFFF),
    fond_survol: Couleur::hex(0xE3E3E3),
    fond_selection: Couleur::hex(0xE6E6E6),
    bord: Couleur::hex(0xC8C8C8),
    bord_survol: Couleur::hex(0xA0A0A0),
    separateur: Couleur::hex(0xE0E0E0),
    focus: Couleur::hex(0x1B1B1B),
    texte: Couleur::hex(0x1B1B1B),
    texte_secondaire: Couleur::hex(0x5F5F5F),
    texte_desactive: Couleur::hex(0xA0A0A0),
    accent: Couleur::hex(0x0078D4),
    accent_survol: Couleur::hex(0x005FB8),
    texte_sur_accent: Couleur::hex(0xFFFFFF),
    accent_texte: Couleur::hex(0x005FB8),
    erreur: Couleur::hex(0xC42B1C),
    etat: Couleur::hex(0x9D5D00),
    pastille_off: Couleur::hex(0x5F5F5F),
    pastille_on: Couleur::hex(0xFFFFFF),
};

/// Palette d'un thème.
pub const fn palette(theme: Theme) -> Palette {
    match theme {
        Theme::Sombre => SOMBRE,
        Theme::Clair => CLAIR,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Enveloppe {
        #[serde(default)]
        mode: ModeCouleur,
    }

    fn lire(toml_src: &str) -> Result<ModeCouleur, toml::de::Error> {
        toml::from_str::<Enveloppe>(toml_src).map(|e| e.mode)
    }

    #[test]
    fn noms_et_libelles() {
        assert_eq!(ModeCouleur::depuis_nom("sombre"), ModeCouleur::Sombre);
        assert_eq!(ModeCouleur::depuis_nom("  CLAIR "), ModeCouleur::Clair);
        assert_eq!(ModeCouleur::depuis_nom("systeme"), ModeCouleur::Systeme);
        assert_eq!(ModeCouleur::depuis_nom("système"), ModeCouleur::Systeme);
        assert_eq!(ModeCouleur::Sombre.libelle(), "Mode sombre");
        assert_eq!(ModeCouleur::Clair.libelle(), "Mode clair");
        assert_eq!(ModeCouleur::Systeme.libelle(), "Mode du système");
        assert_eq!(ModeCouleur::default(), ModeCouleur::Systeme);
    }

    #[test]
    fn inconnu_donne_systeme() {
        for nom in ["", "noir", "dark", "light", "sombre2", "auto"] {
            assert_eq!(ModeCouleur::depuis_nom(nom), ModeCouleur::Systeme, "{nom}");
        }
    }

    #[test]
    fn aller_retour_et_ordre() {
        assert_eq!(
            ModeCouleur::TOUS,
            [ModeCouleur::Sombre, ModeCouleur::Clair, ModeCouleur::Systeme]
        );
        for (i, m) in ModeCouleur::TOUS.iter().enumerate() {
            assert_eq!(m.index(), i);
            assert_eq!(ModeCouleur::depuis_index(i), Some(*m));
            assert_eq!(ModeCouleur::depuis_nom(m.nom_config()), *m);
        }
        assert_eq!(ModeCouleur::depuis_index(3), None);
    }

    #[test]
    fn serde_chaine() {
        assert_eq!(lire("mode = \"sombre\"").ok(), Some(ModeCouleur::Sombre));
        assert_eq!(lire("mode = \"Clair\"").ok(), Some(ModeCouleur::Clair));
        assert_eq!(lire("mode = \"bizarre\"").ok(), Some(ModeCouleur::Systeme));
        assert_eq!(lire("").ok(), Some(ModeCouleur::Systeme));
        // Une valeur qui n'est pas une chaîne rend le fichier invalide.
        assert!(lire("mode = 3").is_err());
        assert!(lire("mode = true").is_err());
    }

    #[test]
    fn theme_effectif_selon_mode() {
        for s in [None, Some(true), Some(false)] {
            assert_eq!(theme_effectif(ModeCouleur::Sombre, s), Theme::Sombre);
            assert_eq!(theme_effectif(ModeCouleur::Clair, s), Theme::Clair);
        }
        assert_eq!(theme_effectif(ModeCouleur::Systeme, Some(true)), Theme::Clair);
        assert_eq!(theme_effectif(ModeCouleur::Systeme, Some(false)), Theme::Sombre);
        assert_eq!(theme_effectif(ModeCouleur::Systeme, None), Theme::Clair);
    }

    #[test]
    fn changement_de_theme() {
        assert!(est_changement_theme("ImmersiveColorSet"));
        assert!(!est_changement_theme("immersivecolorset"));
        assert!(!est_changement_theme("Policy"));
        assert!(!est_changement_theme(""));
    }

    #[test]
    fn couleurs() {
        let c = Couleur::hex(0x0078D4);
        assert_eq!((c.r, c.g, c.b), (0x00, 0x78, 0xD4));
        assert_eq!(c.colorref(), 0x00D4_7800);
        assert!((Couleur::hex(0xFFFFFF).luminance() - 1.0).abs() < 1e-9);
        assert!(Couleur::hex(0x000000).luminance().abs() < 1e-9);
        assert!((contraste(Couleur::hex(0), Couleur::hex(0xFFFFFF)) - 21.0).abs() < 1e-6);
        assert!((contraste(c, c) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn valeurs_sombres_de_la_spec() {
        let p = palette(Theme::Sombre);
        assert_eq!(p.fond_barre, Couleur::hex(0x2A2A2A));
        assert_eq!(p.fond_contenu, Couleur::hex(0x161616));
        assert_eq!(p.fond_champ, Couleur::hex(0x1F1F1F));
        // Accent cohérent avec le logo (bleu Windows 11), pas d'orange.
        assert_eq!(palette(Theme::Clair).accent, Couleur::hex(0x0078D4));
        assert!(p.accent.b > p.accent.r && p.accent.b > p.accent.g);
    }

    #[test]
    fn contrastes_wcag() {
        for theme in [Theme::Sombre, Theme::Clair] {
            let p = palette(theme);
            let fonds = [p.fond_barre, p.fond_contenu, p.fond_champ, p.fond_survol, p.fond_selection];
            for fond in fonds {
                for (nom, texte) in [
                    ("texte", p.texte),
                    ("texte_secondaire", p.texte_secondaire),
                    ("accent_texte", p.accent_texte),
                ] {
                    let c = contraste(texte, fond);
                    assert!(c >= 4.5, "{theme:?} {nom} sur {fond:?} : {c:.2}");
                }
                assert!(contraste(p.focus, fond) >= 3.0, "{theme:?} focus");
                assert!(contraste(p.accent, fond) >= 3.0, "{theme:?} accent");
            }
            for fond in [p.fond_contenu, p.fond_champ] {
                assert!(contraste(p.erreur, fond) >= 4.5, "{theme:?} erreur");
                assert!(contraste(p.etat, fond) >= 4.5, "{theme:?} etat");
            }
            assert!(contraste(p.texte_sur_accent, p.accent) >= 4.5, "{theme:?} sur accent");
            assert!(contraste(p.texte_sur_accent, p.accent_survol) >= 4.5, "{theme:?} sur accent survolé");
            assert!(contraste(p.pastille_on, p.accent) >= 3.0, "{theme:?} pastille on");
            assert!(contraste(p.pastille_off, p.fond_champ) >= 3.0, "{theme:?} pastille off");
            assert!(contraste(p.bord_survol, p.fond_contenu) >= 1.5, "{theme:?} bord survol");
        }
    }
}
