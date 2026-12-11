//! Sections du menu latéral de la fenêtre de paramètres et liens de la
//! section « À propos » (v0.7.0, logique pure).

use super::icones::Icone;
use crate::traduction::t;

/// Section affichée dans la zone de contenu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Transparence,
    Jelly,
    Effets,
    Barre,
    Miniatures,
    Options,
    APropos,
}

/// Groupe d'entrées de la colonne de gauche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Groupe {
    /// Groupe du haut (réglages, ordre des anciens onglets).
    Haut,
    /// Groupe collé au bas de la colonne (« Options », « À propos »).
    Bas,
}

impl Section {
    /// Toutes les sections, dans l'ordre du menu (haut puis bas).
    pub const TOUTES: [Section; 7] = [
        Section::Transparence,
        Section::Jelly,
        Section::Effets,
        Section::Barre,
        Section::Miniatures,
        Section::Options,
        Section::APropos,
    ];

    /// Position dans [`Section::TOUTES`].
    pub fn index(self) -> usize {
        match self {
            Section::Transparence => 0,
            Section::Jelly => 1,
            Section::Effets => 2,
            Section::Barre => 3,
            Section::Miniatures => 4,
            Section::Options => 5,
            Section::APropos => 6,
        }
    }

    /// Section à la position `index`.
    pub fn depuis_index(index: usize) -> Option<Section> {
        Self::TOUTES.get(index).copied()
    }

    /// Libellé de l'entrée de menu, repris comme titre de la section.
    pub fn libelle(self) -> String {
        t(match self {
            Section::Transparence => "section.transparence",
            Section::Jelly => "section.jelly",
            Section::Effets => "section.effets",
            Section::Barre => "section.barre",
            Section::Miniatures => "section.miniatures",
            Section::Options => "section.options",
            Section::APropos => "section.apropos",
        })
    }

    /// Groupe de l'entrée dans la colonne.
    pub fn groupe(self) -> Groupe {
        match self {
            Section::Options | Section::APropos => Groupe::Bas,
            _ => Groupe::Haut,
        }
    }

    /// Icône de l'entrée.
    pub fn icone(self) -> Icone {
        match self {
            Section::Transparence => Icone::Transparence,
            Section::Jelly => Icone::Jelly,
            Section::Effets => Icone::Effets,
            Section::Barre => Icone::Barre,
            Section::Miniatures => Icone::Miniatures,
            Section::Options => Icone::Options,
            Section::APropos => Icone::APropos,
        }
    }

    /// Section suivante (flèche Bas), `None` après la dernière (pas de bouclage).
    pub fn suivante(self) -> Option<Section> {
        Self::depuis_index(self.index() + 1)
    }

    /// Section précédente (flèche Haut), `None` avant la première.
    pub fn precedente(self) -> Option<Section> {
        self.index().checked_sub(1).and_then(Self::depuis_index)
    }
}

/// Lien de la section « À propos » (URL constantes uniquement).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lien {
    GitHub,
    Licence,
}

impl Lien {
    /// Tous les liens, dans l'ordre d'affichage.
    pub const TOUS: [Lien; 2] = [Lien::GitHub, Lien::Licence];

    /// Adresse ouverte dans le navigateur par défaut.
    pub fn url(self) -> &'static str {
        match self {
            Lien::GitHub => "https://github.com/Amethystedev/RustPiz",
            Lien::Licence => "https://www.gnu.org/licenses/gpl-3.0.html",
        }
    }

    /// Texte du lien.
    pub fn libelle(self) -> String {
        match self {
            Lien::GitHub => "GitHub".to_string(),
            Lien::Licence => t("apropos.lien_licence"),
        }
    }
}

/// Anti-rebond de l'ouverture d'un lien : une nouvelle ouverture n'est
/// permise que `delai_ms` après la précédente (un double-clic, ou un clic
/// suivi d'Entrée, n'ouvre pas deux onglets). `derniere_ms` : instant de la
/// dernière ouverture (`None` : aucune). Horloge monotone en millisecondes.
pub fn ouverture_permise(maintenant_ms: u64, derniere_ms: Option<u64>, delai_ms: u64) -> bool {
    derniere_ms.is_none_or(|d| maintenant_ms.saturating_sub(d) >= delai_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_et_ordre() {
        let libelles: Vec<String> = Section::TOUTES.iter().map(|s| s.libelle()).collect();
        assert_eq!(
            libelles,
            [
                "Transparence",
                "Jelly",
                "Effets Ouverture/Fermeture",
                "Barre des tâches",
                "Miniatures",
                "Options",
                "À propos"
            ]
        );
        for (i, s) in Section::TOUTES.iter().enumerate() {
            assert_eq!(s.index(), i);
            assert_eq!(Section::depuis_index(i), Some(*s));
        }
        assert_eq!(Section::depuis_index(7), None);
        assert!(libelles.iter().all(|l| !l.starts_with("Param")));
    }

    #[test]
    fn groupes() {
        let bas: Vec<Section> =
            Section::TOUTES.iter().copied().filter(|s| s.groupe() == Groupe::Bas).collect();
        assert_eq!(bas, [Section::Options, Section::APropos]);
        // Groupe du haut d'abord, puis groupe du bas (contigus).
        let premier_bas = Section::TOUTES.iter().position(|s| s.groupe() == Groupe::Bas);
        assert_eq!(premier_bas, Some(5));
    }

    #[test]
    fn navigation_sans_bouclage() {
        assert_eq!(Section::Transparence.precedente(), None);
        assert_eq!(Section::Transparence.suivante(), Some(Section::Jelly));
        assert_eq!(Section::Miniatures.suivante(), Some(Section::Options));
        assert_eq!(Section::Options.precedente(), Some(Section::Miniatures));
        assert_eq!(Section::APropos.suivante(), None);
        assert_eq!(Section::APropos.precedente(), Some(Section::Options));
    }

    #[test]
    fn icones_distinctes() {
        for (i, a) in Section::TOUTES.iter().enumerate() {
            for b in &Section::TOUTES[i + 1..] {
                assert_ne!(a.icone(), b.icone());
            }
        }
    }

    #[test]
    fn liens_constants() {
        assert_eq!(Lien::GitHub.url(), "https://github.com/Amethystedev/RustPiz");
        assert_eq!(Lien::Licence.url(), "https://www.gnu.org/licenses/gpl-3.0.html");
        assert_eq!(Lien::GitHub.libelle(), "GitHub");
        assert_eq!(Lien::Licence.libelle(), "Licence GPL-3");
        for l in Lien::TOUS {
            assert!(l.url().starts_with("https://"));
            assert!(!l.url().contains('@'));
        }
    }

    #[test]
    fn anti_rebond_des_liens() {
        assert!(ouverture_permise(1000, None, 500));
        assert!(!ouverture_permise(1200, Some(1000), 500));
        assert!(ouverture_permise(1500, Some(1000), 500));
        // Horloge qui recule (impossible en monotone) : refus prudent.
        assert!(!ouverture_permise(900, Some(1000), 500));
    }
}
