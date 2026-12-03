//! Boutons dessinés par Studio (`BS_OWNERDRAW`) : transport, onglets,
//! « Appliquer », bouton du shader. Le texte affiché est celui de la
//! fenêtre (`SetWindowTextW`), donc lu aussi par les lecteurs d'écran.
//! Double tampon : le bouton est composé en mémoire puis copié d'un bloc.

use rustpiz_studio::geometrie::Rect;
use rustpiz_studio::vectoriel::{CouleurA, Forme, Toile};
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED};

use super::gdi::{self, Dib, UNE_LIGNE_CENTREE};
use super::texte_fenetre;

/// Apparence d'un bouton.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Genre {
    /// Bouton ordinaire ; `actif` : état « enfoncé » (lecture, boucle).
    Bouton { actif: bool },
    /// Onglet du panneau ; `choisi` : onglet affiché.
    Onglet { choisi: bool },
}

/// Dessine le bouton décrit par `d`.
pub(crate) unsafe fn dessiner(d: &DRAWITEMSTRUCT, genre: Genre) {
    let r = gdi::rect_de(d.rcItem);
    let (l, h) = (r.largeur(), r.hauteur());
    let Some(mut dib) = Dib::new(l, h) else { return };
    let p = gdi::palette();
    let f = gdi::polices().dpi as f32 / 96.0;
    let presse = d.itemState.0 & ODS_SELECTED.0 != 0;
    let desactive = d.itemState.0 & ODS_DISABLED.0 != 0;
    let focus = d.itemState.0 & ODS_FOCUS.0 != 0 && d.itemState.0 & ODS_NOFOCUSRECT.0 == 0;
    let texte = texte_fenetre(d.hwndItem);
    let mut toile = Toile::new(l as u32, h as u32);
    let couleur_texte;
    match genre {
        Genre::Onglet { choisi } => {
            toile.effacer(if choisi { p.fond_contenu } else { p.fond_barre });
            if choisi {
                let e = (3.0 * f).round().max(2.0) as i32;
                toile.remplir_rect(0, h - e, l, h, CouleurA::opaque(p.accent));
            } else {
                toile.remplir_rect(0, h - (f.round() as i32).max(1), l, h, CouleurA::opaque(p.separateur));
            }
            if presse {
                toile.remplir_rect(0, 0, l, h, CouleurA::avec_alpha(p.fond_survol, 160));
            }
            couleur_texte = if choisi { p.texte } else { p.texte_secondaire };
            if focus {
                let m = 4.0 * f;
                toile.remplir(
                    &[Forme::Contour {
                        forme: Box::new(Forme::RectArrondi { x0: m, y0: m, x1: l as f32 - m, y1: h as f32 - m, rayon: 4.0 * f }),
                        epaisseur: 2.0 * f,
                    }],
                    CouleurA::opaque(p.focus),
                );
            }
        }
        Genre::Bouton { actif } => {
            toile.effacer(p.fond_barre);
            let (fond, bord) = if actif {
                (if presse { p.accent_presse } else { p.accent }, p.accent)
            } else if presse {
                (p.fond_survol, p.bord_survol)
            } else {
                (p.fond_champ, p.bord)
            };
            let rayon = 5.0 * f;
            let corps = Forme::RectArrondi { x0: 0.5, y0: 0.5, x1: l as f32 - 0.5, y1: h as f32 - 0.5, rayon };
            toile.remplir(std::slice::from_ref(&corps), CouleurA::opaque(fond));
            toile.remplir(&[Forme::Contour { forme: Box::new(corps), epaisseur: f.max(1.0) }], CouleurA::opaque(bord));
            if focus {
                let m = 2.5 * f;
                toile.remplir(
                    &[Forme::Contour {
                        forme: Box::new(Forme::RectArrondi { x0: m, y0: m, x1: l as f32 - m, y1: h as f32 - m, rayon: (rayon - 2.0 * f).max(1.0) }),
                        epaisseur: 1.5 * f,
                    }],
                    CouleurA::opaque(if actif { p.texte_sur_accent } else { p.focus }),
                );
            }
            couleur_texte = if desactive {
                p.texte_desactive
            } else if actif {
                p.texte_sur_accent
            } else {
                p.texte
            };
        }
    }
    dib.charger(&toile, 0, 0);
    let polices = gdi::polices();
    let police = match genre {
        Genre::Onglet { choisi: true } => polices.interface_gras,
        _ => polices.interface,
    };
    let marge = (6.0 * f) as i32;
    gdi::ecrire(dib.hdc, &texte, Rect::new(marge, 0, (l - marge).max(marge), h), couleur_texte, police, UNE_LIGNE_CENTREE);
    dib.copier(HDC(d.hDC.0), r.gauche, r.haut);
}
