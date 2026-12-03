//! Compilation de CONTRÔLE du shader, identique à celle de l'import de
//! RustPiz (`src/animations/perso/import.rs` + `d3d_commun::compiler`) :
//!
//! - `d3dcompiler_47.dll` chargée DYNAMIQUEMENT, depuis System32 seulement
//!   (`LoadLibraryExW(LOAD_LIBRARY_SEARCH_SYSTEM32)`), résolue une fois ;
//! - source = `hlsl::composer` de la bibliothèque (prélude, tampon de
//!   constantes, aides, `#line 1 "shader.hlsl"`, code, épilogue), nom de
//!   source `shader.hlsl`, point d'entrée `ps_effet`, profil `ps_4_0`,
//!   options `D3DCOMPILE_ENABLE_STRICTNESS | D3DCOMPILE_OPTIMIZATION_LEVEL3` ;
//! - fil dédié à pile de 16 Mio, attente BORNÉE à
//!   `hlsl::COMPILATION_MAX_MS` (3000 ms) ; au-delà le fil est abandonné
//!   (il finit seul, son résultat est ignoré) ; deux fils abandonnés encore
//!   actifs bloquent toute nouvelle compilation ; code compilé limité à
//!   `hlsl::BYTECODE_MAX` octets.
//!
//! Différence avec RustPiz : l'attente ne BLOQUE PAS l'interface. Le fil
//! poste [`WM_COMPILATION`] à la fenêtre principale ; un minuteur de 3 s
//! déclare le dépassement. Une seule compilation à la fois.

use std::cell::RefCell;
use std::ffi::{c_void, CString};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::OnceLock;
use std::time::Instant;

use rustpiz_rpfx::hlsl::{BYTECODE_MAX, COMPILATION_MAX_MS};
use windows::core::{s, w, Interface, HRESULT, PCSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer, WM_APP};

/// Message posté par le fil de compilation (wParam : jeton).
pub(crate) const WM_COMPILATION: u32 = WM_APP + 1;
/// Minuteur du délai maximal de compilation.
pub(crate) const MINUTEUR_COMPILATION: usize = 2;

/// `D3DCOMPILE_ENABLE_STRICTNESS | D3DCOMPILE_OPTIMIZATION_LEVEL3`.
const DRAPEAUX_COMPILATION: u32 = 0x0800 | 0x8000;
/// Longueur maximale des messages du compilateur conservés (caractères).
const MESSAGES_MAX: usize = 8000;
/// Fils abandonnés encore actifs au-delà desquels on refuse.
const FILS_ABANDONNES_MAX: usize = 2;

static FILS: AtomicUsize = AtomicUsize::new(0);

struct JetonFil;

impl Drop for JetonFil {
    fn drop(&mut self) {
        FILS.fetch_sub(1, Ordering::SeqCst);
    }
}

type FnD3DCompile = unsafe extern "system" fn(
    psrcdata: *const c_void,
    srcdatasize: usize,
    psourcename: PCSTR,
    pdefines: *const c_void,
    pinclude: *mut c_void,
    pentrypoint: PCSTR,
    ptarget: PCSTR,
    flags1: u32,
    flags2: u32,
    ppcode: *mut *mut c_void,
    pperrormsgs: *mut *mut c_void,
) -> HRESULT;

static D3DCOMPILE: OnceLock<Result<FnD3DCompile, String>> = OnceLock::new();

/// `D3DCompile` (System32 seulement), résolue une fois pour le processus.
fn charger() -> Result<FnD3DCompile, String> {
    D3DCOMPILE
        .get_or_init(|| unsafe {
            let module = LoadLibraryExW(w!("d3dcompiler_47.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
                .map_err(|e| format!("chargement de d3dcompiler_47.dll impossible — HRESULT {:#010x}", e.code().0 as u32))?;
            match GetProcAddress(module, s!("D3DCompile")) {
                // SAFETY : signature documentée de D3DCompile (d3dcompiler.h).
                Some(f) => Ok(std::mem::transmute::<unsafe extern "system" fn() -> isize, FnD3DCompile>(f)),
                None => Err("D3DCompile introuvable dans d3dcompiler_47.dll".into()),
            }
        })
        .clone()
}

/// Résultat brut d'une compilation.
pub(crate) enum Brut {
    Reussie { octets: usize, avertissements: String },
    Echec { hresult: u32, messages: String },
}

unsafe fn texte_blob(b: &ID3DBlob) -> String {
    let p = b.GetBufferPointer() as *const u8;
    let n = b.GetBufferSize();
    if p.is_null() || n == 0 {
        return String::new();
    }
    String::from_utf8_lossy(std::slice::from_raw_parts(p, n)).trim_end_matches('\0').trim_end().chars().take(MESSAGES_MAX).collect()
}

/// Appel de `D3DCompile` (fil de compilation).
unsafe fn compiler(f: FnD3DCompile, source: &str) -> Brut {
    let (Ok(nom), Ok(entree), Ok(profil)) = (CString::new("shader.hlsl"), CString::new("ps_effet"), CString::new("ps_4_0")) else {
        return Brut::Echec { hresult: 0, messages: "paramètres de compilation invalides".into() };
    };
    let mut code: *mut c_void = std::ptr::null_mut();
    let mut erreurs: *mut c_void = std::ptr::null_mut();
    let hr = f(
        source.as_ptr() as *const c_void,
        source.len(),
        PCSTR(nom.as_ptr() as *const u8),
        std::ptr::null(),
        std::ptr::null_mut(),
        PCSTR(entree.as_ptr() as *const u8),
        PCSTR(profil.as_ptr() as *const u8),
        DRAPEAUX_COMPILATION,
        0,
        &mut code,
        &mut erreurs,
    );
    let code = (!code.is_null()).then(|| ID3DBlob::from_raw(code));
    let erreurs = (!erreurs.is_null()).then(|| ID3DBlob::from_raw(erreurs));
    let messages = erreurs.as_ref().map(|b| texte_blob(b)).unwrap_or_default();
    if hr.is_err() {
        return Brut::Echec { hresult: hr.0 as u32, messages };
    }
    match code {
        Some(c) if c.GetBufferSize() > 0 && !c.GetBufferPointer().is_null() => Brut::Reussie { octets: c.GetBufferSize(), avertissements: messages },
        _ => Brut::Echec { hresult: hr.0 as u32, messages: "aucun code produit".into() },
    }
}

/// Raison de la compilation (suite à donner au résultat).
pub(crate) enum But {
    /// « Vérifier » : diagnostics dans l'onglet Shader.
    Verifier { lignes: u32 },
    /// « Installer dans RustPiz » : octets validés à installer si la
    /// compilation réussit.
    Installer { octets: Vec<u8>, id: String, nom: String },
}

/// Issue d'une compilation de contrôle.
pub(crate) enum Issue {
    Reussie { octets: usize, avertissements: String, ms: u128 },
    Echec { hresult: u32, messages: String },
    /// Code compilé au-delà de `BYTECODE_MAX`.
    TropGros(usize),
    /// Délai de 3 s dépassé (fil abandonné).
    TropLongue(u128),
    /// Fil de compilation arrêté sans résultat.
    Interrompue,
}

struct EnCours {
    jeton: u64,
    but: But,
    debut: Instant,
    recepteur: Receiver<Brut>,
}

thread_local! {
    static EN_COURS: RefCell<Option<EnCours>> = const { RefCell::new(None) };
    static COMPTEUR: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Vrai si une compilation est en cours.
pub(crate) fn en_cours() -> bool {
    EN_COURS.with(|e| e.try_borrow().map(|e| e.is_some()).unwrap_or(true))
}

/// Lance la compilation de `source` (source COMPOSÉE). Erreur : message
/// prêt à afficher (compilateur absent, compilation déjà en cours, trop
/// de fils abandonnés, fil impossible).
pub(crate) unsafe fn lancer(hwnd: HWND, source: String, but: But) -> Result<(), String> {
    if en_cours() {
        return Err("Une compilation est déjà en cours.".into());
    }
    let f = charger().map_err(|e| format!("Compilateur de shaders indisponible ({e}) : un effet à shader ne peut pas être vérifié ni installé."))?;
    if FILS.load(Ordering::SeqCst) >= FILS_ABANDONNES_MAX {
        return Err("Des compilations abandonnées sont encore en cours : réessayez dans quelques instants (ou redémarrez Studio).".into());
    }
    FILS.fetch_add(1, Ordering::SeqCst);
    let jeton_fil = JetonFil;
    let jeton = COMPTEUR.with(|c| {
        let n = c.get().wrapping_add(1);
        c.set(n);
        n
    });
    let (envoi, recepteur) = mpsc::channel();
    let cible = hwnd.0 as isize;
    let lance = std::thread::Builder::new()
        .name("rustpiz-studio-compil".into())
        // Même pile que RustPiz : l'analyse du compilateur peut être très
        // récursive sur un shader à longues chaînes d'opérateurs.
        .stack_size(16 << 20)
        .spawn(move || {
            let _jeton = jeton_fil;
            // SAFETY : `compiler` n'appelle que D3DCompile (résolue depuis
            // System32) avec une source et des noms possédés par ce fil.
            let r = unsafe { compiler(f, &source) };
            if envoi.send(r).is_ok() {
                // SAFETY : PostMessageW est sûr depuis n'importe quel fil ;
                // une fenêtre détruite fait simplement échouer l'appel.
                unsafe {
                    let _ = PostMessageW(Some(HWND(cible as *mut c_void)), WM_COMPILATION, WPARAM(jeton as usize), LPARAM(0));
                }
            }
        });
    if let Err(e) = lance {
        return Err(format!("Fil de compilation impossible à créer ({e})."));
    }
    EN_COURS.with(|e| {
        if let Ok(mut e) = e.try_borrow_mut() {
            *e = Some(EnCours { jeton, but, debut: Instant::now(), recepteur });
        }
    });
    let _ = SetTimer(Some(hwnd), MINUTEUR_COMPILATION, COMPILATION_MAX_MS as u32, None);
    Ok(())
}

/// Résultat arrivé (`WM_COMPILATION` de jeton `jeton`) ; `None` : jeton
/// périmé (compilation abandonnée) ou rien à lire.
pub(crate) unsafe fn recevoir(hwnd: HWND, jeton: u64) -> Option<(But, Issue)> {
    let pris = EN_COURS.with(|e| {
        let mut e = e.try_borrow_mut().ok()?;
        let courant = e.as_ref()?;
        if courant.jeton != jeton {
            return None;
        }
        let r = match courant.recepteur.try_recv() {
            Ok(r) => Ok(r),
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(()),
        };
        e.take().map(|c| (c, r))
    })?;
    let _ = KillTimer(Some(hwnd), MINUTEUR_COMPILATION);
    let (c, r) = pris;
    let ms = c.debut.elapsed().as_millis();
    let issue = match r {
        Err(()) => Issue::Interrompue,
        Ok(Brut::Echec { hresult, messages }) => Issue::Echec { hresult, messages },
        Ok(Brut::Reussie { octets, .. }) if octets > BYTECODE_MAX => Issue::TropGros(octets),
        Ok(Brut::Reussie { .. }) if ms > COMPILATION_MAX_MS => Issue::TropLongue(ms),
        Ok(Brut::Reussie { octets, avertissements }) => Issue::Reussie { octets, avertissements, ms },
    };
    Some((c.but, issue))
}

/// Minuteur de 3 s : la compilation en cours est abandonnée.
pub(crate) unsafe fn delai_expire(hwnd: HWND) -> Option<(But, Issue)> {
    let _ = KillTimer(Some(hwnd), MINUTEUR_COMPILATION);
    let c = EN_COURS.with(|e| e.try_borrow_mut().ok().and_then(|mut e| e.take()))?;
    let ms = c.debut.elapsed().as_millis();
    // Le récepteur est abandonné : le fil finira seul, son envoi échouera.
    Some((c.but, Issue::TropLongue(ms)))
}
