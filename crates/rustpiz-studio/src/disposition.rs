//! Mise en page de la fenêtre principale (logique pure).
//!
//! ```text
//! +---------------------------+------------------------------------------+
//! | [Métadonnées] [Shader]    | Aperçu (dessiné)                         |
//! +---------------------------+                                          |
//! | Panneau (contrôles natifs,|                                          |
//! | défilement vertical)      +------------------------------------------+
//! |                           | Transport : Lecture, Boucle, Sens,       |
//! |                           | Vitesse | Temps (ms) [  ] Valeur [  ] OK |
//! |                           +------------------------------------------+
//! |                           | Timeline (dessinée)                      |
//! +---------------------------+------------------------------------------+
//! | Barre d'état                                                         |
//! +----------------------------------------------------------------------+
//! ```
//!
//! Toutes les positions sont en pixels PHYSIQUES de la zone cliente ; les
//! dimensions logiques (96 DPI) sont mises à l'échelle par le facteur DPI du
//! moniteur de la fenêtre (Studio suit le DPI par moniteur). Aucune taille,
//! même nulle ou minuscule, ne provoque de panique ni de rectangle négatif ;
//! les zones ne se chevauchent jamais. Un élément de la barre de transport
//! qui ne tient pas entièrement est rendu VIDE (la coque le masque).

use crate::geometrie::{dpi, Rect};

/// Largeur du panneau des métadonnées (px logiques).
pub const LARGEUR_PANNEAU: f32 = 340.0;
/// Part maximale de la largeur cliente occupée par le panneau.
pub const PART_PANNEAU_MAX: f32 = 0.45;
/// Largeur du panneau quand l'onglet « Shader » est affiché (px logiques) :
/// l'éditeur du code a besoin de place.
pub const LARGEUR_PANNEAU_SHADER: f32 = 560.0;
/// Part maximale de la largeur cliente du panneau, onglet « Shader ».
pub const PART_PANNEAU_SHADER_MAX: f32 = 0.55;
/// Hauteur de la rangée des onglets (px logiques).
pub const HAUTEUR_ONGLETS: f32 = 38.0;
/// Hauteur de la barre de transport (px logiques).
pub const HAUTEUR_TRANSPORT: f32 = 44.0;
/// Hauteur des contrôles de la barre de transport (px logiques).
pub const HAUTEUR_CONTROLE: f32 = 28.0;
/// Hauteur de la barre d'état (px logiques).
pub const HAUTEUR_ETAT: f32 = 26.0;
/// Part de la colonne de droite (hors transport) occupée par la timeline.
pub const PART_CHRONO: f32 = 0.42;
/// Hauteur minimale souhaitée de la timeline et de l'aperçu (px logiques).
pub const HAUTEUR_CHRONO_MIN: f32 = 150.0;
pub const HAUTEUR_APERCU_MIN: f32 = 120.0;
/// Taille minimale de la zone cliente (px logiques) : `WM_GETMINMAXINFO`.
pub const TAILLE_MIN: (f32, f32) = (760.0, 520.0);
/// Taille de départ de la zone cliente (px logiques), réduite à la zone de
/// travail du moniteur.
pub const TAILLE_DEFAUT: (f32, f32) = (1280.0, 820.0);
/// Écart entre deux éléments de la barre de transport (px logiques).
pub const ECART: f32 = 8.0;

/// Largeurs logiques des éléments de la barre de transport, dans l'ordre :
/// Lecture, Boucle, Sens, Vitesse, « Temps (ms) », champ, « Valeur »,
/// champ, Appliquer. Prévues pour les libellés les plus longs (« Sens :
/// Ouverture », « Vitesse : 0,25× ») à la police de l'interface.
pub const LARGEURS_TRANSPORT: [f32; 9] = [92.0, 104.0, 136.0, 112.0, 74.0, 84.0, 50.0, 92.0, 92.0];

/// Éléments de la barre de transport (rectangle vide : masqué).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ElementsTransport {
    pub lecture: Rect,
    pub boucle: Rect,
    pub sens: Rect,
    pub vitesse: Rect,
    pub lib_temps: Rect,
    pub champ_temps: Rect,
    pub lib_valeur: Rect,
    pub champ_valeur: Rect,
    pub appliquer: Rect,
}

impl ElementsTransport {
    /// Tous les éléments, dans l'ordre de [`LARGEURS_TRANSPORT`].
    pub fn tous(&self) -> [Rect; 9] {
        [
            self.lecture,
            self.boucle,
            self.sens,
            self.vitesse,
            self.lib_temps,
            self.champ_temps,
            self.lib_valeur,
            self.champ_valeur,
            self.appliquer,
        ]
    }
}

/// Zones de la fenêtre principale.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Disposition {
    pub client: Rect,
    pub facteur: f32,
    pub onglet_meta: Rect,
    pub onglet_shader: Rect,
    /// Rangée des onglets (fond peint par la fenêtre principale).
    pub onglets: Rect,
    /// Conteneur du panneau (fenêtre enfant défilante).
    pub panneau: Rect,
    /// Filet vertical entre le panneau et la colonne de droite.
    pub separateur: Rect,
    pub apercu: Rect,
    pub transport: Rect,
    pub elements: ElementsTransport,
    pub chrono: Rect,
    pub etat: Rect,
}

fn facteur_sain(f: f32) -> f32 {
    if f.is_finite() && f > 0.0 {
        f.clamp(0.5, 8.0)
    } else {
        1.0
    }
}

/// Place les éléments de la barre de transport de gauche à droite ; un
/// élément qui ne tient pas, et tous les suivants, sont vides.
fn disposer_transport(barre: Rect, f: f32) -> ElementsTransport {
    let h = dpi(HAUTEUR_CONTROLE, f).min(barre.hauteur());
    let haut = barre.haut + (barre.hauteur() - h) / 2;
    let ecart = dpi(ECART, f);
    let mut x = barre.gauche + ecart;
    let mut r = [Rect::default(); 9];
    let mut plein = false;
    for (k, l) in LARGEURS_TRANSPORT.iter().enumerate() {
        // Écart plus large avant le groupe « Temps / Valeur ».
        if k == 4 {
            x += ecart * 2;
        }
        let l = dpi(*l, f);
        if plein || h <= 0 || x + l > barre.droite - ecart {
            plein = true;
            r[k] = Rect::new(barre.gauche, haut, barre.gauche, haut);
            continue;
        }
        r[k] = Rect::new(x, haut, x + l, haut + h);
        x += l + ecart;
    }
    // Un champ sans son libellé (ou l'inverse) n'a pas de sens : le groupe
    // « Temps / Valeur / Appliquer » est entier ou absent.
    if r[4..9].iter().any(Rect::est_vide) {
        for e in r[4..9].iter_mut() {
            *e = Rect::new(barre.gauche, haut, barre.gauche, haut);
        }
    }
    ElementsTransport {
        lecture: r[0],
        boucle: r[1],
        sens: r[2],
        vitesse: r[3],
        lib_temps: r[4],
        champ_temps: r[5],
        lib_valeur: r[6],
        champ_valeur: r[7],
        appliquer: r[8],
    }
}

/// Disposition pour une zone cliente `largeur x hauteur` (px physiques) et
/// un facteur DPI (1 = 96 DPI), onglet « Métadonnées ».
pub fn disposer(largeur: i32, hauteur: i32, facteur: f32) -> Disposition {
    disposer_onglet(largeur, hauteur, facteur, false)
}

/// Disposition selon l'onglet affiché (`shader` : panneau élargi).
pub fn disposer_onglet(largeur: i32, hauteur: i32, facteur: f32, shader: bool) -> Disposition {
    let f = facteur_sain(facteur);
    let (l, h) = (largeur.max(0), hauteur.max(0));
    let client = Rect::new(0, 0, l, h);
    let etat_h = dpi(HAUTEUR_ETAT, f).min(h);
    let etat = Rect::new(0, h - etat_h, l, h);
    let corps_h = h - etat_h;

    let (lp, part) = if shader { (LARGEUR_PANNEAU_SHADER, PART_PANNEAU_SHADER_MAX) } else { (LARGEUR_PANNEAU, PART_PANNEAU_MAX) };
    let panneau_l = dpi(lp, f).min((l as f32 * part) as i32).max(0);
    let onglets_h = dpi(HAUTEUR_ONGLETS, f).min(corps_h);
    let onglets = Rect::new(0, 0, panneau_l, onglets_h);
    let moitie = panneau_l / 2;
    let onglet_meta = Rect::new(0, 0, moitie, onglets_h);
    let onglet_shader = Rect::new(moitie, 0, panneau_l, onglets_h);
    let panneau = Rect::new(0, onglets_h, panneau_l, corps_h);

    let sep_l = dpi(1.0, f).min(l - panneau_l).max(0);
    let separateur = Rect::new(panneau_l, 0, panneau_l + sep_l, corps_h);
    let x0 = panneau_l + sep_l;

    let transport_h = dpi(HAUTEUR_TRANSPORT, f).min(corps_h);
    let reste = corps_h - transport_h;
    let chrono_min = dpi(HAUTEUR_CHRONO_MIN, f).min(reste);
    let mut chrono_h = ((reste as f32 * PART_CHRONO) as i32).max(chrono_min).min(reste);
    let apercu_min = dpi(HAUTEUR_APERCU_MIN, f).min(reste / 2);
    if reste - chrono_h < apercu_min {
        chrono_h = reste - apercu_min;
    }
    let apercu_h = reste - chrono_h;
    let apercu = Rect::new(x0, 0, l, apercu_h);
    let transport = Rect::new(x0, apercu_h, l, apercu_h + transport_h);
    let chrono = Rect::new(x0, transport.bas, l, corps_h);
    Disposition {
        client,
        facteur: f,
        onglet_meta,
        onglet_shader,
        onglets,
        panneau,
        separateur,
        apercu,
        elements: disposer_transport(transport, f),
        transport,
        chrono,
        etat,
    }
}

/// Taille minimale de la zone cliente (px physiques).
pub fn taille_min(facteur: f32) -> (i32, i32) {
    let f = facteur_sain(facteur);
    (dpi(TAILLE_MIN.0, f), dpi(TAILLE_MIN.1, f))
}

/// Taille de départ de la zone cliente : [`TAILLE_DEFAUT`] au DPI, réduite
/// à 90 % de la zone de travail (`travail` : largeur, hauteur en px
/// physiques ; cadre de fenêtre non compris), jamais sous la taille
/// minimale si la zone de travail la permet.
pub fn taille_initiale(facteur: f32, travail: (i32, i32)) -> (i32, i32) {
    let f = facteur_sain(facteur);
    let (lmin, hmin) = taille_min(f);
    let (lt, ht) = ((travail.0.max(0) as f32 * 0.9) as i32, (travail.1.max(0) as f32 * 0.9) as i32);
    let l = dpi(TAILLE_DEFAUT.0, f).min(lt).max(lmin.min(travail.0.max(0)));
    let h = dpi(TAILLE_DEFAUT.1, f).min(ht).max(hmin.min(travail.1.max(0)));
    (l, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zones(d: &Disposition) -> Vec<Rect> {
        let mut v = vec![d.onglets, d.panneau, d.separateur, d.apercu, d.transport, d.chrono, d.etat];
        v.retain(|r| !r.est_vide());
        v
    }

    fn se_chevauchent(a: &Rect, b: &Rect) -> bool {
        !a.intersection(b).est_vide()
    }

    #[test]
    fn toutes_tailles_et_dpi_sans_chevauchement() {
        let tailles = [0, 1, 2, 7, 30, 100, 333, 760, 1024, 1280, 1920, 3840, 9000];
        for f in [0.5f32, 1.0, 1.25, 1.5, 1.75, 2.0, 3.0, 8.0, 0.0, -1.0, f32::NAN, f32::INFINITY] {
            for &l in &tailles {
                for &h in &tailles {
                    for shader in [false, true] {
                    let d = disposer_onglet(l, h, f, shader);
                    let z = zones(&d);
                    for r in &z {
                        assert!(d.client.englobe(r), "{l}x{h} f={f} : {r:?} hors de {:?}", d.client);
                        assert!(r.largeur() >= 0 && r.hauteur() >= 0);
                    }
                    for (i, a) in z.iter().enumerate() {
                        for b in &z[i + 1..] {
                            assert!(!se_chevauchent(a, b), "{l}x{h} f={f} : {a:?} et {b:?}");
                        }
                    }
                    // Onglets dans la rangée, éléments dans la barre de transport.
                    assert!(d.onglets.englobe(&d.onglet_meta) || d.onglet_meta.est_vide());
                    assert!(d.onglets.englobe(&d.onglet_shader) || d.onglet_shader.est_vide());
                    let e = d.elements.tous();
                    for (i, a) in e.iter().enumerate() {
                        if a.est_vide() {
                            continue;
                        }
                        assert!(d.transport.englobe(a), "{l}x{h} f={f} : {a:?}");
                        for b in &e[i + 1..] {
                            assert!(b.est_vide() || !se_chevauchent(a, b));
                        }
                    }
                    // Surface couverte : tout le client (aux arrondis près, aucune perte).
                    let aire: i64 = z.iter().map(|r| r.largeur() as i64 * r.hauteur() as i64).sum();
                    assert_eq!(aire, l.max(0) as i64 * h.max(0) as i64, "{l}x{h} f={f}");
                    }
                }
            }
        }
    }

    #[test]
    fn taille_normale_a_100_et_200_pour_cent() {
        for f in [1.0f32, 2.0] {
            let (l, h) = (dpi(1280.0, f), dpi(820.0, f));
            let d = disposer(l, h, f);
            assert_eq!(d.panneau.largeur(), dpi(340.0, f));
            assert_eq!(d.etat.hauteur(), dpi(26.0, f));
            assert_eq!(d.transport.hauteur(), dpi(44.0, f));
            assert!(d.chrono.hauteur() >= dpi(150.0, f));
            assert!(d.apercu.hauteur() >= dpi(120.0, f));
            // Toute la barre de transport est visible.
            assert!(d.elements.tous().iter().all(|r| !r.est_vide()), "{:?}", d.elements);
            assert_eq!(d.elements.lecture.hauteur(), dpi(28.0, f));
        }
    }

    #[test]
    fn onglet_shader_elargit_le_panneau() {
        let m = disposer_onglet(1600, 900, 1.0, false);
        let s = disposer_onglet(1600, 900, 1.0, true);
        assert_eq!(m.panneau.largeur(), 340);
        assert_eq!(s.panneau.largeur(), 560);
        assert!(s.apercu.largeur() < m.apercu.largeur());
        // Fenêtre étroite : 55 % au plus.
        assert_eq!(disposer_onglet(800, 600, 1.0, true).panneau.largeur(), 440);
    }

    #[test]
    fn transport_etroit_masque_le_groupe_entier() {
        // Juste assez pour les quatre boutons.
        let d = disposer(dpi(340.0, 1.0) * 2 + 520, 600, 1.0);
        let e = d.elements;
        assert!(!e.lecture.est_vide() && !e.vitesse.est_vide());
        let groupe = [e.lib_temps, e.champ_temps, e.lib_valeur, e.champ_valeur, e.appliquer];
        assert!(groupe.iter().all(Rect::est_vide) || groupe.iter().all(|r| !r.est_vide()));
    }

    #[test]
    fn taille_initiale_bornee() {
        assert_eq!(taille_initiale(1.0, (3840, 2160)), (1280, 820));
        assert_eq!(taille_initiale(2.0, (3840, 2100)), (2560, 1640));
        // Petit écran : 90 % de la zone de travail mais au moins le minimum.
        let (l, h) = taille_initiale(1.0, (1000, 700));
        assert_eq!((l, h), (900, 630));
        let (l, h) = taille_initiale(1.0, (800, 540));
        assert_eq!((l, h), (760, 520));
        // Écran plus petit que le minimum : la zone de travail.
        assert_eq!(taille_initiale(1.0, (640, 480)), (640, 480));
        assert_eq!(taille_initiale(1.0, (0, -5)), (0, 0));
        assert_eq!(taille_min(1.5), (1140, 780));
    }
}
