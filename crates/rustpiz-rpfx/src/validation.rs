//! Validation complète d'un paquet `.rpfx` (module pur) : archive,
//! manifeste, chronologie et shader. Aucune compilation ici (elle a lieu à
//! l'import, puis paresseusement au préchauffage).

use std::fmt;

use crate::hlsl::{self, ErreurHlsl};
use crate::manifeste::{self, ErreurManifeste};
use crate::modele::EffetValide;
use crate::paquet::{self, ErreurPaquet, Paquet};

/// Motif de refus d'un effet perso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurEffet {
    Paquet(ErreurPaquet),
    Manifeste(ErreurManifeste),
    Hlsl(ErreurHlsl),
}

impl From<ErreurPaquet> for ErreurEffet {
    fn from(e: ErreurPaquet) -> Self {
        ErreurEffet::Paquet(e)
    }
}

impl From<ErreurManifeste> for ErreurEffet {
    fn from(e: ErreurManifeste) -> Self {
        ErreurEffet::Manifeste(e)
    }
}

impl From<ErreurHlsl> for ErreurEffet {
    fn from(e: ErreurHlsl) -> Self {
        ErreurEffet::Hlsl(e)
    }
}

impl fmt::Display for ErreurEffet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErreurEffet::Paquet(e) => write!(f, "paquet : {e}"),
            ErreurEffet::Manifeste(e) => write!(f, "{e}"),
            ErreurEffet::Hlsl(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ErreurEffet {}

/// Lit et valide entièrement les octets d'un fichier `.rpfx`.
pub fn analyser(octets: &[u8]) -> Result<EffetValide, ErreurEffet> {
    let paquet = paquet::lire(octets)?;
    valider_lu(&paquet)
}

/// Valide le contenu d'un paquet AVANT écriture (même règles que la
/// lecture d'un `.rpfx` : bornes des entrées, aperçu PNG, manifeste,
/// shader). Utilisé par l'écrivain et par un éditeur.
pub fn valider_contenu(contenu: &Paquet) -> Result<EffetValide, ErreurEffet> {
    paquet::verifier_contenu(contenu)?;
    valider_lu(contenu)
}

/// Étapes de validation qui suivent la lecture de l'archive.
fn valider_lu(paquet: &Paquet) -> Result<EffetValide, ErreurEffet> {
    let (manifeste, chronologie) =
        manifeste::analyser(&paquet.effet_toml, paquet.shader.is_some())?;
    let shader = match &paquet.shader {
        Some(source) => Some(hlsl::verifier(source)?),
        None => None,
    };
    Ok(EffetValide {
        manifeste,
        chronologie,
        shader,
        apercu_present: paquet.apercu.is_some(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chronologie::Cible;
    use crate::hlsl::exemples::VAGUE as VAGUE_HLSL;
    use crate::manifeste::exemples::{REBOND, VAGUE};
    use crate::paquet::ecrivain_test::{zip, EntreeTest};

    #[test]
    fn rebond_sans_shader() {
        let v = zip(&[EntreeTest::new("effet.toml", REBOND.as_bytes(), 8)], None);
        let e = analyser(&v).expect("rebond");
        assert_eq!(e.manifeste.id().as_str(), "rebond");
        assert!(e.shader.is_none());
        assert!(!e.apercu_present);
        assert!(e.chronologie.contient(Cible::Echelle));
    }

    #[test]
    fn vague_avec_shader_et_apercu() {
        let mut png = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
        png.extend_from_slice(&[0; 16]);
        let v = zip(
            &[
                EntreeTest::new("effet.toml", VAGUE.as_bytes(), 8),
                EntreeTest::new("shader.hlsl", VAGUE_HLSL.as_bytes(), 8),
                EntreeTest::new("apercu.png", &png, 0),
            ],
            None,
        );
        let e = analyser(&v).expect("vague");
        assert!(e.shader.is_some());
        assert!(e.apercu_present);
    }

    #[test]
    fn erreurs_par_etape() {
        assert!(matches!(analyser(b"rien"), Err(ErreurEffet::Paquet(_))));
        // Manifeste à shader sans shader.hlsl.
        let v = zip(&[EntreeTest::new("effet.toml", VAGUE.as_bytes(), 8)], None);
        assert!(matches!(analyser(&v), Err(ErreurEffet::Manifeste(_))));
        // Shader refusé.
        let v = zip(
            &[
                EntreeTest::new("effet.toml", VAGUE.as_bytes(), 8),
                EntreeTest::new("shader.hlsl", b"#define X\n", 0),
            ],
            None,
        );
        let e = analyser(&v).expect_err("hlsl");
        assert!(matches!(e, ErreurEffet::Hlsl(_)));
        assert!(e.to_string().starts_with("shader.hlsl"));
    }

    #[test]
    fn exemples_rpfx_valides() {
        let rebond =
            analyser(include_bytes!("../../../exemples-effets/rebond.rpfx")).expect("rebond");
        assert_eq!(rebond.manifeste.id().as_str(), "rebond");
        assert!(rebond.shader.is_none());
        let vague = analyser(include_bytes!("../../../exemples-effets/vague.rpfx")).expect("vague");
        assert_eq!(vague.manifeste.id().as_str(), "vague");
        assert!(vague.shader.is_some());
        let dissolution = analyser(include_bytes!("../../../exemples-effets/dissolution.rpfx"))
            .expect("dissolution");
        assert_eq!(dissolution.manifeste.id().as_str(), "dissolution");
        assert!(dissolution.shader.is_some());
    }
}
