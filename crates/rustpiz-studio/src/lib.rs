//! # RustPiz Studio : logique pure de l'éditeur d'effets `.rpfx`
//!
//! RustPiz Studio est un exécutable séparé (`rustpiz-studio.exe`) qui crée
//! et modifie les effets d'ouverture/fermeture de RustPiz (paquets `.rpfx`,
//! format 1, spécification `docs/format-rpfx.md`). L'interface est en Win32
//! natif « maison » (comme la fenêtre Paramètres de RustPiz), sans framework
//! graphique.
//!
//! Cette bibliothèque contient TOUTE la logique sans appel Windows, compilée
//! et testée sur n'importe quel hôte :
//! `cargo test -p rustpiz-studio --lib --target x86_64-unknown-linux-gnu`.
//! La coque Win32 (phase B, dans le binaire) ne fait que relayer les
//! événements et afficher ce que ces modules calculent :
//!
//! - [`apparence`] et [`vectoriel`] : couleurs, thèmes, rastériseur
//!   antialiasé (toiles BGRA prémultipliées, affichées par `GdiAlphaBlend`) ;
//! - [`texte`] : commandes de texte positionnées (dessinées par GDI côté
//!   coque : aucune police n'est rastérisée ici) ;
//! - [`evaluation`] : images clés en millisecondes et valeur des pistes à
//!   un instant (même sémantique que le moteur RustPiz) ;
//! - [`edition`] : le [`edition::Document`] (opérations sur les images
//!   clés et les pistes, métadonnées, annuler/rétablir, état « modifié »,
//!   validation par la bibliothèque `rustpiz-rpfx` avant toute écriture) ;
//! - [`gabarits`] : modèles de départ ;
//! - [`geometrie`], [`chrono_vue`] : géométrie de la timeline (temps <->
//!   pixels, règle, hit-testing, glisser, clavier, mise en page au DPI) ;
//! - [`lecture`] : lecture de l'animation (horloge injectée) ;
//! - [`apercu`] : aperçu APPROXIMATIF des transformations sur une fenêtre
//!   factice ; [`rendu_timeline`] : dessin de la timeline ;
//! - phase B1 (coque) : [`disposition`] (mise en page de la fenêtre
//!   principale), [`panneau`] (champs des métadonnées, onglet « Shader »),
//!   [`commandes`] (menus, identifiants, raccourcis, libellés dynamiques),
//!   [`saisie`] (nombres saisis), [`fichiers`] (extension, noms Windows,
//!   temporaire d'écriture atomique, dossier d'installation, accent de
//!   RustPiz lu de façon tolérante), [`diagnostics`] (onglet « Shader » :
//!   texte de l'éditeur, diagnostics du vérificateur et du compilateur,
//!   message d'installation).
//!
//! Les shaders sont édités et vérifiés (vérificateur lexical de
//! `rustpiz-rpfx`) mais jamais rendus par Studio : l'aperçu ne montre que
//! les transformations des pistes standard.

pub mod apercu;
pub mod apparence;
pub mod chrono_vue;
pub mod commandes;
pub mod diagnostics;
pub mod disposition;
pub mod edition;
pub mod evaluation;
pub mod fichiers;
pub mod gabarits;
pub mod geometrie;
pub mod lecture;
pub mod panneau;
pub mod rendu_timeline;
pub mod saisie;
pub mod texte;
pub mod vectoriel;

#[cfg(test)]
mod png_test;

/// Version de RustPiz Studio (celle du paquet).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
