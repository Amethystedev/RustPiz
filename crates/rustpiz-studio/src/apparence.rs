//! Apparence de RustPiz Studio : thèmes, couleurs, palettes (logique pure).
//!
//! ## Provenance : COPIE adaptée, pas extraction
//!
//! Ce module reprend `src/apparence.rs` de RustPiz (v0.8.3 : `ModeCouleur`,
//! `Theme`, `Couleur`, contrastes WCAG, `Palette`, `palette_accentuee`) et
//! les fonctions de code hexadécimal de `src/accent.rs` (`parser_hex`,
//! `formater_hex`). Choix délibéré de COPIER plutôt que d'extraire une crate
//! commune :
//! - autonomie de Studio (il évolue sans toucher RustPiz, déjà validé par
//!   l'utilisateur sous Windows) ;
//! - aucun risque de régression de RustPiz (son code et ses tests restent
//!   inchangés, son exécutable n'est pas reconstruit pour Studio).
//!
//! Adaptations : pas de `serde` (Studio n'a pas de fichier de configuration
//! à ce stade) ; palette complétée des couleurs propres à Studio (fond de
//! l'aperçu, damier, grille de la timeline, couleurs des courbes). Les
//! valeurs communes sont IDENTIQUES à celles de RustPiz (testé ci-dessous),
//! pour que les deux applications se ressemblent.

use rustpiz_rpfx::Cible;

/// Mode de couleur choisi par l'utilisateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModeCouleur {
    /// Thème sombre, quel que soit le réglage de Windows.
    Sombre,
    /// Thème clair, quel que soit le réglage de Windows.
    Clair,
    /// Suit le mode des applications de Windows (défaut).
    #[default]
    Systeme,
}

impl ModeCouleur {
    /// Tous les modes, dans l'ordre d'affichage.
    pub const TOUS: [ModeCouleur; 3] = [ModeCouleur::Sombre, ModeCouleur::Clair, ModeCouleur::Systeme];

    /// Mode depuis son nom (espaces ignorés, insensible à la casse) ; nom
    /// inconnu -> [`ModeCouleur::Systeme`].
    pub fn depuis_nom(nom: &str) -> Self {
        match nom.trim().to_lowercase().as_str() {
            "sombre" => ModeCouleur::Sombre,
            "clair" => ModeCouleur::Clair,
            _ => ModeCouleur::Systeme,
        }
    }

    /// Nom de configuration.
    pub fn nom_config(self) -> &'static str {
        match self {
            ModeCouleur::Sombre => "sombre",
            ModeCouleur::Clair => "clair",
            ModeCouleur::Systeme => "systeme",
        }
    }

    /// Libellé affiché.
    pub fn libelle(self) -> &'static str {
        match self {
            ModeCouleur::Sombre => "Mode sombre",
            ModeCouleur::Clair => "Mode clair",
            ModeCouleur::Systeme => "Mode du système",
        }
    }
}

/// Thème effectivement appliqué.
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

    /// Luminance relative WCAG 2.x (0 = noir, 1 = blanc).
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
        let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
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

/// Couleur depuis un code hexadécimal : `#RRGGBB` ou `#RGB` (chaque chiffre
/// doublé), `#` facultatif, espaces de début et de fin ignorés, majuscules
/// ou minuscules. `None` pour tout autre texte (vide compris). Copie de
/// `accent::parser_hex` de RustPiz.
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

/// Couleurs d'un thème. Les champs jusqu'à `pastille_on` sont ceux de
/// RustPiz (mêmes valeurs) ; les suivants sont propres à Studio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Fond des colonnes latérales (étiquettes des pistes, panneaux).
    pub fond_barre: Couleur,
    /// Fond de la zone de contenu.
    pub fond_contenu: Couleur,
    /// Fond des champs, listes et listes déroulantes.
    pub fond_champ: Couleur,
    /// Fond d'un élément survolé.
    pub fond_survol: Couleur,
    /// Fond de l'élément sélectionné (piste choisie).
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
    /// Texte secondaire (aides, graduations).
    pub texte_secondaire: Couleur,
    /// Texte d'un contrôle désactivé.
    pub texte_desactive: Couleur,
    /// Couleur d'accent (remplissages : image clé choisie, tête de lecture).
    pub accent: Couleur,
    /// Accent survolé.
    pub accent_survol: Couleur,
    /// Accent pressé.
    pub accent_presse: Couleur,
    /// Texte posé sur un fond d'accent.
    pub texte_sur_accent: Couleur,
    /// Texte en couleur d'accent (liens, entrée choisie).
    pub accent_texte: Couleur,
    /// Messages d'erreur.
    pub erreur: Couleur,
    /// Messages d'état (avertissements).
    pub etat: Couleur,
    /// Pastille d'un interrupteur désactivé.
    pub pastille_off: Couleur,
    /// Pastille d'un interrupteur activé (sur l'accent).
    pub pastille_on: Couleur,
    /// Studio : fond uni de l'aperçu.
    pub fond_apercu: Couleur,
    /// Studio : cases du damier de l'aperçu.
    pub damier_a: Couleur,
    pub damier_b: Couleur,
    /// Studio : graduations secondaires et lignes de grille de la timeline.
    pub grille: Couleur,
}

/// Palette sombre (accent : bleu Windows 11 éclairci).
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
    fond_apercu: Couleur::hex(0x0E0E0E),
    damier_a: Couleur::hex(0x1C1C1C),
    damier_b: Couleur::hex(0x262626),
    grille: Couleur::hex(0x2C2C2C),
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
    fond_apercu: Couleur::hex(0xE4E6EA),
    damier_a: Couleur::hex(0xE9E9E9),
    damier_b: Couleur::hex(0xD6D6D6),
    grille: Couleur::hex(0xEBEBEB),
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
/// elle l'atteint déjà (recherche par pas de 1/200, voir RustPiz).
fn ajuster_contraste(c: Couleur, extreme: Couleur, fonds: &[Couleur], seuil: f64) -> Couleur {
    let suffit = |x: Couleur| fonds.iter().all(|f| contraste(x, *f) >= seuil);
    (0..=200)
        .map(|k| c.melange(extreme, k as f64 / 200.0))
        .find(|x| suffit(*x))
        .unwrap_or(extreme)
}

/// Noir ou blanc, celui qui contraste le plus avec `fond`.
pub fn noir_ou_blanc(fond: Couleur) -> Couleur {
    if contraste(NOIR, fond) >= contraste(BLANC, fond) {
        NOIR
    } else {
        BLANC
    }
}

/// Palette de `theme` recolorée avec la couleur d'accentuation `accent`
/// (`None` : palette d'origine). Mêmes règles que RustPiz v0.8.3 :
/// remplissage ajusté au minimum pour 3:1 sur tous les fonds, texte sur
/// accent noir ou blanc, survol/pressé à 12 %/24 % vers le côté opposé au
/// texte, texte d'accent ajusté pour 4,5:1.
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

/// Couleur de la courbe d'une piste (Studio). Teintes distinctes par
/// famille (décalages, échelles, rotation, opacité, flou, paramètres),
/// ajustées pour 3:1 au moins sur le fond de la timeline du thème.
pub fn couleur_piste(theme: Theme, cible: Cible) -> Couleur {
    let brute = match cible {
        Cible::DecalageX => Couleur::hex(0xE8684A),
        Cible::DecalageY => Couleur::hex(0xE89A3C),
        Cible::Echelle => Couleur::hex(0x3FB37F),
        Cible::EchelleX => Couleur::hex(0x2FA36B),
        Cible::EchelleY => Couleur::hex(0x6CC24A),
        Cible::Rotation => Couleur::hex(0xB07CE8),
        Cible::Opacite => Couleur::hex(0x4C9BFF),
        Cible::Flou => Couleur::hex(0x2BB8C4),
        Cible::P(k) => [0xD9649B, 0xC9A227, 0x8F9CF2, 0x55B7A0, 0xE07B39, 0x9AB83A, 0xC47BD6, 0x5FA8D3]
            .get(k as usize)
            .map(|h| Couleur::hex(*h))
            .unwrap_or(Couleur::hex(0x9A9A9A)),
    };
    let base = palette(theme);
    let extreme = match theme {
        Theme::Sombre => BLANC,
        Theme::Clair => NOIR,
    };
    ajuster_contraste(brute, extreme, &[base.fond_contenu, base.fond_selection], CONTRASTE_REMPLISSAGE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_et_libelles() {
        assert_eq!(ModeCouleur::depuis_nom("sombre"), ModeCouleur::Sombre);
        assert_eq!(ModeCouleur::depuis_nom("  CLAIR "), ModeCouleur::Clair);
        assert_eq!(ModeCouleur::depuis_nom("bizarre"), ModeCouleur::Systeme);
        for m in ModeCouleur::TOUS {
            assert_eq!(ModeCouleur::depuis_nom(m.nom_config()), m);
            assert!(!m.libelle().is_empty());
        }
    }

    #[test]
    fn theme_effectif_selon_mode() {
        for s in [None, Some(true), Some(false)] {
            assert_eq!(theme_effectif(ModeCouleur::Sombre, s), Theme::Sombre);
            assert_eq!(theme_effectif(ModeCouleur::Clair, s), Theme::Clair);
        }
        assert_eq!(theme_effectif(ModeCouleur::Systeme, Some(false)), Theme::Sombre);
        assert_eq!(theme_effectif(ModeCouleur::Systeme, None), Theme::Clair);
        assert!(est_changement_theme("ImmersiveColorSet"));
        assert!(!est_changement_theme("Policy"));
    }

    #[test]
    fn couleurs_et_hex() {
        let c = Couleur::hex(0x0078D4);
        assert_eq!(c.colorref(), 0x00D4_7800);
        assert!((contraste(NOIR, BLANC) - 21.0).abs() < 1e-6);
        assert_eq!(parser_hex("#0078d4"), Some(c));
        assert_eq!(parser_hex(" 0078D4 "), Some(c));
        assert_eq!(parser_hex("#fff"), Some(BLANC));
        for t in ["", "#", "#12", "#12345", "#1234567", "#GGGGGG", "+0078D4", "#00 78D4"] {
            assert_eq!(parser_hex(t), None, "{t}");
        }
        assert_eq!(formater_hex(c), "#0078D4");
        assert_eq!(parser_hex(&formater_hex(Couleur::hex(0x123ABC))), Some(Couleur::hex(0x123ABC)));
        assert_eq!(NOIR.melange(BLANC, f64::NAN), NOIR);
        assert_eq!(NOIR.melange(BLANC, 0.5), Couleur::hex(0x808080));
    }

    #[test]
    fn valeurs_communes_identiques_a_rustpiz() {
        // Valeurs de src/apparence.rs de RustPiz (v0.8.3).
        let s = palette(Theme::Sombre);
        assert_eq!(s.fond_barre, Couleur::hex(0x2A2A2A));
        assert_eq!(s.fond_contenu, Couleur::hex(0x161616));
        assert_eq!(s.accent, Couleur::hex(0x4CC2FF));
        assert_eq!(s.texte, Couleur::hex(0xF0F0F0));
        let c = palette(Theme::Clair);
        assert_eq!(c.fond_contenu, Couleur::hex(0xFBFBFB));
        assert_eq!(c.accent, Couleur::hex(0x0078D4));
        assert_eq!(c.accent_texte, Couleur::hex(0x005FB8));
        assert_eq!(accent_defaut(Theme::Clair), Couleur::hex(0x0078D4));
    }

    #[test]
    fn contrastes_wcag() {
        for theme in [Theme::Sombre, Theme::Clair] {
            let p = palette(theme);
            for fond in [p.fond_barre, p.fond_contenu, p.fond_champ, p.fond_survol, p.fond_selection] {
                for texte in [p.texte, p.texte_secondaire, p.accent_texte] {
                    assert!(contraste(texte, fond) >= 4.5, "{theme:?}");
                }
                assert!(contraste(p.accent, fond) >= 3.0, "{theme:?}");
            }
            assert!(contraste(p.texte_sur_accent, p.accent) >= 4.5);
            // Le texte reste lisible sur le fond de l'aperçu et le damier.
            for fond in [p.fond_apercu, p.damier_a, p.damier_b] {
                assert!(contraste(p.texte, fond) >= 4.5, "{theme:?} aperçu");
            }
        }
    }

    #[test]
    fn accent_personnalise_lisible() {
        let mut essais = vec![NOIR, BLANC, Couleur::hex(0xFFFF00), Couleur::hex(0x161616), Couleur::hex(0xFBFBFB)];
        for r in (0..=255).step_by(85) {
            for g in (0..=255).step_by(85) {
                for b in (0..=255).step_by(85) {
                    essais.push(Couleur { r: r as u8, g: g as u8, b: b as u8 });
                }
            }
        }
        for theme in [Theme::Sombre, Theme::Clair] {
            assert_eq!(palette_accentuee(theme, None), palette(theme));
            for c in &essais {
                let p = palette_accentuee(theme, Some(*c));
                for fond in [p.fond_barre, p.fond_contenu, p.fond_champ, p.fond_survol, p.fond_selection] {
                    assert!(contraste(p.accent, fond) >= 3.0, "{theme:?} {c:?}");
                    assert!(contraste(p.accent_texte, fond) >= 4.5, "{theme:?} {c:?}");
                }
                assert!(contraste(p.texte_sur_accent, p.accent_presse) >= 4.5);
                assert_ne!(p.accent_survol, p.accent);
            }
        }
    }

    #[test]
    fn couleurs_des_pistes_lisibles_et_distinctes() {
        for theme in [Theme::Sombre, Theme::Clair] {
            let p = palette(theme);
            let couleurs: Vec<Couleur> = Cible::TOUTES.iter().map(|c| couleur_piste(theme, *c)).collect();
            for c in &couleurs {
                assert!(contraste(*c, p.fond_contenu) >= 3.0, "{theme:?} {c:?}");
                assert!(contraste(*c, p.fond_selection) >= 3.0, "{theme:?} {c:?}");
            }
            // Les familles principales ont des couleurs différentes.
            assert_ne!(couleur_piste(theme, Cible::Opacite), couleur_piste(theme, Cible::Echelle));
            assert_ne!(couleur_piste(theme, Cible::DecalageX), couleur_piste(theme, Cible::Rotation));
            assert_eq!(couleur_piste(theme, Cible::P(200)), couleur_piste(theme, Cible::P(201)));
        }
    }
}
