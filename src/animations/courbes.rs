//! Courbes d'animation (module pur, sans Win32).
//!
//! Depuis la v0.9.1, [`Piste`], [`Courbe`] et [`coefficients`] sont définis
//! dans la bibliothèque `rustpiz-rpfx` (`crates/rustpiz-rpfx/src/courbes.rs`,
//! code et tests inchangés) : les effets perso en dépendent pour leurs
//! chronologies. Ce module les réexporte pour le reste de RustPiz (plans,
//! surimpression DirectComposition, effets à shader). Les temps sont en
//! **secondes** (unité de DirectComposition).

pub use rustpiz_rpfx::courbes::{coefficients, Courbe, Piste};
