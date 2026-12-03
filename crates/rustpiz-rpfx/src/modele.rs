//! Modèle d'un effet perso validé (module pur).
//!
//! [`EffetValide`] : contenu d'un paquet `.rpfx` entièrement vérifié
//! (manifeste, chronologie, shader). L'effet INSTALLÉ (empreinte SHA-256 du
//! fichier, chemin, clé du cache des shaders) est propre à RustPiz et reste
//! dans l'application (`src/animations/perso/modele.rs`).

use crate::chronologie::Chronologie;
use crate::hlsl::ShaderValide;
use crate::manifeste::Manifeste;

/// Contenu vérifié d'un paquet d'effet.
#[derive(Debug, Clone, PartialEq)]
pub struct EffetValide {
    pub manifeste: Manifeste,
    pub chronologie: Chronologie,
    /// Shader vérifié (effet « à shader ») ; `None` : effet de composition.
    pub shader: Option<ShaderValide>,
    /// Le paquet contient un `apercu.png` valide (jamais décodé).
    pub apercu_present: bool,
}
