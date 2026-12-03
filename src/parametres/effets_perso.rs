//! Import et suppression d'effets perso `.rpfx` depuis la fenêtre de
//! paramètres (v0.9.0, Win32) : boîte « Ouvrir », glisser-déposer d'un
//! fichier sur la fenêtre, boîtes de confirmation et d'information.
//!
//! Vérification, compilation de contrôle, installation et suppression sont
//! faites par `animations::perso` (qui journalise). Après un import ou une
//! suppression, la liste des effets est reconstruite, l'effet concerné (ou
//! « Fondu » après une suppression) est sélectionné et compte comme un
//! choix de l'utilisateur (`EFFET_CHOISI`) ; RIEN n'est écrit dans
//! `config.toml` (« Tester » ou « Valider » appliquent le choix).
//!
//! Réentrance : la boîte « Ouvrir » et les boîtes de message pompent les
//! messages ; `IMPORT_EN_COURS` (garde [`GardeImport`]) refuse un second
//! import / une suppression pendant ce temps (clic, Entrée, dépôt). La
//! fenêtre peut être détruite pendant une boîte : `IsWindow` est vérifié
//! avant de toucher aux contrôles.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, RPC_E_CHANGED_MODE};
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, OFN_DONTADDTORECENT, OFN_ENABLESIZING, OFN_EXPLORER,
    OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Shell::{DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    IsWindow, LoadCursorW, MessageBoxW, SetCursor, IDC_WAIT, IDYES, MB_DEFBUTTON2,
    MB_ICONINFORMATION, MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_YESNO, MESSAGEBOX_RESULT,
    MESSAGEBOX_STYLE,
};

use super::ids::ID_CB_EFFET;
use super::liste_effets;
use super::pages::{nom_effet_liste, remplir_liste_effets, selection_liste};
use super::sections::Section;
use super::{choisir_section, large, EFFET_CHOISI, IMPORT_EN_COURS};
use crate::animations::perso::{self, IdPerso};
use crate::logging;

/// Taille du tampon du chemin de la boîte « Ouvrir » (caractères UTF-16).
const TAMPON_CHEMIN: usize = 32_768;
/// Titre des boîtes de message.
const TITRE: PCWSTR = w!("RustPiz — Effets perso");
/// Effet sélectionné après la suppression de l'effet choisi (repli de
/// l'exécution pour un effet perso introuvable).
const EFFET_APRES_SUPPRESSION: &str = "fondu";

/// Garde anti-réentrance des imports / suppressions (relâchée au `Drop`).
struct GardeImport;

impl GardeImport {
    /// `None` si un import ou une suppression est déjà en cours.
    fn prendre() -> Option<GardeImport> {
        if IMPORT_EN_COURS.with(|c| c.replace(true)) {
            None
        } else {
            Some(GardeImport)
        }
    }
}

impl Drop for GardeImport {
    fn drop(&mut self) {
        IMPORT_EN_COURS.with(|c| c.set(false));
    }
}

/// Boîte de message modale (propriétaire `hwnd` s'il existe encore).
unsafe fn boite(hwnd: HWND, texte: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let texte = large(texte);
    let parent = if IsWindow(Some(hwnd)).as_bool() {
        Some(hwnd)
    } else {
        None
    };
    MessageBoxW(parent, PCWSTR(texte.as_ptr()), TITRE, style)
}

/// Vrai si la fenêtre de paramètres existe toujours.
unsafe fn fenetre_vivante(hwnd: HWND) -> bool {
    IsWindow(Some(hwnd)).as_bool()
}

/// Reconstruit la liste avec `nom_config` sélectionné, compté comme un
/// choix de l'utilisateur (« Valider » réarme les effets en échec).
unsafe fn selectionner(hwnd: HWND, nom_config: &str) {
    if fenetre_vivante(hwnd) {
        remplir_liste_effets(hwnd, nom_config);
        EFFET_CHOISI.with(|c| c.set(true));
    }
}

/// Vrai si le chemin a l'extension `.rpfx` (casse ignorée).
fn extension_rpfx(chemin: &Path) -> bool {
    chemin
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("rpfx"))
}

/// Clic sur « Importer un effet… » : boîte « Ouvrir » puis import.
/// Annulation : rien.
pub(super) unsafe fn importer_par_dialogue(hwnd: HWND) {
    let Some(_garde) = GardeImport::prendre() else {
        return;
    };
    let Some(chemin) = choisir_fichier(hwnd) else {
        return;
    };
    if fenetre_vivante(hwnd) {
        importer(hwnd, &chemin);
    }
}

/// Boîte « Ouvrir » (fichiers `.rpfx`) ; COM en STA autour de l'appel
/// (comme `a_propos::ouvrir_lien` : S_OK / S_FALSE équilibrés par
/// `CoUninitialize`, RPC_E_CHANGED_MODE toléré). `None` : annulation ou
/// échec (journalisé).
unsafe fn choisir_fichier(hwnd: HWND) -> Option<PathBuf> {
    let mut tampon = vec![0u16; TAMPON_CHEMIN];
    // `large` ajoute le NUL final : la liste se termine par deux NUL.
    let filtre = large("Effets RustPiz (*.rpfx)\0*.rpfx\0");
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filtre.as_ptr()),
        nFilterIndex: 1,
        lpstrFile: PWSTR(tampon.as_mut_ptr()),
        nMaxFile: TAMPON_CHEMIN as u32,
        lpstrTitle: w!("Importer un effet RustPiz"),
        Flags: OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_HIDEREADONLY
            | OFN_DONTADDTORECENT
            | OFN_EXPLORER
            | OFN_ENABLESIZING,
        ..Default::default()
    };
    let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    if com.is_err() && com != RPC_E_CHANGED_MODE {
        logging::avertir(&format!(
            "Paramètres : CoInitializeEx a échoué ({:#010x}) avant la boîte « Ouvrir ».",
            com.0 as u32
        ));
    }
    let choisi = GetOpenFileNameW(&mut ofn).as_bool();
    let erreur = if choisi { 0 } else { CommDlgExtendedError().0 };
    if com.is_ok() {
        CoUninitialize();
    }
    if !choisi {
        // 0 : annulation par l'utilisateur.
        if erreur != 0 {
            logging::erreur(&format!(
                "Paramètres : boîte « Ouvrir » des effets perso en échec (CommDlgExtendedError = {erreur:#x})."
            ));
        }
        return None;
    }
    let fin = tampon.iter().position(|c| *c == 0).unwrap_or(tampon.len());
    if fin == 0 {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(&tampon[..fin])))
}

/// `WM_DROPFILES` : exactement un fichier `.rpfx` est importé (section des
/// effets affichée) ; sinon une boîte l'explique. `DragFinish` est
/// toujours appelé, avant toute boîte.
pub(super) unsafe fn sur_depot(hwnd: HWND, depot: HDROP) {
    let chemin = fichier_depose(depot);
    DragFinish(depot);
    let Some(_garde) = GardeImport::prendre() else {
        logging::info("Paramètres : fichier déposé ignoré (import déjà en cours).");
        return;
    };
    match chemin {
        Some(c) if extension_rpfx(&c) => {
            choisir_section(hwnd, Section::Effets);
            importer(hwnd, &c);
        }
        _ => {
            boite(
                hwnd,
                "Déposez un seul fichier .rpfx sur cette fenêtre pour importer un effet.",
                MB_OK | MB_ICONINFORMATION,
            );
        }
    }
}

/// Chemin du fichier déposé s'il y en a exactement un.
unsafe fn fichier_depose(depot: HDROP) -> Option<PathBuf> {
    if DragQueryFileW(depot, u32::MAX, None) != 1 {
        return None;
    }
    let longueur = DragQueryFileW(depot, 0, None) as usize;
    if longueur == 0 || longueur >= TAMPON_CHEMIN {
        return None;
    }
    let mut tampon = vec![0u16; longueur + 1];
    let lus = (DragQueryFileW(depot, 0, Some(&mut tampon)) as usize).min(longueur);
    if lus == 0 {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(&tampon[..lus])))
}

/// Import d'un fichier (garde déjà prise) : vérification complète,
/// confirmation si un effet de même identifiant existe avec un autre
/// contenu, installation, liste reconstruite, boîte d'information.
unsafe fn importer(hwnd: HWND, chemin: &Path) {
    // Vérification + compilation de contrôle (au plus quelques secondes).
    if let Ok(attente) = LoadCursorW(None, IDC_WAIT) {
        SetCursor(Some(attente));
    }
    let prepare = match perso::preparer_import(chemin) {
        Ok(p) => p,
        Err(e) => {
            // Motif déjà journalisé par `preparer_import`.
            boite(
                hwnd,
                &format!("Effet non importé — {e}."),
                MB_OK | MB_ICONWARNING,
            );
            return;
        }
    };
    let id = prepare.id().clone();
    let nom = prepare.nom().to_string();
    let version = prepare.version();
    match prepare.existant.clone() {
        Some((_, true)) => {
            selectionner(hwnd, &id.nom_config());
            boite(
                hwnd,
                &format!(
                    "L'effet « {nom} » ({}, version {version}) est déjà installé à l'identique : il \
                     est sélectionné dans la liste.",
                    id.nom_config()
                ),
                MB_OK | MB_ICONINFORMATION,
            );
            return;
        }
        Some((ancienne, false)) => {
            let question = format!(
                "Un effet « {} » est déjà installé en version {ancienne}.\n\nLe remplacer par « {nom} » \
                 version {version} ?",
                id.nom_config()
            );
            if boite(hwnd, &question, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) != IDYES {
                logging::info(&format!(
                    "Import d'effet perso : remplacement de {} refusé.",
                    id.nom_fichier()
                ));
                return;
            }
        }
        None => {}
    }
    let auteur = prepare.auteur().to_string();
    let licence = prepare.licence().to_string();
    let description = match prepare.description().trim() {
        "" => String::new(),
        d => format!("\n\n{d}"),
    };
    let avec_shader = prepare.avec_shader();
    match perso::installer(prepare) {
        Ok(resume) => {
            selectionner(hwnd, &resume.id.nom_config());
            boite(
                hwnd,
                &format!(
                    "Effet « {nom} » ({}, version {version}, auteur : {auteur}, licence : {licence}{}) \
                     importé.{description}\n\nCliquez Tester ou Valider pour l'utiliser.",
                    resume.id.nom_config(),
                    if avec_shader { ", avec shader" } else { "" }
                ),
                MB_OK | MB_ICONINFORMATION,
            );
        }
        Err(e) => {
            // La liste suit l'état réel du dossier (rechargé ou non).
            if fenetre_vivante(hwnd) {
                let courant = selection_liste(hwnd, ID_CB_EFFET)
                    .and_then(nom_effet_liste)
                    .unwrap_or_else(|| liste_effets::EFFET_PAR_DEFAUT.to_string());
                remplir_liste_effets(hwnd, &courant);
            }
            boite(
                hwnd,
                &format!("Effet non importé — {e}."),
                MB_OK | MB_ICONWARNING,
            );
        }
    }
}

/// Clic sur « Supprimer l'effet sélectionné » : effet perso installé
/// seulement, après confirmation ; « Fondu » est ensuite sélectionné.
pub(super) unsafe fn supprimer_selection(hwnd: HWND) {
    let Some(_garde) = GardeImport::prendre() else {
        return;
    };
    let selection = selection_liste(hwnd, ID_CB_EFFET).and_then(nom_effet_liste);
    let Some(id) = selection.as_deref().and_then(IdPerso::depuis_nom_config) else {
        boite(
            hwnd,
            "Sélectionnez d'abord un effet perso (marqué « (perso) ») dans la liste : les effets \
             intégrés ne peuvent pas être supprimés.",
            MB_OK | MB_ICONINFORMATION,
        );
        return;
    };
    let Some(effet) = perso::trouver(&id) else {
        boite(
            hwnd,
            &format!(
                "L'effet {} n'est pas installé : rien à supprimer.",
                id.nom_config()
            ),
            MB_OK | MB_ICONINFORMATION,
        );
        return;
    };
    let question = format!(
        "Supprimer l'effet « {} » ({}) ?\n\nLe fichier {} sera supprimé du dossier des effets. Tant \
         qu'un autre effet n'est pas validé, les fenêtres utiliseront « Fondu ».",
        effet.nom(),
        id.nom_config(),
        id.nom_fichier()
    );
    drop(effet);
    if boite(hwnd, &question, MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) != IDYES {
        return;
    }
    match perso::supprimer(&id) {
        Ok(()) => {
            selectionner(hwnd, EFFET_APRES_SUPPRESSION);
            boite(
                hwnd,
                "Effet supprimé. Valider pour enregistrer le nouveau choix.",
                MB_OK | MB_ICONINFORMATION,
            );
        }
        Err(e) => {
            if fenetre_vivante(hwnd) {
                remplir_liste_effets(hwnd, &id.nom_config());
            }
            boite(
                hwnd,
                &format!("Effet non supprimé — {e}."),
                MB_OK | MB_ICONWARNING,
            );
        }
    }
}
