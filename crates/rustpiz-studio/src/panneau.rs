//! Panneau des métadonnées et onglet « Shader » (logique pure) : liste des
//! champs, libellés, correspondance avec le [`Document`](crate::edition::Document)
//! et mise en page à tout DPI et à toute largeur.
//!
//! La coque crée un contrôle Win32 natif par champ (EDIT, EDIT multiligne,
//! COMBOBOX), un libellé STATIC au-dessus et un message STATIC en dessous
//! (validation immédiate : texte en couleur d'erreur + cadre rouge peint par
//! le panneau, jamais la couleur seule). Les positions sont en pixels
//! physiques dans le repère du CONTENU du panneau (avant défilement) ; les
//! nombres de lignes (libellés, messages) sont mesurés par la coque
//! (`DrawTextW` + `DT_CALCRECT`) et fournis ici.

use rustpiz_rpfx::{CourbeProgression, UniteTemps};

use crate::edition::Champ;
use crate::geometrie::{dpi, Rect};

/// Champ du panneau.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ChampPanneau {
    Id,
    Nom,
    Auteur,
    Version,
    Licence,
    Description,
    Duree,
    Unite,
    CentreX,
    CentreY,
    Marge,
    Courbe,
}

/// Genre de contrôle d'un champ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenreChamp {
    /// EDIT d'une ligne (texte libre).
    Texte,
    /// EDIT multiligne.
    Multiligne,
    /// EDIT d'une ligne pour un nombre (validé par [`crate::saisie`]).
    Nombre,
    /// Liste déroulante.
    Liste,
}

/// Nombre de champs.
pub const NB_CHAMPS: usize = 12;
/// Lignes visibles du champ « Description ».
pub const LIGNES_DESCRIPTION: i32 = 4;

impl ChampPanneau {
    /// Tous les champs, dans l'ordre d'affichage (et de tabulation).
    pub const TOUS: [ChampPanneau; NB_CHAMPS] = [
        ChampPanneau::Id,
        ChampPanneau::Nom,
        ChampPanneau::Auteur,
        ChampPanneau::Version,
        ChampPanneau::Licence,
        ChampPanneau::Description,
        ChampPanneau::Duree,
        ChampPanneau::Unite,
        ChampPanneau::CentreX,
        ChampPanneau::CentreY,
        ChampPanneau::Marge,
        ChampPanneau::Courbe,
    ];

    /// Index dans [`ChampPanneau::TOUS`].
    pub fn index(self) -> usize {
        ChampPanneau::TOUS.iter().position(|c| *c == self).unwrap_or(0)
    }

    /// Libellé affiché au-dessus du contrôle.
    pub fn libelle(self) -> &'static str {
        match self {
            ChampPanneau::Id => "Identifiant (nom du fichier installé)",
            ChampPanneau::Nom => "Nom",
            ChampPanneau::Auteur => "Auteur",
            ChampPanneau::Version => "Version (par exemple 1.0.0)",
            ChampPanneau::Licence => "Licence",
            ChampPanneau::Description => "Description",
            ChampPanneau::Duree => "Durée (ms, de 100 à 2000 ; les images clés suivent)",
            ChampPanneau::Unite => "Temps écrits dans effet.toml",
            ChampPanneau::CentreX => "Centre X (0 à 1)",
            ChampPanneau::CentreY => "Centre Y (0 à 1)",
            ChampPanneau::Marge => "Marge (shader : 0 à 0,25 ; vide : aucune)",
            ChampPanneau::Courbe => "Courbe de progression (shader)",
        }
    }

    pub fn genre(self) -> GenreChamp {
        match self {
            ChampPanneau::Description => GenreChamp::Multiligne,
            ChampPanneau::Duree | ChampPanneau::CentreX | ChampPanneau::CentreY | ChampPanneau::Marge => GenreChamp::Nombre,
            ChampPanneau::Unite | ChampPanneau::Courbe => GenreChamp::Liste,
            _ => GenreChamp::Texte,
        }
    }

    /// Champ du document correspondant (messages de validation).
    pub fn champ_document(self) -> Champ {
        match self {
            ChampPanneau::Id => Champ::Id,
            ChampPanneau::Nom => Champ::Nom,
            ChampPanneau::Auteur => Champ::Auteur,
            ChampPanneau::Version => Champ::Version,
            ChampPanneau::Licence => Champ::Licence,
            ChampPanneau::Description => Champ::Description,
            ChampPanneau::Duree => Champ::Duree,
            ChampPanneau::Unite => Champ::Temps,
            ChampPanneau::CentreX | ChampPanneau::CentreY => Champ::Centre,
            ChampPanneau::Marge => Champ::Marge,
            ChampPanneau::Courbe => Champ::CourbeProgression,
        }
    }

    /// Champ du panneau qui affiche le message d'un champ du document (le
    /// centre a deux contrôles et un seul message, sous « Centre X »).
    pub fn depuis_champ_document(c: Champ) -> Option<ChampPanneau> {
        ChampPanneau::TOUS.into_iter().find(|p| p.champ_document() == c)
    }

    /// Champs réservés aux effets à shader (affichés seulement avec un
    /// shader, ou si le fichier ouvert leur donne une valeur à corriger).
    pub fn reserve_shader(self) -> bool {
        matches!(self, ChampPanneau::Marge | ChampPanneau::Courbe)
    }
}

/// Mesures fournies par la coque.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MesuresPanneau {
    /// Largeur du contenu (px, barre de défilement déduite).
    pub largeur: i32,
    pub facteur: f32,
    /// Hauteur d'une ligne de la police de l'interface (px).
    pub ligne: i32,
    /// Lignes du libellé de chaque champ (index de [`ChampPanneau::TOUS`]).
    pub lignes_libelle: [i32; NB_CHAMPS],
    /// Lignes du message de chaque champ (0 : aucun message).
    pub lignes_message: [i32; NB_CHAMPS],
    /// Champs affichés.
    pub visibles: [bool; NB_CHAMPS],
    /// Lignes de la liste des problèmes (0 : section masquée).
    pub lignes_problemes: i32,
}

impl MesuresPanneau {
    /// Mesures par défaut : une ligne par libellé, aucun message, tous les
    /// champs visibles.
    pub fn new(largeur: i32, facteur: f32, ligne: i32) -> MesuresPanneau {
        MesuresPanneau {
            largeur,
            facteur,
            ligne,
            lignes_libelle: [1; NB_CHAMPS],
            lignes_message: [0; NB_CHAMPS],
            visibles: [true; NB_CHAMPS],
            lignes_problemes: 1,
        }
    }
}

/// Placement d'un champ (repère du contenu). Champ masqué : rectangles vides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlacementChamp {
    pub libelle: Rect,
    /// Cadre peint par le panneau (bord normal, focus ou erreur).
    pub cadre: Rect,
    /// Contrôle natif (à l'intérieur du cadre ; pour une liste, le cadre).
    pub controle: Rect,
    /// Message de validation (vide : aucun).
    pub message: Rect,
}

/// Mise en page de l'onglet « Métadonnées ».
#[derive(Debug, Clone, PartialEq)]
pub struct DispositionPanneau {
    pub champs: [PlacementChamp; NB_CHAMPS],
    /// Titre « Problèmes » et liste (vides si masqués).
    pub titre_problemes: Rect,
    pub problemes: Rect,
    /// Hauteur totale du contenu (px).
    pub hauteur_totale: i32,
}

fn facteur_sain(f: f32) -> f32 {
    if f.is_finite() && f > 0.0 {
        f.clamp(0.5, 8.0)
    } else {
        1.0
    }
}

/// Marge horizontale du contenu (px logiques).
pub const MARGE: f32 = 14.0;
/// Espace avant chaque champ (px logiques).
pub const ESPACE_CHAMP: f32 = 10.0;
/// Retrait du texte dans son cadre (px logiques).
pub const RETRAIT: f32 = 7.0;

/// Hauteur du cadre d'un champ d'une ligne (px).
pub fn hauteur_cadre(ligne: i32, facteur: f32) -> i32 {
    ligne.max(1) + 2 * dpi(RETRAIT, facteur_sain(facteur)) - dpi(2.0, facteur_sain(facteur))
}

/// Mise en page de l'onglet « Métadonnées ».
pub fn disposer(m: &MesuresPanneau) -> DispositionPanneau {
    let f = facteur_sain(m.facteur);
    let ligne = m.ligne.max(1);
    let l = m.largeur.max(0);
    let marge = dpi(MARGE, f).min(l / 4);
    let (x0, x1) = (marge, (l - marge).max(marge));
    let retrait = dpi(RETRAIT, f);
    let mut champs = [PlacementChamp::default(); NB_CHAMPS];
    let mut y = 0;
    let vide = |y: i32| Rect::new(x0, y, x0, y);
    let mut k = 0;
    while k < NB_CHAMPS {
        let c = ChampPanneau::TOUS[k];
        if !m.visibles[k] {
            champs[k] = PlacementChamp { libelle: vide(y), cadre: vide(y), controle: vide(y), message: vide(y) };
            k += 1;
            continue;
        }
        y += dpi(ESPACE_CHAMP, f);
        // Centre X et Centre Y côte à côte (même ligne, un seul message).
        let paire = c == ChampPanneau::CentreX && m.visibles.get(k + 1).copied().unwrap_or(false);
        let colonnes: Vec<(usize, i32, i32)> = if paire {
            let milieu = x0 + (x1 - x0) / 2;
            let ecart = dpi(6.0, f).min((x1 - x0) / 8);
            vec![(k, x0, (milieu - ecart).max(x0)), (k + 1, (milieu + ecart).min(x1), x1)]
        } else {
            vec![(k, x0, x1)]
        };
        let lignes_lib = colonnes.iter().map(|(i, _, _)| m.lignes_libelle[*i].clamp(1, 8)).max().unwrap_or(1);
        let lib_bas = y + lignes_lib * ligne;
        let haut_cadre = lib_bas + dpi(4.0, f);
        let h_cadre = match c.genre() {
            GenreChamp::Multiligne => ligne * LIGNES_DESCRIPTION + 2 * retrait,
            _ => hauteur_cadre(ligne, f),
        };
        let bas_cadre = haut_cadre + h_cadre;
        for (i, a, b) in &colonnes {
            let cadre = Rect::new(*a, haut_cadre, *b, bas_cadre);
            // Texte retiré du cadre, sans jamais en sortir.
            let gauche = (a + retrait).min(*b);
            let droite = (b - retrait).max(gauche);
            let controle = match ChampPanneau::TOUS[*i].genre() {
                GenreChamp::Liste => cadre,
                GenreChamp::Multiligne => Rect::new(gauche, haut_cadre + retrait, droite, (bas_cadre - retrait).max(haut_cadre + retrait)),
                _ => {
                    let h = (ligne + dpi(2.0, f)).min(h_cadre);
                    let haut = haut_cadre + (h_cadre - h) / 2;
                    Rect::new(gauche, haut, droite, haut + h)
                }
            };
            champs[*i] = PlacementChamp { libelle: Rect::new(*a, y, *b, lib_bas), cadre, controle, message: vide(bas_cadre) };
        }
        y = bas_cadre;
        let lignes_msg = m.lignes_message[k].clamp(0, 12);
        if lignes_msg > 0 {
            let haut = y + dpi(3.0, f);
            champs[k].message = Rect::new(x0, haut, x1, haut + lignes_msg * ligne);
            y = champs[k].message.bas;
        }
        k += colonnes.len();
    }
    let (titre_problemes, problemes) = if m.lignes_problemes > 0 {
        y += dpi(18.0, f);
        let t = Rect::new(x0, y, x1, y + ligne);
        y = t.bas + dpi(4.0, f);
        let p = Rect::new(x0, y, x1, y + m.lignes_problemes.clamp(1, 40) * ligne);
        y = p.bas;
        (t, p)
    } else {
        (vide(y), vide(y))
    };
    DispositionPanneau { champs, titre_problemes, problemes, hauteur_totale: y + dpi(14.0, f) }
}

/// Mise en page de l'onglet « Shader » : état, boutons « Ajouter / Retirer
/// le shader » et « Vérifier », note, éditeur du code (contrôle EDIT
/// multiligne) puis liste des diagnostics (double-clic : aller à la ligne).
/// L'onglet ne défile pas : l'éditeur prend la hauteur restante (au moins
/// [`LIGNES_CODE_MIN`] lignes ; en dessous, le contenu défile).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DispositionShader {
    pub info: Rect,
    pub bouton_shader: Rect,
    pub bouton_verifier: Rect,
    pub note: Rect,
    /// Cadre de l'éditeur (peint par le panneau).
    pub cadre_code: Rect,
    /// Contrôle EDIT (dans le cadre).
    pub code: Rect,
    pub titre_diagnostics: Rect,
    pub diagnostics: Rect,
    pub hauteur_totale: i32,
}

/// Lignes minimales de l'éditeur du shader.
pub const LIGNES_CODE_MIN: i32 = 6;
/// Lignes visibles de la liste des diagnostics.
pub const LIGNES_DIAGNOSTICS: i32 = 5;
/// Largeur maximale d'un bouton de l'onglet « Shader » (px logiques).
pub const LARGEUR_BOUTON_SHADER: f32 = 190.0;

/// `hauteur` : hauteur visible du panneau ; `ligne` : ligne de la police de
/// l'interface ; `ligne_code` : ligne de la police du code.
pub fn disposer_shader(largeur: i32, hauteur: i32, facteur: f32, ligne: i32, ligne_code: i32, lignes_info: i32, lignes_note: i32) -> DispositionShader {
    let f = facteur_sain(facteur);
    let ligne = ligne.max(1);
    let ligne_code = ligne_code.max(1);
    let l = largeur.max(0);
    let marge = dpi(MARGE, f).min(l / 4);
    let (x0, x1) = (marge, (l - marge).max(marge));
    let retrait = dpi(RETRAIT, f).min((x1 - x0) / 4);
    let mut y = dpi(ESPACE_CHAMP, f) + dpi(4.0, f);
    let info = Rect::new(x0, y, x1, y + lignes_info.clamp(1, 12) * ligne);
    y = info.bas + dpi(10.0, f);
    let ecart = dpi(8.0, f).min((x1 - x0) / 8);
    let bl = dpi(LARGEUR_BOUTON_SHADER, f).min(((x1 - x0) - ecart) / 2).max(0);
    let hb = dpi(32.0, f);
    let bouton_shader = Rect::new(x0, y, x0 + bl, y + hb);
    let bouton_verifier = Rect::new((x0 + bl + ecart).min(x1), y, (x0 + 2 * bl + ecart).min(x1), y + hb);
    y = bouton_shader.bas + dpi(10.0, f);
    let note = Rect::new(x0, y, x1, y + lignes_note.clamp(1, 12) * ligne);
    y = note.bas + dpi(10.0, f);
    // Bas : titre + liste des diagnostics.
    let h_diag = LIGNES_DIAGNOSTICS * ligne + dpi(4.0, f);
    let bas_fixe = dpi(8.0, f) + ligne + dpi(4.0, f) + h_diag + dpi(14.0, f);
    let h_code_min = LIGNES_CODE_MIN * ligne_code + 2 * retrait;
    let h_code = (hauteur - y - bas_fixe).max(h_code_min);
    let cadre_code = Rect::new(x0, y, x1, y + h_code);
    let code = Rect::new(
        (x0 + retrait).min(x1),
        y + retrait,
        (x1 - retrait).max((x0 + retrait).min(x1)),
        (y + h_code - retrait).max(y + retrait),
    );
    y = cadre_code.bas + dpi(8.0, f);
    let titre_diagnostics = Rect::new(x0, y, x1, y + ligne);
    y = titre_diagnostics.bas + dpi(4.0, f);
    let diagnostics = Rect::new(x0, y, x1, y + h_diag);
    DispositionShader {
        info,
        bouton_shader,
        bouton_verifier,
        note,
        cadre_code,
        code,
        titre_diagnostics,
        diagnostics,
        hauteur_totale: diagnostics.bas + dpi(14.0, f),
    }
}

/// Choix de la liste « Temps écrits dans effet.toml ».
pub const OPTIONS_UNITE: [(UniteTemps, &str); 2] =
    [(UniteTemps::Normalise, "Fractions de la durée (0 à 1)"), (UniteTemps::Ms, "Millisecondes")];

/// Choix de la liste « Courbe de progression » (`None` : clé omise, linéaire).
pub const OPTIONS_COURBE: [(Option<CourbeProgression>, &str); 4] = [
    (None, "Linéaire (défaut)"),
    (Some(CourbeProgression::Entree), "Entrée (démarrage lent)"),
    (Some(CourbeProgression::Sortie), "Sortie (arrivée lente)"),
    (Some(CourbeProgression::EntreeSortie), "Entrée et sortie"),
];

/// Index de la liste pour une unité.
pub fn index_unite(u: UniteTemps) -> usize {
    OPTIONS_UNITE.iter().position(|(x, _)| *x == u).unwrap_or(0)
}

/// Index de la liste pour une courbe (`Some(Lineaire)` = défaut).
pub fn index_courbe(c: Option<CourbeProgression>) -> usize {
    let c = c.filter(|c| *c != CourbeProgression::Lineaire);
    OPTIONS_COURBE.iter().position(|(x, _)| *x == c).unwrap_or(0)
}

/// Défilement vertical borné du contenu (0 à hauteur totale - visible).
pub fn borner_defilement(defilement: i32, hauteur_totale: i32, visible: i32) -> i32 {
    defilement.clamp(0, (hauteur_totale - visible.max(0)).max(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correspondances() {
        for c in ChampPanneau::TOUS {
            assert_eq!(ChampPanneau::TOUS[c.index()], c);
            assert!(!c.libelle().is_empty());
        }
        assert_eq!(ChampPanneau::depuis_champ_document(Champ::Centre), Some(ChampPanneau::CentreX));
        assert_eq!(ChampPanneau::depuis_champ_document(Champ::Duree), Some(ChampPanneau::Duree));
        assert_eq!(ChampPanneau::depuis_champ_document(Champ::Pistes), None);
        // Tous les champs textuels du document ont un contrôle.
        for c in Champ::TEXTES {
            assert!(ChampPanneau::depuis_champ_document(c).is_some(), "{c:?}");
        }
        assert!(ChampPanneau::Marge.reserve_shader() && !ChampPanneau::Duree.reserve_shader());
    }

    fn verifier(d: &DispositionPanneau, m: &MesuresPanneau) {
        let mut precedent_bas = 0;
        for (k, p) in d.champs.iter().enumerate() {
            if !m.visibles[k] {
                assert!(p.cadre.est_vide() && p.controle.est_vide() && p.libelle.est_vide());
                continue;
            }
            for r in [p.libelle, p.cadre, p.message] {
                assert!(r.gauche >= 0 && r.droite <= m.largeur.max(0) && r.haut >= 0 && r.bas <= d.hauteur_totale, "{k} {r:?}");
            }
            assert!(p.cadre.englobe(&p.controle) || p.controle.est_vide(), "{k} {:?} {:?}", p.cadre, p.controle);
            assert!(p.libelle.bas <= p.cadre.haut);
            assert!(p.message.est_vide() || p.message.haut >= p.cadre.bas);
            assert_eq!(p.message.est_vide(), m.lignes_message[k] == 0 || m.largeur <= 0, "{k}");
            // Les champs descendent (Centre Y partage la ligne de Centre X).
            if ChampPanneau::TOUS[k] != ChampPanneau::CentreY {
                assert!(p.libelle.haut >= precedent_bas, "{k}");
                precedent_bas = p.cadre.bas.max(p.message.bas);
            }
        }
        assert!(d.problemes.bas <= d.hauteur_totale);
    }

    #[test]
    fn toutes_largeurs_et_dpi() {
        for f in [1.0f32, 1.25, 1.5, 2.0, 3.0, 0.0, f32::NAN] {
            for l in [0, 1, 10, 60, 240, 340, 700, 2000] {
                for ligne in [1, 16, 20, 40] {
                    let mut m = MesuresPanneau::new(l, f, ligne);
                    let d = disposer(&m);
                    verifier(&d, &m);
                    m.lignes_message[0] = 2;
                    m.lignes_message[ChampPanneau::CentreX.index()] = 1;
                    m.lignes_libelle[ChampPanneau::Duree.index()] = 2;
                    m.visibles[ChampPanneau::Marge.index()] = false;
                    m.lignes_problemes = 0;
                    let d2 = disposer(&m);
                    verifier(&d2, &m);
                    assert!(d2.problemes.est_vide());
                }
            }
        }
    }

    #[test]
    fn centre_sur_une_ligne_et_messages_decalent() {
        let m = MesuresPanneau::new(340, 1.0, 16);
        let d = disposer(&m);
        let (x, y) = (d.champs[ChampPanneau::CentreX.index()], d.champs[ChampPanneau::CentreY.index()]);
        assert_eq!(x.cadre.haut, y.cadre.haut);
        assert!(x.cadre.droite < y.cadre.gauche);
        let mut m2 = m;
        m2.lignes_message[ChampPanneau::Id.index()] = 2;
        let d2 = disposer(&m2);
        let nom = ChampPanneau::Nom.index();
        assert_eq!(d2.champs[nom].cadre.haut - d.champs[nom].cadre.haut, 2 * 16 + 3);
        assert_eq!(d2.hauteur_totale - d.hauteur_totale, 2 * 16 + 3);
        // Description : 4 lignes.
        let desc = d.champs[ChampPanneau::Description.index()];
        assert!(desc.controle.hauteur() >= 4 * 16);
    }

    #[test]
    fn onglet_shader_et_defilement() {
        for f in [1.0f32, 1.5, 2.0, 0.0, f32::NAN] {
            for (l, h) in [(0, 0), (340, 200), (340, 900), (560, 1200), (20, 5000), (1, 1)] {
                let d = disposer_shader(l, h, f, 16, 15, 3, 2);
                assert!(d.info.bas <= d.bouton_shader.haut && d.bouton_shader.bas <= d.note.haut && d.note.bas <= d.cadre_code.haut);
                assert_eq!(d.bouton_shader.haut, d.bouton_verifier.haut);
                assert!(d.bouton_shader.droite <= d.bouton_verifier.gauche || d.bouton_verifier.est_vide());
                assert!(d.bouton_verifier.droite <= l.max(0).max(d.bouton_verifier.gauche));
                assert!(d.cadre_code.englobe(&d.code) || d.code.est_vide(), "{l}x{h} {:?} {:?}", d.cadre_code, d.code);
                assert!(d.cadre_code.hauteur() >= 6 * 15);
                assert!(d.cadre_code.bas <= d.titre_diagnostics.haut && d.titre_diagnostics.bas <= d.diagnostics.haut);
                assert!(d.diagnostics.bas <= d.hauteur_totale);
                assert!(d.diagnostics.hauteur() >= LIGNES_DIAGNOSTICS * 16);
            }
        }
        // Grand panneau : l'éditeur remplit la hauteur visible.
        let d = disposer_shader(560, 1200, 1.0, 16, 15, 2, 2);
        assert!(d.hauteur_totale <= 1200 && d.hauteur_totale >= 1180, "{}", d.hauteur_totale);
        assert_eq!(borner_defilement(-5, 100, 50), 0);
        assert_eq!(borner_defilement(80, 100, 50), 50);
        assert_eq!(borner_defilement(10, 40, 50), 0);
        assert_eq!(borner_defilement(10, 100, -3), 10);
    }

    #[test]
    fn listes() {
        for (k, (u, l)) in OPTIONS_UNITE.iter().enumerate() {
            assert_eq!(index_unite(*u), k);
            assert!(!l.is_empty());
        }
        for (k, (c, _)) in OPTIONS_COURBE.iter().enumerate() {
            assert_eq!(index_courbe(*c), k);
        }
        assert_eq!(index_courbe(Some(CourbeProgression::Lineaire)), 0);
        // Chaque courbe du format a une entrée.
        for c in CourbeProgression::TOUTES {
            assert!(OPTIONS_COURBE.iter().any(|(x, _)| x.unwrap_or(CourbeProgression::Lineaire) == c));
        }
    }
}
