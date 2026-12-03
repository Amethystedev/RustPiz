//! Effets perso importés depuis des paquets `.rpfx` (v0.9.0).
//!
//! Format décrit dans `docs/format-rpfx.md`. Depuis la v0.9.1, tout ce qui
//! définit le FORMAT (identifiant, lecteur ZIP, manifeste, chronologie,
//! vérification HLSL, effet validé, validation) vit dans la bibliothèque
//! pure `rustpiz-rpfx` (`crates/rustpiz-rpfx`), partagée avec le futur
//! éditeur. Restent ici les parties propres à RustPiz : l'effet installé
//! (`modele` : empreinte, chemin, clé du cache des shaders), les plans
//! DirectComposition / D3D11 (`plan_perso`, pur) et, pour Windows
//! seulement, le registre des effets installés (`%APPDATA%\RustPiz\effets`)
//! et l'import (vérification, compilation de contrôle, installation,
//! suppression).
//!
//! Les modules `registre` et `import` (et la façade qui les utilise) ne sont
//! compilés que pour Windows : la mini-crate de tests purs (hôte Linux)
//! inclut ce fichier sans eux.

#[cfg(windows)]
mod import;
mod modele;
mod plan_perso;
#[cfg(windows)]
mod registre;

pub(crate) use modele::EffetPerso;
pub(crate) use plan_perso::construire as construire_plan;
#[cfg(windows)]
pub(crate) use rustpiz_rpfx::hlsl::{texte_journal, BYTECODE_MAX};
pub(crate) use rustpiz_rpfx::IdPerso;
pub(crate) use rustpiz_rpfx::{PistesUniformes, ValeursUniformes};

#[cfg(test)]
pub(crate) use rustpiz_rpfx::hlsl::CBUFFER_PERSO_HLSL;

// Façade pour la fenêtre Paramètres (liste / import / suppression).
#[cfg(windows)]
pub(crate) use import::{installer, preparer_import, supprimer};
#[cfg(windows)]
pub(crate) use modele::ResumePerso;

/// Source HLSL complète du pixel shader de l'effet (`None` : effet sans
/// shader).
pub(crate) fn composer_hlsl(effet: &EffetPerso) -> Option<String> {
    effet
        .valide
        .shader
        .as_ref()
        .map(rustpiz_rpfx::hlsl::composer)
}

/// Effet perso installé portant cet identifiant.
#[cfg(windows)]
pub(crate) fn trouver(id: &IdPerso) -> Option<std::rc::Rc<EffetPerso>> {
    registre::trouver(id)
}

/// Relit le dossier des effets perso (sans réévaluer l'effet choisi).
#[cfg(windows)]
pub(crate) fn recharger_registre() {
    registre::recharger();
}

/// Relit le dossier des effets perso PUIS résout de nouveau l'effet choisi
/// (après un import ou une suppression : un effet perso supprimé passe au
/// repli « Fondu », un effet remplacé est pris en compte).
#[cfg(windows)]
pub(crate) fn rafraichir() {
    registre::recharger();
    crate::animations::reresoudre_effet();
}

/// Effets installés, triés par nom (sans casse) puis par identifiant.
#[cfg(windows)]
pub(crate) fn lister() -> Vec<ResumePerso> {
    let mut v: Vec<ResumePerso> = registre::effets()
        .iter()
        .map(|e| ResumePerso::depuis(e))
        .collect();
    modele::trier(&mut v);
    v
}

/// Nombre de fichiers `.rpfx` ignorés au dernier chargement (voir journal).
#[cfg(windows)]
pub(crate) fn ignores() -> usize {
    registre::ignores()
}

/// Exemple « rebond » validé (tests).
#[cfg(test)]
pub(crate) fn exemple_rebond() -> modele::EffetValide {
    let (manifeste, chronologie) =
        rustpiz_rpfx::manifeste::analyser(rustpiz_rpfx::exemples::REBOND.effet_toml, false)
            .expect("rebond");
    modele::EffetValide {
        manifeste,
        chronologie,
        shader: None,
        apercu_present: false,
    }
}
