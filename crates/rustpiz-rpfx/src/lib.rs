//! # rustpiz-rpfx : le format des effets perso `.rpfx` de RustPiz
//!
//! Bibliothèque PURE (aucun code Windows, aucune entrée-sortie : seulement
//! des octets et des textes en mémoire), compilée et testée sur n'importe
//! quel hôte. Elle est partagée par RustPiz (lecture des effets installés)
//! et par le futur éditeur « RustPiz Studio » (création et enregistrement).
//! Spécification du format : `docs/format-rpfx.md` du dépôt.
//!
//! ## Découpe (v0.9.1)
//!
//! Tout ce qui définit le FORMAT vit ici :
//! - [`identifiant`] : identifiant d'effet (`IdPerso`, `perso:<id>`) ;
//! - [`paquet`] : lecteur ZIP maison sûr (sous-ensemble strict, bornes,
//!   CRC-32) ; [`ecrivain`] : écrivain du même sous-ensemble, qui refuse
//!   tout paquet que le lecteur refuserait ;
//! - [`manifeste`] : analyse et validation de `effet.toml` (format 1) ;
//!   [`edition`] : modèle modifiable du manifeste et écriture
//!   déterministe de `effet.toml` ;
//! - [`chronologie`] : pistes et images clés, sens d'animation
//!   ([`Sens`]), uniformes des shaders perso ; [`courbes`] : segments
//!   cubiques et pistes (évaluation, inversion temporelle, coefficients) ;
//! - [`hlsl`] : vérificateur lexical du shader, composition de la source
//!   complète, prélude/épilogue HLSL communs (`PRELUDE_HLSL`,
//!   `EPILOGUE_HLSL`, aussi utilisés par les effets intégrés de RustPiz) ;
//! - [`modele`] ([`EffetValide`]) et [`validation`] ([`ErreurEffet`],
//!   `analyser`, `valider_contenu`) ;
//! - [`exemples`] : les trois effets d'exemple et des gabarits.
//!
//! Restent dans RustPiz (spécifiques à l'application) : le registre des
//! effets installés (`%APPDATA%\RustPiz\effets`), l'import Win32
//! (compilation de contrôle par `D3DCompile`, SHA-256 BCrypt), l'effet
//! installé (`EffetPerso` : empreinte, chemin, clé du cache des shaders),
//! la construction des plans DirectComposition / D3D11 (`plan_perso`) et
//! le cache des shaders. RustPiz réexporte `courbes`, [`Sens`] et le
//! prélude/épilogue HLSL : ces types et textes n'existent qu'ici.
//!
//! ## Pour un éditeur
//!
//! - ouvrir : [`EffetEdition::depuis_rpfx`] ; partir d'un modèle :
//!   [`ModeleEffet::nouveau`], [`exemples::TOUS`], [`exemples::GABARIT_SHADER`] ;
//! - modifier les champs publics de [`ModeleEffet`] (bornes dans
//!   [`manifeste`], [`Cible::bornes`], [`Cible::neutre`], [`Interp::TOUTES`]...) ;
//! - vérifier : [`EffetEdition::valider`] (mêmes règles que RustPiz) ;
//!   aperçu de l'animation : [`PistesUniformes`] / [`Chronologie::piste`] ;
//! - enregistrer : [`EffetEdition::ecrire_rpfx`] ou [`ecrire`].
//!
//! Aucune panique sur entrée externe : lectures bornées, aucun `unwrap`
//! hors des tests.

pub mod chronologie;
pub mod courbes;
pub mod ecrivain;
pub mod edition;
pub mod exemples;
pub mod hlsl;
pub mod identifiant;
pub mod manifeste;
pub mod modele;
pub mod paquet;
pub mod validation;

pub use chronologie::{
    Chronologie, Cible, ImageCle, Interp, PistesUniformes, Sens, ValeursUniformes,
};
pub use courbes::{Courbe, Piste, Segment};
pub use ecrivain::{ecrire, ErreurEcriture};
pub use edition::{
    texte_toml, CourbeProgression, EffetEdition, ImageEdition, ModeleEffet, UniteTemps,
};
pub use hlsl::{ErreurHlsl, ShaderValide};
pub use identifiant::IdPerso;
pub use manifeste::{ErreurManifeste, Manifeste};
pub use modele::EffetValide;
pub use paquet::{lire, ErreurPaquet, Paquet};
pub use validation::{analyser, valider_contenu, ErreurEffet};

/// Marge maximale (px) autour de la fenêtre pendant un effet (plafond de
/// `marge` des effets à shader et de la marge calculée des effets sans
/// shader).
pub const MARGE_MAX_PX: i32 = 240;
