//! Panneau de gauche (fenêtre enfant défilante `RustPizStudioPanneau`) :
//! onglet « Métadonnées » (contrôles natifs, validation immédiate) et
//! onglet « Shader » (éditeur, « Ajouter / Retirer le shader »,
//! « Vérifier », diagnostics).
//!
//! Validation immédiate : chaque frappe dans un champ texte modifie le
//! document (saisie fusionnée dans UNE entrée « Annuler » jusqu'à la perte
//! du focus) et le message de la bibliothèque s'affiche SOUS le champ, en
//! couleur d'erreur, avec un cadre rouge (jamais la couleur seule). Les
//! nombres sont lus par `saisie` (virgule ou point) : un texte illisible ou
//! hors bornes n'est PAS appliqué, le message le dit et le champ garde le
//! texte saisi. La durée s'applique à Entrée ou à la sortie du champ (elle
//! met les images clés à l'échelle : pas à chaque chiffre tapé).
//!
//! Les contrôles sont des enfants du panneau ; leur position suit le
//! défilement (`disposer`). Tous les objets GDI viennent de `gdi` (polices et
//! pinceaux partagés) : aucun n'est créé ici hors du double tampon.

use std::cell::{Cell, RefCell};

use rustpiz_studio::apparence::Theme;
use rustpiz_studio::diagnostics::{self, Diagnostic};
use rustpiz_studio::edition::Champ;
use rustpiz_studio::geometrie::{dpi, Rect};
use rustpiz_studio::panneau::{
    self as pn, borner_defilement, index_courbe, index_unite, ChampPanneau, DispositionPanneau, DispositionShader, GenreChamp,
    MesuresPanneau, NB_CHAMPS, OPTIONS_COURBE, OPTIONS_UNITE,
};
use rustpiz_studio::saisie;
use rustpiz_rpfx::paquet::SHADER_MAX;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, SetBkColor, SetBkMode, SetTextColor, HDC, PAINTSTRUCT, TRANSPARENT};
use windows::Win32::UI::Controls::{
    SetScrollInfo, DRAWITEMSTRUCT, EM_GETLINECOUNT, EM_LINEINDEX, EM_LINELENGTH, EM_SCROLLCARET, EM_SETLIMITTEXT, EM_SETREADONLY, EM_SETSEL,
    EM_SETTABSTOPS,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetScrollInfo, LoadCursorW, RegisterClassW, SendMessageW,
    SetWindowPos, ShowWindow, CBN_KILLFOCUS, CBN_SELCHANGE, CBN_SETFOCUS, CBS_DROPDOWNLIST, CB_ADDSTRING, CB_GETCURSEL,
    CB_SETCURSEL, CB_SETITEMHEIGHT, EN_CHANGE, EN_KILLFOCUS, EN_MAXTEXT, EN_SETFOCUS, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE,
    ES_NOHIDESEL, ES_WANTRETURN, IDC_ARROW, LBN_DBLCLK, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY, LB_ADDSTRING, LB_GETCURSEL,
    LB_RESETCONTENT, LB_SETHORIZONTALEXTENT, SB_BOTTOM, SB_LINEDOWN, SB_LINEUP, SB_PAGEDOWN, SB_PAGEUP, SB_THUMBTRACK, SB_TOP,
    SB_VERT, SCROLLINFO, SIF_ALL, SIF_DISABLENOSCROLL, SIF_PAGE, SIF_POS, SIF_RANGE, SIF_TRACKPOS,
    SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE, SW_SHOWNA, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COMMAND, WM_CTLCOLOREDIT,
    WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DRAWITEM, WM_ERASEBKGND, WM_MOUSEWHEEL, WM_PAINT, WM_SETFONT, WM_SIZE,
    WM_VSCROLL, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN, WS_EX_CONTROLPARENT, WS_HSCROLL, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
    HMENU, BS_OWNERDRAW,
};

use super::boutons::{self, Genre};
use super::etat::{avec, en_ecriture_programmee, noter_poignee, poignee, Fenetre, Gravite, Onglet};
use super::gdi::{self, Dib, Fond};
use super::principale::{self, Origine};
use super::theme::{habiller, Habit};
use super::{definir_texte, large, texte_fenetre, SS_LEFT, SS_NOPREFIX};

pub(crate) const CLASSE: PCWSTR = w!("RustPizStudioPanneau");

const ID_CHAMP: i32 = 2000;
const ID_LIBELLE: i32 = 2100;
const ID_MESSAGE: i32 = 2200;
const ID_TITRE_PB: i32 = 2300;
const ID_PB: i32 = 2301;
const ID_INFO: i32 = 2400;
pub(crate) const ID_B_SHADER: i32 = 2401;
pub(crate) const ID_B_VERIFIER: i32 = 2402;
const ID_NOTE: i32 = 2403;
const ID_CODE: i32 = 2404;
const ID_TITRE_DIAG: i32 = 2405;
const ID_DIAG: i32 = 2406;

/// Nombre maximal de problèmes listés (les suivants sont comptés).
const PROBLEMES_AFFICHES: usize = 12;

const NOTE_SHADER: &str = "L'aperçu de Studio n'exécute jamais le shader : seules les transformations des pistes \
y sont montrées. « Vérifier » lance le vérificateur de RustPiz puis la compilation de contrôle (d3dcompiler_47.dll, \
ps_4_0, 3 s au plus), comme à l'import dans RustPiz. Dans l'éditeur, Tab insère une tabulation ; Ctrl+Tab passe au \
contrôle suivant. Le code doit rester en ASCII, sans « # ».";

#[derive(Clone, Copy, Default)]
struct Controles {
    champs: [isize; NB_CHAMPS],
    libelles: [isize; NB_CHAMPS],
    messages: [isize; NB_CHAMPS],
    titre_pb: isize,
    pb: isize,
    info: isize,
    b_shader: isize,
    b_verif: isize,
    note: isize,
    code: isize,
    titre_diag: isize,
    diag: isize,
}

/// Textes calculés par [`synchroniser`] (mesurés par [`disposer`]).
#[derive(Clone, Default)]
struct Textes {
    messages: [String; NB_CHAMPS],
    visibles: [bool; NB_CHAMPS],
    problemes: String,
    info: String,
}

thread_local! {
    static CTRL: Cell<Option<Controles>> = const { Cell::new(None) };
    static TEXTES: RefCell<Textes> = RefCell::new(Textes::default());
    static DISP_META: RefCell<Option<DispositionPanneau>> = const { RefCell::new(None) };
    static DISP_SHADER: Cell<Option<DispositionShader>> = const { Cell::new(None) };
    static DEFIL: Cell<i32> = const { Cell::new(0) };
    static FOCUS: Cell<i32> = const { Cell::new(0) };
    static DIAGS: RefCell<Vec<Diagnostic>> = const { RefCell::new(Vec::new()) };
    static DIAG_PERIME: Cell<bool> = const { Cell::new(false) };
    static TAMPON: RefCell<Option<Dib>> = const { RefCell::new(None) };
    /// Nombre de problèmes au dernier [`synchroniser`] (barre d'état).
    static NB_PROBLEMES: Cell<usize> = const { Cell::new(0) };
}

/// Nombre de problèmes du document au dernier [`synchroniser`].
pub(crate) fn nombre_problemes() -> usize {
    NB_PROBLEMES.with(|n| n.get())
}

fn h(brut: isize) -> HWND {
    HWND(brut as *mut core::ffi::c_void)
}

fn controles() -> Option<Controles> {
    CTRL.with(|c| c.get())
}

/// Enregistre la classe du panneau.
pub(crate) unsafe fn enregistrer(instance: HINSTANCE) {
    let classe = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: instance,
        lpszClassName: CLASSE,
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        ..Default::default()
    };
    let _ = RegisterClassW(&classe);
}

unsafe fn creer_ctrl(parent: HWND, instance: HINSTANCE, classe: PCWSTR, texte: &str, style: WINDOW_STYLE, id: i32) -> isize {
    let t = large(texte);
    CreateWindowExW(
        WINDOW_EX_STYLE(0),
        classe,
        PCWSTR(t.as_ptr()),
        WS_CHILD | style,
        0,
        0,
        10,
        10,
        Some(parent),
        Some(HMENU(id as isize as *mut core::ffi::c_void)),
        Some(instance),
        None,
    )
    .map(|h| h.0 as isize)
    .unwrap_or(0)
}

/// Crée le panneau et tous ses contrôles (ordre = ordre de tabulation).
pub(crate) unsafe fn creer(parent: HWND, instance: HINSTANCE) -> HWND {
    let Ok(panneau) = CreateWindowExW(
        WS_EX_CONTROLPARENT,
        CLASSE,
        PCWSTR::null(),
        WS_CHILD | WS_VISIBLE | WS_VSCROLL | WS_CLIPCHILDREN,
        0,
        0,
        10,
        10,
        Some(parent),
        Some(HMENU(3001isize as *mut core::ffi::c_void)),
        Some(instance),
        None,
    ) else {
        return HWND::default();
    };
    noter_poignee(Fenetre::Panneau, panneau);
    let statique = WINDOW_STYLE(SS_LEFT.0 | SS_NOPREFIX.0);
    let mut c = Controles::default();
    for (k, champ) in ChampPanneau::TOUS.iter().enumerate() {
        c.libelles[k] = creer_ctrl(panneau, instance, w!("STATIC"), champ.libelle(), statique, ID_LIBELLE + k as i32);
        let id = ID_CHAMP + k as i32;
        c.champs[k] = match champ.genre() {
            GenreChamp::Texte | GenreChamp::Nombre => {
                creer_ctrl(panneau, instance, w!("EDIT"), "", WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32), id)
            }
            GenreChamp::Multiligne => creer_ctrl(
                panneau,
                instance,
                w!("EDIT"),
                "",
                WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32),
                id,
            ),
            GenreChamp::Liste => {
                let liste = creer_ctrl(panneau, instance, w!("COMBOBOX"), "", WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE(CBS_DROPDOWNLIST as u32), id);
                let options: Vec<&str> = if *champ == ChampPanneau::Unite {
                    OPTIONS_UNITE.iter().map(|(_, l)| *l).collect()
                } else {
                    OPTIONS_COURBE.iter().map(|(_, l)| *l).collect()
                };
                for o in options {
                    let t = large(o);
                    let _ = SendMessageW(h(liste), CB_ADDSTRING, Some(WPARAM(0)), Some(LPARAM(t.as_ptr() as isize)));
                }
                liste
            }
        };
        if champ.genre() != GenreChamp::Liste {
            let _ = SendMessageW(h(c.champs[k]), EM_SETLIMITTEXT, Some(WPARAM(rustpiz_studio::edition::SAISIE_MAX)), None);
        }
        c.messages[k] = creer_ctrl(panneau, instance, w!("STATIC"), "", statique, ID_MESSAGE + k as i32);
    }
    c.titre_pb = creer_ctrl(panneau, instance, w!("STATIC"), "", statique, ID_TITRE_PB);
    c.pb = creer_ctrl(panneau, instance, w!("STATIC"), "", statique, ID_PB);
    c.info = creer_ctrl(panneau, instance, w!("STATIC"), "", statique, ID_INFO);
    let bouton = WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32);
    c.b_shader = creer_ctrl(panneau, instance, w!("BUTTON"), "Ajouter un shader", bouton, ID_B_SHADER);
    c.b_verif = creer_ctrl(panneau, instance, w!("BUTTON"), "Vérifier", bouton, ID_B_VERIFIER);
    c.note = creer_ctrl(panneau, instance, w!("STATIC"), NOTE_SHADER, statique, ID_NOTE);
    c.code = creer_ctrl(
        panneau,
        instance,
        w!("EDIT"),
        "",
        WS_TABSTOP | WS_VSCROLL | WS_HSCROLL | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL | ES_AUTOHSCROLL | ES_WANTRETURN | ES_NOHIDESEL) as u32),
        ID_CODE,
    );
    // Limite en caractères du contrôle (CR des fins de ligne compris) : le
    // double de la limite du format ; le document refuse au-delà de
    // SHADER_MAX octets (message dans la barre d'état).
    let _ = SendMessageW(h(c.code), EM_SETLIMITTEXT, Some(WPARAM(2 * SHADER_MAX as usize)), None);
    // Tabulations de 4 caractères (16 unités de boîte de dialogue).
    let taquets: [u32; 1] = [16];
    let _ = SendMessageW(h(c.code), EM_SETTABSTOPS, Some(WPARAM(1)), Some(LPARAM(taquets.as_ptr() as isize)));
    c.titre_diag = creer_ctrl(panneau, instance, w!("STATIC"), "", statique, ID_TITRE_DIAG);
    c.diag = creer_ctrl(
        panneau,
        instance,
        w!("LISTBOX"),
        "",
        WS_TABSTOP | WS_VSCROLL | WS_HSCROLL | WINDOW_STYLE((LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32),
        ID_DIAG,
    );
    CTRL.with(|x| x.set(Some(c)));
    appliquer_polices();
    panneau
}

/// Toutes les poignées des contrôles du panneau.
fn tous(c: &Controles) -> Vec<isize> {
    let mut v = Vec::with_capacity(3 * NB_CHAMPS + 10);
    v.extend_from_slice(&c.champs);
    v.extend_from_slice(&c.libelles);
    v.extend_from_slice(&c.messages);
    v.extend_from_slice(&[c.titre_pb, c.pb, c.info, c.b_shader, c.b_verif, c.note, c.code, c.titre_diag, c.diag]);
    v
}

/// Donne les polices courantes aux contrôles (création, changement de DPI).
pub(crate) unsafe fn appliquer_polices() {
    let Some(c) = controles() else { return };
    let p = gdi::polices();
    for x in tous(&c) {
        let police = if x == c.code { p.code } else if x == c.titre_pb || x == c.titre_diag { p.interface_gras } else { p.interface };
        let _ = SendMessageW(h(x), WM_SETFONT, Some(WPARAM(police.0 as usize)), Some(LPARAM(1)));
    }
    // Hauteur du champ de sélection des listes : celle d'une ligne.
    for (k, champ) in ChampPanneau::TOUS.iter().enumerate() {
        if champ.genre() == GenreChamp::Liste {
            let hl = (p.ligne + dpi(6.0, p.dpi as f32 / 96.0)) as usize;
            let _ = SendMessageW(h(c.champs[k]), CB_SETITEMHEIGHT, Some(WPARAM(usize::MAX)), Some(LPARAM(hl as isize)));
        }
    }
}

/// Habille les contrôles au thème (barres de défilement, listes).
pub(crate) unsafe fn appliquer_theme(theme: Theme) {
    let Some(c) = controles() else { return };
    habiller(poignee(Fenetre::Panneau), Habit::Defilement, theme);
    for (k, champ) in ChampPanneau::TOUS.iter().enumerate() {
        let habit = if champ.genre() == GenreChamp::Liste { Habit::Liste } else { Habit::Defilement };
        habiller(h(c.champs[k]), habit, theme);
    }
    habiller(h(c.code), Habit::Defilement, theme);
    habiller(h(c.diag), Habit::Defilement, theme);
}

/// Remise à zéro (nouveau document) : défilement, diagnostics.
pub(crate) unsafe fn reinitialiser() {
    DEFIL.with(|d| d.set(0));
    definir_diagnostics(Vec::new(), false);
}

/// Index du champ d'un contrôle.
fn champ_de(c: &Controles, hwnd: isize) -> Option<usize> {
    c.champs.iter().position(|x| *x == hwnd && hwnd != 0)
}

// ---------------------------------------------------------------------------
// Synchronisation document -> contrôles
// ---------------------------------------------------------------------------

/// Valeur affichée d'un champ.
enum Valeur {
    Texte(String),
    Liste(usize),
}

/// Met les contrôles en accord avec le document. `forcer` : réécrit aussi
/// les champs en erreur de saisie et le champ qui a le focus (annuler,
/// nouveau document) ; `origine` : contrôle à ne pas réécrire (celui qu'on
/// est en train de taper).
pub(crate) unsafe fn synchroniser(forcer: bool, origine: Option<Origine>) {
    let Some(c) = controles() else { return };
    let focus = GetFocus().0 as isize;
    let Some((valeurs, textes, shader, bouton_shader, verif_actif)) = avec(|a| {
        let doc = &a.doc;
        let m = doc.modele();
        let mut valeurs: Vec<Valeur> = Vec::with_capacity(NB_CHAMPS);
        let mut t = Textes::default();
        for (k, champ) in ChampPanneau::TOUS.iter().enumerate() {
            valeurs.push(match champ {
                ChampPanneau::Id => Valeur::Texte(m.id.clone()),
                ChampPanneau::Nom => Valeur::Texte(m.nom.clone()),
                ChampPanneau::Auteur => Valeur::Texte(m.auteur.clone()),
                ChampPanneau::Version => Valeur::Texte(m.version.clone()),
                ChampPanneau::Licence => Valeur::Texte(m.licence.clone()),
                ChampPanneau::Description => Valeur::Texte(diagnostics::vers_edit(&m.description)),
                ChampPanneau::Duree => Valeur::Texte(m.duree_ms.to_string()),
                ChampPanneau::Unite => Valeur::Liste(index_unite(m.temps)),
                ChampPanneau::CentreX => Valeur::Texte(m.centre.map(|c| saisie::texte_nombre(c[0])).unwrap_or_default()),
                ChampPanneau::CentreY => Valeur::Texte(m.centre.map(|c| saisie::texte_nombre(c[1])).unwrap_or_default()),
                ChampPanneau::Marge => Valeur::Texte(m.marge.map(saisie::texte_nombre).unwrap_or_default()),
                ChampPanneau::Courbe => Valeur::Liste(index_courbe(m.courbe_progression)),
            });
            let message = match champ {
                ChampPanneau::CentreY => None,
                ChampPanneau::CentreX => a.erreurs_saisie[k]
                    .clone()
                    .or_else(|| a.erreurs_saisie[ChampPanneau::CentreY.index()].clone())
                    .or_else(|| doc.message_champ(Champ::Centre)),
                ChampPanneau::Unite => a.erreurs_saisie[k].clone(),
                _ => a.erreurs_saisie[k].clone().or_else(|| doc.message_champ(champ.champ_document())),
            };
            t.messages[k] = message.unwrap_or_default();
            t.visibles[k] = match champ {
                ChampPanneau::Marge => doc.a_shader() || m.marge.is_some(),
                ChampPanneau::Courbe => doc.a_shader() || m.courbe_progression.is_some(),
                _ => true,
            };
        }
        let problemes = doc.problemes();
        NB_PROBLEMES.with(|n| n.set(problemes.len()));
        t.problemes = if problemes.is_empty() {
            "Aucun problème : l'effet peut être enregistré et installé.".to_string()
        } else {
            let mut s: Vec<String> = problemes.iter().take(PROBLEMES_AFFICHES).map(|p| format!("• {}", p.message)).collect();
            if problemes.len() > PROBLEMES_AFFICHES {
                s.push(format!("… et {} autre(s).", problemes.len() - PROBLEMES_AFFICHES));
            }
            s.join("\n")
        };
        let shader = doc.shader().map(str::to_string);
        t.info = match &shader {
            None => "Cet effet n'a pas de shader : RustPiz anime l'image de la fenêtre avec les pistes. \
                     Un shader (HLSL) permet de calculer chaque pixel et ouvre les pistes p0 à p7."
                .to_string(),
            Some(s) => format!(
                "Effet avec shader (HLSL, ps_4_0) : {} ligne(s), {} octets sur {SHADER_MAX}. Pistes p0 à p7 disponibles ; \
                 le flou est interdit.",
                diagnostics::nombre_lignes(s),
                s.len()
            ),
        };
        let titre_pb = if problemes.is_empty() { "Validation".to_string() } else { format!("Problèmes à corriger ({})", problemes.len()) };
        (valeurs, (t, titre_pb), shader, if doc.a_shader() { "Retirer le shader" } else { "Ajouter un shader" }, doc.a_shader())
    }) else {
        return;
    };
    let (t, titre_pb) = textes;
    let sauf_champ = match origine {
        Some(Origine::Champ(ch)) => Some(ch.index()),
        _ => None,
    };
    for (k, v) in valeurs.iter().enumerate() {
        let ctrl = c.champs[k];
        if Some(k) == sauf_champ {
            continue;
        }
        let en_erreur = avec(|a| a.erreurs_saisie[k].is_some()).unwrap_or(false);
        let genre = ChampPanneau::TOUS[k].genre();
        if !forcer && (en_erreur || (ctrl == focus && genre == GenreChamp::Nombre)) {
            continue;
        }
        match v {
            Valeur::Texte(s) => {
                definir_texte(h(ctrl), s);
                if ctrl == focus && forcer {
                    let n = s.encode_utf16().count();
                    let _ = SendMessageW(h(ctrl), EM_SETSEL, Some(WPARAM(n)), Some(LPARAM(n as isize)));
                }
            }
            Valeur::Liste(i) => {
                let actuel = SendMessageW(h(ctrl), CB_GETCURSEL, None, None).0;
                if actuel != *i as isize {
                    super::etat::ecriture_programmee(|| {
                        let _ = SendMessageW(h(ctrl), CB_SETCURSEL, Some(WPARAM(*i)), None);
                    });
                }
            }
        }
    }
    for k in 0..NB_CHAMPS {
        definir_texte(h(c.messages[k]), &t.messages[k]);
    }
    definir_texte(h(c.titre_pb), &titre_pb);
    definir_texte(h(c.pb), &t.problemes);
    definir_texte(h(c.info), &t.info);
    definir_texte(h(c.b_shader), bouton_shader);
    let compilation = super::shader::en_cours();
    definir_texte(h(c.b_verif), if compilation { "Compilation…" } else { "Vérifier" });
    // Pas désactivé pendant une compilation (le focus clavier serait perdu) :
    // un second clic est refusé avec un message.
    let _ = EnableWindow(h(c.b_verif), verif_actif);
    // Éditeur du shader.
    let code = h(c.code);
    let _ = SendMessageW(code, EM_SETREADONLY, Some(WPARAM(usize::from(shader.is_none()))), None);
    if origine != Some(Origine::Shader) {
        let voulu = diagnostics::vers_edit(shader.as_deref().unwrap_or(""));
        if (forcer || c.code != focus || shader.is_none()) && texte_fenetre(code) != voulu {
            definir_texte(code, &voulu);
        }
    }
    TEXTES.with(|x| {
        if let Ok(mut x) = x.try_borrow_mut() {
            *x = t;
        }
    });
    maj_titre_diagnostics();
    disposer();
    let p = poignee(Fenetre::Panneau);
    if !p.0.is_null() {
        let _ = InvalidateRect(Some(p), None, false);
        for x in [c.b_shader, c.b_verif] {
            let _ = InvalidateRect(Some(h(x)), None, false);
        }
    }
}

// ---------------------------------------------------------------------------
// Mise en page et défilement
// ---------------------------------------------------------------------------

unsafe fn client(hwnd: HWND) -> (i32, i32) {
    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    ((rc.right - rc.left).max(0), (rc.bottom - rc.top).max(0))
}

/// Place les contrôles selon l'onglet, les messages et le défilement.
pub(crate) unsafe fn disposer() {
    let panneau = poignee(Fenetre::Panneau);
    let Some(c) = controles() else { return };
    if panneau.0.is_null() {
        return;
    }
    let (l, hv) = client(panneau);
    let Some((onglet, facteur)) = avec(|a| (a.onglet, a.facteur())) else { return };
    let p = gdi::polices();
    let marge = dpi(pn::MARGE, facteur).min(l / 4);
    let largeur_texte = (l - 2 * marge).max(1);
    let t = TEXTES.with(|t| t.try_borrow().map(|t| t.clone()).unwrap_or_default());
    // Placements (repère du contenu) : (poignée, rectangle, visible).
    let mut places: Vec<(isize, Rect, bool)> = Vec::with_capacity(3 * NB_CHAMPS + 10);
    let total;
    let meta = onglet == Onglet::Metadonnees;
    if meta {
        let mut m = MesuresPanneau::new(l, facteur, p.ligne);
        for (k, champ) in ChampPanneau::TOUS.iter().enumerate() {
            let largeur = if matches!(champ, ChampPanneau::CentreX | ChampPanneau::CentreY) { largeur_texte / 2 } else { largeur_texte };
            m.lignes_libelle[k] = gdi::lignes(champ.libelle(), largeur).max(1);
            m.lignes_message[k] = gdi::lignes(&t.messages[k], largeur_texte);
            m.visibles[k] = t.visibles[k];
        }
        m.lignes_problemes = gdi::lignes(&t.problemes, largeur_texte).max(1);
        let d = pn::disposer(&m);
        for (k, pl) in d.champs.iter().enumerate() {
            let vis = m.visibles[k];
            places.push((c.libelles[k], pl.libelle, vis));
            places.push((c.champs[k], pl.controle, vis));
            places.push((c.messages[k], pl.message, vis && !pl.message.est_vide()));
        }
        places.push((c.titre_pb, d.titre_problemes, true));
        places.push((c.pb, d.problemes, true));
        total = d.hauteur_totale;
        DISP_META.with(|x| {
            if let Ok(mut x) = x.try_borrow_mut() {
                *x = Some(d);
            }
        });
    } else {
        let ligne_code = ligne_police_code();
        let d = pn::disposer_shader(l, hv, facteur, p.ligne, ligne_code, gdi::lignes(&t.info, largeur_texte), gdi::lignes(NOTE_SHADER, largeur_texte));
        let un = dpi(1.0, facteur);
        let interieur = Rect::new(d.diagnostics.gauche + un, d.diagnostics.haut + un, d.diagnostics.droite - un, d.diagnostics.bas - un);
        places.extend_from_slice(&[
            (c.info, d.info, true),
            (c.b_shader, d.bouton_shader, true),
            (c.b_verif, d.bouton_verifier, true),
            (c.note, d.note, true),
            (c.code, d.code, true),
            (c.titre_diag, d.titre_diagnostics, true),
            (c.diag, interieur, true),
        ]);
        total = d.hauteur_totale;
        DISP_SHADER.with(|x| x.set(Some(d)));
    }
    let defil = borner_defilement(DEFIL.with(|d| d.get()), total, hv);
    DEFIL.with(|d| d.set(defil));
    let si = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS | SIF_DISABLENOSCROLL,
        nMin: 0,
        nMax: (total - 1).max(0),
        nPage: hv.max(0) as u32,
        nPos: defil,
        nTrackPos: 0,
    };
    let _ = SetScrollInfo(panneau, SB_VERT, &si, true);
    // Contrôles de l'autre onglet : masqués.
    let visibles_ici: Vec<isize> = places.iter().map(|(x, _, _)| *x).collect();
    for x in tous(&c) {
        if !visibles_ici.contains(&x) {
            let _ = ShowWindow(h(x), SW_HIDE);
        }
    }
    for (x, r, vis) in places {
        if x == 0 {
            continue;
        }
        if !vis || r.est_vide() {
            let _ = ShowWindow(h(x), SW_HIDE);
            continue;
        }
        // Les listes déroulantes ont besoin de la hauteur de la liste dépliée.
        let hauteur = if c.champs.iter().enumerate().any(|(k, y)| *y == x && ChampPanneau::TOUS[k].genre() == GenreChamp::Liste) {
            r.hauteur() + 8 * p.ligne
        } else {
            r.hauteur()
        };
        let _ = SetWindowPos(h(x), None, r.gauche, r.haut - defil, r.largeur(), hauteur, SWP_NOZORDER | SWP_NOACTIVATE);
        let _ = ShowWindow(h(x), SW_SHOWNA);
    }
    let _ = SendMessageW(h(c.diag), LB_SETHORIZONTALEXTENT, Some(WPARAM(dpi(2400.0, facteur).max(1) as usize)), None);
    let _ = InvalidateRect(Some(panneau), None, false);
}

/// Hauteur d'une ligne de la police du code.
unsafe fn ligne_police_code() -> i32 {
    let p = gdi::polices();
    gdi::hauteur_police(p.code, p.ligne)
}

/// Défile de `dy` px.
unsafe fn defiler(dy: i32) {
    if dy == 0 {
        return;
    }
    DEFIL.with(|d| d.set(d.get() + dy));
    disposer();
}

/// Défile pour rendre visible le contrôle `x` (focus au clavier).
unsafe fn rendre_visible(x: isize) {
    let Some(c) = controles() else { return };
    let panneau = poignee(Fenetre::Panneau);
    let (_, hv) = client(panneau);
    let rect = if let Some(k) = champ_de(&c, x) {
        DISP_META.with(|d| d.try_borrow().ok().and_then(|d| d.as_ref().map(|d| d.champs[k].cadre)))
    } else {
        None
    };
    let Some(r) = rect else { return };
    let defil = DEFIL.with(|d| d.get());
    let marge = dpi(8.0, avec(|a| a.facteur()).unwrap_or(1.0));
    if r.haut - marge < defil {
        defiler(r.haut - marge - defil);
    } else if r.bas + marge > defil + hv {
        defiler(r.bas + marge - defil - hv);
    }
}

// ---------------------------------------------------------------------------
// Dessin
// ---------------------------------------------------------------------------

unsafe fn peindre(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    if hdc.0.is_null() {
        let _ = EndPaint(hwnd, &ps);
        return;
    }
    let (l, hv) = client(hwnd);
    let p = gdi::palette();
    let defil = DEFIL.with(|d| d.get());
    let focus = FOCUS.with(|f| f.get());
    let f = avec(|a| a.facteur()).unwrap_or(1.0);
    let onglet = avec(|a| a.onglet).unwrap_or(Onglet::Metadonnees);
    let t = TEXTES.with(|t| t.try_borrow().map(|t| t.clone()).unwrap_or_default());
    TAMPON.with(|tp| {
        let Ok(mut tp) = tp.try_borrow_mut() else { return };
        let Some(dib) = Dib::assurer(&mut tp, l, hv) else { return };
        gdi::remplir(dib.hdc, Rect::new(0, 0, l, hv), p.fond_barre);
        let un = dpi(1.0, f).max(1);
        let deux = dpi(2.0, f).max(2);
        let decaler = |r: Rect| Rect::new(r.gauche, r.haut - defil, r.droite, r.bas - defil);
        let mut cadres: Vec<(Rect, bool, bool)> = Vec::new();
        if onglet == Onglet::Metadonnees {
            if let Some(d) = DISP_META.with(|d| d.try_borrow().ok().and_then(|d| d.clone())) {
                for (k, champ) in ChampPanneau::TOUS.iter().enumerate() {
                    if !t.visibles[k] || champ.genre() == GenreChamp::Liste {
                        continue;
                    }
                    let erreur = !t.messages[k].is_empty()
                        || (*champ == ChampPanneau::CentreY && !t.messages[ChampPanneau::CentreX.index()].is_empty());
                    cadres.push((decaler(d.champs[k].cadre), erreur, focus == ID_CHAMP + k as i32));
                }
            }
        } else if let Some(d) = DISP_SHADER.with(|d| d.get()) {
            cadres.push((decaler(d.cadre_code), false, focus == ID_CODE));
            cadres.push((decaler(d.diagnostics), false, focus == ID_DIAG));
        }
        for (r, erreur, a_focus) in cadres {
            gdi::remplir(dib.hdc, r, p.fond_champ);
            let (couleur, e) = if erreur {
                (p.erreur, deux)
            } else if a_focus {
                (p.accent, deux)
            } else {
                (p.bord, un)
            };
            gdi::cadre(dib.hdc, r, e, couleur);
        }
        dib.copier(hdc, 0, 0);
    });
    let _ = EndPaint(hwnd, &ps);
}

/// Couleurs d'un contrôle statique ou d'un champ.
unsafe fn couleurs(hdc: HDC, ctrl: isize) -> LRESULT {
    let Some(c) = controles() else { return LRESULT(0) };
    let p = gdi::palette();
    let _ = SetBkMode(hdc, TRANSPARENT);
    let champ = c.champs.contains(&ctrl) || ctrl == c.code || ctrl == c.diag;
    if champ {
        let _ = SetTextColor(hdc, gdi::cref(p.texte));
        let _ = SetBkColor(hdc, gdi::cref(p.fond_champ));
        return LRESULT(gdi::pinceau(Fond::Champ).0 as isize);
    }
    let pb_erreur = TEXTES.with(|t| t.try_borrow().map(|t| !t.problemes.starts_with("Aucun")).unwrap_or(false));
    let couleur = if c.messages.contains(&ctrl) || (ctrl == c.pb && pb_erreur) {
        p.erreur
    } else if ctrl == c.note || ctrl == c.info || ctrl == c.pb {
        p.texte_secondaire
    } else {
        p.texte
    };
    let _ = SetTextColor(hdc, gdi::cref(couleur));
    let _ = SetBkColor(hdc, gdi::cref(p.fond_barre));
    LRESULT(gdi::pinceau(Fond::Barre).0 as isize)
}

// ---------------------------------------------------------------------------
// Saisie
// ---------------------------------------------------------------------------

/// Texte d'un champ du panneau.
fn texte_champ(c: &Controles, champ: ChampPanneau) -> String {
    texte_fenetre(h(c.champs[champ.index()]))
}

/// Une frappe dans le champ `k`.
unsafe fn champ_change(c: &Controles, k: usize) {
    let champ = ChampPanneau::TOUS[k];
    let texte = texte_champ(c, champ);
    match champ.genre() {
        GenreChamp::Texte | GenreChamp::Multiligne => {
            let valeur = if champ == ChampPanneau::Description { diagnostics::depuis_edit(&texte) } else { texte };
            avec(|a| match a.doc.definir_texte(champ.champ_document(), &valeur) {
                Ok(_) => a.erreurs_saisie[k] = None,
                Err(r) => a.erreurs_saisie[k] = Some(r.message),
            });
        }
        GenreChamp::Nombre => match champ {
            ChampPanneau::Duree => {
                let r = saisie::parser_duree(&texte);
                avec(|a| a.erreurs_saisie[k] = r.err());
            }
            ChampPanneau::CentreX | ChampPanneau::CentreY => {
                let (x, y) = (texte_champ(c, ChampPanneau::CentreX), texte_champ(c, ChampPanneau::CentreY));
                let r = saisie::parser_centre(&x, &y);
                avec(|a| {
                    let (ix, iy) = (ChampPanneau::CentreX.index(), ChampPanneau::CentreY.index());
                    a.erreurs_saisie[iy] = None;
                    a.erreurs_saisie[ix] = match r {
                        Ok(centre) => a.doc.definir_centre(centre).err().map(|e| e.message),
                        Err(m) => Some(m),
                    };
                });
            }
            ChampPanneau::Marge => {
                let r = saisie::parser_marge(&texte);
                avec(|a| {
                    a.erreurs_saisie[k] = match r {
                        Ok(m) => a.doc.definir_marge(m).err().map(|e| e.message),
                        Err(m) => Some(m),
                    };
                });
            }
            _ => {}
        },
        GenreChamp::Liste => {}
    }
    principale::document_change(Some(Origine::Champ(champ)));
}

/// Nouveau choix dans une liste.
unsafe fn liste_change(c: &Controles, k: usize) {
    let champ = ChampPanneau::TOUS[k];
    let i = SendMessageW(h(c.champs[k]), CB_GETCURSEL, None, None).0;
    if i < 0 {
        return;
    }
    let i = i as usize;
    avec(|a| {
        let r = match champ {
            ChampPanneau::Unite => OPTIONS_UNITE.get(i).map(|(u, _)| a.doc.definir_unite_temps(*u)),
            ChampPanneau::Courbe => OPTIONS_COURBE.get(i).map(|(cp, _)| a.doc.definir_courbe_progression(*cp)),
            _ => None,
        };
        if let Some(Err(e)) = r {
            a.noter(e.message, Gravite::Erreur);
        }
    });
    // La liste est réécrite d'après le document (choix refusé : annulé).
    principale::document_change(None);
}

/// Validation d'un champ (Entrée, sortie du champ) : la durée est
/// appliquée, les nombres valides sont réécrits sous forme normalisée.
unsafe fn valider_champ(c: &Controles, k: usize) {
    let champ = ChampPanneau::TOUS[k];
    avec(|a| a.doc.sceller());
    if champ == ChampPanneau::Duree {
        let texte = texte_champ(c, champ);
        avec(|a| match saisie::parser_duree(&texte) {
            Ok(v) if v == a.doc.modele().duree_ms => a.erreurs_saisie[k] = None,
            Ok(v) => {
                a.erreurs_saisie[k] = a.doc.definir_duree(v, true).err().map(|e| e.message);
                a.doc.sceller();
            }
            Err(m) => a.erreurs_saisie[k] = Some(m),
        });
    }
    if champ.genre() == GenreChamp::Nombre {
        // Réécriture normalisée des champs numériques sans erreur.
        let sans_erreur = avec(|a| a.erreurs_saisie[k].is_none()).unwrap_or(false);
        if sans_erreur {
            principale::document_change(None);
            let valeur = avec(|a| {
                let m = a.doc.modele();
                match champ {
                    ChampPanneau::Duree => m.duree_ms.to_string(),
                    ChampPanneau::CentreX => m.centre.map(|c| saisie::texte_nombre(c[0])).unwrap_or_default(),
                    ChampPanneau::CentreY => m.centre.map(|c| saisie::texte_nombre(c[1])).unwrap_or_default(),
                    ChampPanneau::Marge => m.marge.map(saisie::texte_nombre).unwrap_or_default(),
                    _ => String::new(),
                }
            });
            if let Some(v) = valeur {
                definir_texte(h(c.champs[k]), &v);
            }
            return;
        }
    }
    principale::document_change(None);
}

/// Entrée pressée (commande IDOK de la boucle de dialogue) : traitée si le
/// focus est dans le panneau.
pub(crate) unsafe fn valider_focus() -> bool {
    let Some(c) = controles() else { return false };
    let focus = GetFocus().0 as isize;
    if let Some(k) = champ_de(&c, focus) {
        valider_champ(&c, k);
        return true;
    }
    if focus == c.diag && focus != 0 {
        aller_au_diagnostic();
        return true;
    }
    false
}

/// Le contrôle est l'éditeur du shader (Tab y insère une tabulation).
pub(crate) fn est_editeur_shader(hwnd: HWND) -> bool {
    controles().is_some_and(|c| c.code != 0 && c.code == hwnd.0 as isize)
}

/// Une frappe dans l'éditeur du shader.
unsafe fn code_change(c: &Controles) {
    let texte = diagnostics::depuis_edit(&texte_fenetre(h(c.code)));
    avec(|a| {
        if !a.doc.a_shader() {
            return;
        }
        if a.doc.shader() != Some(texte.as_str()) {
            if let Err(r) = a.doc.definir_shader(&texte) {
                a.noter(r.message, Gravite::Erreur);
            }
        }
    });
    if !DIAGS.with(|d| d.try_borrow().map(|d| d.is_empty()).unwrap_or(true)) && !DIAG_PERIME.with(|p| p.replace(true)) {
        maj_titre_diagnostics();
    }
    principale::document_change(Some(Origine::Shader));
}

// ---------------------------------------------------------------------------
// Diagnostics
// ---------------------------------------------------------------------------

unsafe fn maj_titre_diagnostics() {
    let Some(c) = controles() else { return };
    let vide = DIAGS.with(|d| d.try_borrow().map(|d| d.is_empty()).unwrap_or(true));
    let perime = DIAG_PERIME.with(|p| p.get());
    let titre = if vide {
        "Diagnostics : cliquez sur « Vérifier »".to_string()
    } else if perime {
        "Diagnostics (le shader a changé depuis : vérifiez de nouveau)".to_string()
    } else {
        "Diagnostics (double-clic ou Entrée : aller à la ligne)".to_string()
    };
    definir_texte(h(c.titre_diag), &titre);
}

/// Remplace la liste des diagnostics.
pub(crate) unsafe fn definir_diagnostics(liste: Vec<Diagnostic>, perime: bool) {
    let Some(c) = controles() else { return };
    let diag = h(c.diag);
    let _ = SendMessageW(diag, LB_RESETCONTENT, None, None);
    for d in &liste {
        let t = large(&d.libelle());
        let _ = SendMessageW(diag, LB_ADDSTRING, Some(WPARAM(0)), Some(LPARAM(t.as_ptr() as isize)));
    }
    DIAGS.with(|x| {
        if let Ok(mut x) = x.try_borrow_mut() {
            *x = liste;
        }
    });
    DIAG_PERIME.with(|p| p.set(perime));
    maj_titre_diagnostics();
}

/// Place le curseur de l'éditeur sur la ligne du diagnostic choisi.
unsafe fn aller_au_diagnostic() {
    let Some(c) = controles() else { return };
    let i = SendMessageW(h(c.diag), LB_GETCURSEL, None, None).0;
    if i < 0 {
        return;
    }
    let Some((ligne, colonne)) = DIAGS.with(|d| d.try_borrow().ok().and_then(|d| d.get(i as usize).and_then(|x| x.ligne.map(|l| (l, x.colonne))))) else {
        return;
    };
    aller_a(ligne, colonne);
}

/// Curseur de l'éditeur en `ligne` (1..), `colonne` (1..) si donnée.
pub(crate) unsafe fn aller_a(ligne: u32, colonne: Option<u32>) {
    let Some(c) = controles() else { return };
    let code = h(c.code);
    let n = SendMessageW(code, EM_GETLINECOUNT, None, None).0.max(1) as u32;
    let l = ligne.clamp(1, n) - 1;
    let debut = SendMessageW(code, EM_LINEINDEX, Some(WPARAM(l as usize)), None).0;
    if debut < 0 {
        return;
    }
    let longueur = SendMessageW(code, EM_LINELENGTH, Some(WPARAM(debut as usize)), None).0.max(0);
    let col = colonne.map(|c| (c.saturating_sub(1) as isize).min(longueur)).unwrap_or(0);
    let pos = (debut + col) as usize;
    let _ = SetFocus(Some(code));
    let _ = SendMessageW(code, EM_SETSEL, Some(WPARAM(pos)), Some(LPARAM(pos as isize)));
    let _ = SendMessageW(code, EM_SCROLLCARET, None, None);
}

/// Donne le focus à l'éditeur du shader.
pub(crate) unsafe fn focus_code() {
    if let Some(c) = controles() {
        let _ = SetFocus(Some(h(c.code)));
    }
}

// ---------------------------------------------------------------------------
// Procédure
// ---------------------------------------------------------------------------

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            peindre(hwnd);
            LRESULT(0)
        }
        WM_SIZE => {
            disposer();
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => couleurs(HDC(wparam.0 as *mut core::ffi::c_void), lparam.0),
        WM_DRAWITEM => {
            let d = lparam.0 as *const DRAWITEMSTRUCT;
            if !d.is_null() {
                boutons::dessiner(&*d, Genre::Bouton { actif: false });
            }
            LRESULT(1)
        }
        WM_VSCROLL => {
            let mut si = SCROLLINFO { cbSize: std::mem::size_of::<SCROLLINFO>() as u32, fMask: SIF_ALL | SIF_TRACKPOS, ..Default::default() };
            if GetScrollInfo(hwnd, SB_VERT, &mut si).is_ok() {
                let ligne = gdi::polices().ligne.max(1) * 2;
                let page = si.nPage as i32;
                let code = (wparam.0 & 0xFFFF) as i32;
                let pos = match code {
                    c if c == SB_LINEUP.0 => Some(si.nPos - ligne),
                    c if c == SB_LINEDOWN.0 => Some(si.nPos + ligne),
                    c if c == SB_PAGEUP.0 => Some(si.nPos - page),
                    c if c == SB_PAGEDOWN.0 => Some(si.nPos + page),
                    c if c == SB_THUMBTRACK.0 => Some(si.nTrackPos),
                    c if c == SB_TOP.0 => Some(0),
                    c if c == SB_BOTTOM.0 => Some(si.nMax),
                    _ => None,
                };
                if let Some(pos) = pos {
                    defiler(pos - DEFIL.with(|d| d.get()));
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
            let ligne = gdi::polices().ligne.max(1);
            defiler(-delta * 3 * ligne / 120);
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            let Some(c) = controles() else { return LRESULT(0) };
            if id == ID_B_SHADER && code == 0 {
                let a_shader = avec(|a| a.doc.a_shader()).unwrap_or(false);
                principale::executer(if a_shader {
                    rustpiz_studio::commandes::Commande::RetirerShader
                } else {
                    rustpiz_studio::commandes::Commande::AjouterShader
                });
            } else if id == ID_B_VERIFIER && code == 0 {
                principale::verifier_shader();
            } else if id == ID_DIAG && code == LBN_DBLCLK {
                aller_au_diagnostic();
            } else if id == ID_CODE {
                match code {
                    c2 if c2 == EN_CHANGE && !en_ecriture_programmee() => code_change(&c),
                    c2 if c2 == EN_MAXTEXT => {
                        principale::noter_message(&format!("L'éditeur est plein (le format limite le shader à {SHADER_MAX} octets)."), Gravite::Erreur)
                    }
                    c2 if c2 == EN_SETFOCUS || c2 == EN_KILLFOCUS => {
                        FOCUS.with(|f| f.set(if c2 == EN_SETFOCUS { id } else { 0 }));
                        if c2 == EN_KILLFOCUS {
                            avec(|a| a.doc.sceller());
                        }
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                    _ => {}
                }
            } else if (ID_CHAMP..ID_CHAMP + NB_CHAMPS as i32).contains(&id) {
                let k = (id - ID_CHAMP) as usize;
                let liste = ChampPanneau::TOUS[k].genre() == GenreChamp::Liste;
                match code {
                    c2 if !liste && c2 == EN_CHANGE => {
                        if !en_ecriture_programmee() {
                            champ_change(&c, k);
                        }
                    }
                    c2 if liste && c2 == CBN_SELCHANGE => {
                        if !en_ecriture_programmee() {
                            liste_change(&c, k);
                        }
                    }
                    c2 if (!liste && c2 == EN_SETFOCUS) || (liste && c2 == CBN_SETFOCUS) => {
                        FOCUS.with(|f| f.set(id));
                        rendre_visible(c.champs[k]);
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                    c2 if (!liste && c2 == EN_KILLFOCUS) || (liste && c2 == CBN_KILLFOCUS) => {
                        if FOCUS.with(|f| f.get()) == id {
                            FOCUS.with(|f| f.set(0));
                        }
                        if !liste {
                            valider_champ(&c, k);
                        } else {
                            avec(|a| a.doc.sceller());
                        }
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            TAMPON.with(|t| {
                if let Ok(mut t) = t.try_borrow_mut() {
                    *t = None;
                }
            });
            CTRL.with(|c| c.set(None));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
