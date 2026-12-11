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
//!   « ImmersiveColorSet » (changement du thème de Windows) ;
//! - [`palette_accentuee`] (v0.8.3) : palette d'un thème recolorée avec la
//!   couleur d'accentuation choisie par l'utilisateur (clé `couleur_accent`),
//!   variantes dérivées et contrastes garantis (voir la fonction).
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
    pub fn libelle(self) -> String {
        crate::traduction::t(match self {
            ModeCouleur::Sombre => "options.mode_sombre",
            ModeCouleur::Clair => "options.mode_clair",
            ModeCouleur::Systeme => "options.mode_systeme",
        })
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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

    /// Luminance relative WCAG 2.x (0 = noir, 1 = blanc) : contrastes de la
    /// palette (couleur d'accentuation, v0.8.3).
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

    /// Mélange linéaire (sRGB, par canal) vers `autre` : `t` = 0 donne
    /// `self`, 1 donne `autre` (borné à 0..=1).
    pub fn melange(self, autre: Couleur, t: f64) -> Couleur {
        let t = t.clamp(0.0, 1.0);
        let canal = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * t).round().clamp(0.0, 255.0) as u8;
        Couleur { r: canal(self.r, autre.r), g: canal(self.g, autre.g), b: canal(self.b, autre.b) }
    }
}

/// Noir et blanc purs.
pub const NOIR: Couleur = Couleur::hex(0x000000);
pub const BLANC: Couleur = Couleur::hex(0xFFFFFF);

/// Rapport de contraste WCAG entre deux couleurs (1 à 21).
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
    /// Accent pressé (bouton primaire enfoncé, v0.8.3).
    pub accent_presse: Couleur,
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
    accent_presse: Couleur::hex(0x42A1D2),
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
    accent_presse: Couleur::hex(0x004A94),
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

/// Accent par défaut d'un thème (#4CC2FF en sombre, #0078D4 en clair).
pub const fn accent_defaut(theme: Theme) -> Couleur {
    palette(theme).accent
}

/// Contraste minimal (WCAG 1.4.11) d'un remplissage d'accent sur les fonds.
pub const CONTRASTE_REMPLISSAGE: f64 = 3.0;
/// Contraste minimal (WCAG 1.4.3) d'un texte en couleur d'accent.
pub const CONTRASTE_TEXTE: f64 = 4.5;

/// Plus petit pas de mélange de `c` vers `extreme` (noir ou blanc) qui
/// donne au moins `seuil` de contraste avec CHAQUE fond ; `c` inchangée si
/// elle l'atteint déjà. Recherche par pas de 1/200 : le contraste avec un
/// fond n'est pas monotone (il passe par 1 quand la couleur traverse le
/// fond), une dichotomie pourrait s'arrêter du mauvais côté. `extreme`
/// lui-même atteint le seuil avec les fonds des palettes (testé).
fn ajuster_contraste(c: Couleur, extreme: Couleur, fonds: &[Couleur], seuil: f64) -> Couleur {
    let suffit = |x: Couleur| fonds.iter().all(|f| contraste(x, *f) >= seuil);
    (0..=200)
        .map(|k| c.melange(extreme, k as f64 / 200.0))
        .find(|x| suffit(*x))
        .unwrap_or(extreme)
}

/// Noir ou blanc, celui qui contraste le plus avec `fond` (toujours au
/// moins 4,58:1, racine de 21).
pub fn noir_ou_blanc(fond: Couleur) -> Couleur {
    if contraste(NOIR, fond) >= contraste(BLANC, fond) {
        NOIR
    } else {
        BLANC
    }
}

/// Palette de `theme` recolorée avec la couleur d'accentuation `accent`
/// (`None` : palette d'origine, inchangée, couleur du thème). Fonction pure.
///
/// - `accent` (remplissages : interrupteurs, case, bouton Valider, curseurs,
///   barrettes du menu et des listes, traits de focus des champs) : la
///   couleur choisie, éclaircie (thème sombre) ou assombrie (thème clair)
///   AU MINIMUM pour atteindre 3:1 sur tous les fonds ; inchangée sinon ;
/// - `texte_sur_accent` et `pastille_on` : noir ou blanc, le plus contrasté
///   (>= 4,5:1) ;
/// - `accent_survol` / `accent_presse` : 12 % / 24 % vers le noir ou le blanc,
///   du côté opposé au texte posé dessus (le contraste avec lui augmente ;
///   accent déjà noir ou blanc pur : vers le texte, contraste toujours
///   supérieur à 10:1) ;
/// - `accent_texte` (entrée de menu choisie, liens) : la couleur choisie,
///   éclaircie (sombre) ou assombrie (clair) au minimum pour 4,5:1 sur tous
///   les fonds.
pub fn palette_accentuee(theme: Theme, accent: Option<Couleur>) -> Palette {
    let base = palette(theme);
    let Some(c) = accent else { return base };
    let fonds = [base.fond_barre, base.fond_contenu, base.fond_champ, base.fond_survol, base.fond_selection];
    let extreme = match theme {
        Theme::Sombre => BLANC,
        Theme::Clair => NOIR,
    };
    let remplissage = ajuster_contraste(c, extreme, &fonds, CONTRASTE_REMPLISSAGE);
    let sur_accent = noir_ou_blanc(remplissage);
    let oppose = if sur_accent == NOIR { BLANC } else { NOIR };
    // Accent déjà noir ou blanc pur : la variante part vers le texte (le
    // contraste reste très supérieur à 4,5:1), sinon elle serait identique.
    let variante = |t: f64| {
        let v = remplissage.melange(oppose, t);
        if v == remplissage {
            remplissage.melange(sur_accent, t)
        } else {
            v
        }
    };
    Palette {
        accent: remplissage,
        accent_survol: variante(0.12),
        accent_presse: variante(0.24),
        texte_sur_accent: sur_accent,
        pastille_on: sur_accent,
        accent_texte: ajuster_contraste(c, extreme, &fonds, CONTRASTE_TEXTE),
        ..base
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
            assert!(contraste(p.texte_sur_accent, p.accent_presse) >= 4.5, "{theme:?} sur accent pressé");
            assert!(contraste(p.pastille_on, p.accent) >= 3.0, "{theme:?} pastille on");
            assert!(contraste(p.pastille_off, p.fond_champ) >= 3.0, "{theme:?} pastille off");
            assert!(contraste(p.bord_survol, p.fond_contenu) >= 1.5, "{theme:?} bord survol");
        }
    }

    /// Couleurs d'essai : défauts, primaires, gris, extrêmes, couleurs
    /// proches des fonds, grille de teintes.
    fn accents_d_essai() -> Vec<Couleur> {
        let mut v: Vec<Couleur> = [
            0x4CC2FF, 0x0078D4, 0x000000, 0xFFFFFF, 0x161616, 0x2A2A2A, 0xFBFBFB, 0xF0F0F0, 0x808080,
            0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0x00FFFF, 0xFF00FF, 0xFFD700, 0x7F7F00, 0x123456,
        ]
        .iter()
        .map(|h| Couleur::hex(*h))
        .collect();
        for r in (0..=255).step_by(51) {
            for g in (0..=255).step_by(51) {
                for b in (0..=255).step_by(51) {
                    v.push(Couleur { r: r as u8, g: g as u8, b: b as u8 });
                }
            }
        }
        v
    }

    #[test]
    fn sans_accent_palette_d_origine() {
        for theme in [Theme::Sombre, Theme::Clair] {
            assert_eq!(palette_accentuee(theme, None), palette(theme));
        }
        assert_eq!(accent_defaut(Theme::Sombre), Couleur::hex(0x4CC2FF));
        assert_eq!(accent_defaut(Theme::Clair), Couleur::hex(0x0078D4));
    }

    #[test]
    fn accent_personnalise_lisible() {
        for theme in [Theme::Sombre, Theme::Clair] {
            for c in accents_d_essai() {
                let p = palette_accentuee(theme, Some(c));
                let fonds = [p.fond_barre, p.fond_contenu, p.fond_champ, p.fond_survol, p.fond_selection];
                for fond in fonds {
                    assert!(contraste(p.accent, fond) >= 3.0, "{theme:?} {c:?} remplissage");
                    assert!(contraste(p.accent_texte, fond) >= 4.5, "{theme:?} {c:?} texte");
                }
                assert!(p.texte_sur_accent == NOIR || p.texte_sur_accent == BLANC);
                assert_eq!(p.pastille_on, p.texte_sur_accent);
                assert!(contraste(p.texte_sur_accent, p.accent) >= 4.5, "{theme:?} {c:?} sur accent");
                assert!(contraste(p.texte_sur_accent, p.accent_survol) >= 4.5, "{theme:?} {c:?} survol");
                assert!(contraste(p.texte_sur_accent, p.accent_presse) >= 4.5, "{theme:?} {c:?} pressé");
                assert_ne!(p.accent_survol, p.accent, "{theme:?} {c:?} survol distinct");
                // Le reste de la palette est inchangé.
                let base = palette(theme);
                assert_eq!((p.texte, p.fond_contenu, p.focus, p.erreur), (base.texte, base.fond_contenu, base.focus, base.erreur));
            }
        }
    }

    #[test]
    fn accent_deja_contraste_inchange() {
        // Un accent suffisamment contrasté est gardé tel quel (pas de dérive).
        let c = Couleur::hex(0xFF8C00);
        let p = palette_accentuee(Theme::Sombre, Some(c));
        assert_eq!(p.accent, c);
        assert_eq!(p.accent_texte, c);
        assert_eq!(p.texte_sur_accent, NOIR);
        // En clair, un jaune vif est assombri pour le texte (lien lisible).
        let jaune = Couleur::hex(0xFFD700);
        let p = palette_accentuee(Theme::Clair, Some(jaune));
        assert!(p.accent_texte.luminance() < jaune.luminance());
        assert!(p.accent.luminance() < jaune.luminance());
        // En sombre, un bleu nuit est éclairci.
        let nuit = Couleur::hex(0x101040);
        let p = palette_accentuee(Theme::Sombre, Some(nuit));
        assert!(p.accent.luminance() > nuit.luminance());
    }

    #[test]
    fn melange_et_noir_blanc() {
        let c = Couleur::hex(0x204060);
        assert_eq!(c.melange(BLANC, 0.0), c);
        assert_eq!(c.melange(BLANC, 1.0), BLANC);
        assert_eq!(c.melange(NOIR, 2.0), NOIR);
        assert_eq!(Couleur::hex(0x000000).melange(BLANC, 0.5), Couleur::hex(0x808080));
        assert_eq!(noir_ou_blanc(Couleur::hex(0xFFFF00)), NOIR);
        assert_eq!(noir_ou_blanc(Couleur::hex(0x0000A0)), BLANC);
        assert_eq!(Couleur::default(), NOIR);
    }
}
