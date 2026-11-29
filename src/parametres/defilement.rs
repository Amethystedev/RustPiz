//! Défilement de la page (v0.7.0, logique pure) : utilisé seulement quand
//! l'écran est trop bas pour la disposition compacte
//! (`Disposition::defilement`). Seule la PAGE défile : titre, message et
//! pied (Tester / Valider / Fermer) restent fixes.
//!
//! Les positions sont relatives au haut du contenu de la page (décalage 0 =
//! haut du contenu visible) : `vue` = hauteur visible, `contenu` = hauteur
//! du contenu de la section affichée.

use super::disposition::Rect;

/// Contrôle d'une page pour le calcul de la zone à rendre visible
/// (rectangle relatif au haut du contenu, ordre de tabulation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bloc {
    pub rect: Rect,
    /// Atteignable au clavier (Tab).
    pub focusable: bool,
}

/// Décalage maximal (0 si le contenu tient dans la vue).
pub fn maximum(vue: i32, contenu: i32) -> i32 {
    (contenu - vue.max(0)).max(0)
}

/// Décalage ramené dans `[0, maximum]`.
pub fn borner(decalage: i32, vue: i32, contenu: i32) -> i32 {
    decalage.clamp(0, maximum(vue, contenu))
}

/// Zone verticale `(haut, bas)` à rendre visible quand le contrôle
/// `index` reçoit le focus : le contrôle, le texte non focusable qui le
/// précède immédiatement (libellé passé à la ligne) et les textes non
/// focusables qui le suivent jusqu'au prochain contrôle focusable (aide,
/// note, état : ainsi tout le contenu est lisible au seul clavier). Si cette
/// zone est plus haute que `vue`, le contrôle lui-même passe en premier
/// (aligné en haut de la vue).
pub fn zone_a_montrer(blocs: &[Bloc], index: usize, vue: i32) -> Option<(i32, i32)> {
    let cible = blocs.get(index)?;
    let mut haut = cible.rect.haut;
    let mut bas = cible.rect.bas;
    if let Some(precedent) = index.checked_sub(1).and_then(|i| blocs.get(i)) {
        if !precedent.focusable {
            haut = haut.min(precedent.rect.haut);
        }
    }
    for suivant in blocs.iter().skip(index + 1) {
        if suivant.focusable {
            break;
        }
        bas = bas.max(suivant.rect.bas);
    }
    if bas - haut > vue {
        haut = cible.rect.haut;
        bas = haut + vue;
    }
    Some((haut, bas))
}

/// Décalage minimal (depuis `decalage`) qui rend la zone `(haut, bas)`
/// entièrement visible (le haut prime si elle est plus haute que la vue).
pub fn pour_montrer(decalage: i32, vue: i32, contenu: i32, zone: (i32, i32)) -> i32 {
    let (haut, bas) = zone;
    let d = if haut < decalage {
        haut
    } else if bas > decalage + vue {
        (bas - vue).min(haut)
    } else {
        decalage
    };
    borner(d, vue, contenu)
}

/// Mouvement signé d'un `wParam` de `WM_MOUSEWHEEL` (mot de poids fort :
/// 120 par cran, positif vers le haut, négatif vers le bas).
pub fn delta_molette(wparam: usize) -> i32 {
    ((wparam >> 16) & 0xFFFF) as u16 as i16 as i32
}

/// Vrai si l'appui de la touche `vk` (code virtuel) doit ramener le contrôle
/// focalisé dans la vue : toutes les touches (Tab compris) sauf les
/// modificatrices (Maj, Ctrl, Alt, Win, génériques ou gauche / droite) et
/// Impr. écran, qui ne doivent pas faire sauter une page défilée à la
/// molette. Les relâchements et les caractères ne sont jamais suivis (filtrés
/// par l'appelant).
pub fn touche_suit_focus(vk: usize) -> bool {
    // VK_SHIFT/CONTROL/MENU, VK_SNAPSHOT, VK_LWIN/RWIN, VK_LSHIFT..VK_RMENU.
    !matches!(vk, 0x10..=0x12 | 0x2C | 0x5B | 0x5C | 0xA0..=0xA5)
}

/// Décalage après un mouvement de molette `delta` (120 par cran, positif
/// vers le haut ; pavés tactiles : valeurs plus fines) ; `pas` = pixels par
/// cran.
pub fn apres_molette(decalage: i32, delta: i32, pas: i32, vue: i32, contenu: i32) -> i32 {
    let mouvement = (delta as i64 * pas as i64 / 120) as i32;
    borner(decalage - mouvement, vue, contenu)
}

/// Commande de la barre de défilement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Commande {
    LigneHaut,
    LigneBas,
    PageHaut,
    PageBas,
    Debut,
    Fin,
    /// Position absolue (glissement du curseur de la barre).
    Position(i32),
}

/// Décalage après une commande de la barre (`ligne` = pas d'une flèche).
pub fn apres_commande(decalage: i32, commande: Commande, ligne: i32, vue: i32, contenu: i32) -> i32 {
    let page = (vue - ligne).max(ligne);
    let d = match commande {
        Commande::LigneHaut => decalage - ligne,
        Commande::LigneBas => decalage + ligne,
        Commande::PageHaut => decalage - page,
        Commande::PageBas => decalage + page,
        Commande::Debut => 0,
        Commande::Fin => maximum(vue, contenu),
        Commande::Position(p) => p,
    };
    borner(d, vue, contenu)
}

/// Partie visible `(haut, bas)` d'un contrôle `r` (coordonnées clientes)
/// dans la vue `vue`, RELATIVE au contrôle ; `None` si entièrement visible
/// (aucune région nécessaire) ; `Some((0, 0))` si entièrement caché.
pub fn partie_visible(r: Rect, vue: Rect) -> Option<(i32, i32)> {
    if r.haut >= vue.haut && r.bas <= vue.bas {
        return None;
    }
    let haut = r.haut.max(vue.haut);
    let bas = r.bas.min(vue.bas);
    if bas <= haut {
        return Some((0, 0));
    }
    Some((haut - r.haut, bas - r.haut))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bloc(haut: i32, bas: i32, focusable: bool) -> Bloc {
        Bloc { rect: Rect::new(0, haut, 100, bas), focusable }
    }

    #[test]
    fn bornes() {
        assert_eq!(maximum(200, 150), 0);
        assert_eq!(maximum(200, 350), 150);
        assert_eq!(borner(-5, 200, 350), 0);
        assert_eq!(borner(500, 200, 350), 150);
        assert_eq!(borner(40, 200, 350), 40);
    }

    #[test]
    fn zone_avec_aides_et_libelle() {
        // libellé (non focusable), champ, aide, aide, interrupteur.
        let blocs = [
            bloc(0, 20, false),
            bloc(24, 56, true),
            bloc(60, 78, false),
            bloc(80, 110, false),
            bloc(120, 152, true),
        ];
        assert_eq!(zone_a_montrer(&blocs, 1, 300), Some((0, 110)));
        assert_eq!(zone_a_montrer(&blocs, 4, 300), Some((80, 152)));
        // Vue trop basse : le contrôle d'abord, aligné en haut.
        assert_eq!(zone_a_montrer(&blocs, 1, 50), Some((24, 74)));
        assert_eq!(zone_a_montrer(&blocs, 9, 50), None);
    }

    #[test]
    fn montrer_minimal() {
        // Déjà visible : rien ne bouge.
        assert_eq!(pour_montrer(40, 200, 500, (60, 120)), 40);
        // Au-dessus : aligné en haut.
        assert_eq!(pour_montrer(100, 200, 500, (60, 120)), 60);
        // En dessous : aligné en bas.
        assert_eq!(pour_montrer(0, 200, 500, (250, 320)), 120);
        // Plus haute que la vue : le haut prime.
        assert_eq!(pour_montrer(0, 100, 500, (250, 400)), 250);
        // Borné au maximum.
        assert_eq!(pour_montrer(0, 200, 300, (250, 320)), 100);
    }

    #[test]
    fn molette_et_commandes() {
        assert_eq!(apres_molette(100, 120, 48, 200, 500), 52);
        assert_eq!(apres_molette(100, -240, 48, 200, 500), 196);
        assert_eq!(apres_molette(10, 120, 48, 200, 500), 0);
        assert_eq!(apres_molette(290, -120, 48, 200, 500), 300);
        // Pavé tactile : petits deltas, petits mouvements.
        assert_eq!(apres_molette(100, 10, 48, 200, 500), 96);
        assert_eq!(apres_commande(100, Commande::LigneBas, 24, 200, 500), 124);
        assert_eq!(apres_commande(100, Commande::LigneHaut, 24, 200, 500), 76);
        assert_eq!(apres_commande(100, Commande::PageBas, 24, 200, 500), 276);
        assert_eq!(apres_commande(100, Commande::PageHaut, 24, 200, 500), 0);
        assert_eq!(apres_commande(100, Commande::Fin, 24, 200, 500), 300);
        assert_eq!(apres_commande(100, Commande::Debut, 24, 200, 500), 0);
        assert_eq!(apres_commande(0, Commande::Position(999), 24, 200, 500), 300);
        // Vue minuscule : la page avance au moins d'une ligne.
        assert_eq!(apres_commande(0, Commande::PageBas, 24, 10, 500), 24);
    }

    #[test]
    fn delta_signe_de_la_molette() {
        assert_eq!(delta_molette(120 << 16), 120);
        assert_eq!(delta_molette(0xFF88 << 16), -120);
        // Le mot bas (touches tenues : MK_*) est ignoré.
        assert_eq!(delta_molette((0xFF88 << 16) | 0x000C), -120);
        assert_eq!(delta_molette((10 << 16) | 0xFFFF), 10);
        assert_eq!(delta_molette(0), 0);
    }

    #[test]
    fn touches_qui_suivent_le_focus() {
        // Tab, Entrée, Espace, flèches, Début, F4, lettre.
        for vk in [0x09, 0x0D, 0x20, 0x25, 0x26, 0x27, 0x28, 0x24, 0x73, 0x41] {
            assert!(touche_suit_focus(vk), "{vk:#x}");
        }
        // Maj, Ctrl, Alt, Impr. écran, Win, variantes gauche / droite.
        for vk in [0x10, 0x11, 0x12, 0x2C, 0x5B, 0x5C, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5] {
            assert!(!touche_suit_focus(vk), "{vk:#x}");
        }
    }

    #[test]
    fn visibilite_des_controles() {
        let vue = Rect::new(0, 100, 500, 300);
        assert_eq!(partie_visible(Rect::new(0, 120, 50, 150), vue), None);
        assert_eq!(partie_visible(Rect::new(0, 90, 50, 130), vue), Some((10, 40)));
        assert_eq!(partie_visible(Rect::new(0, 280, 50, 320), vue), Some((0, 20)));
        assert_eq!(partie_visible(Rect::new(0, 300, 50, 330), vue), Some((0, 0)));
        assert_eq!(partie_visible(Rect::new(0, 40, 50, 100), vue), Some((0, 0)));
    }
}
