//! Coque Win32 de RustPiz Studio (fenêtres natives, aucun framework).
//!
//! La logique vit dans la bibliothèque `rustpiz_studio` (pure, testée sur
//! hôte Linux) ; la coque relaie les messages Windows et affiche ce que la
//! bibliothèque calcule.
//!
//! Fenêtres :
//! - fenêtre principale `RustPizStudio` ([`principale`]) : menu natif,
//!   onglets « Métadonnées » / « Shader », barre de transport (boutons
//!   dessinés, champs « Temps » et « Valeur » de l'image clé choisie),
//!   barre d'état peinte ; redimensionnable (taille minimale), DPI par
//!   moniteur (`WM_DPICHANGED`), thème clair/sombre de Windows ;
//! - panneau défilant `RustPizStudioPanneau` ([`panneau`]) : champs natifs
//!   des métadonnées avec validation immédiate, onglet « Shader » (éditeur,
//!   « Vérifier », diagnostics) ;
//! - aperçu `RustPizStudioApercu` ([`apercu`]) et timeline
//!   `RustPizStudioTimeline` ([`chrono`]) dessinés en double tampon.
//!
//! Décisions :
//! - **Instances multiples autorisées** (aucun mutex) : chaque fenêtre
//!   édite son propre fichier ; deux instances qui enregistrent le même
//!   fichier se remplacent l'une l'autre (écriture atomique : jamais de
//!   fichier à moitié écrit).
//! - **Aucun journal fichier** : Studio n'écrit que les fichiers demandés
//!   (`.rpfx` enregistré ou installé). Les erreurs sont affichées (barre
//!   d'état, boîtes) ; une panique affiche une boîte d'erreur française
//!   sans donnée personnelle (nom du fichier source et ligne seulement,
//!   jamais le message de la panique, qui pourrait contenir un chemin).
//! - DPI par moniteur (manifeste PerMonitorV2), différent de RustPiz (DPI
//!   système) : Studio est une fenêtre d'édition souvent déplacée entre
//!   écrans.
//! - Jamais d'écriture dans `config.toml` de RustPiz (lecture tolérante de
//!   `couleur_accent` seulement, au démarrage).

pub(crate) mod apercu;
pub(crate) mod boutons;
pub(crate) mod chrono;
pub(crate) mod etat;
pub(crate) mod fichiers;
pub(crate) mod gdi;
pub(crate) mod panneau;
pub(crate) mod principale;
pub(crate) mod shader;
pub(crate) mod theme;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowTextLengthW, GetWindowTextW, MessageBoxW, SetWindowTextW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MB_TASKMODAL,
    MESSAGEBOX_RESULT, MESSAGEBOX_STYLE,
};

/// Styles des contrôles STATIC (`SS_LEFT`, `SS_NOPREFIX` : définis
/// localement, leur feature `Win32_System_SystemServices` n'est pas utile
/// ailleurs).
pub(crate) const SS_LEFT: windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE = windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x0);
pub(crate) const SS_NOPREFIX: windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE = windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x80);

/// Titre des boîtes de message.
pub(crate) const TITRE_APPLI: &str = "RustPiz Studio";

/// Chaîne large terminée par NUL.
pub(crate) fn large(texte: &str) -> Vec<u16> {
    texte.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Abscisse signée d'un `LPARAM` de souris.
pub(crate) fn x_lparam(l: LPARAM) -> i32 {
    (l.0 & 0xFFFF) as u16 as i16 as i32
}

/// Ordonnée signée d'un `LPARAM` de souris.
pub(crate) fn y_lparam(l: LPARAM) -> i32 {
    ((l.0 >> 16) & 0xFFFF) as u16 as i16 as i32
}

/// Texte d'une fenêtre (borné à 64 Ki caractères).
pub(crate) fn texte_fenetre(h: HWND) -> String {
    if h.0.is_null() {
        return String::new();
    }
    unsafe {
        let n = GetWindowTextLengthW(h).clamp(0, 65_536) as usize;
        if n == 0 {
            return String::new();
        }
        let mut tampon = vec![0u16; n + 1];
        let lu = GetWindowTextW(h, &mut tampon).max(0) as usize;
        String::from_utf16_lossy(&tampon[..lu.min(n)])
    }
}

/// Écrit le texte d'une fenêtre si différent (sans `EN_CHANGE` traité :
/// écriture programmée). Ne doit pas être appelé pendant un emprunt de
/// l'état (le contrôle envoie des messages à son parent).
pub(crate) fn definir_texte(h: HWND, texte: &str) {
    if h.0.is_null() || texte_fenetre(h) == texte {
        return;
    }
    let t = large(texte);
    etat::ecriture_programmee(|| unsafe {
        let _ = SetWindowTextW(h, PCWSTR(t.as_ptr()));
    });
}

/// Boîte de message (titre « RustPiz Studio »).
pub(crate) fn boite(parent: HWND, texte: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let t = large(texte);
    let titre = large(TITRE_APPLI);
    let parent = (!parent.0.is_null()).then_some(parent);
    unsafe { MessageBoxW(parent, PCWSTR(t.as_ptr()), PCWSTR(titre.as_ptr()), style) }
}

/// Hook de panique : boîte d'erreur française, sans donnée personnelle.
fn installer_hook_panique() {
    std::panic::set_hook(Box::new(|info| {
        let lieu = info
            .location()
            .map(|l| {
                let fichier = l.file().rsplit(['/', '\\']).next().unwrap_or("?");
                format!("{fichier}, ligne {}", l.line())
            })
            .unwrap_or_else(|| "inconnu".to_string());
        let texte = format!(
            "RustPiz Studio a rencontré une erreur interne et doit se fermer.\n\n\
             Les modifications non enregistrées sont perdues. Les fichiers déjà enregistrés \
             ne sont pas touchés (écriture atomique).\n\nEmplacement : {lieu}"
        );
        let t = large(&texte);
        let titre = large(TITRE_APPLI);
        unsafe {
            let _ = MessageBoxW(None, PCWSTR(t.as_ptr()), PCWSTR(titre.as_ptr()), MB_OK | MB_ICONERROR | MB_TASKMODAL | MB_SETFOREGROUND);
        }
    }));
}

/// Point d'entrée de la coque ; renvoie le code de sortie.
pub(crate) fn lancer() -> i32 {
    installer_hook_panique();
    // Premier argument : fichier `.rpfx` à ouvrir (« Ouvrir avec »).
    let fichier = std::env::args_os().skip(1).find(|a| !a.is_empty()).map(std::path::PathBuf::from);
    unsafe { principale::executer_application(fichier) }
}
