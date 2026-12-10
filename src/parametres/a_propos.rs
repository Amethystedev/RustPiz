//! Section « À propos » (v0.7.0) : en-tête non focusable
//! (`RustPizAPropos` : logo, « RustPiz », version, lignes « libellé /
//! valeur » séparées par des filets) et liens cliquables (`RustPizLien`).
//!
//! Liens : couleur d'accent, soulignés au survol et au focus, curseur main,
//! clic, Entrée (réclamée par `WM_GETDLGCODE` avec son `WM_CHAR` '\r',
//! sinon `IsDialogMessageW` la transformerait en « Valider ») ou Espace ;
//! Tab et Échap restent au dialogue. Ouverture dans le navigateur par défaut
//! (`ShellExecuteW`, « open ») avec des URL CONSTANTES uniquement
//! ([`Lien::url`]), COM initialisé en STA autour de l'appel (recommandation
//! de `ShellExecuteW`) ; anti-rebond (double-clic = une seule ouverture) ;
//! échec (code <= 32) journalisé et signalé dans la fenêtre. Aucune adresse
//! électronique ni information personnelle n'est affichée.
//!
//! « Copier le chemin » (v0.7.1) : même contrôle, mais l'action copie le
//! chemin de l'exécutable en cours dans le presse-papiers
//! (`CF_UNICODETEXT`) ; « Chemin copié. » ou l'échec dans la ligne de
//! message. [`lien_de`] reste réservé aux URL.
//!
//! « Journal des modifications » (v0.11.0) : même contrôle ; le
//! `CHANGELOG.md` embarqué (`crate::changelog`) est écrit dans le dossier de
//! données puis ouvert par l'application des fichiers `.txt`
//! (`ShellExecuteExW` avec `SEE_MASK_CLASSNAME`), le `.md` pouvant n'avoir
//! aucune association ou être associé à un navigateur. Cette voie gère le
//! Bloc-notes empaqueté de Windows 11, pour lequel il n'y a pas toujours de
//! chemin d'exécutable à interroger (`AssocQueryStringW`). Repli : le
//! `notepad.exe` du dossier système, par chemin complet. Pas de « runas » :
//! l'éditeur hérite en principe du niveau de RustPiz (administrateur compris).

use std::cell::Cell;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    GlobalFree, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, RECT, RPC_E_CHANGED_MODE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, DRAW_TEXT_FORMAT, DT_LEFT, DT_RIGHT, DT_SINGLELINE,
    DT_TOP, DT_VCENTER, HDC, PAINTSTRUCT,
};
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::SystemInformation::{GetSystemDirectoryW, GetTickCount64};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetDoubleClickTime, GetFocus, ReleaseCapture, SetCapture, SetFocus,
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_RETURN, VK_SPACE,
};
use windows::Win32::UI::Shell::{
    ShellExecuteExW, ShellExecuteW, SEE_MASK_CLASSNAME, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC,
    SHELLEXECUTEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, GetClientRect, GetDlgCtrlID, GetParent, GetWindowLongPtrW, LoadCursorW,
    RegisterClassW, SetCursor, SetWindowLongPtrW, DLGC_WANTMESSAGE, GWLP_USERDATA, HTCLIENT,
    IDC_ARROW, IDC_HAND, SW_SHOWNORMAL, WM_CAPTURECHANGED, WM_ERASEBKGND, WM_GETDLGCODE,
    WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
    WM_SETCURSOR, WM_SETFOCUS, WM_UPDATEUISTATE, WNDCLASSW,
};

use super::controles::{est_entree, point_souris};
use super::dessin::{
    anneau, ecrire, focus_visible, largeur_texte, palette, peindre_toile, polices, px, rect_de,
    remplir, texte_fenetre, Dib, CENTRE, UNE_LIGNE,
};
use super::icones::dessiner_logo;
use super::ids::{ID_LIEN_COPIER, ID_LIEN_GITHUB, ID_LIEN_JOURNAL, ID_LIEN_LICENCE};
use super::mise_en_page::{geometrie_a_propos, texte_version, LIGNES_A_PROPOS};
use super::sections::{ouverture_permise, Lien};
use super::vectoriel::CouleurA;
use crate::logging;

/// Classe de l'en-tête.
pub(super) const CLASSE_ENTETE: PCWSTR = w!("RustPizAPropos");
/// Classe des liens.
pub(super) const CLASSE_LIEN: PCWSTR = w!("RustPizLien");

thread_local! {
    /// Instant (GetTickCount64, ms) de la dernière ouverture d'un lien.
    static DERNIERE_OUVERTURE: Cell<Option<u64>> = const { Cell::new(None) };
    /// Ouverture en cours (ShellExecuteW peut pomper des messages).
    static OUVERTURE_EN_COURS: Cell<bool> = const { Cell::new(false) };
}

/// État d'un lien dans `GWLP_USERDATA`.
const LIEN_SURVOL: isize = 1;
const LIEN_PRESSE: isize = 2;

/// Enregistre les deux classes (échec ignoré si déjà enregistrées).
pub(super) unsafe fn enregistrer(instance: HINSTANCE) {
    let entete = WNDCLASSW {
        lpfnWndProc: Some(procedure_entete),
        hInstance: instance,
        lpszClassName: CLASSE_ENTETE,
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        ..Default::default()
    };
    let _ = RegisterClassW(&entete);
    let lien = WNDCLASSW {
        lpfnWndProc: Some(procedure_lien),
        hInstance: instance,
        lpszClassName: CLASSE_LIEN,
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        ..Default::default()
    };
    let _ = RegisterClassW(&lien);
}

// ---------------------------------------------------------------------------
// En-tête
// ---------------------------------------------------------------------------

unsafe extern "system" fn procedure_entete(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.0.is_null() {
                peindre_entete(hwnd, hdc);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn peindre_entete(hwnd: HWND, hdc: HDC) {
    let mut rc = RECT::default();
    if GetClientRect(hwnd, &mut rc).is_err() {
        return;
    }
    let client = rect_de(rc);
    let Some(tampon) = Dib::new(client.largeur(), client.hauteur()) else { return };
    let p = palette();
    let f = polices();
    remplir(tampon.hdc, client, p.fond_contenu);
    let version = texte_version(env!("CARGO_PKG_VERSION"));
    // Mêmes mesures que la mise en page (même police, même DPI).
    let g = geometrie_a_propos(
        client.largeur(),
        super::dessin::DPI.with(|d| d.get()),
        f.ligne,
        f.ligne_grande,
        largeur_texte(tampon.hdc, f.grande.h, "RustPiz"),
        largeur_texte(tampon.hdc, f.normale.h, &version),
    );
    peindre_toile(tampon.hdc, &dessiner_logo(g.logo.largeur().max(0) as u32), g.logo.gauche, g.logo.haut);
    let haut_gauche = DRAW_TEXT_FORMAT(DT_SINGLELINE.0 | DT_TOP.0 | DT_LEFT.0);
    ecrire(tampon.hdc, "RustPiz", g.nom, p.texte, f.grande.h, haut_gauche);
    ecrire(tampon.hdc, &version, g.version, p.texte_secondaire, f.normale.h, haut_gauche);
    for filet in g.filets {
        remplir(tampon.hdc, filet, p.separateur);
    }
    let a_droite = DRAW_TEXT_FORMAT(DT_SINGLELINE.0 | DT_VCENTER.0 | DT_RIGHT.0);
    for (zone, (libelle, valeur)) in g.lignes.iter().zip(LIGNES_A_PROPOS) {
        ecrire(tampon.hdc, libelle, *zone, p.texte_secondaire, f.normale.h, UNE_LIGNE);
        ecrire(tampon.hdc, valeur, *zone, p.texte, f.normale.h, a_droite);
    }
    tampon.copier(hdc, 0, 0);
}

// ---------------------------------------------------------------------------
// Liens
// ---------------------------------------------------------------------------

fn lien_de(id: i32) -> Option<Lien> {
    match id {
        ID_LIEN_GITHUB => Some(Lien::GitHub),
        ID_LIEN_LICENCE => Some(Lien::Licence),
        _ => None,
    }
}

/// Copie `texte` dans le presse-papiers (`CF_UNICODETEXT`), propriétaire
/// `proprietaire`. Le presse-papiers est refermé sur tous les chemins ; la
/// mémoire n'est libérée que si le système ne l'a pas reçue.
unsafe fn copier_dans_presse_papiers(proprietaire: HWND, texte: &str) -> windows::core::Result<()> {
    let unites: Vec<u16> = texte.encode_utf16().chain(std::iter::once(0)).collect();
    OpenClipboard(Some(proprietaire))?;
    let resultat = (|| -> windows::core::Result<()> {
        EmptyClipboard()?;
        let memoire = GlobalAlloc(GMEM_MOVEABLE, unites.len() * std::mem::size_of::<u16>())?;
        let destination = GlobalLock(memoire) as *mut u16;
        if destination.is_null() {
            let erreur = windows::core::Error::from_thread();
            let _ = GlobalFree(Some(memoire));
            return Err(erreur);
        }
        std::ptr::copy_nonoverlapping(unites.as_ptr(), destination, unites.len());
        // Faux (sans erreur) quand le verrou retombe à zéro : ignoré.
        let _ = GlobalUnlock(memoire);
        if let Err(e) = SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(memoire.0))) {
            let _ = GlobalFree(Some(memoire));
            return Err(e);
        }
        // La mémoire appartient désormais au presse-papiers.
        Ok(())
    })();
    let _ = CloseClipboard();
    resultat
}

/// « Copier le chemin » : chemin complet de l'exécutable en cours.
unsafe fn copier_chemin(hwnd: HWND) {
    let parent = GetParent(hwnd).ok();
    let chemin = crate::installation::chemin_exe_affichable();
    let texte = match copier_dans_presse_papiers(parent.unwrap_or(hwnd), &chemin) {
        Ok(()) => {
            logging::info("Paramètres : chemin de l'exécutable copié dans le presse-papiers.");
            "Chemin copié."
        }
        Err(e) => {
            logging::erreur(&format!("Paramètres : copie du chemin impossible ({e})."));
            "Impossible de copier le chemin (presse-papiers occupé ?)."
        }
    };
    if let Some(parent) = parent {
        super::pages::message(parent, texte);
    }
}

/// Action du lien `hwnd` : copie du chemin, journal des modifications, ou
/// ouverture de l'URL.
unsafe fn activer(hwnd: HWND) {
    match GetDlgCtrlID(hwnd) {
        ID_LIEN_COPIER => copier_chemin(hwnd),
        ID_LIEN_JOURNAL => ouvrir_journal(hwnd),
        _ => ouvrir(hwnd),
    }
}

/// Anti-rebond : faux pendant le délai de double-clic qui suit une ouverture,
/// et pendant une ouverture en cours (réentrance). Vrai : ouverture réservée,
/// à libérer en remettant `OUVERTURE_EN_COURS` à faux.
unsafe fn reserver_ouverture() -> bool {
    let maintenant = GetTickCount64();
    let delai = u64::from(GetDoubleClickTime().max(300));
    if OUVERTURE_EN_COURS.with(|c| c.get())
        || !ouverture_permise(maintenant, DERNIERE_OUVERTURE.with(|d| d.get()), delai)
    {
        return false;
    }
    // Instant noté AVANT l'appel (qui peut traiter d'autres messages).
    DERNIERE_OUVERTURE.with(|d| d.set(Some(maintenant)));
    OUVERTURE_EN_COURS.with(|c| c.set(true));
    true
}

/// Exécute `appel` avec COM initialisé en STA (recommandé autour de
/// `ShellExecuteW` : certaines extensions du Shell l'exigent). S_OK /
/// S_FALSE : appel équilibré par CoUninitialize (le fil revient à son état
/// antérieur : le `RoInitialize` STA ultérieur des animations n'est pas
/// affecté ; s'il a déjà eu lieu, S_FALSE ne fait qu'incrémenter puis
/// décrémenter le compteur). RPC_E_CHANGED_MODE (fil déjà en MTA) : toléré,
/// rien à libérer.
unsafe fn avec_com<T>(appel: impl FnOnce() -> T) -> T {
    let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    if com.is_err() && com != RPC_E_CHANGED_MODE {
        logging::avertir(&format!("Paramètres : CoInitializeEx a échoué ({:#010x}).", com.0 as u32));
    }
    let resultat = appel();
    if com.is_ok() {
        CoUninitialize();
    }
    resultat
}

fn utf16_nul(unites: impl Iterator<Item = u16>) -> Vec<u16> {
    unites.chain(std::iter::once(0)).collect()
}

/// Dossier système (`System32`), jamais déduit du dossier courant.
unsafe fn dossier_systeme() -> Option<PathBuf> {
    let mut tampon = [0u16; 260];
    let n = GetSystemDirectoryW(Some(&mut tampon)) as usize;
    (n > 0 && n < tampon.len())
        .then(|| PathBuf::from(std::ffi::OsString::from_wide(&tampon[..n])))
}

/// Ouvre `chemin` avec l'éditeur de texte : application de la classe `.txt`,
/// puis, en cas d'échec, Bloc-notes du dossier système.
unsafe fn ouvrir_dans_editeur(parent: Option<HWND>, chemin: &Path) -> Result<(), String> {
    let fichier = utf16_nul(chemin.as_os_str().encode_wide());
    let systeme = dossier_systeme();
    let repertoire = systeme.as_ref().map(|d| utf16_nul(d.as_os_str().encode_wide()));
    let repertoire = repertoire.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr()));
    // NOASYNC : l'activation doit être terminée avant CoUninitialize.
    // NO_UI : pas de boîte système, l'échec est traité ici.
    let base = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        hwnd: parent.unwrap_or_default(),
        lpDirectory: repertoire,
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    let mut classe = base;
    classe.fMask |= SEE_MASK_CLASSNAME;
    classe.lpClass = w!(".txt");
    classe.lpVerb = w!("open");
    classe.lpFile = PCWSTR(fichier.as_ptr());
    let Err(erreur_classe) = ShellExecuteExW(&mut classe) else { return Ok(()) };
    logging::avertir(&format!(
        "Paramètres : application des fichiers .txt indisponible ({erreur_classe}) ; essai du Bloc-notes."
    ));
    let Some(systeme) = systeme else {
        return Err("dossier système introuvable".to_string());
    };
    let bloc_notes = utf16_nul(systeme.join("notepad.exe").as_os_str().encode_wide());
    let unites: Vec<u16> = chemin.as_os_str().encode_wide().collect();
    let arguments = utf16_nul(crate::changelog::entre_guillemets(&unites).into_iter());
    let mut repli = base;
    repli.lpFile = PCWSTR(bloc_notes.as_ptr());
    repli.lpParameters = PCWSTR(arguments.as_ptr());
    ShellExecuteExW(&mut repli).map_err(|e| format!("Bloc-notes : {e}"))
}

/// « Journal des modifications » : écrit le fichier puis l'ouvre. Rien n'est
/// ouvert si l'écriture échoue.
unsafe fn ouvrir_journal(hwnd: HWND) {
    if !reserver_ouverture() {
        return;
    }
    let parent = GetParent(hwnd).ok();
    let contenu = crate::changelog::vers_crlf(crate::changelog::CONTENU);
    let echec = match crate::changelog::ecrire(&crate::config::chemin_dossier(), &contenu) {
        Err(e) => {
            logging::erreur(&format!("Paramètres : journal des modifications non écrit ({e})."));
            Some("Impossible d'écrire le journal des modifications (détails dans journal.log).")
        }
        Ok(chemin) => match avec_com(|| ouvrir_dans_editeur(parent, &chemin)) {
            Err(e) => {
                logging::erreur(&format!(
                    "Paramètres : ouverture de {} impossible ({e}).",
                    chemin.display()
                ));
                Some("Impossible d'ouvrir le journal des modifications (détails dans journal.log).")
            }
            Ok(()) => {
                logging::info("Paramètres : journal des modifications ouvert.");
                None
            }
        },
    };
    OUVERTURE_EN_COURS.with(|c| c.set(false));
    if let (Some(parent), Some(texte)) = (parent, echec) {
        super::pages::message(parent, texte);
    }
}

/// Ouvre le lien `hwnd` dans le navigateur par défaut (URL constante),
/// avec anti-rebond ([`reserver_ouverture`]).
unsafe fn ouvrir(hwnd: HWND) {
    let Some(lien) = lien_de(GetDlgCtrlID(hwnd)) else { return };
    if !reserver_ouverture() {
        return;
    }
    let url: Vec<u16> = utf16_nul(lien.url().encode_utf16());
    let parent = GetParent(hwnd).ok();
    let resultat = avec_com(|| {
        ShellExecuteW(
            parent,
            w!("open"),
            PCWSTR(url.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    });
    OUVERTURE_EN_COURS.with(|c| c.set(false));
    let code = resultat.0 as isize;
    if code <= 32 {
        logging::erreur(&format!(
            "Paramètres : ouverture du lien « {} » ({}) impossible (ShellExecuteW = {code}).",
            lien.libelle(),
            lien.url()
        ));
        if let Some(parent) = parent {
            super::pages::message(
                parent,
                "Impossible d'ouvrir le lien dans le navigateur (détails dans journal.log).",
            );
        }
    } else {
        logging::info(&format!("Paramètres : lien « {} » ouvert.", lien.libelle()));
    }
}

unsafe fn etat(hwnd: HWND) -> isize {
    GetWindowLongPtrW(hwnd, GWLP_USERDATA)
}

unsafe fn changer_etat(hwnd: HWND, poser: isize, retirer: isize) {
    let avant = etat(hwnd);
    let apres = (avant | poser) & !retirer;
    if apres != avant {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, apres);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

unsafe fn dans_client(hwnd: HWND, lparam: LPARAM) -> bool {
    let mut rc = RECT::default();
    let p = point_souris(lparam);
    GetClientRect(hwnd, &mut rc).is_ok() && rect_de(rc).contient(p.x, p.y)
}

unsafe extern "system" fn procedure_lien(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.0.is_null() {
                peindre_lien(hwnd, hdc);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
                if let Ok(main) = LoadCursorW(None, IDC_HAND) {
                    let _ = SetCursor(Some(main));
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            if etat(hwnd) & LIEN_SURVOL == 0 {
                let mut suivi = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut suivi);
                changer_etat(hwnd, LIEN_SURVOL, 0);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            changer_etat(hwnd, 0, LIEN_SURVOL);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let _ = SetFocus(Some(hwnd));
            let _ = SetCapture(hwnd);
            changer_etat(hwnd, LIEN_PRESSE, 0);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let presse = etat(hwnd) & LIEN_PRESSE != 0;
            changer_etat(hwnd, 0, LIEN_PRESSE);
            if GetCapture() == hwnd {
                let _ = ReleaseCapture();
            }
            if presse && dans_client(hwnd, lparam) {
                activer(hwnd);
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            changer_etat(hwnd, 0, LIEN_PRESSE);
            LRESULT(0)
        }
        WM_GETDLGCODE => LRESULT(if est_entree(lparam) { DLGC_WANTMESSAGE as isize } else { 0 }),
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            // Répétition automatique ignorée (bit 30 : touche déjà enfoncée).
            let repetition = (lparam.0 >> 30) & 1 != 0;
            if (vk == VK_RETURN.0 || vk == VK_SPACE.0) && !repetition {
                activer(hwnd);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_UPDATEUISTATE => {
            let r = DefWindowProcW(hwnd, msg, wparam, lparam);
            let _ = InvalidateRect(Some(hwnd), None, false);
            r
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn peindre_lien(hwnd: HWND, hdc: HDC) {
    let mut rc = RECT::default();
    if GetClientRect(hwnd, &mut rc).is_err() {
        return;
    }
    let client = rect_de(rc);
    let Some(tampon) = Dib::new(client.largeur(), client.hauteur()) else { return };
    let p = palette();
    let f = polices();
    remplir(tampon.hdc, client, p.fond_contenu);
    let focus = GetFocus() == hwnd;
    let souligne = focus || etat(hwnd) & LIEN_SURVOL != 0;
    let police = if souligne { f.soulignee.h } else { f.normale.h };
    let texte = texte_fenetre(hwnd);
    ecrire(tampon.hdc, &texte, client, p.accent_texte, police, CENTRE);
    if focus && focus_visible(hwnd) {
        anneau(tampon.hdc, client, px(4), px(2).max(2), CouleurA::opaque(p.focus));
    }
    tampon.copier(hdc, 0, 0);
}
