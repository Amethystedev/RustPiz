//! Effets d'exemple et gabarits (module pur).
//!
//! Les trois exemples sont les fichiers de `exemples-effets/` du dépôt
//! RustPiz, inclus à la compilation (source unique : aucun texte dupliqué).
//! Les gabarits servent de point de départ à un éditeur.

use crate::ecrivain::{self, ErreurEcriture};
use crate::paquet::Paquet;

/// Effet d'exemple : textes de ses fichiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exemple {
    /// Identifiant (`id` du manifeste).
    pub id: &'static str,
    /// Texte de `effet.toml`.
    pub effet_toml: &'static str,
    /// Texte de `shader.hlsl` (`None` : effet de composition).
    pub shader: Option<&'static str>,
}

impl Exemple {
    /// Contenu du paquet (sans aperçu ni LISEZMOI).
    pub fn paquet(&self) -> Paquet {
        Paquet {
            effet_toml: self.effet_toml.to_string(),
            shader: self.shader.map(str::to_string),
            apercu: None,
            lisezmoi: None,
        }
    }

    /// Octets d'un `.rpfx` de l'exemple (écrivain de la bibliothèque ; pas
    /// identiques à ceux de `construire.py`, qui compresse avec zlib).
    pub fn ecrire_rpfx(&self) -> Result<Vec<u8>, ErreurEcriture> {
        ecrivain::ecrire(&self.paquet())
    }
}

/// « Rebond » : sans shader (échelle et opacité).
pub const REBOND: Exemple = Exemple {
    id: "rebond",
    effet_toml: include_str!("../../../exemples-effets/rebond/effet.toml"),
    shader: None,
};

/// « Vague » : avec shader (ondulation pilotée par p0 et p1).
pub const VAGUE: Exemple = Exemple {
    id: "vague",
    effet_toml: include_str!("../../../exemples-effets/vague/effet.toml"),
    shader: Some(include_str!("../../../exemples-effets/vague/shader.hlsl")),
};

/// « Dissolution » : avec shader (bruit fractal et liseré coloré).
pub const DISSOLUTION: Exemple = Exemple {
    id: "dissolution",
    effet_toml: include_str!("../../../exemples-effets/dissolution/effet.toml"),
    shader: Some(include_str!(
        "../../../exemples-effets/dissolution/shader.hlsl"
    )),
};

/// Les trois exemples.
pub const TOUS: [Exemple; 3] = [REBOND, VAGUE, DISSOLUTION];

/// Gabarit de `shader.hlsl` : un fondu à compléter, accepté tel quel par
/// le vérificateur. Contrat rappelé en commentaire (ASCII seulement, comme
/// tout le shader ; voir `docs/format-rpfx.md`, section 3).
pub const GABARIT_SHADER: &str = "\
// Gabarit pour un effet RustPiz (format 1), a completer.
//
// Fonction imposee, definie une seule fois :
//   float4 effet(float2 uv, float2 px)
// uv : point de la fenetre (image capturee), coordonnees normalisees (0 a 1) ;
// px : le meme point en pixels de cette image (0 a taille_image).
// Renvoyer une couleur en alpha PREMULTIPLIE : fenetre intacte quand
// progression vaut 0, entierement transparente quand elle vaut 1.
// La chronologie decrit la FERMETURE ; une ouverture la joue a rebours.
//
// Variables : progression (0 a 1, selon courbe_progression), graine
// (0 a 1), taille_image, taille_cible, marge (pixels), rayon, sens,
// opacite, et les pistes : tl_decalage (pixels), tl_echelle, tl_centre
// (pixels), tl_rotation (radians, sens horaire), tl_t (temps normalise
// de fermeture), tl_p0 (= p0, p1, p2, p3), tl_p1 (= p4, p5, p6, p7).
// Fonctions : lire(uv), lire_transforme(px) (image deplacee, tournee et
// mise a l echelle par les pistes), masque_coins(px), h21(p), bruit(p),
// fbm(p), remap(x, a, b).
//
// Interdits : preprocesseur, guillemets et apostrophes, caracteres non
// ASCII, ressources et registres, while, do, goto ; chaque boucle for
// doit etre precedee de [unroll(N)] avec N de 1 a 64 et avoir la forme
// for (int k = 0; k < L; k++) ; constantes globales declarees static.
float4 effet(float2 uv, float2 px)
{
    // Image de la fenetre transformee par les pistes standard.
    float4 c = lire_transforme(px);
    // Fondu lineaire : remplacez-le par votre effet.
    return c * (1.0 - saturate(progression));
}
";

/// Gabarit de `effet.toml` à utiliser avec [`GABARIT_SHADER`] (valide tel
/// quel ; changer `id`, `nom` et `auteur`).
pub const GABARIT_MANIFESTE_SHADER: &str = r#"format = 1
id = "mon_effet"
nom = "Mon effet"
auteur = "Moi"
version = "1.0.0"
licence = "CC0-1.0"
description = "Effet créé à partir du gabarit."
duree_ms = 500
marge = 0
courbe_progression = "lineaire"

[pistes.p0]
images = [ { t = 0, v = 0 }, { t = 1, v = 1 } ]
"#;

/// Gabarit de `effet.toml` sans shader (fondu avec léger rétrécissement ;
/// valide tel quel).
pub const GABARIT_MANIFESTE_COMPOSITION: &str = r#"format = 1
id = "mon_effet"
nom = "Mon effet"
auteur = "Moi"
version = "1.0.0"
licence = "CC0-1.0"
description = "Effet créé à partir du gabarit."
duree_ms = 300

[pistes.opacite]
images = [ { t = 0, v = 1 }, { t = 1, v = 0, interp = "entree" } ]

[pistes.echelle]
images = [ { t = 0, v = 1 }, { t = 1, v = 0.9, interp = "sortie" } ]
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{hlsl, manifeste, validation};

    #[test]
    fn exemples_valides_et_identiques_aux_paquets() {
        let paquets: [&[u8]; 3] = [
            include_bytes!("../../../exemples-effets/rebond.rpfx"),
            include_bytes!("../../../exemples-effets/vague.rpfx"),
            include_bytes!("../../../exemples-effets/dissolution.rpfx"),
        ];
        for (ex, octets) in TOUS.iter().zip(paquets) {
            // Les .rpfx fournis contiennent exactement ces textes.
            let lu = crate::paquet::lire(octets).expect("paquet");
            assert_eq!(lu, ex.paquet(), "{}", ex.id);
            let v = validation::analyser(octets).expect("valide");
            assert_eq!(v.manifeste.id().as_str(), ex.id);
            assert_eq!(v.shader.is_some(), ex.shader.is_some());
            // Aller-retour par l'écrivain : même validation.
            let reecrit = ex.ecrire_rpfx().expect("écriture");
            assert_eq!(validation::analyser(&reecrit).expect("relu"), v);
            assert_eq!(crate::paquet::lire(&reecrit).expect("relu"), lu);
        }
    }

    #[test]
    fn gabarits_valides() {
        let s = hlsl::verifier(GABARIT_SHADER).expect("gabarit shader");
        assert!(hlsl::composer(&s).contains("float4 effet(float2 uv, float2 px)"));
        manifeste::analyser(GABARIT_MANIFESTE_SHADER, true).expect("manifeste shader");
        manifeste::analyser(GABARIT_MANIFESTE_COMPOSITION, false).expect("manifeste composition");
        let p = Paquet {
            effet_toml: GABARIT_MANIFESTE_SHADER.to_string(),
            shader: Some(GABARIT_SHADER.to_string()),
            ..Paquet::default()
        };
        crate::ecrire(&p).expect("paquet gabarit");
    }
}
