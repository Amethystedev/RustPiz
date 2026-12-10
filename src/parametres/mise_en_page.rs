//! Mise en page du contenu de chaque section de la fenêtre de paramètres
//! (v0.7.0, logique pure) et géométrie de la section « À propos ».
//!
//! Chaque section est décrite par une liste d'[`Element`] (identifiant,
//! genre de contrôle, texte, rectangle en pixels PHYSIQUES dans la zone
//! `page` de la [`super::disposition::Disposition`]), dans l'ordre de
//! création, qui est aussi l'ordre de tabulation. Les textes sont mesurés
//! par l'appelant ([`Mesureur`] : police réelle côté Win32, estimation
//! prudente dans les tests), ce qui permet de vérifier hors de Windows
//! qu'aucune page ne déborde et qu'aucun texte n'est tronqué.

use super::disposition::{echelle, Densite, Disposition, Mesures, Rect};
use super::ids::*;
use super::roue::{taille_grille, DIAMETRE_ROUE, LARGEUR_BARRE_VALEUR, MARGE_FOCUS};
use super::sections::{Lien, Section};

/// Mesure du texte dans la police des contrôles (pixels physiques).
pub trait Mesureur {
    /// Hauteur d'une ligne (police normale).
    fn ligne(&self) -> i32;
    /// Largeur d'un texte sur une seule ligne (police normale).
    fn largeur(&self, texte: &str) -> i32;
    /// Hauteur d'un texte coupé aux mots à la largeur `largeur` (police
    /// normale ; au moins une ligne).
    fn hauteur(&self, texte: &str, largeur: i32) -> i32;
    /// Hauteur d'une ligne de la grande police (nom dans « À propos »).
    fn ligne_grande(&self) -> i32;
    /// Largeur d'un texte dans la grande police.
    fn largeur_grande(&self, texte: &str) -> i32;
}

/// Genre de contrôle à créer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Genre {
    /// Interrupteur owner-draw (pilule + libellé).
    Interrupteur,
    /// Bascule dessinée en case à cocher (« Lancer au démarrage »).
    Case,
    /// Libellé sur une ligne, centré verticalement.
    Libelle,
    /// Valeur d'un curseur (« 80 % »), sur une ligne.
    Valeur,
    /// Curseur horizontal.
    Curseur,
    /// Liste déroulante (rectangle = champ fermé).
    Liste,
    /// Cadre d'un champ de raccourci (le champ est dans [`zone_saisie`]).
    Champ,
    /// Texte sur plusieurs lignes (aide, note, état).
    Texte,
    /// En-tête de la section « À propos » (logo, nom, version, lignes).
    APropos,
    /// Lien cliquable.
    Lien,
    /// Roue teinte / saturation (contrôle maison, v0.8.3).
    Roue,
    /// Barre de luminosité (contrôle maison, v0.8.3).
    BarreValeur,
    /// Cadre du champ du code hexadécimal (le champ est dans [`zone_saisie`]).
    ChampHex,
    /// Aperçu de la couleur choisie (contrôle maison non focusable).
    Apercu,
    /// Grille des couleurs favorites (contrôle maison).
    Favoris,
    /// Bouton secondaire (owner-draw) de la page.
    Bouton,
    /// Tableau des logiciels transparents (cadre ; la liste est dedans).
    ListeLogiciels,
}

/// Libellé et boutons du tableau des logiciels transparents.
pub const TEXTE_LBL_LOGICIELS: &str = "Activer transparence dans";
pub const TEXTES_BOUTONS_LOGICIELS: [&str; 2] = ["Ajouter…", "Retirer"];

/// Contrôle d'une page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub id: i32,
    pub genre: Genre,
    /// Texte initial (vide pour les textes dynamiques et les valeurs).
    pub texte: String,
    pub rect: Rect,
}

// Textes fixes des pages.
/// Aide de l'effet DWM.
pub const TEXTE_AIDE_DWM: &str =
    "Appliqué après Valider, à la fenêtre sous le curseur au bout de 3 secondes.";
/// Aide des raccourcis.
pub const TEXTE_AIDE_RACCOURCIS: &str = "Cliquez dans un champ puis appuyez sur la combinaison voulue \
     (Echap : annuler, Tab : champ suivant).";
/// Note de la section « Barre des tâches » : conditions d'application.
pub const TEXTE_NOTE_BARRE: &str =
    "Appliqué à l'Explorateur à la validation (Windows 11). En cas de conflit (Windhawk, \
     TranslucentTB…), rien n'est appliqué : une notification le signale et RustPiz ne \
     réessaie qu'après un changement de réglage ou un redémarrage de l'Explorateur.";
/// Note de la section « Miniatures » : conditions d'application.
pub const TEXTE_NOTE_MINIATURES: &str =
    "Appliqué à la validation. Les miniatures demandent Windows 11 24H2 (build 26100) ou plus \
     récent.";
/// Note du mode de couleur (et de la couleur d'accentuation, v0.8.3).
pub const TEXTE_NOTE_MODE: &str = "Mode et couleur appliqués avec Tester ou Valider.";
/// Libellé du sélecteur de couleur d'accentuation (v0.8.3).
pub const TEXTE_LBL_ACCENT: &str = "Couleur d'accentuation";
/// Libellé de la grille des favoris.
pub const TEXTE_LBL_FAVORIS: &str = "Favoris";
/// Boutons du sélecteur, dans l'ordre de `ids::BOUTONS_ACCENT`.
pub const TEXTES_BOUTONS_ACCENT: [&str; 3] = ["Ajouter aux favoris", "Retirer des favoris", "Réinitialiser"];
/// Boutons des effets perso (v0.9.0), dans l'ordre de `ids::BOUTONS_EFFETS`.
pub const TEXTES_BOUTONS_EFFETS: [&str; 2] = ["Importer un effet…", "Supprimer l'effet sélectionné"];
/// Note des effets perso (format, glisser-déposer). La documentation du
/// format n'est pas livrée avec l'exécutable : la note renvoie au dépôt
/// GitHub (dossier docs), sans chemin local.
pub const TEXTE_NOTE_EFFETS_PERSO: &str =
    "Effets perso : fichiers .rpfx (format décrit dans le dossier docs du dépôt GitHub de \
     RustPiz). Vous pouvez aussi glisser un fichier .rpfx sur cette fenêtre.";
/// Note de « Lancer au démarrage » (texte demandé, v0.7.2).
pub const TEXTE_NOTE_LANCER: &str =
    "Si cette case est cochée, RustPiz démarrera automatiquement au démarrage de Windows. Sinon, \
     il faudra le lancer manuellement pour profiter de ses avantages.";
/// Lien qui ouvre le journal des modifications (« À propos », v0.11.0).
pub const TEXTE_LIEN_JOURNAL: &str = "Journal des modifications";
/// Libellé du chemin de l'exécutable (« À propos », v0.7.1).
pub const TEXTE_LBL_CHEMIN: &str = "Emplacement de l'exécutable";
/// Lien qui copie ce chemin dans le presse-papiers.
pub const TEXTE_LIEN_COPIER: &str = "Copier le chemin";
/// Marge (px logiques) retirée à la largeur du texte du chemin pour le
/// couper : la mesure peut différer un peu du rendu du contrôle STATIC, qui
/// ne doit jamais recouper une ligne (la dernière serait masquée).
pub const MARGE_CHEMIN: i32 = 12;
/// Lignes « libellé / valeur » de la section « À propos » (aucune adresse
/// ni information personnelle ; copyright repris du fichier LICENSE).
pub const LIGNES_A_PROPOS: [(&str, &str); 2] =
    [("Licence", "GPL-3.0-only"), ("Copyright", "© 2026 Amethystedev")];
/// Valeur la plus large d'un curseur (réserve la colonne des valeurs).
const VALEUR_LA_PLUS_LARGE: &str = "300 %";

/// Lignes réservées au texte d'état du Jelly (texte dynamique).
pub const LIGNES_ETAT_JELLY: i32 = 4;

// Dimensions logiques (96 DPI).
/// Hauteur minimale d'une rangée de contrôle (interrupteur, liste, champ…).
pub const HAUTEUR_RANGEE: i32 = 32;
/// Largeur d'une pilule d'interrupteur et écart avant son libellé.
pub const LARGEUR_PILULE: i32 = 40;
pub const HAUTEUR_PILULE: i32 = 20;
pub const ECART_PILULE: i32 = 12;
/// Côté de la case à cocher et écart avant son libellé.
pub const COTE_CASE: i32 = 20;
pub const ECART_CASE: i32 = 10;
/// Retrait intérieur gauche des bascules (anneau de focus).
pub const RETRAIT_BASCULE: i32 = 4;
/// Largeur des listes courtes et des champs de raccourci.
pub const LARGEUR_LISTE_COURTE: i32 = 220;
pub const LARGEUR_CHAMP: i32 = 220;
/// Colonne des libellés : largeur minimale et écart avant le contrôle.
pub const COLONNE_MIN: i32 = 150;
pub const ECART_COLONNE: i32 = 16;
/// Marge horizontale du champ de saisie dans son cadre.
pub const MARGE_SAISIE: i32 = 8;
/// Taille du logo de la section « À propos ».
pub const TAILLE_LOGO_A_PROPOS: i32 = 64;
/// Sélecteur de couleur (v0.8.3) : écart roue -> barre de luminosité,
/// écart barre -> colonne de droite, largeur du cadre du code hexadécimal,
/// écart cadre -> aperçu, largeur minimale et écart des boutons.
pub const ECART_ROUE_BARRE: i32 = 8;
pub const ECART_COLONNE_COULEUR: i32 = 16;
pub const LARGEUR_HEX: i32 = 92;
pub const ECART_APERCU: i32 = 8;
pub const LARGEUR_BOUTON_PAGE_MIN: i32 = 96;
pub const ECART_BOUTONS_PAGE: i32 = 8;

/// Hauteur d'une rangée de contrôle pour la ligne de texte `ligne`.
pub fn hauteur_rangee(dpi: u32, ligne: i32) -> i32 {
    echelle(HAUTEUR_RANGEE, dpi).max(ligne + echelle(14, dpi))
}

/// Largeur minimale d'une bascule pour afficher `largeur_texte` en entier
/// (pilule ou case, écart, libellé, marge ; même géométrie que
/// `dessin::dessiner_bascule`). Sert aux tests de troncature.
#[cfg(test)]
pub fn largeur_bascule(genre: Genre, largeur_texte: i32, dpi: u32) -> i32 {
    let e = |v| echelle(v, dpi);
    let dessin = match genre {
        Genre::Case => e(COTE_CASE) + e(ECART_CASE),
        _ => e(LARGEUR_PILULE) + e(ECART_PILULE),
    };
    e(RETRAIT_BASCULE) + dessin + largeur_texte + e(RETRAIT_BASCULE)
}

/// Rectangle du champ de saisie (EDIT sans bord) dans le cadre `cadre` :
/// retrait horizontal, hauteur d'une ligne (+ 2 px), centré verticalement.
pub fn zone_saisie(cadre: Rect, ligne: i32, dpi: u32) -> Rect {
    let marge = echelle(MARGE_SAISIE, dpi);
    let h = (ligne + echelle(2, dpi)).min(cadre.hauteur());
    let haut = cadre.haut + (cadre.hauteur() - h) / 2;
    Rect::new(cadre.gauche + marge, haut, cadre.droite - marge, haut + h)
}

/// Géométrie de l'en-tête « À propos » (relative au contrôle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GeometrieAPropos {
    pub logo: Rect,
    pub nom: Rect,
    pub version: Rect,
    /// Lignes « libellé / valeur » ([`LIGNES_A_PROPOS`]).
    pub lignes: [Rect; 2],
    /// Filets au-dessus, entre et sous les lignes.
    pub filets: [Rect; 3],
    /// Hauteur totale du contrôle.
    pub hauteur: i32,
}

/// Géométrie de l'en-tête « À propos » pour un contrôle de `largeur` px :
/// logo + nom (grande police) + version, centrés ; puis les lignes séparées
/// par des filets de 1 px.
pub fn geometrie_a_propos(
    largeur: i32,
    dpi: u32,
    ligne: i32,
    ligne_grande: i32,
    largeur_nom: i32,
    largeur_version: i32,
) -> GeometrieAPropos {
    let e = |v| echelle(v, dpi);
    let un = e(1).max(1);
    let logo_c = e(TAILLE_LOGO_A_PROPOS);
    let texte_l = largeur_nom.max(largeur_version) + e(4);
    let texte_h = ligne_grande + e(2) + ligne;
    let bloc_h = logo_c.max(texte_h);
    let total = logo_c + e(16) + texte_l;
    let x0 = ((largeur - total) / 2).max(0);
    let haut = e(4);
    let logo_haut = haut + (bloc_h - logo_c) / 2;
    let logo = Rect::new(x0, logo_haut, x0 + logo_c, logo_haut + logo_c);
    let texte_x = logo.droite + e(16);
    let texte_haut = haut + (bloc_h - texte_h) / 2;
    let nom = Rect::new(texte_x, texte_haut, texte_x + texte_l, texte_haut + ligne_grande);
    let version = Rect::new(texte_x, nom.bas + e(2), texte_x + texte_l, nom.bas + e(2) + ligne);
    let rangee = e(40).max(ligne + e(16));
    let mut y = haut + bloc_h + e(24);
    let mut filets = [Rect::default(); 3];
    let mut lignes = [Rect::default(); 2];
    for i in 0..3 {
        filets[i] = Rect::new(0, y, largeur, y + un);
        y += un;
        if i < 2 {
            lignes[i] = Rect::new(e(4), y, largeur - e(4), y + rangee);
            y += rangee;
        }
    }
    GeometrieAPropos { logo, nom, version, lignes, filets, hauteur: y }
}

/// Texte de la version affiché dans « À propos ».
pub fn texte_version(version: &str) -> String {
    format!("Version {version}")
}

/// Textes dynamiques des pages, calculés à l'ouverture de la fenêtre.
#[derive(Debug, Clone, Copy)]
pub struct Contexte<'a> {
    /// Texte d'état de la section des effets.
    pub etat_effets: &'a str,
    /// Chemin complet de l'exécutable en cours (« À propos »), lisible.
    pub chemin_exe: &'a str,
}

/// Indice d'octet de la fin des `k` premiers caractères de `texte`.
fn fin_caracteres(texte: &str, k: usize) -> usize {
    texte.char_indices().nth(k).map_or(texte.len(), |(i, _)| i)
}

/// Longueur (octets, frontière de caractère) du plus long début de `reste`
/// qui tient dans `largeur` px ; au moins un caractère. Recherche
/// exponentielle puis dichotomique : O(log n) mesures de textes d'au plus
/// deux lignes.
fn debut_qui_tient(reste: &str, largeur: i32, m: &dyn Mesureur) -> usize {
    let tient = |k: usize| m.largeur(&reste[..fin_caracteres(reste, k)]) <= largeur;
    let mut bas = 1;
    let mut haut = 2;
    loop {
        if fin_caracteres(reste, haut) == reste.len() {
            if tient(haut) {
                return reste.len();
            }
            break;
        }
        if !tient(haut) {
            break;
        }
        bas = haut;
        haut = haut.saturating_mul(2);
    }
    while haut - bas > 1 {
        let milieu = bas + (haut - bas) / 2;
        if tient(milieu) {
            bas = milieu;
        } else {
            haut = milieu;
        }
    }
    fin_caracteres(reste, bas)
}

/// Coupe un chemin en lignes d'au plus `largeur` px (sauf un caractère seul
/// trop large) : coupure après le dernier `\` ou `/` de la ligne s'il en
/// laisse au moins le tiers, sinon au caractère. La concaténation des lignes
/// redonne exactement le chemin ; aucune ligne vide, jamais de coupure au
/// milieu d'un caractère. Chemin vide : aucune ligne.
pub fn couper_chemin(chemin: &str, largeur: i32, m: &dyn Mesureur) -> Vec<String> {
    let mut lignes = Vec::new();
    let mut reste = chemin;
    while !reste.is_empty() {
        let n = debut_qui_tient(reste, largeur, m);
        let mut coupe = n;
        if n < reste.len() {
            if let Some(i) = reste[..n].rfind(['\\', '/']) {
                let apres = i + 1;
                if apres < n && m.largeur(&reste[..apres]).saturating_mul(3) >= largeur {
                    coupe = apres;
                }
            }
        }
        lignes.push(reste[..coupe].to_string());
        reste = &reste[coupe..];
    }
    lignes
}

/// Assemble les rangées d'une page.
struct Page<'a> {
    m: &'a dyn Mesureur,
    dpi: u32,
    densite: Densite,
    zone: Rect,
    y: i32,
    elements: Vec<Element>,
}

impl Page<'_> {
    fn e(&self, v: i32) -> i32 {
        echelle(v, self.dpi)
    }

    fn rangee(&self) -> i32 {
        hauteur_rangee(self.dpi, self.m.ligne())
    }

    fn pousser(&mut self, id: i32, genre: Genre, texte: &str, rect: Rect) {
        self.elements.push(Element { id, genre, texte: texte.to_string(), rect });
    }

    /// Écart vertical de `v` px logiques (moitié en densité compacte), en
    /// pixels.
    fn ecart(&self, v: i32) -> i32 {
        let v = if self.densite == Densite::Compacte { (v + 1) / 2 } else { v };
        self.e(v)
    }

    /// Avance de l'écart vertical de `v` px logiques.
    fn espace(&mut self, v: i32) {
        self.y += self.ecart(v);
    }

    /// Interrupteur ou case, toute la largeur.
    fn bascule(&mut self, id: i32, genre: Genre, texte: &str) {
        let h = self.rangee();
        let r = Rect::new(self.zone.gauche, self.y, self.zone.droite, self.y + h);
        self.pousser(id, genre, texte, r);
        self.y += h;
    }

    /// Libellé sur une ligne, toute la largeur.
    fn libelle(&mut self, id: i32, texte: &str) {
        let h = self.m.ligne() + self.e(4);
        let r = Rect::new(self.zone.gauche, self.y, self.zone.droite, self.y + h);
        self.pousser(id, Genre::Libelle, texte, r);
        self.y += h;
    }

    /// Texte multiligne mesuré (au moins `lignes_min` lignes).
    fn texte(&mut self, id: i32, texte: &str, lignes_min: i32) {
        let l = self.zone.largeur();
        // Mesure prudente : largeur réduite de 4 px logiques (coupures
        // légèrement différentes entre DrawText et le contrôle STATIC).
        let h = self
            .m
            .hauteur(texte, l - self.e(4))
            .max(self.m.ligne() * lignes_min.max(1))
            + self.e(2);
        let r = Rect::new(self.zone.gauche, self.y, self.zone.droite, self.y + h);
        self.pousser(id, Genre::Texte, texte, r);
        self.y += h;
    }

    /// Texte déjà coupé en `lignes` (une ligne par élément, jointes par
    /// CR LF) ; hauteur = lignes x hauteur de ligne + marge.
    fn texte_lignes(&mut self, id: i32, lignes: &[String]) {
        let n = lignes.len().max(1) as i32;
        let h = n * self.m.ligne() + self.e(4);
        let r = Rect::new(self.zone.gauche, self.y, self.zone.droite, self.y + h);
        self.pousser(id, Genre::Texte, &lignes.join("\r\n"), r);
        self.y += h;
    }

    /// Lien aligné à gauche, largeur de son texte.
    fn lien_gauche(&mut self, id: i32, texte: &str) {
        let h = self.rangee();
        let l = (self.m.largeur(texte) + self.e(16)).min(self.zone.largeur());
        let r = Rect::new(self.zone.gauche, self.y, self.zone.gauche + l, self.y + h);
        self.pousser(id, Genre::Lien, texte, r);
        self.y += h;
    }

    /// Liste déroulante toute la largeur.
    fn liste_large(&mut self, id: i32) {
        let h = self.rangee();
        let r = Rect::new(self.zone.gauche, self.y, self.zone.droite, self.y + h);
        self.pousser(id, Genre::Liste, "", r);
        self.y += h;
    }

    /// Sélecteur de la couleur d'accentuation (v0.8.3) :
    ///
    /// ```text
    /// +--------+ +-+  [#4CC2FF ]  [■ Couleur du thème      ]
    /// |  roue  | | |  Favoris
    /// |        | | |  ■ ■ ■ ■ ■ ■
    /// +--------+ +-+  ■ ■ ■ ■ ■ ■
    /// [Ajouter aux favoris] [Retirer des favoris] [Réinitialiser]
    /// ```
    ///
    /// Roue et barre de luminosité à gauche (carrés de taille fixe au DPI),
    /// colonne de droite : code hexadécimal + aperçu, puis la grille des
    /// favoris ; boutons en dessous, renvoyés à la ligne si la largeur
    /// manque.
    fn selecteur_couleur(&mut self) {
        let z = self.zone;
        let haut = self.y;
        let marge = self.e(MARGE_FOCUS);
        let cote = self.e(DIAMETRE_ROUE) + 2 * marge;
        let roue = Rect::new(z.gauche, haut, z.gauche + cote, haut + cote);
        let xb = roue.droite + self.e(ECART_ROUE_BARRE);
        let barre = Rect::new(xb, haut, xb + self.e(LARGEUR_BARRE_VALEUR) + 2 * marge, haut + cote);
        let x0 = barre.droite + self.e(ECART_COLONNE_COULEUR);
        let h = self.rangee();
        let hex = Rect::new(x0, haut, (x0 + self.e(LARGEUR_HEX)).min(z.droite), haut + h);
        let apercu = Rect::new((hex.droite + self.e(ECART_APERCU)).min(z.droite - 1), haut, z.droite, haut + h);
        self.pousser(ID_ROUE_ACCENT, Genre::Roue, "", roue);
        self.pousser(ID_VALEUR_ACCENT, Genre::BarreValeur, "", barre);
        self.pousser(ID_ED_HEX, Genre::ChampHex, "", hex);
        self.pousser(ID_APERCU_ACCENT, Genre::Apercu, "", apercu);
        let y = hex.bas + self.ecart(6);
        let lbl = Rect::new(x0, y, z.droite, y + self.m.ligne() + self.e(4));
        self.pousser(ID_LBL_FAVORIS, Genre::Libelle, TEXTE_LBL_FAVORIS, lbl);
        let y = lbl.bas + self.ecart(2);
        let (gl, gh) = taille_grille(self.dpi);
        let grille = Rect::new(x0, y, (x0 + gl).min(z.droite), y + gh);
        self.pousser(ID_FAVORIS, Genre::Favoris, "", grille);
        self.y = roue.bas.max(grille.bas);
        self.espace(10);
        let boutons: Vec<(i32, &str)> = BOUTONS_ACCENT.iter().copied().zip(TEXTES_BOUTONS_ACCENT).collect();
        self.rangee_boutons(&boutons);
    }

    /// Tableau des logiciels transparents : libellé, puis la liste avec
    /// « Ajouter » et « Retirer » empilés à sa droite.
    fn tableau_logiciels(&mut self) {
        self.libelle(ID_LBL_LOGICIELS, TEXTE_LBL_LOGICIELS);
        self.espace(4);
        let z = self.zone;
        let h = self.rangee();
        let ecart = self.ecart(8);
        let l = (TEXTES_BOUTONS_LOGICIELS.iter().map(|t| self.m.largeur(t)).max().unwrap_or(0) + self.e(32))
            .max(self.e(LARGEUR_BOUTON_PAGE_MIN));
        let x = z.droite - l;
        let liste = Rect::new(z.gauche, self.y, x - self.e(ECART_BOUTONS_PAGE), self.y + 2 * h + ecart);
        self.pousser(ID_LISTE_LOGICIELS, Genre::ListeLogiciels, "", liste);
        let mut y = self.y;
        for (id, texte) in BOUTONS_LOGICIELS.iter().zip(TEXTES_BOUTONS_LOGICIELS) {
            self.pousser(*id, Genre::Bouton, texte, Rect::new(x, y, z.droite, y + h));
            y += h + ecart;
        }
        self.y = liste.bas;
    }

    /// Rangée de boutons secondaires alignée à gauche : largeur du texte +
    /// marges (au moins [`LARGEUR_BOUTON_PAGE_MIN`]), renvoyés à la ligne si
    /// la largeur manque (sélecteur de couleur, effets perso).
    fn rangee_boutons(&mut self, boutons: &[(i32, &str)]) {
        let z = self.zone;
        let h = self.rangee();
        let mut x = z.gauche;
        let mut y = self.y;
        for (id, texte) in boutons {
            let l = (self.m.largeur(texte) + self.e(32)).max(self.e(LARGEUR_BOUTON_PAGE_MIN)).min(z.largeur());
            if x > z.gauche && x + l > z.droite {
                x = z.gauche;
                y += h + self.ecart(6);
            }
            self.pousser(*id, Genre::Bouton, texte, Rect::new(x, y, x + l, y + h));
            x += l + self.e(ECART_BOUTONS_PAGE);
        }
        self.y = y + h;
    }

    /// Colonne des libellés pour ces textes.
    fn colonne(&self, textes: &[&str]) -> i32 {
        let max = textes.iter().map(|t| self.m.largeur(t)).max().unwrap_or(0);
        (max + self.e(ECART_COLONNE)).max(self.e(COLONNE_MIN))
    }

    /// Rangée « libellé | curseur | valeur ».
    fn rangee_curseur(&mut self, colonne: i32, ids: (i32, i32, i32), texte: &str) {
        let h = self.rangee();
        let z = self.zone;
        let valeur = self.m.largeur(VALEUR_LA_PLUS_LARGE) + self.e(12);
        let x1 = z.gauche + colonne;
        let x2 = z.droite - valeur;
        self.pousser(ids.0, Genre::Libelle, texte, Rect::new(z.gauche, self.y, x1, self.y + h));
        self.pousser(ids.1, Genre::Curseur, "", Rect::new(x1, self.y, x2, self.y + h));
        self.pousser(ids.2, Genre::Valeur, "", Rect::new(x2 + self.e(6), self.y, z.droite, self.y + h));
        self.y += h;
    }

    /// Rangée « libellé | contrôle de largeur `largeur` » ; si le libellé ne
    /// laisse pas la place, le contrôle passe à la ligne suivante.
    fn rangee_controle(&mut self, colonne: i32, ids: (i32, i32), genre: Genre, texte: &str, largeur: i32) {
        let h = self.rangee();
        let z = self.zone;
        let largeur = largeur.min(z.largeur());
        let colonne = colonne.max(self.m.largeur(texte) + self.e(ECART_COLONNE));
        if colonne + largeur <= z.largeur() {
            self.pousser(ids.0, Genre::Libelle, texte, Rect::new(z.gauche, self.y, z.gauche + colonne, self.y + h));
            let x = z.gauche + colonne;
            self.pousser(ids.1, genre, "", Rect::new(x, self.y, x + largeur, self.y + h));
            self.y += h;
        } else {
            self.libelle(ids.0, texte);
            self.espace(4);
            let r = Rect::new(z.gauche, self.y, z.gauche + largeur, self.y + h);
            self.pousser(ids.1, genre, "", r);
            self.y += h;
        }
    }
}

/// Contrôles de la section `section` dans la zone `page` (pour une page
/// défilante : `Disposition::page_virtuelle`). `ctx` : textes dynamiques
/// (état des effets, chemin de l'exécutable), calculés à l'ouverture.
pub fn elements(
    section: Section,
    page: Rect,
    dpi: u32,
    m: &dyn Mesureur,
    ctx: &Contexte,
    densite: Densite,
) -> Vec<Element> {
    let mut p = Page { m, dpi, densite, zone: page, y: page.haut, elements: Vec::new() };
    match section {
        Section::Transparence => {
            p.bascule(ID_SW_ACTIF, Genre::Interrupteur, "Activer Transparence");
            p.espace(2);
            p.bascule(ID_SW_DEMARRAGE, Genre::Interrupteur, "Activer la transparence au démarrage");
            p.espace(12);
            p.tableau_logiciels();
            p.espace(12);
            let raccourcis = [
                (ID_LBL_BASCULE, ID_ED_BASCULE, "Raccourci bascule"),
                (ID_LBL_DIMINUER, ID_ED_DIMINUER, "Raccourci Opacité -"),
                (ID_LBL_AUGMENTER, ID_ED_AUGMENTER, "Raccourci Opacité +"),
            ];
            let mut textes: Vec<&str> = raccourcis.iter().map(|r| r.2).collect();
            textes.push("Opacité par défaut");
            let colonne = p.colonne(&textes);
            p.rangee_curseur(colonne, (ID_LBL_OPACITE, ID_TB_OPACITE, ID_VAL_OPACITE), "Opacité par défaut");
            p.espace(12);
            let courte = p.e(LARGEUR_LISTE_COURTE);
            p.rangee_controle(
                colonne,
                (ID_LBL_DWM, ID_CB_DWM),
                Genre::Liste,
                "Effet DWM (fenêtre sous le curseur)",
                courte,
            );
            p.espace(4);
            p.texte(ID_AIDE_DWM, TEXTE_AIDE_DWM, 1);
            p.espace(12);
            let champ = p.e(LARGEUR_CHAMP);
            for (i, (lbl, ed, texte)) in raccourcis.iter().enumerate() {
                if i > 0 {
                    p.espace(6);
                }
                p.rangee_controle(colonne, (*lbl, *ed), Genre::Champ, texte, champ);
            }
            p.espace(6);
            p.texte(ID_AIDE_RACCOURCIS, TEXTE_AIDE_RACCOURCIS, 1);
        }
        Section::Jelly => {
            p.bascule(ID_SW_JELLY, Genre::Interrupteur, "Activer Jelly");
            p.espace(12);
            let colonne = p.colonne(&["Puissance de Jelly"]);
            p.rangee_curseur(colonne, (ID_LBL_JELLY, ID_TB_JELLY, ID_VAL_JELLY), "Puissance de Jelly");
            p.espace(8);
            p.texte(ID_ETAT_JELLY, "", LIGNES_ETAT_JELLY);
        }
        Section::Effets => {
            p.bascule(ID_SW_OUVERTURE, Genre::Interrupteur, "Animer l'ouverture des fenêtres");
            p.espace(2);
            p.bascule(ID_SW_FERMETURE, Genre::Interrupteur, "Animer la fermeture des fenêtres");
            p.espace(12);
            p.libelle(ID_LBL_EFFET, "Effet d'animation des fenêtres");
            p.espace(4);
            p.liste_large(ID_CB_EFFET);
            // Effets perso (v0.9.0) : import / suppression, note.
            p.espace(8);
            let boutons: Vec<(i32, &str)> = BOUTONS_EFFETS.iter().copied().zip(TEXTES_BOUTONS_EFFETS).collect();
            p.rangee_boutons(&boutons);
            p.espace(6);
            p.texte(ID_NOTE_EFFETS_PERSO, TEXTE_NOTE_EFFETS_PERSO, 2);
            p.espace(12);
            p.texte(ID_ETAT_EFFETS, ctx.etat_effets, 1);
        }
        Section::Barre => {
            p.bascule(ID_SW_BARRE, Genre::Interrupteur, "Activer la barre des tâches");
            p.espace(12);
            p.libelle(ID_LBL_THEME, "Thème de la barre des tâches");
            p.espace(4);
            p.liste_large(ID_CB_THEME);
            p.espace(12);
            p.texte(ID_NOTE_BARRE, TEXTE_NOTE_BARRE, 1);
        }
        Section::Miniatures => {
            p.bascule(ID_SW_MINIATURES, Genre::Interrupteur, "Activer les miniatures personnalisées");
            p.espace(12);
            let colonne = p.colonne(&["Taille des miniatures"]);
            p.rangee_curseur(
                colonne,
                (ID_LBL_MINIATURES, ID_TB_MINIATURES, ID_VAL_MINIATURES),
                "Taille des miniatures",
            );
            p.espace(8);
            p.texte(ID_NOTE_MINIATURES, TEXTE_NOTE_MINIATURES, 1);
        }
        Section::Options => {
            let colonne = p.colonne(&["Mode de couleur"]);
            let courte = p.e(LARGEUR_LISTE_COURTE);
            p.rangee_controle(colonne, (ID_LBL_MODE, ID_CB_MODE), Genre::Liste, "Mode de couleur", courte);
            p.espace(4);
            p.texte(ID_NOTE_MODE, TEXTE_NOTE_MODE, 1);
            p.espace(12);
            p.libelle(ID_LBL_ACCENT, TEXTE_LBL_ACCENT);
            p.espace(4);
            p.selecteur_couleur();
            p.espace(16);
            p.bascule(ID_CASE_LANCER, Genre::Case, "Lancer au démarrage");
            p.espace(4);
            p.texte(ID_NOTE_LANCER, TEXTE_NOTE_LANCER, 1);
        }
        Section::APropos => {
            let version = texte_version(env!("CARGO_PKG_VERSION"));
            let g = geometrie_a_propos(
                page.largeur(),
                dpi,
                m.ligne(),
                m.ligne_grande(),
                m.largeur_grande("RustPiz"),
                m.largeur(&version),
            );
            let r = Rect::new(page.gauche, p.y, page.droite, p.y + g.hauteur);
            p.pousser(ID_APROPOS, Genre::APropos, "", r);
            p.y = r.bas;
            // Journal des modifications, juste sous le copyright.
            p.espace(8);
            p.lien_gauche(ID_LIEN_JOURNAL, TEXTE_LIEN_JOURNAL);
            // Emplacement de l'exécutable : chemin complet sur autant de
            // lignes que nécessaire, puis « Copier le chemin ».
            p.espace(16);
            p.libelle(ID_LBL_CHEMIN, TEXTE_LBL_CHEMIN);
            p.espace(2);
            let lignes = couper_chemin(ctx.chemin_exe, page.largeur() - p.e(MARGE_CHEMIN), m);
            p.texte_lignes(ID_CHEMIN_EXE, &lignes);
            p.espace(2);
            p.lien_gauche(ID_LIEN_COPIER, TEXTE_LIEN_COPIER);
            p.espace(16);
            // Deux liens côte à côte, centrés.
            let h = p.rangee();
            let largeurs: Vec<i32> =
                Lien::TOUS.iter().map(|l| m.largeur(l.libelle()) + p.e(16)).collect();
            let ecart = p.e(24);
            let total: i32 = largeurs.iter().sum::<i32>() + ecart;
            let mut x = page.gauche + ((page.largeur() - total) / 2).max(0);
            for ((lien, id), l) in Lien::TOUS.iter().zip(LIENS_URL).zip(largeurs) {
                p.pousser(id, Genre::Lien, lien.libelle(), Rect::new(x, p.y, x + l, p.y + h));
                x += l + ecart;
            }
            p.y += h;
        }
    }
    p.elements
}

/// Hauteur exigée par le contenu de la section la plus haute (à partir du
/// haut de `page`), pour [`super::disposition::Mesures::hauteur_page_min`].
pub fn hauteur_requise(page: Rect, dpi: u32, m: &dyn Mesureur, ctx: &Contexte, densite: Densite) -> i32 {
    Section::TOUTES
        .iter()
        .map(|s| hauteur_section(*s, page, dpi, m, ctx, densite))
        .max()
        .unwrap_or(0)
}

/// Hauteur du contenu d'une section (depuis le haut de `page`).
pub fn hauteur_section(
    section: Section,
    page: Rect,
    dpi: u32,
    m: &dyn Mesureur,
    ctx: &Contexte,
    densite: Densite,
) -> i32 {
    elements(section, page, dpi, m, ctx, densite)
        .iter()
        .map(|e| e.rect.bas - page.haut)
        .max()
        .unwrap_or(0)
}

/// Disposition finale adaptée à l'écran : densité normale si la fenêtre
/// tient dans `mesures.hauteur_client_max` (ou si elle est illimitée),
/// sinon densité compacte, qui rend la page défilante si elle ne tient
/// toujours pas. La hauteur de la page est celle exigée par la section la
/// plus haute (`hauteur_page_min` de `mesures` est recalculé).
pub fn disposer(mesures: Mesures, m: &dyn Mesureur, ctx: &Contexte) -> Disposition {
    let essai = |densite: Densite| {
        let mut mes = Mesures { densite, hauteur_page_min: 0, ..mesures };
        // Largeur de page indépendante de la hauteur : une première passe
        // suffit à mesurer les textes coupés aux mots.
        let base = Disposition::calculer(&mes);
        mes.hauteur_page_min = hauteur_requise(base.page, mes.dpi, m, ctx, densite);
        Disposition::calculer(&mes)
    };
    let normale = essai(Densite::Normale);
    if mesures.hauteur_client_max <= 0 || normale.client.hauteur() <= mesures.hauteur_client_max {
        return normale;
    }
    essai(Densite::Compacte)
}

/// Largeur de texte nécessaire à un élément d'une seule ligne (`None` pour
/// les éléments multilignes ou sans texte fixe ; tests de troncature).
#[cfg(test)]
pub fn largeur_texte_requise(e: &Element, m: &dyn Mesureur, dpi: u32) -> Option<i32> {
    match e.genre {
        Genre::Interrupteur | Genre::Case => Some(largeur_bascule(e.genre, m.largeur(&e.texte), dpi)),
        Genre::Libelle => Some(m.largeur(&e.texte)),
        Genre::Lien => Some(m.largeur(&e.texte) + echelle(8, dpi)),
        Genre::Bouton => Some(m.largeur(&e.texte) + echelle(16, dpi)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::disposition::{placer, BOUTON_FERMER, BOUTON_TESTER};
    use super::*;

    /// Estimation de Segoe UI 9 pt (police des messages de Windows 11) :
    /// `car` px par caractère à 96 DPI (réel ≈ 6 ; 7 = prudent), coupure
    /// gloutonne aux espaces.
    struct Estimation {
        dpi: u32,
        car: f32,
    }

    impl Estimation {
        fn px(&self, texte: &str, car: f32) -> i32 {
            (texte.chars().count() as f32 * car * self.dpi as f32 / 96.0).ceil() as i32
        }
    }

    impl Mesureur for Estimation {
        fn ligne(&self) -> i32 {
            echelle(16, self.dpi)
        }
        fn largeur(&self, texte: &str) -> i32 {
            self.px(texte, self.car)
        }
        fn hauteur(&self, texte: &str, largeur: i32) -> i32 {
            let mut lignes = 1;
            let mut courante = 0;
            let espace = self.px(" ", self.car);
            for mot in texte.split(' ') {
                let l = self.px(mot, self.car);
                if courante > 0 && courante + espace + l > largeur {
                    lignes += 1;
                    courante = l;
                } else if courante > 0 {
                    courante += espace + l;
                } else {
                    courante = l;
                }
            }
            lignes * self.ligne()
        }
        fn ligne_grande(&self) -> i32 {
            echelle(38, self.dpi)
        }
        fn largeur_grande(&self, texte: &str) -> i32 {
            self.px(texte, self.car * 2.6)
        }
    }

    const DPIS: [u32; 4] = [96, 120, 144, 192];
    /// Texte d'état des effets le plus long plausible (deux paragraphes).
    const ETAT_EFFETS_LONG: &str = "Animations indisponibles : aucun adaptateur graphique matériel \
        compatible (Direct3D 11). Les réglages sont enregistrés mais restent sans effet.\r\nUn effet \
        « indisponible » n'a pas pu être compilé par le GPU : le choisir puis Valider retente sa \
        compilation (détails dans journal.log).";

    /// Chemin d'exécutable typique (téléchargement).
    const CHEMIN_TYPE: &str = r"C:\Users\Utilisateur\Downloads\rustpiz-v0.7.1-windows-x64.exe";

    /// Contexte des pages (chemin typique).
    fn ctx(etat: &str) -> Contexte<'_> {
        Contexte { etat_effets: etat, chemin_exe: CHEMIN_TYPE }
    }

    fn mesures(m: &Estimation) -> Mesures {
        let libelle = Section::TOUTES.iter().map(|s| m.largeur(s.libelle())).max().unwrap_or(0);
        Mesures {
            dpi: m.dpi,
            largeur_max_libelle: libelle,
            hauteur_texte: m.ligne(),
            hauteur_titre: echelle(27, m.dpi),
            hauteur_page_min: 0,
            densite: Densite::Normale,
            hauteur_client_max: 0,
        }
    }

    /// Disposition finale (comme `creer_fenetre`, écran illimité) : la page
    /// grandit si le contenu l'exige.
    fn disposition(m: &Estimation, etat: &str) -> Disposition {
        disposer(mesures(m), m, &ctx(etat))
    }

    #[test]
    fn pages_dans_la_zone_sans_chevauchement() {
        for dpi in DPIS {
            for car in [6.0f32, 7.0, 8.0] {
                let m = Estimation { dpi, car };
                let d = disposition(&m, ETAT_EFFETS_LONG);
                for s in Section::TOUTES {
                    let els = elements(s, d.page, dpi, &m, &ctx(ETAT_EFFETS_LONG), d.densite);
                    let ids: Vec<i32> = els.iter().map(|e| e.id).collect();
                    // Mêmes contrôles et même ordre que PAGES (ordre de tabulation).
                    assert_eq!(ids, PAGES[s.index()], "{dpi} {s:?}");
                    for (i, a) in els.iter().enumerate() {
                        assert!(a.rect.largeur() > 0 && a.rect.hauteur() > 0, "{dpi} {car} {}", a.id);
                        assert!(d.page.englobe(&a.rect), "{dpi} {car} {s:?} {} hors page", a.id);
                        assert!(!a.rect.intersecte(&d.message) && !a.rect.intersecte(&d.pied));
                        for b in &els[i + 1..] {
                            assert!(!a.rect.intersecte(&b.rect), "{dpi} {car} {} / {}", a.id, b.id);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn textes_sur_une_ligne_entiers() {
        for dpi in DPIS {
            // Estimation prudente : 7 px/caractère à 96 DPI (Segoe UI 9 pt ≈ 6).
            for car in [6.0f32, 7.0] {
                let m = Estimation { dpi, car };
                let d = disposition(&m, ETAT_EFFETS_LONG);
                for s in Section::TOUTES {
                    for e in elements(s, d.page, dpi, &m, &ctx(ETAT_EFFETS_LONG), d.densite) {
                        if let Some(l) = largeur_texte_requise(&e, &m, dpi) {
                            assert!(l <= e.rect.largeur(), "{dpi} {car} {} « {} » : {l} > {}", e.id, e.texte, e.rect.largeur());
                        }
                        if matches!(e.genre, Genre::Libelle | Genre::Valeur | Genre::Interrupteur | Genre::Case) {
                            assert!(e.rect.hauteur() >= m.ligne(), "{dpi} {}", e.id);
                        }
                        if e.genre == Genre::Texte && e.id != ID_CHEMIN_EXE {
                            // Texte entier à sa largeur (mesure prudente).
                            assert!(m.hauteur(&e.texte, e.rect.largeur()) <= e.rect.hauteur(), "{dpi} {}", e.id);
                        }
                    }
                }
                // Valeurs des curseurs.
                let v = m.largeur(VALEUR_LA_PLUS_LARGE);
                for s in [Section::Transparence, Section::Jelly, Section::Miniatures] {
                    for e in elements(s, d.page, dpi, &m, &ctx(""), d.densite) {
                        if e.genre == Genre::Valeur {
                            assert!(v <= e.rect.largeur(), "{dpi} {}", e.id);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn taille_nominale() {
        // Mesures nominales à 96 DPI : la page « Transparence » et son tableau
        // des logiciels fixent la hauteur de la fenêtre.
        let m = Estimation { dpi: 96, car: 6.0 };
        let d = disposition(&m, ETAT_EFFETS_LONG);
        assert_eq!(d.client.largeur(), 800);
        assert!((580..=720).contains(&d.client.hauteur()), "{}", d.client.hauteur());
        assert!(d.defilement.is_none());
    }

    #[test]
    fn rangees_et_saisie() {
        for dpi in DPIS {
            let m = Estimation { dpi, car: 7.0 };
            let d = disposition(&m, "");
            let els = elements(Section::Transparence, d.page, dpi, &m, &ctx(""), d.densite);
            for e in els.iter().filter(|e| e.genre == Genre::Champ) {
                let z = zone_saisie(e.rect, m.ligne(), dpi);
                assert!(e.rect.englobe(&z), "{dpi}");
                assert!(z.hauteur() >= m.ligne());
                // Place pour le texte de capture « Appuyez sur les touches… ».
                assert!(m.largeur("Appuyez sur les touches…") <= z.largeur(), "{dpi}");
                // Bas du cadre libre (trait d'accent de 2 px au focus).
                assert!(e.rect.bas - z.bas >= echelle(2, dpi));
            }
            // Listes et champs alignés sur la colonne des libellés.
            let x = |id| els.iter().find(|e| e.id == id).map(|e| e.rect.gauche);
            assert_eq!(x(ID_ED_BASCULE), x(ID_ED_DIMINUER));
            assert_eq!(x(ID_ED_BASCULE), x(ID_TB_OPACITE));
            assert!(hauteur_rangee(dpi, m.ligne()) >= echelle(HAUTEUR_RANGEE, dpi));
        }
    }

    #[test]
    fn a_propos_centre_et_filets() {
        for dpi in DPIS {
            let m = Estimation { dpi, car: 7.0 };
            let largeur = echelle(500, dpi);
            let version = texte_version("0.7.1");
            let g = geometrie_a_propos(
                largeur,
                dpi,
                m.ligne(),
                m.ligne_grande(),
                m.largeur_grande("RustPiz"),
                m.largeur(&version),
            );
            assert_eq!(g.logo.largeur(), echelle(TAILLE_LOGO_A_PROPOS, dpi));
            assert_eq!(g.logo.largeur(), g.logo.hauteur());
            // Bloc logo + texte centré (à 1 px près).
            let gauche = g.logo.gauche;
            let droite = g.nom.droite.max(g.version.droite);
            assert!((gauche - (largeur - droite)).abs() <= 2, "{dpi} {gauche} {droite}");
            assert!(g.nom.largeur() >= m.largeur_grande("RustPiz"));
            assert!(g.version.largeur() >= m.largeur(&version));
            assert!(g.nom.bas <= g.version.haut && !g.logo.intersecte(&g.nom));
            // Filets de 1 px autour des lignes, dans l'ordre.
            for f in g.filets {
                assert_eq!(f.hauteur(), echelle(1, dpi).max(1));
            }
            assert!(g.filets[0].haut >= g.logo.bas.max(g.version.bas));
            for (i, (l, v)) in LIGNES_A_PROPOS.iter().enumerate() {
                assert_eq!(g.lignes[i].haut, g.filets[i].bas);
                assert_eq!(g.filets[i + 1].haut, g.lignes[i].bas);
                assert!(g.lignes[i].hauteur() >= m.ligne());
                assert!(m.largeur(l) + m.largeur(v) + echelle(24, dpi) <= g.lignes[i].largeur());
            }
            assert_eq!(g.hauteur, g.filets[2].bas);
        }
        assert_eq!(texte_version("0.7.1"), "Version 0.7.1");
        // Aucune adresse électronique ni « Licensed to ».
        for (l, v) in LIGNES_A_PROPOS {
            assert!(!v.contains('@') && !l.contains("Licensed"));
        }
    }

    #[test]
    fn liens_centres_et_focusables() {
        let m = Estimation { dpi: 120, car: 7.0 };
        let d = disposition(&m, "");
        let els = elements(Section::APropos, d.page, 120, &m, &ctx(""), d.densite);
        let liens: Vec<&Element> = els.iter().filter(|e| e.genre == Genre::Lien).collect();
        assert_eq!(liens.len(), 4);
        // Journal des modifications en premier : sous la ligne Copyright
        // (dans l'en-tête), avant le libellé du chemin, sans chevauchement.
        let journal = liens[0];
        assert_eq!((journal.id, journal.texte.as_str()), (ID_LIEN_JOURNAL, TEXTE_LIEN_JOURNAL));
        assert_eq!(journal.rect.gauche, d.page.gauche);
        let entete = els.iter().find(|e| e.id == ID_APROPOS).expect("en-tête");
        let version = texte_version(env!("CARGO_PKG_VERSION"));
        let g = geometrie_a_propos(
            d.page.largeur(),
            120,
            m.ligne(),
            m.ligne_grande(),
            m.largeur_grande("RustPiz"),
            m.largeur(&version),
        );
        assert!(journal.rect.haut >= entete.rect.haut + g.lignes[1].bas);
        assert!(journal.rect.haut >= entete.rect.bas);
        let libelle = els.iter().find(|e| e.id == ID_LBL_CHEMIN).expect("libellé");
        assert!(journal.rect.bas <= libelle.rect.haut);
        assert!(els.iter().filter(|e| e.id != journal.id).all(|e| !e.rect.intersecte(&journal.rect)));
        let liens = &liens[1..];
        // « Copier le chemin » d'abord (tabulation), aligné à gauche sous le chemin.
        assert_eq!((liens[0].id, liens[0].texte.as_str()), (ID_LIEN_COPIER, TEXTE_LIEN_COPIER));
        assert_eq!(liens[0].rect.gauche, d.page.gauche);
        let chemin = els.iter().find(|e| e.id == ID_CHEMIN_EXE).expect("chemin");
        assert!(liens[0].rect.haut >= chemin.rect.bas);
        assert_eq!(liens[1].texte, "GitHub");
        assert_eq!(liens[2].texte, "Licence GPL-3");
        assert!(liens[1].rect.droite < liens[2].rect.gauche);
        assert!(liens[1].rect.haut >= liens[0].rect.bas);
        let centre = (liens[1].rect.gauche + liens[2].rect.droite) / 2;
        assert!((centre - (d.page.gauche + d.page.droite) / 2).abs() <= 2);
        // Libellé puis chemin sous l'en-tête.
        let libelle = els.iter().find(|e| e.id == ID_LBL_CHEMIN).expect("libellé");
        assert_eq!(libelle.texte, TEXTE_LBL_CHEMIN);
        assert!(libelle.rect.haut >= els[0].rect.bas && chemin.rect.haut >= libelle.rect.bas);
        assert_eq!(chemin.texte, CHEMIN_TYPE);
    }

    /// Lignes d'un texte de chemin (jointes par CR LF).
    fn lignes_de(texte: &str) -> Vec<&str> {
        texte.split("\r\n").collect()
    }

    #[test]
    fn coupe_de_chemin() {
        let m = Estimation { dpi: 96, car: 7.0 };
        // Court : une seule ligne.
        assert_eq!(couper_chemin(r"C:\a\b.exe", 500, &m), vec![r"C:\a\b.exe".to_string()]);
        // Vide : aucune ligne.
        assert!(couper_chemin("", 500, &m).is_empty());
        // Coupure après le dernier séparateur qui laisse au moins le tiers.
        let chemin = r"C:\Users\Utilisateur\Documents\Projets\rustpiz.exe";
        let l = couper_chemin(chemin, 7 * 30, &m);
        assert_eq!(l.concat(), chemin);
        assert_eq!(l[0], r"C:\Users\Utilisateur\");
        // Séparateur trop tôt (moins du tiers) : coupure au caractère.
        let chemin = r"C:\aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.exe";
        let l = couper_chemin(chemin, 7 * 20, &m);
        assert_eq!(l[0].chars().count(), 20);
        assert_eq!(l.concat(), chemin);
        // Sans séparateur : au caractère.
        let sans = "a".repeat(95);
        let l = couper_chemin(&sans, 7 * 10, &m);
        assert_eq!(l.len(), 10);
        assert!(l.iter().take(9).all(|x| x.len() == 10));
        // Barre oblique acceptée comme séparateur.
        let l = couper_chemin("C:/abcdefghij/klmnopqrst/uv.exe", 7 * 16, &m);
        assert_eq!(l[0], "C:/abcdefghij/");
        // Largeur minuscule (ou négative) : un caractère par ligne, terminé.
        for largeur in [0, 1, -5] {
            let l = couper_chemin(r"C:\é😀x", largeur, &m);
            assert_eq!(l, vec!["C", ":", "\\", "é", "😀", "x"]);
        }
    }

    #[test]
    fn coupe_de_chemin_largeur_respectee() {
        let chemins = [
            format!(r"C:\{}\RustPiz.exe", "dossier très long\\".repeat(20)),
            format!(r"\\serveur\partage\{}.exe", "😀é".repeat(150)),
            "x".repeat(400),
        ];
        for dpi in [96, 120, 144, 168] {
            for car in [6.0f32, 7.0, 8.0] {
                let m = Estimation { dpi, car };
                for largeur in [echelle(40, dpi), echelle(300, dpi), echelle(560, dpi)] {
                    for c in &chemins {
                        let l = couper_chemin(c, largeur, &m);
                        assert_eq!(l.concat(), *c, "{dpi} {car}");
                        for ligne in &l {
                            assert!(!ligne.is_empty());
                            assert!(m.largeur(ligne) <= largeur || ligne.chars().count() == 1, "{dpi} {car} {largeur} {ligne}");
                        }
                        // Gloutonne : une ligne (sauf la dernière) ne tient pas
                        // avec le caractère suivant.
                        for (i, ligne) in l.iter().enumerate().take(l.len().saturating_sub(1)) {
                            let suivant = l[i + 1].chars().next().map(String::from).unwrap_or_default();
                            let separateur = ligne.ends_with('\\') || ligne.ends_with('/');
                            assert!(separateur || m.largeur(&(ligne.clone() + &suivant)) > largeur, "{dpi} {ligne}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_propos_chemin_long() {
        // Chemin de 400 caractères : tout dans la page (fixe ou défilante),
        // sans chevauchement, ni sur le message ni sur le pied, lignes entières.
        let long = format!(r"C:\{}\RustPiz.exe", "Répertoire & sous-dossier\\".repeat(15));
        let chemin: String = long.chars().take(400).collect();
        assert_eq!(chemin.chars().count(), 400);
        let contexte = Contexte { etat_effets: ETAT_EFFETS_LONG, chemin_exe: &chemin };
        let mut vus = std::collections::HashSet::new();
        for car in [6.0f32, 7.0] {
            for ec in ecrans() {
                let m = Estimation { dpi: ec.dpi, car };
                let mut mes = mesures(&m);
                mes.hauteur_client_max = ec.zone.hauteur() - cadre(ec.dpi).1;
                for mes in [mesures(&m), mes] {
                    let d = disposer(mes, &m, &contexte);
                    vus.insert((d.densite == Densite::Compacte, d.defilement.is_some()));
                    let virt = d.page_virtuelle();
                    for s in Section::TOUTES {
                        let els = elements(s, virt, ec.dpi, &m, &contexte, d.densite);
                        for (i, a) in els.iter().enumerate() {
                            assert!(virt.englobe(&a.rect), "{} {s:?} {}", ec.nom, a.id);
                            if d.defilement.is_none() {
                                assert!(d.page.englobe(&a.rect), "{} {}", ec.nom, a.id);
                                assert!(!a.rect.intersecte(&d.message) && !a.rect.intersecte(&d.pied));
                            }
                            for b in &els[i + 1..] {
                                assert!(!a.rect.intersecte(&b.rect), "{} {} / {}", ec.nom, a.id, b.id);
                            }
                        }
                        let h = hauteur_section(s, virt, ec.dpi, &m, &contexte, d.densite);
                        assert!(h <= d.hauteur_virtuelle, "{}", ec.nom);
                    }
                    let els = elements(Section::APropos, virt, ec.dpi, &m, &contexte, d.densite);
                    let e = els.iter().find(|e| e.id == ID_CHEMIN_EXE).expect("chemin");
                    let lignes = lignes_de(&e.texte);
                    assert_eq!(lignes.concat(), chemin);
                    // Marge de sécurité : le contrôle ne recoupe aucune ligne.
                    let utile = e.rect.largeur() - echelle(MARGE_CHEMIN, ec.dpi);
                    for l in &lignes {
                        assert!(m.largeur(l) <= utile, "{} {l}", ec.nom);
                    }
                    assert!(e.rect.hauteur() >= lignes.len() as i32 * m.ligne(), "{}", ec.nom);
                    assert!(lignes.len() > 1);
                }
            }
        }
        // Les trois dispositions ont été couvertes.
        for attendu in [(false, false), (true, false), (true, true)] {
            assert!(vus.contains(&attendu), "{attendu:?} non couverte : {vus:?}");
        }
    }

    /// Texte exact de la note, et hauteur réservée suffisante à tous les DPI.
    #[test]
    fn note_lancer_au_demarrage() {
        assert_eq!(
            TEXTE_NOTE_LANCER,
            "Si cette case est cochée, RustPiz démarrera automatiquement au démarrage de Windows. \
             Sinon, il faudra le lancer manuellement pour profiter de ses avantages."
        );
        for dpi in DPIS {
            for car in [6.0f32, 7.0, 8.0] {
                let m = Estimation { dpi, car };
                let d = disposition(&m, "");
                let els = elements(Section::Options, d.page, dpi, &m, &ctx(""), d.densite);
                let note = els.iter().find(|e| e.id == ID_NOTE_LANCER).expect("note");
                assert_eq!(note.texte, TEXTE_NOTE_LANCER);
                let requise = m.hauteur(TEXTE_NOTE_LANCER, note.rect.largeur() - echelle(4, dpi));
                assert!(note.rect.hauteur() >= requise && d.page.englobe(&note.rect), "{dpi} {car}");
            }
        }
    }

    #[test]
    fn bascules_largeur() {
        assert_eq!(
            largeur_bascule(Genre::Interrupteur, 100, 96),
            RETRAIT_BASCULE * 2 + LARGEUR_PILULE + ECART_PILULE + 100
        );
        assert_eq!(largeur_bascule(Genre::Case, 100, 96), RETRAIT_BASCULE * 2 + COTE_CASE + ECART_CASE + 100);
    }

    /// Écran de test : définition, DPI, zone de travail (pixels physiques).
    struct Ecran {
        nom: &'static str,
        dpi: u32,
        zone: Rect,
    }

    /// Barre des tâches de Windows 11 : 48 px logiques en bas.
    fn ecran(nom: &'static str, largeur: i32, hauteur: i32, dpi: u32) -> Ecran {
        Ecran { nom, dpi, zone: Rect::new(0, 0, largeur, hauteur - echelle(48, dpi)) }
    }

    fn ecrans() -> Vec<Ecran> {
        vec![
            ecran("1366x768 125 %", 1366, 768, 120),
            ecran("1920x1080 175 %", 1920, 1080, 168),
            ecran("1920x1200 200 %", 1920, 1200, 192),
            ecran("1366x768 150 %", 1366, 768, 144),
            ecran("1920x1080 100 %", 1920, 1080, 96),
            ecran("1920x1080 125 %", 1920, 1080, 120),
            ecran("1920x1080 150 %", 1920, 1080, 144),
        ]
    }

    /// Cadre de la fenêtre (bordures + barre de titre, prudent) : largeur
    /// et hauteur ajoutées à la zone cliente.
    fn cadre(dpi: u32) -> (i32, i32) {
        (echelle(16, dpi), echelle(39, dpi))
    }

    /// Les 7 écrans : la fenêtre entière tient dans la zone de travail, le
    /// pied (Tester / Valider / Fermer) est visible, chaque contrôle est soit
    /// dans la page fixe, soit atteignable par défilement de la page seule.
    #[test]
    fn petits_ecrans() {
        for car in [6.0f32, 7.0] {
            for ec in ecrans() {
                let m = Estimation { dpi: ec.dpi, car };
                let (cl, ch) = cadre(ec.dpi);
                let mut mes = mesures(&m);
                mes.hauteur_client_max = ec.zone.hauteur() - ch;
                let d = disposer(mes, &m, &ctx(ETAT_EFFETS_LONG));
                let (fl, fh) = (d.client.largeur() + cl, d.client.hauteur() + ch);
                let (x, y) = placer(ec.zone, fl, fh);
                let fenetre = Rect::new(x, y, x + fl, y + fh);
                if car == 7.0 {
                    println!(
                        "{} : client {}x{} (fenêtre {}x{}), densité {:?}, défilement {}, page {} / contenu {}",
                        ec.nom,
                        d.client.largeur(),
                        d.client.hauteur(),
                        fl,
                        fh,
                        d.densite,
                        d.defilement.is_some(),
                        d.page.hauteur(),
                        d.hauteur_virtuelle
                    );
                }
                assert!(ec.zone.englobe(&fenetre), "{} {car} : {fenetre:?} hors de {:?}", ec.nom, ec.zone);
                // Pied, boutons, message : dans le client, sous la page.
                for b in d.boutons {
                    assert!(d.pied.englobe(&b) && d.client.englobe(&b), "{}", ec.nom);
                }
                assert!(d.boutons[BOUTON_TESTER].gauche >= d.barre.droite);
                assert!(d.boutons[BOUTON_FERMER].droite <= d.client.droite);
                assert!(d.page.bas <= d.message.haut && d.message.bas <= d.filet_pied.haut);
                // Colonne de gauche : toutes les entrées dans le client.
                for r in d.entrees {
                    assert!(r.haut >= d.entete.bas && r.bas <= d.client.hauteur(), "{}", ec.nom);
                }
                // Contenu : dans la page (fixe) ou dans la page virtuelle
                // (défilante), sans chevauchement du titre.
                let virt = d.page_virtuelle();
                for s in Section::TOUTES {
                    let els = elements(s, virt, ec.dpi, &m, &ctx(ETAT_EFFETS_LONG), d.densite);
                    for e in &els {
                        assert!(virt.englobe(&e.rect), "{} {car} {s:?} {}", ec.nom, e.id);
                        assert!(e.rect.haut >= d.filet_titre.bas);
                        if d.defilement.is_none() {
                            assert!(d.page.englobe(&e.rect), "{} {car} {}", ec.nom, e.id);
                        }
                    }
                    let h = hauteur_section(s, virt, ec.dpi, &m, &ctx(ETAT_EFFETS_LONG), d.densite);
                    assert!(h <= d.hauteur_virtuelle, "{}", ec.nom);
                }
                if let Some(barre) = d.defilement {
                    assert!(d.densite == Densite::Compacte);
                    assert!(barre.gauche >= d.page.droite && barre.droite <= d.client.droite);
                    assert!(d.hauteur_virtuelle > d.page.hauteur());
                }
            }
        }
        // Écrans confortables : disposition normale inchangée.
        for (nom, dpi) in [("1920x1080 100 %", 96), ("1920x1080 125 %", 120)] {
            let ec = ecran(nom, 1920, 1080, dpi);
            let m = Estimation { dpi, car: 7.0 };
            let mut mes = mesures(&m);
            mes.hauteur_client_max = ec.zone.hauteur() - cadre(dpi).1;
            let d = disposer(mes, &m, &ctx(ETAT_EFFETS_LONG));
            assert_eq!(d.densite, Densite::Normale, "{nom}");
            assert!(d.defilement.is_none());
            assert_eq!(d, disposition(&m, ETAT_EFFETS_LONG));
        }
        // 1920 x 1080 à 150 % tient sans défilement en densité compacte ;
        // les écrans plus bas défilent.
        let ec = ecran("1920x1080 150 %", 1920, 1080, 144);
        let m = Estimation { dpi: ec.dpi, car: 7.0 };
        let mut mes = mesures(&m);
        mes.hauteur_client_max = ec.zone.hauteur() - cadre(ec.dpi).1;
        let d = disposer(mes, &m, &ctx(ETAT_EFFETS_LONG));
        assert_eq!(d.densite, Densite::Compacte);
        assert!(d.defilement.is_none());
        for ec in ecrans().into_iter().take(4) {
            let m = Estimation { dpi: ec.dpi, car: 7.0 };
            let mut mes = mesures(&m);
            mes.hauteur_client_max = ec.zone.hauteur() - cadre(ec.dpi).1;
            let d = disposer(mes, &m, &ctx(ETAT_EFFETS_LONG));
            assert_eq!(d.densite, Densite::Compacte, "{}", ec.nom);
            assert!(d.defilement.is_some(), "{}", ec.nom);
        }
    }

    /// Effets perso (v0.9.0) : boutons sous la liste, dans l'ordre, sans
    /// chevauchement, sur une ligne en disposition nominale ; note puis état
    /// en dessous ; la section n'agrandit pas la fenêtre nominale.
    #[test]
    fn boutons_effets_perso() {
        for dpi in DPIS {
            for car in [6.0f32, 7.0, 8.0] {
                let m = Estimation { dpi, car };
                for densite in [Densite::Normale, Densite::Compacte] {
                    let mut mes = mesures(&m);
                    mes.densite = densite;
                    let d = disposer(mes, &m, &ctx(ETAT_EFFETS_LONG));
                    let virt = d.page_virtuelle();
                    let els = elements(Section::Effets, virt, dpi, &m, &ctx(ETAT_EFFETS_LONG), densite);
                    let r = |id| els.iter().find(|e| e.id == id).map(|e| e.rect).expect("élément");
                    let liste = r(ID_CB_EFFET);
                    let boutons: Vec<Rect> = BOUTONS_EFFETS.iter().map(|id| r(*id)).collect();
                    for (b, texte) in boutons.iter().zip(TEXTES_BOUTONS_EFFETS) {
                        assert!(b.haut >= liste.bas, "{dpi} {car}");
                        assert!(b.largeur() >= m.largeur(texte) + echelle(16, dpi), "{dpi} {car}");
                        assert!(virt.englobe(b));
                    }
                    assert!(!boutons[0].intersecte(&boutons[1]));
                    let note = r(ID_NOTE_EFFETS_PERSO);
                    assert!(note.haut >= boutons.iter().map(|b| b.bas).max().unwrap_or(0));
                    assert!(r(ID_ETAT_EFFETS).haut >= note.bas);
                    let requise = m.hauteur(TEXTE_NOTE_EFFETS_PERSO, note.largeur() - echelle(4, dpi));
                    assert!(note.hauteur() >= requise, "{dpi} {car}");
                }
            }
        }
        let m = Estimation { dpi: 96, car: 7.0 };
        let d = disposition(&m, ETAT_EFFETS_LONG);
        let els = elements(Section::Effets, d.page, 96, &m, &ctx(ETAT_EFFETS_LONG), d.densite);
        let boutons: Vec<&Element> = els.iter().filter(|e| e.genre == Genre::Bouton).collect();
        assert_eq!(boutons.iter().map(|e| e.id).collect::<Vec<_>>(), BOUTONS_EFFETS);
        assert_eq!(boutons[0].rect.haut, boutons[1].rect.haut);
        assert!(boutons[0].rect.droite < boutons[1].rect.gauche);
        assert_eq!(boutons[0].rect.gauche, d.page.gauche);
        let h = hauteur_section(Section::Effets, d.page, 96, &m, &ctx(ETAT_EFFETS_LONG), d.densite);
        assert!(h <= d.page.hauteur(), "{h} > {}", d.page.hauteur());
        assert!(TEXTE_NOTE_EFFETS_PERSO.contains("dépôt GitHub") && TEXTE_NOTE_EFFETS_PERSO.contains("dossier docs"));
        assert!(TEXTE_NOTE_EFFETS_PERSO.contains("glisser"));
        // Aucun chemin local trompeur (la doc n'est pas livrée avec l'exe).
        assert!(!TEXTE_NOTE_EFFETS_PERSO.contains(".md") && !TEXTE_NOTE_EFFETS_PERSO.contains('/'));
    }

    /// Sélecteur de couleur (v0.8.3) : tailles fixes au DPI, alignements,
    /// boutons entiers, rien hors de la page, à tous les DPI et densités.
    #[test]
    fn selecteur_de_couleur() {
        for dpi in DPIS {
            for car in [6.0f32, 7.0, 8.0] {
                let m = Estimation { dpi, car };
                for densite in [Densite::Normale, Densite::Compacte] {
                    let mut mes = mesures(&m);
                    mes.densite = densite;
                    let d = disposer(mes, &m, &ctx(""));
                    let virt = d.page_virtuelle();
                    let els = elements(Section::Options, virt, dpi, &m, &ctx(""), densite);
                    let r = |id| els.iter().find(|e| e.id == id).map(|e| e.rect).expect("élément");
                    let roue = r(ID_ROUE_ACCENT);
                    assert_eq!(roue.largeur(), roue.hauteur());
                    assert_eq!(roue.largeur(), echelle(DIAMETRE_ROUE, dpi) + 2 * echelle(MARGE_FOCUS, dpi));
                    let barre = r(ID_VALEUR_ACCENT);
                    assert_eq!((barre.haut, barre.bas), (roue.haut, roue.bas));
                    assert!(barre.gauche > roue.droite);
                    let hex = r(ID_ED_HEX);
                    let apercu = r(ID_APERCU_ACCENT);
                    let grille = r(ID_FAVORIS);
                    assert!(hex.gauche > barre.droite && apercu.gauche > hex.droite);
                    assert_eq!(grille.gauche, hex.gauche);
                    assert_eq!((grille.largeur(), grille.hauteur()), taille_grille(dpi));
                    // Place pour « #RRGGBB » dans le champ et pour le texte de l'aperçu.
                    let z = zone_saisie(hex, m.ligne(), dpi);
                    assert!(m.largeur("#WWWWWW") <= z.largeur(), "{dpi} {car}");
                    // (estimation prudente de 7 px/caractère au plus, comme les
                    // autres tests de troncature ; au-delà : points de suspension).
                    if car <= 7.0 {
                        assert!(m.largeur("Couleur personnalisée") + echelle(40, dpi) <= apercu.largeur(), "{dpi} {car}");
                    }
                    // Boutons sous la roue et la grille, dans l'ordre, sans chevauchement.
                    let boutons: Vec<Rect> = BOUTONS_ACCENT.iter().map(|id| r(*id)).collect();
                    for b in &boutons {
                        assert!(b.haut >= roue.bas.max(grille.bas), "{dpi} {car}");
                    }
                    assert!(r(ID_CASE_LANCER).haut >= boutons.iter().map(|b| b.bas).max().unwrap_or(0));
                    assert!(r(ID_LBL_ACCENT).bas <= roue.haut && r(ID_NOTE_MODE).bas <= r(ID_LBL_ACCENT).haut);
                }
            }
        }
        // Disposition nominale (96 DPI, 7 px/caractère) : boutons sur une ligne.
        let m = Estimation { dpi: 96, car: 7.0 };
        let d = disposition(&m, "");
        let els = elements(Section::Options, d.page, 96, &m, &ctx(""), d.densite);
        let hauts: Vec<i32> =
            els.iter().filter(|e| BOUTONS_ACCENT.contains(&e.id)).map(|e| e.rect.haut).collect();
        assert_eq!(hauts.len(), 3);
        assert!(hauts.iter().all(|h| *h == hauts[0]));
        // La section Options n'agrandit pas la fenêtre nominale.
        let h = hauteur_section(Section::Options, d.page, 96, &m, &ctx(""), d.densite);
        assert!(h <= d.page.hauteur(), "{h} > {}", d.page.hauteur());
    }
}
