//! Disposition de la fenêtre de paramètres (v0.7.0, logique pure).
//!
//! Toutes les valeurs sont en PIXELS PHYSIQUES (DPI système). Les
//! dimensions logiques (96 DPI) sont mises à l'échelle par [`echelle`] ; les
//! mesures de texte (police réelle) sont fournies par l'appelant
//! ([`Mesures`]).
//!
//! ```text
//! +-----------+--------------------------------------------+
//! | logo  Nom |  Titre de la section                       |
//! |           |  ----------------------------------------  |
//! | [i] Entr. |  page (contrôles de la section)            |
//! | [i] Entr. |                                            |
//! |   ...     |                                            |
//! |           |  message (erreurs)                         |
//! |           +--------------------------------------------+ filet du pied
//! | [i] Opt.  |              [Tester] [Valider] [Fermer]   | pied fixe
//! | [i] À pr. |                                            |
//! +-----------+--------------------------------------------+
//! ```
//!
//! La colonne de gauche (`barre`) ne contient que le logo, le nom et le
//! menu (« Options » et « À propos » collés en bas). Les trois boutons sont
//! dans le PIED FIXE du panneau de DROITE, sous un filet de 1 px : ils ne
//! bougent pas d'une section à l'autre et la page ne les recouvre jamais.
//!
//! Petits écrans : la fenêtre (cadre et barre de titre compris) doit tenir
//! dans la zone de travail du moniteur (`Mesures::hauteur_client_max`). La
//! disposition « normale » est essayée d'abord ; sinon une disposition
//! [`Densite::Compacte`] (espacements resserrés, mêmes contrôles, mêmes
//! hauteurs de rangée) ; si elle ne tient toujours pas, la PAGE seule devient
//! défilante (`Disposition::defilement`) : titre, message et pied restent
//! fixes et toujours visibles, la colonne de gauche garde sa hauteur
//! naturelle (elle est plus basse que le reste). L'enchaînement des essais
//! est fait par `mise_en_page::disposer`, qui connaît la hauteur des pages.

use super::sections::{Groupe, Section};

/// Rectangle `[gauche, droite) x [haut, bas)` en pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub gauche: i32,
    pub haut: i32,
    pub droite: i32,
    pub bas: i32,
}

impl Rect {
    pub const fn new(gauche: i32, haut: i32, droite: i32, bas: i32) -> Self {
        Rect { gauche, haut, droite, bas }
    }

    pub fn largeur(&self) -> i32 {
        self.droite - self.gauche
    }

    pub fn hauteur(&self) -> i32 {
        self.bas - self.haut
    }

    /// Vrai si le point `(x, y)` est dans le rectangle.
    pub fn contient(&self, x: i32, y: i32) -> bool {
        x >= self.gauche && x < self.droite && y >= self.haut && y < self.bas
    }

    /// Vrai si `autre` est entièrement dans ce rectangle (tests).
    #[cfg(test)]
    pub fn englobe(&self, autre: &Rect) -> bool {
        autre.gauche >= self.gauche
            && autre.droite <= self.droite
            && autre.haut >= self.haut
            && autre.bas <= self.bas
    }

    /// Vrai si les deux rectangles ont une partie commune non vide (tests).
    #[cfg(test)]
    pub fn intersecte(&self, autre: &Rect) -> bool {
        self.gauche < autre.droite
            && autre.gauche < self.droite
            && self.haut < autre.bas
            && autre.haut < self.bas
    }

    /// Rectangle agrandi de `dx` / `dy` de chaque côté (rétréci si négatif).
    pub fn gonfle(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.gauche - dx, self.haut - dy, self.droite + dx, self.bas + dy)
    }

    /// Rectangle décalé de `(dx, dy)`.
    pub fn decale(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.gauche + dx, self.haut + dy, self.droite + dx, self.bas + dy)
    }
}

/// Met une dimension logique (96 DPI) à l'échelle de `dpi` (arrondi).
pub fn echelle(valeur: i32, dpi: u32) -> i32 {
    let dpi = dpi.max(96) as i32;
    (valeur * dpi + 48) / 96
}

/// Mesures de texte fournies par l'appelant (pixels physiques).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mesures {
    /// DPI système.
    pub dpi: u32,
    /// Largeur du plus long libellé du menu (police normale).
    pub largeur_max_libelle: i32,
    /// Hauteur d'une ligne de texte (police normale).
    pub hauteur_texte: i32,
    /// Hauteur d'une ligne du titre de section (grande police).
    pub hauteur_titre: i32,
    /// Hauteur minimale de la page exigée par son contenu (section la plus
    /// haute, calculée par `mise_en_page` ; 0 = minimum logique seul) : la
    /// fenêtre grandit au lieu de laisser une page déborder sur le message
    /// ou le pied.
    pub hauteur_page_min: i32,
    /// Densité des espacements.
    pub densite: Densite,
    /// Hauteur cliente maximale (zone de travail du moniteur moins le cadre
    /// et la barre de titre ; 0 = illimitée). Dépassée en densité compacte :
    /// la page devient défilante.
    pub hauteur_client_max: i32,
}

/// Densité des espacements de la fenêtre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Densite {
    /// Espacements d'origine (taille de base 800 x 580 logiques).
    #[default]
    Normale,
    /// Espacements resserrés (écran bas) : marges du titre, message, pied et
    /// écarts entre rangées réduits ; contrôles et rangées inchangés.
    Compacte,
}

// Dimensions logiques (96 DPI).
/// Zone cliente minimale.
pub const LARGEUR_CLIENT: i32 = 800;
pub const HAUTEUR_CLIENT: i32 = 580;
/// Colonne de gauche : largeur minimale.
pub const LARGEUR_BARRE_MIN: i32 = 220;
/// En-tête de la colonne (logo + nom).
pub const HAUTEUR_ENTETE: i32 = 64;
/// Entrée du menu.
pub const HAUTEUR_ENTREE: i32 = 36;
/// Marge autour des entrées (horizontale et en haut/bas des groupes).
pub const MARGE_ENTREE: i32 = 8;
/// Écart vertical entre deux entrées.
pub const ECART_ENTREES: i32 = 2;
/// Intérieur d'une entrée : marge gauche, icône, écart icône/libellé, marge droite.
pub const RETRAIT_ICONE: i32 = 12;
pub const TAILLE_ICONE: i32 = 20;
pub const ECART_ICONE: i32 = 12;
pub const MARGE_DROITE_LIBELLE: i32 = 8;
/// Zone de contenu : marges latérales, position du titre.
pub const MARGE_CONTENU: i32 = 28;
pub const HAUT_TITRE: i32 = 20;
/// Écart titre -> filet, filet -> page.
pub const ECART_FILET_TITRE: i32 = 12;
pub const ECART_PAGE: i32 = 16;
/// Message (erreurs) au-dessus du filet du pied.
pub const HAUTEUR_MESSAGE: i32 = 48;
/// Écart entre la page et le message.
pub const ECART_MESSAGE: i32 = 8;
/// Pied fixe du panneau de droite.
pub const HAUTEUR_PIED: i32 = 64;
pub const LARGEUR_BOUTON: i32 = 100;
pub const HAUTEUR_BOUTON: i32 = 32;
pub const ECART_BOUTONS: i32 = 8;
/// Largeur et hauteur minimales de la page (contrôles de la section la plus
/// chargée : « Transparence »).
pub const LARGEUR_PAGE_MIN: i32 = 500;
pub const HAUTEUR_PAGE_MIN: i32 = 372;
// Densité compacte (mêmes rôles que ci-dessus).
pub const HAUT_TITRE_COMPACT: i32 = 12;
pub const ECART_FILET_TITRE_COMPACT: i32 = 8;
pub const ECART_PAGE_COMPACT: i32 = 10;
/// Message sur deux lignes au moins.
pub const HAUTEUR_MESSAGE_COMPACT: i32 = 36;
pub const ECART_MESSAGE_COMPACT: i32 = 4;
pub const HAUTEUR_PIED_COMPACT: i32 = 52;
/// Page défilante : hauteur minimale de la vue, barre de défilement (dans
/// la marge droite du panneau, à `ECART_DEFILEMENT` de la page).
pub const HAUTEUR_VUE_MIN: i32 = 96;
pub const LARGEUR_DEFILEMENT: i32 = 14;
pub const ECART_DEFILEMENT: i32 = 7;

/// Rang des boutons dans [`Disposition::boutons`] (ordre de gauche à droite
/// et de tabulation).
pub const BOUTON_TESTER: usize = 0;
pub const BOUTON_VALIDER: usize = 1;
pub const BOUTON_FERMER: usize = 2;

/// Disposition complète (pixels physiques, coordonnées clientes de la
/// fenêtre, sauf `entrees` : relatives au contrôle `menu`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Disposition {
    /// Zone cliente (origine 0, 0).
    pub client: Rect,
    /// Colonne de gauche (fond « barre »).
    pub barre: Rect,
    /// En-tête de la colonne : logo + « RustPiz ».
    pub entete: Rect,
    /// Contrôle du menu latéral (toute la colonne, en-tête compris : il
    /// peint aussi le logo et le nom).
    pub menu: Rect,
    /// Entrées du menu, dans l'ordre de [`Section::TOUTES`], RELATIVES au
    /// contrôle `menu`.
    pub entrees: [Rect; 7],
    /// Panneau de droite (fond « contenu »), pied compris.
    pub contenu: Rect,
    /// Titre de la section.
    pub titre: Rect,
    /// Filet sous le titre.
    pub filet_titre: Rect,
    /// Zone des contrôles de la section.
    pub page: Rect,
    /// Message d'erreur / d'information.
    pub message: Rect,
    /// Filet de 1 px au-dessus du pied.
    pub filet_pied: Rect,
    /// Pied fixe du panneau de droite.
    pub pied: Rect,
    /// Boutons Tester, Valider, Fermer (de gauche à droite).
    pub boutons: [Rect; 3],
    /// DPI de calcul.
    pub dpi: u32,
    /// Densité retenue.
    pub densite: Densite,
    /// Page défilante : rectangle de la barre de défilement (dans la marge
    /// droite du panneau, à côté de `page`) ; `None` = page fixe. `page` est
    /// alors la VUE (partie visible) et le contenu, plus haut, est disposé à
    /// partir de `page.haut` sur [`Disposition::hauteur_virtuelle`].
    pub defilement: Option<Rect>,
    /// Hauteur du contenu de la section la plus haute, depuis `page.haut`
    /// (= `page.hauteur()` si la page ne défile pas).
    pub hauteur_virtuelle: i32,
}

impl Disposition {
    /// Calcule la disposition pour les mesures données.
    pub fn calculer(m: &Mesures) -> Disposition {
        let e = |v: i32| echelle(v, m.dpi);
        let un = e(1).max(1);
        let libelle = m.largeur_max_libelle.max(0);
        let texte = m.hauteur_texte.max(0);
        let titre_h = m.hauteur_titre.max(texte).max(e(20));

        // Colonne : libellé le plus long entier (somme des parties
        // arrondies, comme dans `zone_libelle`).
        let interieur = e(RETRAIT_ICONE) + e(TAILLE_ICONE) + e(ECART_ICONE) + e(MARGE_DROITE_LIBELLE);
        let barre_l = e(LARGEUR_BARRE_MIN).max(2 * e(MARGE_ENTREE) + interieur + libelle);
        let entree_h = e(HAUTEUR_ENTREE).max(texte + e(12)).max(e(TAILLE_ICONE) + e(8));
        let bouton_h = e(HAUTEUR_BOUTON).max(texte + e(12));
        let compacte = m.densite == Densite::Compacte;
        // Espacements selon la densité.
        let (haut_titre, ecart_filet, ecart_page, ecart_message) = if compacte {
            (e(HAUT_TITRE_COMPACT), e(ECART_FILET_TITRE_COMPACT), e(ECART_PAGE_COMPACT), e(ECART_MESSAGE_COMPACT))
        } else {
            (e(HAUT_TITRE), e(ECART_FILET_TITRE), e(ECART_PAGE), e(ECART_MESSAGE))
        };
        let (message_h, pied_h, page_min, client_min) = if compacte {
            (
                e(HAUTEUR_MESSAGE_COMPACT).max(2 * texte + e(4)),
                e(HAUTEUR_PIED_COMPACT).max(bouton_h + e(16)),
                0,
                0,
            )
        } else {
            (
                e(HAUTEUR_MESSAGE),
                e(HAUTEUR_PIED).max(bouton_h + e(24)),
                e(HAUTEUR_PAGE_MIN),
                e(HAUTEUR_CLIENT),
            )
        };

        // Contenu : marges, titre, page, message, pied.
        let marge = e(MARGE_CONTENU);
        let page_haut = haut_titre + titre_h + ecart_filet + un + ecart_page;
        let contenu_page = page_min.max(m.hauteur_page_min);
        let sous_page = ecart_message + message_h + un + pied_h;
        let hauteur_contenu = page_haut + contenu_page + sous_page;

        // Colonne : en-tête + 7 entrées + marges.
        let haut_groupe = e(HAUTEUR_ENTETE) + e(MARGE_ENTREE);
        let n_haut = Section::TOUTES.iter().filter(|s| s.groupe() == Groupe::Haut).count() as i32;
        let n_bas = Section::TOUTES.len() as i32 - n_haut;
        let hauteur_colonne = haut_groupe
            + n_haut * entree_h
            + (n_haut - 1) * e(ECART_ENTREES)
            + e(16)
            + n_bas * entree_h
            + (n_bas - 1) * e(ECART_ENTREES)
            + e(MARGE_ENTREE);

        let largeur = e(LARGEUR_CLIENT).max(barre_l + 2 * marge + e(LARGEUR_PAGE_MIN));
        let mut hauteur = client_min.max(hauteur_contenu).max(hauteur_colonne);
        // Densité compacte et écran trop bas : page défilante, fenêtre
        // ramenée à la hauteur disponible (sans descendre sous la colonne ni
        // sous une vue minimale).
        let defile = compacte && m.hauteur_client_max > 0 && hauteur > m.hauteur_client_max;
        if defile {
            let minimum = hauteur_colonne.max(page_haut + e(HAUTEUR_VUE_MIN) + sous_page);
            hauteur = m.hauteur_client_max.max(minimum);
        }

        let client = Rect::new(0, 0, largeur, hauteur);
        let barre = Rect::new(0, 0, barre_l, hauteur);
        let entete = Rect::new(0, 0, barre_l, e(HAUTEUR_ENTETE));
        let menu = barre;

        // Entrées (coordonnées clientes, puis rendues relatives au menu).
        let mut entrees = [Rect::default(); 7];
        let (x0, x1) = (e(MARGE_ENTREE), barre_l - e(MARGE_ENTREE));
        let mut y = haut_groupe;
        let bas: Vec<Section> =
            Section::TOUTES.iter().copied().filter(|s| s.groupe() == Groupe::Bas).collect();
        for s in Section::TOUTES.iter().filter(|s| s.groupe() == Groupe::Haut) {
            entrees[s.index()] = Rect::new(x0, y, x1, y + entree_h);
            y += entree_h + e(ECART_ENTREES);
        }
        // Groupe du bas collé au bas de la colonne.
        let mut y = hauteur - e(MARGE_ENTREE) - n_bas * entree_h - (n_bas - 1) * e(ECART_ENTREES);
        for s in &bas {
            entrees[s.index()] = Rect::new(x0, y, x1, y + entree_h);
            y += entree_h + e(ECART_ENTREES);
        }
        for r in entrees.iter_mut() {
            *r = r.decale(-menu.gauche, -menu.haut);
        }

        let contenu = Rect::new(barre_l, 0, largeur, hauteur);
        let (cg, cd) = (barre_l + marge, largeur - marge);
        let titre = Rect::new(cg, haut_titre, cd, haut_titre + titre_h);
        let filet_titre_haut = titre.bas + ecart_filet;
        let filet_titre = Rect::new(cg, filet_titre_haut, cd, filet_titre_haut + un);
        let pied = Rect::new(barre_l, hauteur - pied_h, largeur, hauteur);
        let filet_pied = Rect::new(barre_l, pied.haut - un, largeur, pied.haut);
        let message = Rect::new(cg, filet_pied.haut - message_h, cd, filet_pied.haut);
        let page = Rect::new(cg, filet_titre.bas + ecart_page, cd, message.haut - ecart_message);
        let defilement = defile.then(|| {
            let x = page.droite + e(ECART_DEFILEMENT);
            Rect::new(x, page.haut, (x + e(LARGEUR_DEFILEMENT)).min(largeur - un), page.bas)
        });
        let hauteur_virtuelle = if defile { contenu_page.max(page.hauteur()) } else { page.hauteur() };

        // Boutons alignés à droite, centrés verticalement dans le pied.
        let bouton_l = e(LARGEUR_BOUTON).max(texte * 4);
        let bouton_haut = pied.haut + (pied.hauteur() - bouton_h) / 2;
        let mut boutons = [Rect::default(); 3];
        let mut droite = cd;
        for i in (0..3).rev() {
            boutons[i] = Rect::new(droite - bouton_l, bouton_haut, droite, bouton_haut + bouton_h);
            droite -= bouton_l + e(ECART_BOUTONS);
        }

        Disposition {
            client,
            barre,
            entete,
            menu,
            entrees,
            contenu,
            titre,
            filet_titre,
            page,
            message,
            filet_pied,
            pied,
            boutons,
            dpi: m.dpi,
            densite: m.densite,
            defilement,
            hauteur_virtuelle,
        }
    }

    /// Zone de mise en page du contenu : `page` prolongée vers le bas sur
    /// [`Disposition::hauteur_virtuelle`] (identique à `page` sans
    /// défilement).
    pub fn page_virtuelle(&self) -> Rect {
        Rect::new(self.page.gauche, self.page.haut, self.page.droite, self.page.haut + self.hauteur_virtuelle)
    }

    /// Entrée du menu sous le point `(x, y)` RELATIF au contrôle `menu`.
    pub fn entree_au_point(&self, x: i32, y: i32) -> Option<Section> {
        self.entrees
            .iter()
            .position(|r| r.contient(x, y))
            .and_then(Section::depuis_index)
    }

    /// Zone de l'icône d'une entrée (relative au menu, carré de 20 px
    /// logiques centré verticalement).
    pub fn zone_icone(&self, section: Section) -> Rect {
        let e = |v: i32| echelle(v, self.dpi);
        let r = self.entrees[section.index()];
        let taille = e(TAILLE_ICONE);
        let haut = r.haut + (r.hauteur() - taille) / 2;
        let gauche = r.gauche + e(RETRAIT_ICONE);
        Rect::new(gauche, haut, gauche + taille, haut + taille)
    }

    /// Zone du libellé d'une entrée (relative au menu).
    pub fn zone_libelle(&self, section: Section) -> Rect {
        let e = |v: i32| echelle(v, self.dpi);
        let r = self.entrees[section.index()];
        let icone = self.zone_icone(section);
        Rect::new(icone.droite + e(ECART_ICONE), r.haut, r.droite - e(MARGE_DROITE_LIBELLE), r.bas)
    }

    /// Zone du logo dans l'en-tête (28 px logiques, centré verticalement).
    pub fn zone_logo(&self) -> Rect {
        let e = |v: i32| echelle(v, self.dpi);
        let taille = e(28);
        let haut = self.entete.haut + (self.entete.hauteur() - taille) / 2;
        let gauche = self.entete.gauche + e(MARGE_ENTREE) + e(RETRAIT_ICONE) - e(4);
        Rect::new(gauche, haut, gauche + taille, haut + taille)
    }

    /// Zone du nom « RustPiz » à droite du logo.
    pub fn zone_nom(&self) -> Rect {
        let e = |v: i32| echelle(v, self.dpi);
        let logo = self.zone_logo();
        Rect::new(logo.droite + e(10), self.entete.haut, self.entete.droite - e(MARGE_ENTREE), self.entete.bas)
    }
}

/// Position du coin haut-gauche d'une fenêtre `largeur` x `hauteur`
/// (pixels physiques, cadre compris) : centrée dans la zone de travail
/// `zone`, puis ramenée entièrement dedans. Fenêtre plus grande que la zone
/// (écran minuscule) : collée au bord haut / gauche (barre de titre
/// toujours atteignable).
pub fn placer(zone: Rect, largeur: i32, hauteur: i32) -> (i32, i32) {
    let axe = |debut: i32, fin: i32, taille: i32| {
        let centre = debut + (fin - debut - taille) / 2;
        centre.min(fin - taille).max(debut)
    };
    (axe(zone.gauche, zone.droite, largeur), axe(zone.haut, zone.bas, hauteur))
}

/// Nombre d'éléments visibles d'une liste déroulante dépliée
/// (`CB_SETMINVISIBLE`) : 10 au plus, et assez peu pour que la liste tienne
/// d'un côté du champ dans une zone de travail de `hauteur_zone` px (0 =
/// inconnue) : le plus grand des deux côtés mesure au moins
/// `(hauteur_zone - hauteur_champ) / 2`. Au moins 1.
pub fn elements_visibles_liste(hauteur_element: i32, hauteur_champ: i32, hauteur_zone: i32) -> i32 {
    const MAX: i32 = 10;
    if hauteur_zone <= 0 || hauteur_element <= 0 {
        return MAX;
    }
    // Bords de la liste dépliée (quelques pixels).
    let place = (hauteur_zone - hauteur_champ) / 2 - 4;
    (place / hauteur_element).clamp(1, MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mesures plausibles de Segoe UI 9 pt (police des messages) à `dpi`.
    fn mesures(dpi: u32) -> Mesures {
        Mesures {
            dpi,
            // « Effets Ouverture/Fermeture » ≈ 160 px à 96 DPI.
            largeur_max_libelle: echelle(160, dpi),
            hauteur_texte: echelle(16, dpi),
            hauteur_titre: echelle(27, dpi),
            hauteur_page_min: 0,
            densite: Densite::Normale,
            hauteur_client_max: 0,
        }
    }

    const DPIS: [u32; 4] = [96, 120, 144, 192];

    #[test]
    fn echelle_arrondie() {
        assert_eq!(echelle(100, 96), 100);
        assert_eq!(echelle(100, 120), 125);
        assert_eq!(echelle(100, 144), 150);
        assert_eq!(echelle(1, 120), 1);
        assert_eq!(echelle(10, 0), 10);
    }

    #[test]
    fn rect_operations() {
        let r = Rect::new(10, 20, 30, 60);
        assert_eq!((r.largeur(), r.hauteur()), (20, 40));
        assert!(r.contient(10, 20) && !r.contient(30, 20) && !r.contient(10, 60));
        assert!(r.intersecte(&Rect::new(29, 59, 40, 70)));
        assert!(!r.intersecte(&Rect::new(30, 20, 40, 60)));
        assert_eq!(r.gonfle(2, 3), Rect::new(8, 17, 32, 63));
        assert!(r.englobe(&r.gonfle(-1, -1)) && !r.englobe(&r.gonfle(1, 0)));
        assert_eq!(r.decale(1, -1), Rect::new(11, 19, 31, 59));
    }

    #[test]
    fn tout_tient_dans_le_client() {
        for dpi in DPIS {
            let d = Disposition::calculer(&mesures(dpi));
            for (nom, r) in [
                ("barre", d.barre),
                ("entete", d.entete),
                ("menu", d.menu),
                ("contenu", d.contenu),
                ("titre", d.titre),
                ("filet_titre", d.filet_titre),
                ("page", d.page),
                ("message", d.message),
                ("filet_pied", d.filet_pied),
                ("pied", d.pied),
            ] {
                assert!(r.largeur() > 0 && r.hauteur() > 0, "{dpi} {nom} vide");
                assert!(d.client.englobe(&r), "{dpi} {nom} hors du client");
            }
            for r in d.entrees.iter().chain(d.boutons.iter()) {
                assert!(d.client.englobe(&r.decale(d.menu.gauche, 0)), "{dpi}");
            }
            assert_eq!(d.filet_pied.hauteur(), 1.max(echelle(1, dpi)));
            assert_eq!(d.filet_titre.hauteur(), 1.max(echelle(1, dpi)));
        }
    }

    #[test]
    fn libelles_entiers_et_proportions() {
        for dpi in DPIS {
            let m = mesures(dpi);
            let d = Disposition::calculer(&m);
            for s in Section::TOUTES {
                let z = d.zone_libelle(s);
                assert!(z.largeur() >= m.largeur_max_libelle, "{dpi} {s:?}");
                assert!(z.hauteur() >= m.hauteur_texte);
                assert!(d.entrees[s.index()].englobe(&d.zone_icone(s)));
                assert!(d.entrees[s.index()].englobe(&z));
                assert!(!d.zone_icone(s).intersecte(&z));
            }
            // Colonne entre 1/5 et 1/3 de la largeur.
            let ratio = d.barre.largeur() as f32 / d.client.largeur() as f32;
            assert!((0.2..=0.34).contains(&ratio), "{dpi} ratio {ratio}");
            assert!(d.entete.englobe(&d.zone_logo()) && d.entete.englobe(&d.zone_nom()));
        }
        // Libellé très long : la colonne s'élargit, la page garde sa largeur.
        let mut m = mesures(144);
        m.largeur_max_libelle = echelle(320, 144);
        let d = Disposition::calculer(&m);
        assert!(d.zone_libelle(Section::Effets).largeur() >= m.largeur_max_libelle);
        assert!(d.page.largeur() >= echelle(LARGEUR_PAGE_MIN, 144));
    }

    #[test]
    fn entrees_sans_chevauchement_groupe_bas_en_bas() {
        for dpi in DPIS {
            let d = Disposition::calculer(&mesures(dpi));
            for i in 0..7 {
                for j in i + 1..7 {
                    assert!(!d.entrees[i].intersecte(&d.entrees[j]), "{dpi} {i} {j}");
                }
                // Sous l'en-tête.
                assert!(d.entrees[i].haut >= d.entete.bas, "{dpi} {i}");
            }
            // Ordre vertical = ordre des sections.
            for i in 0..6 {
                assert!(d.entrees[i].bas <= d.entrees[i + 1].haut);
            }
            // Groupe du bas collé au bas de la colonne, séparé du haut.
            let apropos = d.entrees[Section::APropos.index()];
            assert_eq!(apropos.bas, d.menu.hauteur() - echelle(MARGE_ENTREE, dpi));
            let ecart = d.entrees[Section::Options.index()].haut - d.entrees[Section::Miniatures.index()].bas;
            assert!(ecart >= echelle(16, dpi), "{dpi} écart {ecart}");
        }
    }

    #[test]
    fn entree_au_point() {
        let d = Disposition::calculer(&mesures(120));
        for s in Section::TOUTES {
            let r = d.entrees[s.index()];
            assert_eq!(d.entree_au_point(r.gauche + 1, r.haut + r.hauteur() / 2), Some(s));
        }
        assert_eq!(d.entree_au_point(5, 5), None); // en-tête
        let r = d.entrees[0];
        assert_eq!(d.entree_au_point(r.gauche - 1, r.haut + 1), None);
    }

    #[test]
    fn pied_fixe_a_droite() {
        for dpi in DPIS {
            let d = Disposition::calculer(&mesures(dpi));
            // Pied dans le panneau de DROITE, sous la page et le message.
            assert_eq!(d.pied.gauche, d.barre.droite);
            assert_eq!(d.pied.droite, d.client.droite);
            assert_eq!(d.pied.bas, d.client.bas);
            assert_eq!(d.filet_pied.bas, d.pied.haut);
            assert!(d.page.bas <= d.message.haut);
            assert!(d.message.bas <= d.filet_pied.haut);
            assert!(!d.page.intersecte(&d.pied) && !d.message.intersecte(&d.pied));
            assert!(!d.page.intersecte(&d.message));
            assert!(d.titre.bas <= d.filet_titre.haut && d.filet_titre.bas <= d.page.haut);
            // Boutons : dans le pied, à droite de la colonne, ordre
            // Tester < Valider < Fermer, sans chevauchement, alignés à droite.
            for b in d.boutons {
                assert!(d.pied.englobe(&b), "{dpi}");
                assert!(b.gauche >= d.barre.droite);
                assert!(b.haut > d.page.bas && b.haut > d.message.bas);
                assert!(b.hauteur() >= echelle(HAUTEUR_BOUTON, dpi));
            }
            assert!(d.boutons[BOUTON_TESTER].droite <= d.boutons[BOUTON_VALIDER].gauche);
            assert!(d.boutons[BOUTON_VALIDER].droite <= d.boutons[BOUTON_FERMER].gauche);
            assert_eq!(d.boutons[BOUTON_FERMER].droite, d.client.droite - echelle(MARGE_CONTENU, dpi));
            assert!(d.boutons[BOUTON_TESTER].gauche > d.page.gauche);
        }
    }

    #[test]
    fn page_assez_grande() {
        for dpi in DPIS {
            let d = Disposition::calculer(&mesures(dpi));
            assert!(d.page.largeur() >= echelle(LARGEUR_PAGE_MIN, dpi), "{dpi}");
            assert!(d.page.hauteur() >= echelle(HAUTEUR_PAGE_MIN, dpi), "{dpi}");
            assert!(d.message.hauteur() >= echelle(HAUTEUR_MESSAGE, dpi) - 1);
            // Taille de base à 96 DPI : 800 x 580 logiques.
            if dpi == 96 {
                assert_eq!((d.client.largeur(), d.client.hauteur()), (800, 580));
            }
        }
        // Titre très haut : la fenêtre grandit au lieu d'écraser la page.
        let mut m = mesures(96);
        m.hauteur_titre = 60;
        let d = Disposition::calculer(&m);
        assert!(d.page.hauteur() >= HAUTEUR_PAGE_MIN);
        // Contenu plus haut que le minimum : la page (et la fenêtre) grandit.
        for dpi in DPIS {
            let mut m = mesures(dpi);
            let base = Disposition::calculer(&m);
            m.hauteur_page_min = base.page.hauteur() + echelle(50, dpi);
            let d = Disposition::calculer(&m);
            assert!(d.page.hauteur() >= m.hauteur_page_min, "{dpi}");
            assert_eq!(d.client.hauteur() - base.client.hauteur(), echelle(50, dpi), "{dpi}");
            assert_eq!(d.page.largeur(), base.page.largeur());
            assert!(!d.page.intersecte(&d.message) && d.message.bas <= d.filet_pied.haut);
            // Minimum inférieur à la page de base : rien ne change.
            m.hauteur_page_min = 10;
            assert_eq!(Disposition::calculer(&m), base);
        }
    }

    #[test]
    fn compacte_plus_basse_meme_largeur() {
        for dpi in DPIS {
            let normale = Disposition::calculer(&mesures(dpi));
            let mut m = mesures(dpi);
            m.densite = Densite::Compacte;
            m.hauteur_page_min = normale.page.hauteur() - echelle(HAUTEUR_PAGE_MIN, dpi) + echelle(300, dpi);
            let c = Disposition::calculer(&m);
            assert!(c.defilement.is_none());
            assert_eq!(c.client.largeur(), normale.client.largeur());
            assert!(c.page.hauteur() >= m.hauteur_page_min, "{dpi}");
            assert!(c.page.haut < normale.page.haut && c.pied.hauteur() < normale.pied.hauteur());
            assert!(c.message.hauteur() >= 2 * echelle(16, dpi));
            assert!(c.boutons.iter().all(|b| c.pied.englobe(b)));
        }
    }

    #[test]
    fn page_defilante_si_trop_basse() {
        for dpi in DPIS {
            let mut m = mesures(dpi);
            m.densite = Densite::Compacte;
            m.hauteur_page_min = echelle(400, dpi);
            m.hauteur_client_max = echelle(420, dpi);
            let d = Disposition::calculer(&m);
            let barre = d.defilement.expect("défilement");
            assert_eq!(d.client.hauteur(), m.hauteur_client_max, "{dpi}");
            assert_eq!(d.hauteur_virtuelle, m.hauteur_page_min);
            assert!(d.page.hauteur() >= echelle(HAUTEUR_VUE_MIN, dpi));
            assert!(d.page.bas <= d.message.haut && d.message.bas <= d.filet_pied.haut);
            // Barre de défilement dans la marge droite, hors de la page.
            assert!(barre.gauche >= d.page.droite && barre.droite <= d.client.droite);
            assert_eq!((barre.haut, barre.bas), (d.page.haut, d.page.bas));
            assert_eq!(d.page_virtuelle().hauteur(), d.hauteur_virtuelle);
            // Normale : jamais de défilement (on passe d'abord en compacte).
            m.densite = Densite::Normale;
            assert!(Disposition::calculer(&m).defilement.is_none());
        }
        // Écran minuscule : la fenêtre ne descend pas sous la colonne.
        let mut m = mesures(96);
        m.densite = Densite::Compacte;
        m.hauteur_page_min = 400;
        m.hauteur_client_max = 100;
        let d = Disposition::calculer(&m);
        assert!(d.client.hauteur() > 100);
        assert!(d.entrees.iter().all(|r| r.bas <= d.client.hauteur()));
        assert!(d.page.hauteur() >= HAUTEUR_VUE_MIN);
    }

    #[test]
    fn placement_dans_la_zone() {
        let zone = Rect::new(0, 0, 1366, 708);
        assert_eq!(placer(zone, 1000, 600), (183, 54));
        // Plus haute que la zone : collée en haut.
        assert_eq!(placer(zone, 1000, 800), (183, 0));
        // Zone décalée (second moniteur, barre des tâches en haut).
        let zone = Rect::new(1920, 48, 3840, 1080);
        let (x, y) = placer(zone, 1200, 900);
        assert!(x >= 1920 && x + 1200 <= 3840 && y >= 48 && y + 900 <= 1080);
    }

    #[test]
    fn listes_visibles() {
        assert_eq!(elements_visibles_liste(28, 26, 0), 10);
        assert_eq!(elements_visibles_liste(28, 26, 1032), 10);
        // 1366 x 768 à 150 % : 696 px de zone, éléments de 42 px.
        let n = elements_visibles_liste(42, 39, 696);
        assert!((1..=10).contains(&n) && n * 42 <= (696 - 39) / 2, "{n}");
        assert_eq!(elements_visibles_liste(40, 30, 50), 1);
    }
}
