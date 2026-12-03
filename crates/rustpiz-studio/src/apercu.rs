//! Aperçu APPROXIMATIF d'un effet (logique pure) : une fenêtre factice,
//! dessinée par Studio, transformée par les valeurs des pistes standard à un
//! instant de la chronologie.
//!
//! ## Convention (identique au moteur RustPiz)
//!
//! Lue dans `src/animations/perso/plan_perso.rs`, `surimpression.rs` et
//! `lire_transforme` (prélude HLSL de `rustpiz-rpfx`), et dans
//! `docs/format-rpfx.md` :
//! - `decalage_x` / `decalage_y` : fractions de la largeur / hauteur de la
//!   fenêtre (pixels = fraction x taille) ;
//! - `centre` (défaut 0,5 ; 0,5) : fractions de la fenêtre, centre de
//!   l'échelle ET de la rotation ;
//! - ordre : échelle autour du centre, PUIS rotation autour du centre, PUIS
//!   décalage : `p' = c + R(θ)·S·(p - c) + d` (c'est exactement l'inverse de
//!   `lire_transforme` : `q = p' - d - c`, rotation de `-θ`, division par
//!   l'échelle, `+ c`) ;
//! - rotation en degrés, positif = sens HORAIRE à l'écran (axe y vers le
//!   bas, convention DirectComposition) ;
//! - `echelle` (uniforme) l'emporte sur `echelle_x` / `echelle_y` ;
//! - opacité de GROUPE sur toute la fenêtre (comme l'effet d'opacité de la
//!   racine DirectComposition, ou la multiplication finale du shader) ;
//! - `flou` : écart type en pixels de la fenêtre ;
//! - coins arrondis de 8 px (`RAYON_COINS` de RustPiz) qui suivent la
//!   transformation ;
//! - valeurs absentes : neutres (décalage 0, échelle 1, rotation 0,
//!   opacité 1, flou 0).
//!
//! ## Écarts connus avec le rendu réel (d'où le bandeau « Aperçu
//! approximatif »)
//!
//! - la fenêtre est FACTICE (800 x 520 px « de fenêtre », mise à l'échelle
//!   de l'aperçu) ; les décalages et le flou, exprimés en pixels de fenêtre,
//!   sont mis à la même échelle ;
//! - le SHADER n'est jamais exécuté : pour un effet à shader, l'aperçu ne
//!   montre que les pistes standard telles que `lire_transforme` les
//!   appliquerait, plus l'opacité ; `progression`, `p0`..`p7`, la marge et
//!   tout ce que calcule le shader sont ignorés ;
//! - le flou est un flou gaussien APPROCHÉ (trois flous « boîte »), appliqué
//!   à l'image de la fenêtre AVANT sa transformation ; DirectComposition
//!   applique un `GaussianBlurEffect` dont l'espace exact (avant ou après la
//!   transformation du visuel) n'a pas été vérifié sous Windows ;
//! - l'ordre « transformation puis décalage » du visuel DirectComposition
//!   est supposé (il est certain pour le shader) ;
//! - une ombre légère est dessinée sous la fenêtre (option) : dans RustPiz
//!   la surimpression n'a PAS d'ombre DWM pendant l'effet ;
//! - pas de marge de surimpression : RustPiz coupe l'image au-delà de 240 px
//!   de débordement, l'aperçu ne coupe qu'au bord de sa zone ;
//! - l'opacité d'origine d'une fenêtre déjà transparente est ignorée.

use rustpiz_rpfx::{ModeleEffet, Sens};

use crate::apparence::{palette, palette_accentuee, Couleur, Theme};
use crate::evaluation::EtatTransformation;
use crate::geometrie::dpi;
use crate::texte::{largeur_estimee, nombre_fr, AlignH, AlignV, CommandeTexte, ImageRendue, TaillePolice};
use crate::vectoriel::{pt, Affine, CouleurA, Forme, Toile};

/// Taille de la fenêtre factice (px « de fenêtre »).
pub const FENETRE_L: f64 = 800.0;
pub const FENETRE_H: f64 = 520.0;
/// Rayon des coins (px de fenêtre), celui de RustPiz.
pub const RAYON_COINS: f64 = 8.0;
/// Part de la zone d'aperçu occupée par la fenêtre au repos.
pub const PART_ZONE: f64 = 0.5;
/// Côté maximal de la texture de la fenêtre (px) : au-delà, elle est
/// agrandie par échantillonnage bilinéaire.
pub const TEXTURE_MAX: f64 = 2048.0;
/// Écart type maximal du flou DANS la texture (px) : au-delà, la texture
/// est dessinée en plus basse résolution (un flou n'a pas de détail fin).
const FLOU_TEXTURE_MAX: f64 = 6.0;
/// Marge de la texture autour de la fenêtre (px de fenêtre) : ombre.
const MARGE_OMBRE: f64 = 34.0;
const SIGMA_OMBRE: f64 = 9.0;
const DECALAGE_OMBRE: f64 = 6.0;

/// Fond de la zone d'aperçu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fond {
    Uni,
    Damier,
}

/// Options d'affichage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OptionsApercu {
    pub theme: Theme,
    pub accent: Option<Couleur>,
    pub fond: Fond,
    /// Ombre légère sous la fenêtre (absente dans RustPiz : voir l'en-tête).
    pub ombre: bool,
    /// Contour de la position de repos et repère du centre de transformation.
    pub reperes: bool,
    /// Bandeau « Aperçu approximatif ».
    pub bandeau: bool,
    pub facteur_dpi: f32,
}

impl OptionsApercu {
    /// Options par défaut d'un thème.
    pub fn new(theme: Theme) -> OptionsApercu {
        OptionsApercu { theme, accent: None, fond: Fond::Damier, ombre: true, reperes: true, bandeau: true, facteur_dpi: 1.0 }
    }
}

/// Placement de la fenêtre factice au repos dans la zone d'aperçu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeometrieApercu {
    /// Pixels d'aperçu par pixel de fenêtre.
    pub echelle: f64,
    /// Coin haut gauche de la fenêtre au repos (px d'aperçu).
    pub origine: (f64, f64),
}

/// Géométrie pour une zone `largeur x hauteur` : fenêtre centrée occupant
/// [`PART_ZONE`] de la zone (proportions conservées).
pub fn geometrie(largeur: u32, hauteur: u32) -> GeometrieApercu {
    let (l, h) = (largeur as f64, hauteur as f64);
    let k = (l * PART_ZONE / FENETRE_L).min(h * PART_ZONE / FENETRE_H).max(0.0);
    GeometrieApercu { echelle: k, origine: ((l - FENETRE_L * k) / 2.0, (h - FENETRE_H * k) / 2.0) }
}

/// Centre des transformations du modèle (fractions ; défaut ou valeur
/// invalide : 0,5 ; 0,5).
pub fn centre_du_modele(m: &ModeleEffet) -> (f64, f64) {
    match m.centre {
        Some([x, y]) if x.is_finite() && y.is_finite() && (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) => (x, y),
        _ => (0.5, 0.5),
    }
}

fn fini(v: f64, defaut: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        defaut
    }
}

/// Transformation « pixels de fenêtre -> pixels d'aperçu » de l'état donné.
pub fn transformation(geo: &GeometrieApercu, etat: &EtatTransformation, centre: (f64, f64)) -> Affine {
    let c = (centre.0 * FENETRE_L, centre.1 * FENETRE_H);
    let d = (fini(etat.decalage_x, 0.0) * FENETRE_L, fini(etat.decalage_y, 0.0) * FENETRE_H);
    let rad = fini(etat.rotation_deg, 0.0).to_radians();
    Affine::translation(-c.0, -c.1)
        .puis(Affine::echelle(fini(etat.echelle_x, 1.0), fini(etat.echelle_y, 1.0)))
        .puis(Affine::rotation(rad))
        .puis(Affine::translation(c.0 + d.0, c.1 + d.1))
        .puis(Affine::echelle(geo.echelle, geo.echelle))
        .puis(Affine::translation(geo.origine.0, geo.origine.1))
}

/// Libellé d'état (« Fermeture · 210 / 420 ms ») pour le bandeau.
pub fn legende(sens: Sens, temps_animation_ms: f64, duree_ms: f64) -> String {
    let s = match sens {
        Sens::Fermeture => "Fermeture",
        Sens::Ouverture => "Ouverture",
    };
    format!("{s} · {} / {} ms", nombre_fr(temps_animation_ms.round(), 0), nombre_fr(duree_ms.round(), 0))
}

/// Couleurs de la fenêtre factice.
#[derive(Debug, Clone, Copy)]
struct CouleursFenetre {
    fond: Couleur,
    titre: Couleur,
    laterale: Couleur,
    carte: Couleur,
    ligne: Couleur,
    texte: Couleur,
    bord: Couleur,
    ciel: Couleur,
    montagne: Couleur,
    soleil: Couleur,
    accent: Couleur,
    sur_accent: Couleur,
    survol: Couleur,
}

fn couleurs_fenetre(theme: Theme, accent: Option<Couleur>) -> CouleursFenetre {
    let p = palette_accentuee(theme, accent);
    match theme {
        Theme::Sombre => CouleursFenetre {
            fond: Couleur::hex(0x202020),
            titre: Couleur::hex(0x2C2C2C),
            laterale: Couleur::hex(0x272727),
            carte: Couleur::hex(0x2D2D2D),
            ligne: Couleur::hex(0x5E5E5E),
            texte: Couleur::hex(0xCFCFCF),
            bord: Couleur::hex(0x464646),
            ciel: Couleur::hex(0x2F5D8A),
            montagne: Couleur::hex(0x1C3A55),
            soleil: Couleur::hex(0xF2C14E),
            accent: p.accent,
            sur_accent: p.texte_sur_accent,
            survol: Couleur::hex(0x353535),
        },
        Theme::Clair => CouleursFenetre {
            fond: Couleur::hex(0xFFFFFF),
            titre: Couleur::hex(0xEEF0F3),
            laterale: Couleur::hex(0xF6F7F9),
            carte: Couleur::hex(0xF3F4F6),
            ligne: Couleur::hex(0xC6C9CE),
            texte: Couleur::hex(0x5B5F66),
            bord: Couleur::hex(0xC9CCD1),
            ciel: Couleur::hex(0x9CC9F0),
            montagne: Couleur::hex(0x4E7DA8),
            soleil: Couleur::hex(0xF6C343),
            accent: p.accent,
            sur_accent: p.texte_sur_accent,
            survol: Couleur::hex(0xE6E9ED),
        },
    }
}

/// Clé du cache de la texture de base.
#[derive(Debug, Clone, Copy, PartialEq)]
struct CleTexture {
    theme: Theme,
    accent: Option<Couleur>,
    /// Échelle de la texture, quantifiée au 1/256.
    kt_q: i64,
    ombre: bool,
}

/// Texture de la fenêtre au repos : marge [`MARGE_OMBRE`] (px de fenêtre)
/// tout autour.
#[derive(Debug, Clone)]
struct Texture {
    cle: CleTexture,
    toile: Toile,
    kt: f64,
}

/// Rendu de l'aperçu, avec un cache de la fenêtre dessinée (seules la
/// composition transformée et, s'il y a lieu, le flou sont refaits à chaque
/// image tant que le thème et la taille ne changent pas).
#[derive(Debug, Clone, Default)]
pub struct Apercu {
    cache: Option<Texture>,
}

impl Apercu {
    pub fn new() -> Apercu {
        Apercu::default()
    }

    /// Rend l'aperçu dans une zone `largeur x hauteur` (px physiques) pour
    /// l'état `etat` (valeurs des pistes à l'instant voulu, voir
    /// `Evaluateur::etat`) et le centre de transformation `centre`.
    /// `legende` : texte ajouté au bandeau (voir [`legende`]).
    pub fn rendre(
        &mut self,
        largeur: u32,
        hauteur: u32,
        etat: &EtatTransformation,
        centre: (f64, f64),
        options: &OptionsApercu,
        legende: Option<&str>,
    ) -> ImageRendue {
        let mut toile = Toile::new(largeur, hauteur);
        let (l, h) = (toile.largeur(), toile.hauteur());
        let mut textes = Vec::new();
        if l == 0 || h == 0 {
            return ImageRendue { toile, textes };
        }
        let f = if options.facteur_dpi.is_finite() && options.facteur_dpi > 0.0 { options.facteur_dpi.clamp(0.5, 8.0) } else { 1.0 };
        let p = palette_accentuee(options.theme, options.accent);
        match options.fond {
            Fond::Uni => toile.effacer(p.fond_apercu),
            Fond::Damier => toile.damier(0, 0, l as i32, h as i32, dpi(12.0, f) as u32, (p.damier_a, p.damier_b)),
        }
        let geo = geometrie(l, h);
        let centre = if centre.0.is_finite() && centre.1.is_finite() {
            (centre.0.clamp(0.0, 1.0), centre.1.clamp(0.0, 1.0))
        } else {
            (0.5, 0.5)
        };
        let k = geo.echelle;
        if options.reperes && k > 0.0 {
            // Contour de la fenêtre au repos.
            let (x0, y0) = geo.origine;
            let repos = Forme::RectArrondi {
                x0: x0 as f32,
                y0: y0 as f32,
                x1: (x0 + FENETRE_L * k) as f32,
                y1: (y0 + FENETRE_H * k) as f32,
                rayon: (RAYON_COINS * k) as f32,
            };
            toile.remplir(&[Forme::Contour { forme: Box::new(repos), epaisseur: f }], CouleurA::avec_alpha(p.texte_secondaire, 110));
        }
        // Fenêtre transformée.
        let opacite = fini(etat.opacite, 1.0).clamp(0.0, 1.0);
        let flou = fini(etat.flou_px, 0.0).clamp(0.0, 1000.0);
        if k > 0.0 && opacite > 0.0 {
            let kt_plein = k.min(TEXTURE_MAX / (FENETRE_L + 2.0 * MARGE_OMBRE));
            let kt = if flou * kt_plein > FLOU_TEXTURE_MAX { (FLOU_TEXTURE_MAX / flou).max(1e-3) } else { kt_plein };
            let base = self.texture(options, kt);
            let (kt, marge_tex) = (base.kt, MARGE_OMBRE * base.kt);
            let m = transformation(&geo, etat, centre);
            let sigma = flou * kt;
            if sigma >= 0.5 {
                // Copie agrandie pour laisser le flou s'étaler, puis flou.
                let extra = (3.0 * sigma).ceil() as i32;
                let mut floue = Toile::new(base.toile.largeur() + 2 * extra as u32, base.toile.hauteur() + 2 * extra as u32);
                floue.composer(&base.toile, extra, extra, 1.0);
                floue.flou(sigma as f32);
                let vers_fenetre =
                    Affine::echelle(1.0 / kt, 1.0 / kt).puis(Affine::translation(-(marge_tex + extra as f64) / kt, -(marge_tex + extra as f64) / kt));
                toile.composer_affine(&floue, &vers_fenetre.puis(m), opacite as f32);
            } else {
                let vers_fenetre = Affine::echelle(1.0 / kt, 1.0 / kt).puis(Affine::translation(-marge_tex / kt, -marge_tex / kt));
                toile.composer_affine(&base.toile, &vers_fenetre.puis(m), opacite as f32);
            }
        }
        if options.reperes && k > 0.0 {
            // Repère du centre de transformation (position courante).
            let c = (centre.0 * FENETRE_L + fini(etat.decalage_x, 0.0) * FENETRE_L, centre.1 * FENETRE_H + fini(etat.decalage_y, 0.0) * FENETRE_H);
            let (cx, cy) = (geo.origine.0 + c.0 * k, geo.origine.1 + c.1 * k);
            if cx.is_finite() && cy.is_finite() && cx.abs() < 1e7 && cy.abs() < 1e7 {
                let (cx, cy, r) = (cx as f32, cy as f32, 6.0 * f);
                let croix = [
                    Forme::Trait { points: vec![pt(cx - r, cy), pt(cx + r, cy)], epaisseur: 1.5 * f, ferme: false },
                    Forme::Trait { points: vec![pt(cx, cy - r), pt(cx, cy + r)], epaisseur: 1.5 * f, ferme: false },
                ];
                let ombre: Vec<Forme> = croix
                    .iter()
                    .map(|t| match t {
                        Forme::Trait { points, epaisseur, ferme } => Forme::Trait { points: points.clone(), epaisseur: epaisseur + 2.0 * f, ferme: *ferme },
                        autre => autre.clone(),
                    })
                    .collect();
                toile.remplir(&ombre, CouleurA::avec_alpha(p.fond_apercu, 180));
                toile.remplir(&croix, CouleurA::opaque(p.accent));
            }
        }
        if options.bandeau {
            let titre = "Aperçu approximatif";
            let marge = dpi(12.0, f);
            let pad = dpi(8.0, f);
            let hauteur_ligne = dpi(18.0, f);
            let lignes = if legende.is_some() { 2 } else { 1 };
            let l_titre = largeur_estimee(titre, TaillePolice::Petite, f);
            let l_leg = legende.map(|t| largeur_estimee(t, TaillePolice::Petite, f)).unwrap_or(0);
            let lb = l_titre.max(l_leg) + 2 * pad;
            let hb = lignes * hauteur_ligne + pad;
            toile.remplir(
                &[Forme::RectArrondi {
                    x0: marge as f32,
                    y0: marge as f32,
                    x1: (marge + lb) as f32,
                    y1: (marge + hb) as f32,
                    rayon: 6.0 * f,
                }],
                CouleurA::avec_alpha(p.fond_barre, 225),
            );
            let x = marge + pad;
            let y = marge + pad / 2 + hauteur_ligne / 2;
            textes.push(
                CommandeTexte::new(x, y, titre, p.texte)
                    .taille(TaillePolice::Petite)
                    .gras()
                    .aligner(AlignH::Gauche, AlignV::Milieu)
                    .largeur_max(l as i32 - x),
            );
            if let Some(t) = legende {
                textes.push(
                    CommandeTexte::new(x, y + hauteur_ligne, t, p.texte_secondaire)
                        .taille(TaillePolice::Petite)
                        .aligner(AlignH::Gauche, AlignV::Milieu)
                        .largeur_max(l as i32 - x),
                );
            }
        }
        ImageRendue { toile, textes }
    }

    /// Texture de base (cache) à l'échelle `kt` (quantifiée).
    fn texture(&mut self, options: &OptionsApercu, kt: f64) -> &Texture {
        let kt_q = (kt * 256.0).round().max(1.0) as i64;
        let cle = CleTexture { theme: options.theme, accent: options.accent, kt_q, ombre: options.ombre };
        let a_refaire = self.cache.as_ref().map(|t| t.cle != cle).unwrap_or(true);
        if a_refaire {
            let kt = kt_q as f64 / 256.0;
            self.cache = Some(Texture { cle, toile: dessiner_fenetre(kt, options.ombre, couleurs_fenetre(options.theme, options.accent)), kt });
        }
        // Toujours présent après la ligne précédente.
        self.cache.get_or_insert_with(|| Texture { cle, toile: Toile::new(0, 0), kt: 1.0 })
    }
}

/// Dessine la fenêtre factice (et son ombre) à l'échelle `kt`, avec une
/// marge de [`MARGE_OMBRE`] px de fenêtre tout autour.
fn dessiner_fenetre(kt: f64, ombre: bool, c: CouleursFenetre) -> Toile {
    let m = MARGE_OMBRE;
    let lt = ((FENETRE_L + 2.0 * m) * kt).ceil().max(1.0) as u32;
    let ht = ((FENETRE_H + 2.0 * m) * kt).ceil().max(1.0) as u32;
    let mut t = Toile::new(lt, ht);
    let x = |v: f64| ((v + m) * kt) as f32;
    let y = |v: f64| ((v + m) * kt) as f32;
    let k = kt as f32;
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64, r: f64| Forme::RectArrondi { x0: x(x0), y0: y(y0), x1: x(x1), y1: y(y1), rayon: (r * kt) as f32 };
    let corps = rect(0.0, 0.0, FENETRE_L, FENETRE_H, RAYON_COINS);
    if ombre {
        let mut o = Toile::new(lt, ht);
        o.remplir(&[rect(0.0, DECALAGE_OMBRE, FENETRE_L, FENETRE_H + DECALAGE_OMBRE, RAYON_COINS)], CouleurA { r: 0, g: 0, b: 0, a: 120 });
        o.flou((SIGMA_OMBRE * kt) as f32);
        t.composer(&o, 0, 0, 1.0);
    }
    let dans_corps = |f: Forme| Forme::Intersection(Box::new(corps.clone()), Box::new(f));
    t.remplir(std::slice::from_ref(&corps), CouleurA::opaque(c.fond));
    // Barre de titre (32 px) et colonne latérale (190 px), coupées par les coins.
    t.remplir(&[dans_corps(rect(0.0, 0.0, FENETRE_L, 32.0, 0.0))], CouleurA::opaque(c.titre));
    t.remplir(&[dans_corps(rect(0.0, 33.0, 190.0, FENETRE_H, 0.0))], CouleurA::opaque(c.laterale));
    t.remplir(&[rect(0.0, 32.0, FENETRE_L, 33.0, 0.0)], CouleurA::opaque(c.bord));
    // Icône et titre.
    t.remplir(&[rect(12.0, 9.0, 26.0, 23.0, 3.0)], CouleurA::opaque(c.accent));
    t.remplir(&[rect(36.0, 13.0, 176.0, 19.0, 3.0)], CouleurA::avec_alpha(c.texte, 170));
    // Boutons : réduire, agrandir, fermer.
    let trait_ = |pts: &[(f64, f64)], e: f64| Forme::Trait { points: pts.iter().map(|(a, b)| pt(x(*a), y(*b))).collect(), epaisseur: (e * kt) as f32, ferme: false };
    t.remplir(&[trait_(&[(677.0, 16.0), (687.0, 16.0)], 1.2)], CouleurA::opaque(c.texte));
    t.remplir(&[Forme::Contour { forme: Box::new(rect(723.0, 11.0, 733.0, 21.0, 1.5)), epaisseur: 1.2 * k }], CouleurA::opaque(c.texte));
    t.remplir(&[trait_(&[(772.0, 11.0), (782.0, 21.0)], 1.2), trait_(&[(782.0, 11.0), (772.0, 21.0)], 1.2)], CouleurA::opaque(c.texte));
    // Colonne latérale : un élément choisi, cinq autres.
    t.remplir(&[rect(8.0, 44.0, 182.0, 72.0, 4.0)], CouleurA::opaque(c.survol));
    t.remplir(&[rect(8.0, 50.0, 11.0, 66.0, 1.5)], CouleurA::opaque(c.accent));
    for (i, largeur) in [96.0, 72.0, 110.0, 84.0, 64.0, 90.0].iter().enumerate() {
        let yc = 58.0 + i as f64 * 34.0;
        let couleur = if i == 0 { CouleurA::opaque(c.accent) } else { CouleurA::avec_alpha(c.texte, 150) };
        t.remplir(&[Forme::Disque { centre: pt(x(28.0), y(yc)), rayon: 6.0 * k }], couleur);
        t.remplir(&[rect(44.0, yc - 4.0, 44.0 + largeur, yc + 4.0, 4.0)], CouleurA::avec_alpha(c.texte, if i == 0 { 210 } else { 120 }));
    }
    // Contenu : titre, sous-titre, paragraphe.
    t.remplir(&[rect(218.0, 54.0, 470.0, 70.0, 5.0)], CouleurA::avec_alpha(c.texte, 220));
    t.remplir(&[rect(218.0, 82.0, 380.0, 90.0, 4.0)], CouleurA::avec_alpha(c.texte, 130));
    for (i, largeur) in [540.0, 500.0, 552.0, 470.0, 320.0].iter().enumerate() {
        let yl = 112.0 + i as f64 * 18.0;
        t.remplir(&[rect(218.0, yl, 218.0 + largeur, yl + 7.0, 3.5)], CouleurA::opaque(c.ligne));
    }
    // Carte avec image (ciel, montagnes, soleil).
    t.remplir(&[rect(218.0, 222.0, 520.0, 436.0, 8.0)], CouleurA::opaque(c.carte));
    let image = rect(230.0, 234.0, 508.0, 352.0, 5.0);
    t.remplir(std::slice::from_ref(&image), CouleurA::opaque(c.ciel));
    t.remplir(&[Forme::Disque { centre: pt(x(462.0), y(268.0)), rayon: 15.0 * k }], CouleurA::opaque(c.soleil));
    let montagnes = Forme::Polygone {
        points: [(230.0, 352.0), (300.0, 286.0), (338.0, 318.0), (392.0, 262.0), (470.0, 336.0), (508.0, 312.0), (508.0, 352.0)]
            .iter()
            .map(|(a, b)| pt(x(*a), y(*b)))
            .collect(),
    };
    t.remplir(&[Forme::Intersection(Box::new(image), Box::new(montagnes))], CouleurA::opaque(c.montagne));
    t.remplir(&[rect(230.0, 366.0, 430.0, 376.0, 5.0)], CouleurA::avec_alpha(c.texte, 200));
    t.remplir(&[rect(230.0, 388.0, 490.0, 395.0, 3.5), rect(230.0, 405.0, 440.0, 412.0, 3.5)], CouleurA::opaque(c.ligne));
    // Seconde carte : réglages (interrupteurs).
    t.remplir(&[rect(538.0, 222.0, 776.0, 436.0, 8.0)], CouleurA::opaque(c.carte));
    for i in 0..4 {
        let yc = 254.0 + i as f64 * 46.0;
        t.remplir(&[rect(554.0, yc - 4.0, 554.0 + 90.0 + (i as f64 * 17.0) % 40.0, yc + 4.0, 4.0)], CouleurA::avec_alpha(c.texte, 150));
        let actif = i % 2 == 0;
        let fond = if actif { CouleurA::opaque(c.accent) } else { CouleurA::avec_alpha(c.texte, 90) };
        t.remplir(&[rect(712.0, yc - 9.0, 752.0, yc + 9.0, 9.0)], fond);
        let px = if actif { 743.0 } else { 721.0 };
        t.remplir(&[Forme::Disque { centre: pt(x(px), y(yc)), rayon: 6.0 * k }], CouleurA::opaque(if actif { c.sur_accent } else { c.fond }));
    }
    // Boutons du bas.
    t.remplir(&[rect(218.0, 456.0, 338.0, 488.0, 5.0)], CouleurA::opaque(c.accent));
    t.remplir(&[rect(244.0, 469.0, 312.0, 475.0, 3.0)], CouleurA::opaque(c.sur_accent));
    t.remplir(&[Forme::Contour { forme: Box::new(rect(350.0, 456.0, 470.0, 488.0, 5.0)), epaisseur: 1.2 * k }], CouleurA::opaque(c.bord));
    t.remplir(&[rect(376.0, 469.0, 444.0, 475.0, 3.0)], CouleurA::avec_alpha(c.texte, 170));
    // Bord fin de la fenêtre.
    t.remplir(&[Forme::Contour { forme: Box::new(corps), epaisseur: k.max(0.75) }], CouleurA::avec_alpha(c.bord, 200));
    t
}

/// Couleur de fond de l'aperçu (pour la coque : zone hors toile).
pub fn couleur_fond(theme: Theme) -> Couleur {
    palette(theme).fond_apercu
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evaluation::Evaluateur;
    use crate::gabarits::Gabarit;

    fn etat() -> EtatTransformation {
        EtatTransformation::NEUTRE
    }

    #[test]
    fn geometrie_centree() {
        let g = geometrie(1000, 800);
        assert!((g.echelle - (500.0 / 800.0)).abs() < 1e-12);
        assert!((g.origine.0 - 250.0).abs() < 1e-9);
        assert!((g.origine.1 - (800.0 - 520.0 * g.echelle) / 2.0).abs() < 1e-9);
        assert_eq!(geometrie(0, 0).echelle, 0.0);
    }

    #[test]
    fn transformation_conforme_a_lire_transforme() {
        let geo = GeometrieApercu { echelle: 1.0, origine: (0.0, 0.0) };
        let e = EtatTransformation { decalage_x: 0.1, decalage_y: -0.2, echelle_x: 0.5, echelle_y: 2.0, rotation_deg: 30.0, ..etat() };
        let centre = (0.25, 0.75);
        let m = transformation(&geo, &e, centre);
        // Inverse écrite comme lire_transforme (HLSL du prélude).
        let (cx, cy) = (centre.0 * FENETRE_L, centre.1 * FENETRE_H);
        let (dx, dy) = (0.1 * FENETRE_L, -0.2 * FENETRE_H);
        for (px, py) in [(0.0, 0.0), (800.0, 520.0), (123.0, 456.0)] {
            let (qx, qy) = m.appliquer(px, py);
            let (mut ux, mut uy) = (qx - dx - cx, qy - dy - cy);
            let a = -(30.0f64.to_radians());
            let (s, c) = (a.sin(), a.cos());
            (ux, uy) = (c * ux - s * uy, s * ux + c * uy);
            ux /= 0.5;
            uy /= 2.0;
            assert!((ux + cx - px).abs() < 1e-9 && (uy + cy - py).abs() < 1e-9);
        }
        // Le centre (sans décalage) est fixe ; rotation positive = horaire.
        let r = transformation(&geo, &EtatTransformation { rotation_deg: 90.0, ..etat() }, (0.5, 0.5));
        let (x, y) = r.appliquer(400.0, 260.0);
        assert!((x - 400.0).abs() < 1e-9 && (y - 260.0).abs() < 1e-9);
        // Le point à droite du centre descend (sens horaire, y vers le bas).
        let (x, y) = r.appliquer(500.0, 260.0);
        assert!((x - 400.0).abs() < 1e-9 && (y - 360.0).abs() < 1e-9);
        // Décalage en fractions de la taille, mis à l'échelle de l'aperçu.
        let geo2 = GeometrieApercu { echelle: 0.5, origine: (10.0, 20.0) };
        let d = transformation(&geo2, &EtatTransformation { decalage_x: 1.0, ..etat() }, (0.5, 0.5));
        assert_eq!(d.appliquer(0.0, 0.0), (10.0 + 400.0, 20.0));
    }

    #[test]
    fn rendu_sans_panique_a_toutes_les_tailles() {
        let mut a = Apercu::new();
        let mut o = OptionsApercu::new(Theme::Sombre);
        let etats = [
            etat(),
            EtatTransformation { echelle_x: 0.0, echelle_y: 0.0, ..etat() },
            EtatTransformation { echelle_x: 4.0, echelle_y: 4.0, rotation_deg: 720.0, flou_px: 50.0, ..etat() },
            EtatTransformation { decalage_x: f64::NAN, echelle_x: f64::INFINITY, opacite: f64::NAN, flou_px: f64::INFINITY, ..etat() },
            EtatTransformation { opacite: 0.0, ..etat() },
        ];
        for (l, h) in [(0, 0), (1, 1), (0, 50), (50, 0), (3, 2000), (2000, 3), (64, 40)] {
            for e in &etats {
                for fond in [Fond::Uni, Fond::Damier] {
                    o.fond = fond;
                    let r = a.rendre(l, h, e, (0.5, 0.5), &o, Some("Fermeture · 0 / 300 ms"));
                    assert_eq!(r.toile.largeur(), l);
                    assert_eq!(r.toile.hauteur(), h);
                }
            }
        }
        o.facteur_dpi = f32::NAN;
        let _ = a.rendre(20, 20, &etat(), (f64::NAN, 2.0), &o, None);
    }

    #[test]
    fn rendu_8k() {
        // Écran 8K : texture bornée, composition sur toute la zone utile.
        let mut a = Apercu::new();
        let o = OptionsApercu { fond: Fond::Uni, ..OptionsApercu::new(Theme::Clair) };
        let r = a.rendre(7680, 4320, &etat(), (0.5, 0.5), &o, None);
        assert_eq!((r.toile.largeur(), r.toile.hauteur()), (7680, 4320));
        let g = geometrie(7680, 4320);
        // Le centre de la fenêtre est opaque (fenêtre factice blanche/claire).
        let (cx, cy) = ((g.origine.0 + 300.0 * g.echelle) as u32, (g.origine.1 + 140.0 * g.echelle) as u32);
        assert_eq!(r.toile.pixel(cx, cy).expect("p")[3], 255);
        let tex = a.cache.as_ref().expect("cache");
        assert!(tex.toile.largeur() as f64 <= TEXTURE_MAX + 1.0);
    }

    /// Nombre de pixels qui diffèrent du fond uni.
    fn pixels_de_fenetre(r: &ImageRendue, theme: Theme) -> usize {
        let f = palette(theme).fond_apercu;
        r.toile.octets().chunks(4).filter(|p| (p[0], p[1], p[2]) != (f.b, f.g, f.r)).count()
    }

    #[test]
    fn opacite_echelle_et_flou_visibles() {
        let theme = Theme::Sombre;
        let o = OptionsApercu { fond: Fond::Uni, reperes: false, bandeau: false, ombre: false, ..OptionsApercu::new(theme) };
        let mut a = Apercu::new();
        let plein = a.rendre(400, 300, &etat(), (0.5, 0.5), &o, None);
        let n_plein = pixels_de_fenetre(&plein, theme);
        // Fenêtre au repos : environ la moitié de la zone dans chaque dimension.
        let attendu = (400.0 * 0.5) * (520.0 * 200.0 / 800.0);
        assert!((n_plein as f64 - attendu).abs() < attendu * 0.08, "{n_plein} ~ {attendu}");
        // Échelle 0,5 : surface /4.
        let demi = a.rendre(400, 300, &EtatTransformation { echelle_x: 0.5, echelle_y: 0.5, ..etat() }, (0.5, 0.5), &o, None);
        let n = pixels_de_fenetre(&demi, theme);
        assert!((n as f64 - n_plein as f64 / 4.0).abs() < n_plein as f64 * 0.04, "{n}");
        // Opacité 0 : rien ; échelle nulle : rien.
        let rien = a.rendre(400, 300, &EtatTransformation { opacite: 0.0, ..etat() }, (0.5, 0.5), &o, None);
        assert_eq!(pixels_de_fenetre(&rien, theme), 0);
        let rien = a.rendre(400, 300, &EtatTransformation { echelle_x: 0.0, ..etat() }, (0.5, 0.5), &o, None);
        assert_eq!(pixels_de_fenetre(&rien, theme), 0);
        // Flou : la fenêtre déborde de son rectangle.
        let floue = a.rendre(400, 300, &EtatTransformation { flou_px: 30.0, ..etat() }, (0.5, 0.5), &o, None);
        assert!(pixels_de_fenetre(&floue, theme) > n_plein);
        // Décalage d'une largeur : la fenêtre sort à droite (centre vide).
        let decale = a.rendre(400, 300, &EtatTransformation { decalage_x: 1.0, ..etat() }, (0.5, 0.5), &o, None);
        let f = palette(theme).fond_apercu;
        assert_eq!(decale.toile.pixel(200, 150).map(|p| (p[0], p[1], p[2])), Some((f.b, f.g, f.r)));
        assert!(pixels_de_fenetre(&decale, theme) < n_plein);
    }

    #[test]
    fn bandeau_et_legende() {
        let mut a = Apercu::new();
        let o = OptionsApercu::new(Theme::Clair);
        let r = a.rendre(600, 400, &etat(), (0.5, 0.5), &o, Some(&legende(Sens::Ouverture, 120.4, 420.0)));
        assert_eq!(r.textes.len(), 2);
        assert_eq!(r.textes[0].texte, "Aperçu approximatif");
        assert_eq!(r.textes[1].texte, "Ouverture · 120 / 420 ms");
        let o2 = OptionsApercu { bandeau: false, ..o };
        assert!(a.rendre(600, 400, &etat(), (0.5, 0.5), &o2, Some("x")).textes.is_empty());
    }

    #[test]
    fn rendu_d_un_effet_le_long_de_la_chronologie() {
        let doc = Gabarit::Rebond.document();
        let e = Evaluateur::new(doc.modele());
        let mut a = Apercu::new();
        let o = OptionsApercu { fond: Fond::Uni, reperes: false, bandeau: false, ombre: false, ..OptionsApercu::new(Theme::Sombre) };
        let n0 = pixels_de_fenetre(&a.rendre(320, 240, &e.etat(0.0), centre_du_modele(doc.modele()), &o, None), Theme::Sombre);
        let n1 = pixels_de_fenetre(&a.rendre(320, 240, &e.etat(105.0), (0.5, 0.5), &o, None), Theme::Sombre);
        let nfin = pixels_de_fenetre(&a.rendre(320, 240, &e.etat(420.0), (0.5, 0.5), &o, None), Theme::Sombre);
        assert!(n1 > n0, "gonfle : {n1} > {n0}");
        assert_eq!(nfin, 0, "invisible à la fin");
        assert_eq!(centre_du_modele(doc.modele()), (0.5, 0.5));
        let mut m = doc.modele().clone();
        m.centre = Some([2.0, 0.0]);
        assert_eq!(centre_du_modele(&m), (0.5, 0.5));
        m.centre = Some([0.0, 1.0]);
        assert_eq!(centre_du_modele(&m), (0.0, 1.0));
        assert_eq!(couleur_fond(Theme::Sombre), palette(Theme::Sombre).fond_apercu);
    }
}
