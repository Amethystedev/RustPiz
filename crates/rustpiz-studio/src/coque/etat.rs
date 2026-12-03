//! État de l'application (fil unique de la boucle de messages).
//!
//! Règle de réentrance : l'état est dans un `RefCell` emprunté par
//! [`avec`] le temps d'un calcul ou d'un dessin GDI, JAMAIS pendant un appel
//! Win32 qui peut envoyer un message à nos fenêtres (`SetWindowTextW`,
//! `SetWindowPos`, `MessageBoxW`, `TrackPopupMenu`, boîtes « Ouvrir »…).
//! Un emprunt refusé (réentrance imprévue) fait simplement ignorer
//! l'opération (`None`), sans panique. Les poignées de fenêtres et le
//! drapeau d'écriture programmée sont des `Cell` (lisibles à tout moment).

use std::cell::{Cell, RefCell};
use std::time::Instant;

use rustpiz_rpfx::Cible;
use rustpiz_studio::apercu::Apercu;
use rustpiz_studio::apparence::{Couleur, Theme};
use rustpiz_studio::chrono_vue::{Glisser, Touche, VueChrono};
use rustpiz_studio::edition::{Document, SelImage};
use rustpiz_studio::geometrie::Rect;
use rustpiz_studio::lecture::Lecture;
use rustpiz_studio::panneau::NB_CHAMPS;
use windows::Win32::Foundation::HWND;

/// Gravité d'un message de la barre d'état.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gravite {
    Info,
    Erreur,
}

/// Onglet du panneau de gauche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Onglet {
    Metadonnees,
    Shader,
}

/// Glisser en cours dans la timeline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Glissement {
    pub g: Glisser,
    /// Session d'historique (glisser d'une image clé).
    pub session: Option<u64>,
    /// Le document a été modifié par ce glisser (Échap l'annule).
    pub modifie: bool,
}

/// État complet de l'éditeur.
pub(crate) struct App {
    pub doc: Document,
    pub lecture: Lecture,
    pub vue: VueChrono,
    pub apercu: Apercu,
    pub selection: Option<SelImage>,
    pub piste_choisie: Option<Cible>,
    pub survol: Touche,
    pub glisser: Option<Glissement>,
    /// Session d'historique des ajustements au clavier (Ctrl+flèches).
    pub session_clavier: Option<u64>,
    pub theme: Theme,
    pub accent: Option<Couleur>,
    pub dpi: u32,
    pub onglet: Onglet,
    pub message: Option<(String, Gravite)>,
    /// Saisie refusée par champ du panneau (nombre illisible, borne...) :
    /// le document n'a pas été modifié, le champ garde le texte saisi.
    pub erreurs_saisie: [Option<String>; NB_CHAMPS],
    /// Défilement vertical du panneau (px).
    pub defil_panneau: i32,
    /// Dernier rafraîchissement de la timeline pendant la lecture (ms).
    pub derniere_chrono_ms: f64,
    pub horloge: Instant,
}

impl App {
    pub fn new(doc: Document, theme: Theme, accent: Option<Couleur>, dpi: u32) -> App {
        let facteur = rustpiz_studio::geometrie::facteur_dpi(dpi);
        let vue = VueChrono::new(Rect::new(0, 0, 0, 0), facteur, &doc);
        let lecture = Lecture::new(doc.duree_ms());
        App {
            doc,
            lecture,
            vue,
            apercu: Apercu::new(),
            selection: None,
            piste_choisie: None,
            survol: Touche::Rien,
            glisser: None,
            session_clavier: None,
            theme,
            accent,
            dpi,
            onglet: Onglet::Metadonnees,
            message: None,
            erreurs_saisie: Default::default(),
            defil_panneau: 0,
            derniere_chrono_ms: 0.0,
            horloge: Instant::now(),
        }
    }

    /// Facteur DPI (1 = 96 DPI).
    pub fn facteur(&self) -> f32 {
        rustpiz_studio::geometrie::facteur_dpi(self.dpi)
    }

    /// Heure monotone (ms) de l'horloge de lecture.
    pub fn maintenant_ms(&self) -> f64 {
        self.horloge.elapsed().as_secs_f64() * 1000.0
    }

    /// Remplace le document (Nouveau, Ouvrir) : sélection, lecture, vue et
    /// saisies remises à zéro.
    pub fn remplacer_document(&mut self, doc: Document) {
        let mut lecture = Lecture::new(doc.duree_ms());
        lecture.boucle = self.lecture.boucle;
        lecture.definir_sens(self.lecture.sens);
        lecture.definir_vitesse(self.lecture.vitesse());
        lecture.au_debut();
        self.lecture = lecture;
        let zone = self.vue.disp.zone;
        self.vue = VueChrono::new(zone, self.facteur(), &doc);
        self.doc = doc;
        self.selection = None;
        self.piste_choisie = self.doc.pistes().first().copied();
        self.survol = Touche::Rien;
        self.glisser = None;
        self.session_clavier = None;
        self.erreurs_saisie = Default::default();
        self.defil_panneau = 0;
    }

    /// Remet la sélection et la piste choisie en accord avec le document.
    pub fn verifier_selection(&mut self) {
        if let Some(s) = self.selection {
            if self.doc.image(s).is_none() {
                self.selection = None;
            }
        }
        if let Some(c) = self.piste_choisie {
            if !self.doc.pistes().contains(&c) {
                self.piste_choisie = None;
            }
        }
        if self.piste_choisie.is_none() {
            self.piste_choisie = self.selection.map(|s| s.cible).or_else(|| self.doc.pistes().first().copied());
        }
    }

    pub fn noter(&mut self, texte: impl Into<String>, gravite: Gravite) {
        self.message = Some((texte.into(), gravite));
    }
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    /// Fenêtres (0 : absente).
    static FENETRE: Cell<isize> = const { Cell::new(0) };
    static PANNEAU: Cell<isize> = const { Cell::new(0) };
    static APERCU: Cell<isize> = const { Cell::new(0) };
    static CHRONO: Cell<isize> = const { Cell::new(0) };
    /// Texte écrit par le programme dans un champ : `EN_CHANGE` ignoré.
    static ECRITURE: Cell<bool> = const { Cell::new(false) };
    /// Opération modale en cours (boîte « Ouvrir », confirmation) : les
    /// commandes de fichier sont refusées pendant ce temps.
    static MODAL: Cell<bool> = const { Cell::new(false) };
}

/// Emprunte l'état (None : absent ou déjà emprunté).
pub(crate) fn avec<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| match a.try_borrow_mut() {
        Ok(mut g) => g.as_mut().map(f),
        Err(_) => None,
    })
}

pub(crate) fn installer(app: App) {
    APP.with(|a| {
        if let Ok(mut g) = a.try_borrow_mut() {
            *g = Some(app);
        }
    });
}

pub(crate) fn retirer() {
    APP.with(|a| {
        if let Ok(mut g) = a.try_borrow_mut() {
            *g = None;
        }
    });
}

fn hwnd(brut: isize) -> HWND {
    HWND(brut as *mut core::ffi::c_void)
}

/// Poignées des fenêtres de l'application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fenetre {
    Principale,
    Panneau,
    Apercu,
    Chrono,
}

pub(crate) fn poignee(f: Fenetre) -> HWND {
    let cellule = |c: &'static std::thread::LocalKey<Cell<isize>>| c.with(|v| v.get());
    hwnd(match f {
        Fenetre::Principale => cellule(&FENETRE),
        Fenetre::Panneau => cellule(&PANNEAU),
        Fenetre::Apercu => cellule(&APERCU),
        Fenetre::Chrono => cellule(&CHRONO),
    })
}

pub(crate) fn noter_poignee(f: Fenetre, h: HWND) {
    let v = h.0 as isize;
    match f {
        Fenetre::Principale => FENETRE.with(|c| c.set(v)),
        Fenetre::Panneau => PANNEAU.with(|c| c.set(v)),
        Fenetre::Apercu => APERCU.with(|c| c.set(v)),
        Fenetre::Chrono => CHRONO.with(|c| c.set(v)),
    }
}

/// Exécute `f` avec le drapeau « écriture programmée » levé.
pub(crate) fn ecriture_programmee<R>(f: impl FnOnce() -> R) -> R {
    let avant = ECRITURE.with(|c| c.replace(true));
    let r = f();
    ECRITURE.with(|c| c.set(avant));
    r
}

pub(crate) fn en_ecriture_programmee() -> bool {
    ECRITURE.with(|c| c.get())
}

/// Vrai si une opération modale est en cours.
pub(crate) fn modal_en_cours() -> bool {
    MODAL.with(|c| c.get())
}

/// Garde d'opération modale (relâchée au `Drop`) ; `None` si une opération
/// modale est déjà en cours.
pub(crate) struct GardeModale;

impl GardeModale {
    pub fn prendre() -> Option<GardeModale> {
        if MODAL.with(|c| c.replace(true)) {
            None
        } else {
            Some(GardeModale)
        }
    }
}

impl Drop for GardeModale {
    fn drop(&mut self) {
        MODAL.with(|c| c.set(false));
    }
}
