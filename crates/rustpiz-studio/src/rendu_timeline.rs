//! Dessin de la timeline (logique pure) : règle, pistes, courbes
//! interpolées, images clés (choisie, survolée), tête de lecture, pour les
//! thèmes sombre et clair.
//!
//! La toile produite couvre la zone de la timeline
//! ([`DispositionChrono::zone`](crate::chrono_vue::DispositionChrono)) ; les
//! coordonnées de la toile et des textes sont relatives au coin haut gauche
//! de cette zone. Les textes (graduations, noms de pistes, plages) sont des
//! [`CommandeTexte`] dessinées ensuite par la coque (GDI).
//!
//! Forme des images clés selon l'interpolation du segment qui y ARRIVE :
//! losange = linéaire (et première image), carré = palier, rond = courbes
//! d'accélération (entrée, sortie, entrée et sortie).

use rustpiz_rpfx::{Cible, Interp};

use crate::apparence::{couleur_piste, palette_accentuee, Couleur, Theme};
use crate::chrono_vue::{valeur_vers_y, Touche, VueChrono, RAYON_IMAGE};
use crate::edition::{nom_piste, unite_piste, Document, SelImage};
use crate::evaluation;
use crate::geometrie::{dpi, Rect};
use crate::texte::{nombre_fr, AlignH, AlignV, CommandeTexte, ImageRendue, TaillePolice};
use crate::vectoriel::{pt, CouleurA, Forme, Point, Toile};

/// État d'affichage fourni par la coque.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EtatAffichage {
    pub theme: Theme,
    pub accent: Option<Couleur>,
    /// Image clé choisie.
    pub selection: Option<SelImage>,
    /// Élément survolé (résultat de `VueChrono::toucher`).
    pub survol: Touche,
    /// Piste choisie (surlignée).
    pub piste_choisie: Option<Cible>,
    /// Temps de la tête de lecture (chronologie, ms).
    pub tete_ms: f64,
    /// La timeline a le focus clavier (anneau autour de l'image choisie).
    pub focus: bool,
}

impl EtatAffichage {
    pub fn new(theme: Theme) -> EtatAffichage {
        EtatAffichage { theme, accent: None, selection: None, survol: Touche::Rien, piste_choisie: None, tete_ms: 0.0, focus: false }
    }
}

/// Valeur affichée d'une borne de plage selon la piste.
fn texte_valeur(c: Cible, v: f64) -> String {
    let dec = match c {
        Cible::Rotation | Cible::Flou => 1,
        Cible::P(_) => 2,
        _ => 2,
    };
    let u = unite_piste(c);
    if u.is_empty() || u.starts_with('×') {
        nombre_fr(v, dec)
    } else {
        format!("{} {u}", nombre_fr(v, dec))
    }
}

/// Forme d'une image clé centrée en `(x, y)`.
fn forme_image(interp: Interp, x: f32, y: f32, r: f32) -> Forme {
    match interp {
        Interp::Lineaire => Forme::Polygone { points: vec![pt(x, y - r * 1.25), pt(x + r * 1.25, y), pt(x, y + r * 1.25), pt(x - r * 1.25, y)] },
        Interp::Palier => Forme::RectArrondi { x0: x - r, y0: y - r, x1: x + r, y1: y + r, rayon: r * 0.25 },
        _ => Forme::Disque { centre: pt(x, y), rayon: r * 1.05 },
    }
}

/// Rend la timeline (toile de la taille de la zone de `vue`).
pub fn rendre(vue: &VueChrono, doc: &Document, etat: &EtatAffichage) -> ImageRendue {
    let d = &vue.disp;
    let mut toile = Toile::new(d.zone.largeur().max(0) as u32, d.zone.hauteur().max(0) as u32);
    let mut textes = Vec::new();
    if toile.largeur() == 0 || toile.hauteur() == 0 {
        return ImageRendue { toile, textes };
    }
    let f = d.facteur;
    let p = palette_accentuee(etat.theme, etat.accent);
    let (ox, oy) = (d.zone.gauche, d.zone.haut);
    // Rectangles dans le repère de la toile.
    let loc = |r: Rect| Rect::new(r.gauche - ox, r.haut - oy, r.droite - ox, r.bas - oy);
    let pistes = loc(d.pistes);
    let regle = loc(d.regle);
    let etiquettes = loc(d.etiquettes);
    let coin = loc(d.coin);
    let lx = |x: f64| (x - ox as f64) as f32;
    let ly = |y: f64| (y - oy as f64) as f32;
    let rect_plein = |t: &mut Toile, r: Rect, c: CouleurA| t.remplir_rect(r.gauche, r.haut, r.droite, r.bas, c);

    toile.effacer(p.fond_contenu);
    let un = dpi(1.0, f);
    let temps = &vue.temps;
    let duree = temps.duree_ms();
    let x_debut = temps.temps_vers_x(0.0);
    let x_fin = temps.temps_vers_x(duree);
    let marge_v = vue.marge_valeur();
    let rayon = (RAYON_IMAGE * f).max(2.0);
    let evaluateur = doc.evaluateur();
    let graduations = temps.graduations();

    // Zones hors de l'effet (avant 0, après la fin) : voile, sous les
    // courbes et les images clés (celles des bords restent entières).
    let voile = CouleurA::avec_alpha(p.fond_barre, 150);
    let xd = lx(x_debut).floor() as i32;
    let xf = lx(x_fin).ceil() as i32;
    let dans_effet = |r: Rect| Rect::new(r.gauche.max(xd), r.haut, r.droite.min(xf), r.bas);
    rect_plein(&mut toile, Rect::new(pistes.gauche, pistes.haut, xd.min(pistes.droite), pistes.bas), voile);
    rect_plein(&mut toile, Rect::new(xf.max(pistes.gauche), pistes.haut, pistes.droite, pistes.bas), voile);

    // ---- Pistes ------------------------------------------------------
    for (k, cible) in vue.pistes.cibles.iter().enumerate() {
        let ligne = vue.pistes.ligne(d, k);
        if ligne.bas <= d.pistes.haut || ligne.haut >= d.pistes.bas {
            continue;
        }
        let l = loc(ligne);
        if etat.piste_choisie == Some(*cible) {
            rect_plein(&mut toile, dans_effet(Rect::new(pistes.gauche, l.haut, pistes.droite, l.bas)), CouleurA::opaque(p.fond_selection));
        }
        // Filet bas de la ligne.
        rect_plein(&mut toile, Rect::new(pistes.gauche, l.bas - un, pistes.droite, l.bas), CouleurA::opaque(p.separateur));
        let plage = vue.pistes.plages[k];
        // Grille verticale (graduations majeures).
        for g in graduations.iter().filter(|g| g.majeure) {
            let x = lx(g.x).round() as i32;
            rect_plein(&mut toile, Rect::new(x, l.haut, x + un, l.bas - un), CouleurA::opaque(p.grille));
        }
        // Valeur neutre (ligne horizontale).
        let yn = ly(valeur_vers_y(&ligne, plage, marge_v, evaluation::neutre(*cible))).round() as i32;
        if yn > l.haut && yn < l.bas {
            rect_plein(&mut toile, Rect::new(pistes.gauche, yn, pistes.droite, yn + un), CouleurA::avec_alpha(p.texte_secondaire, 60));
        }
        // Courbe : un point tous les 2 px, plus les instants des images
        // clés (et 1 ms avant un palier).
        let couleur = couleur_piste(etat.theme, *cible);
        let images = doc.images_ms(*cible);
        let x0 = (pistes.gauche as f64 + ox as f64).max(x_debut);
        let x1 = (pistes.droite as f64 + ox as f64).min(x_fin);
        if x1 > x0 {
            let mut instants: Vec<f64> = Vec::new();
            let pas = (2.0 * f as f64).max(1.0);
            let mut x = x0;
            while x <= x1 && instants.len() < 20_000 {
                instants.push(temps.x_vers_temps(x));
                x += pas;
            }
            instants.push(temps.x_vers_temps(x1));
            let (ta, tb) = (temps.x_vers_temps(x0), temps.x_vers_temps(x1));
            for i in &images {
                for t in [i.t_ms - 1.0, i.t_ms - 0.001, i.t_ms] {
                    if t >= ta && t <= tb {
                        instants.push(t);
                    }
                }
            }
            instants.sort_by(f64::total_cmp);
            instants.dedup();
            let haut_l = l.haut as f32 + 1.0;
            let bas_l = l.bas as f32 - 1.0;
            let points: Vec<Point> = instants
                .iter()
                .filter_map(|t| {
                    let v = evaluateur.valeur(*cible, *t)?;
                    let y = ly(valeur_vers_y(&ligne, plage, marge_v, v)).clamp(haut_l, bas_l.max(haut_l));
                    Some(pt(lx(temps.temps_vers_x(*t)), y))
                })
                .collect();
            if points.len() >= 2 {
                toile.remplir(&[Forme::Trait { points, epaisseur: 2.0 * f, ferme: false }], CouleurA::opaque(couleur));
            }
        }
        // Images clés.
        for (index, image) in images.iter().enumerate() {
            let x = lx(temps.temps_vers_x(image.t_ms));
            let y = ly(valeur_vers_y(&ligne, plage, marge_v, image.v));
            if x < pistes.gauche as f32 - rayon * 2.0 || x > pistes.droite as f32 + rayon * 2.0 {
                continue;
            }
            let sel = SelImage { cible: *cible, index };
            let choisie = etat.selection == Some(sel);
            let survolee = etat.survol == Touche::ImageCle(sel);
            let r = if survolee { rayon + 1.5 * f } else { rayon };
            let interp = if index == 0 { Interp::Lineaire } else { image.interp };
            if choisie && etat.focus {
                toile.remplir(&[Forme::Anneau { centre: pt(x, y), rayon: r * 1.25 + 4.0 * f, epaisseur: 1.5 * f }], CouleurA::opaque(p.focus));
            }
            // Contour (fond) puis remplissage.
            toile.remplir(&[forme_image(interp, x, y, r + 1.5 * f)], CouleurA::opaque(if choisie { p.texte } else { p.fond_contenu }));
            let remplissage = if choisie {
                p.accent
            } else if survolee {
                couleur.melange(p.texte, 0.35)
            } else {
                couleur
            };
            toile.remplir(&[forme_image(interp, x, y, r)], CouleurA::opaque(remplissage));
        }
    }
    if vue.pistes.cibles.is_empty() {
        textes.push(
            CommandeTexte::new(pistes.gauche + pistes.largeur() / 2, pistes.haut + dpi(28.0, f), "Aucune piste : ajoutez-en une.", p.texte_secondaire)
                .aligner(AlignH::Centre, AlignV::Milieu)
                .largeur_max(pistes.largeur()),
        );
    }
    // Tête de lecture (trait).
    let xt = lx(temps.temps_vers_x(etat.tete_ms.clamp(0.0, duree)));
    let tete_visible = xt >= pistes.gauche as f32 - 1.0 && xt <= pistes.droite as f32 + 1.0;
    if tete_visible {
        let e = if etat.survol == Touche::TeteLecture { 3.0 * f } else { 2.0 * f };
        toile.remplir(
            &[Forme::Trait { points: vec![pt(xt, regle.bas as f32), pt(xt, pistes.bas as f32)], epaisseur: e, ferme: false }],
            CouleurA::opaque(p.accent),
        );
    }

    // ---- Règle --------------------------------------------------------
    rect_plein(&mut toile, regle, CouleurA::opaque(p.fond_champ));
    rect_plein(&mut toile, Rect::new(regle.gauche, regle.bas - un, regle.droite, regle.bas), CouleurA::opaque(p.separateur));
    for g in &graduations {
        let x = lx(g.x).round() as i32;
        if x < regle.gauche || x >= regle.droite {
            continue;
        }
        let h = if g.majeure { dpi(9.0, f) } else { dpi(4.0, f) };
        let c = if g.majeure { p.texte_secondaire } else { p.bord };
        rect_plein(&mut toile, Rect::new(x, regle.bas - un - h, x + un, regle.bas - un), CouleurA::opaque(c));
        if let Some(t) = &g.libelle {
            textes.push(
                CommandeTexte::new(x + dpi(3.0, f), regle.bas - un - h - dpi(1.0, f), t.clone(), p.texte_secondaire)
                    .taille(TaillePolice::Petite)
                    .aligner(AlignH::Gauche, AlignV::Bas),
            );
        }
    }
    // Fin de l'effet dans la règle.
    let xfin = lx(x_fin).round() as i32;
    if xfin >= regle.gauche && xfin < regle.droite {
        rect_plein(&mut toile, Rect::new(xfin, regle.haut, xfin + un, regle.bas), CouleurA::opaque(p.bord_survol));
    }
    // Poignée de la tête.
    if xt >= regle.gauche as f32 - 8.0 * f && xt <= regle.droite as f32 + 8.0 * f {
        let (w, h0, h1) = (6.0 * f, regle.haut as f32 + 4.0 * f, regle.bas as f32 - 2.0 * f);
        let poignee = Forme::Polygone {
            points: vec![pt(xt - w, h0), pt(xt + w, h0), pt(xt + w, h1 - w), pt(xt, h1), pt(xt - w, h1 - w)],
        };
        let c = if etat.survol == Touche::TeteLecture { p.accent_survol } else { p.accent };
        toile.remplir(&[poignee], CouleurA::opaque(c));
    }

    // ---- Étiquettes et coin -----------------------------------------
    rect_plein(&mut toile, etiquettes, CouleurA::opaque(p.fond_barre));
    rect_plein(&mut toile, coin, CouleurA::opaque(p.fond_barre));
    rect_plein(&mut toile, Rect::new(etiquettes.droite - un, coin.haut, etiquettes.droite, etiquettes.bas), CouleurA::opaque(p.separateur));
    rect_plein(&mut toile, Rect::new(coin.gauche, coin.bas - un, coin.droite, coin.bas), CouleurA::opaque(p.separateur));
    if coin.largeur() > 0 && coin.hauteur() > 0 {
        textes.push(
            CommandeTexte::new(coin.gauche + dpi(10.0, f), coin.haut + coin.hauteur() / 2, format!("{} ms", nombre_fr(etat.tete_ms.clamp(0.0, duree), 1)), p.texte)
                .taille(TaillePolice::Normale)
                .gras()
                .aligner(AlignH::Gauche, AlignV::Milieu)
                .largeur_max(coin.largeur() - dpi(14.0, f)),
        );
    }
    for (k, cible) in vue.pistes.cibles.iter().enumerate() {
        let ligne = loc(vue.pistes.ligne(d, k));
        if ligne.bas <= etiquettes.haut || ligne.haut >= etiquettes.bas {
            continue;
        }
        let choisie = etat.piste_choisie == Some(*cible);
        let survolee = etat.survol == Touche::Etiquette(*cible);
        let fond = if choisie {
            Some(p.fond_selection)
        } else if survolee {
            Some(p.fond_survol)
        } else {
            None
        };
        let bande = Rect::new(etiquettes.gauche, ligne.haut.max(etiquettes.haut), etiquettes.droite - un, ligne.bas.min(etiquettes.bas));
        if let Some(c) = fond {
            rect_plein(&mut toile, bande, CouleurA::opaque(c));
        }
        rect_plein(&mut toile, Rect::new(etiquettes.gauche, ligne.bas - un, etiquettes.droite - un, ligne.bas), CouleurA::opaque(p.separateur));
        // Pastille de couleur de la piste.
        let couleur = couleur_piste(etat.theme, *cible);
        let xm = etiquettes.gauche + dpi(10.0, f);
        let yc = ligne.haut + ligne.hauteur() / 2;
        if choisie {
            rect_plein(&mut toile, Rect::new(etiquettes.gauche, bande.haut, etiquettes.gauche + dpi(3.0, f), bande.bas), CouleurA::opaque(p.accent));
        }
        toile.remplir(
            &[Forme::RectArrondi { x0: xm as f32, y0: (yc - dpi(5.0, f)) as f32, x1: (xm + dpi(4.0, f)) as f32, y1: (yc + dpi(5.0, f)) as f32, rayon: 2.0 * f }],
            CouleurA::opaque(couleur),
        );
        // Textes seulement si la ligne est entièrement visible.
        if ligne.haut >= etiquettes.haut && ligne.bas <= etiquettes.bas {
            let xt = xm + dpi(10.0, f);
            let l_max = etiquettes.droite - xt - dpi(48.0, f);
            let mut nom = CommandeTexte::new(xt, yc, nom_piste(*cible), p.texte).aligner(AlignH::Gauche, AlignV::Milieu).largeur_max(l_max);
            if choisie {
                nom = nom.gras();
            }
            textes.push(nom);
            let plage = vue.pistes.plages[k];
            let xd = etiquettes.droite - dpi(8.0, f);
            textes.push(
                CommandeTexte::new(xd, ligne.haut + dpi(4.0, f), texte_valeur(*cible, plage.1), p.texte_secondaire)
                    .taille(TaillePolice::Petite)
                    .aligner(AlignH::Droite, AlignV::Haut),
            );
            textes.push(
                CommandeTexte::new(xd, ligne.bas - dpi(4.0, f), texte_valeur(*cible, plage.0), p.texte_secondaire)
                    .taille(TaillePolice::Petite)
                    .aligner(AlignH::Droite, AlignV::Bas),
            );
        }
    }
    ImageRendue { toile, textes }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gabarits::Gabarit;

    fn rendu(l: i32, h: i32, f: f32, theme: Theme) -> (ImageRendue, VueChrono, Document) {
        let doc = Gabarit::Rebond.document();
        let vue = VueChrono::new(Rect::new(0, 0, l, h), f, &doc);
        let mut e = EtatAffichage::new(theme);
        e.tete_ms = 210.0;
        e.selection = Some(SelImage { cible: Cible::Echelle, index: 1 });
        e.piste_choisie = Some(Cible::Echelle);
        e.focus = true;
        (rendre(&vue, &doc, &e), vue, doc)
    }

    #[test]
    fn tailles_extremes_sans_panique() {
        for (l, h) in [(0, 0), (1, 1), (0, 100), (100, 0), (7, 3000), (3000, 7), (40, 40)] {
            for f in [1.0, 2.5] {
                let (r, _, _) = rendu(l, h, f, Theme::Sombre);
                assert_eq!(r.toile.largeur() as i32, l);
                assert_eq!(r.toile.hauteur() as i32, h);
            }
        }
        // 8K de large.
        let (r, _, _) = rendu(7680, 400, 3.0, Theme::Clair);
        assert_eq!(r.toile.largeur(), 7680);
        // Zone décalée (origine non nulle) : la toile a la taille de la zone.
        let doc = Gabarit::Vague.document();
        let vue = VueChrono::new(Rect::new(300, 500, 900, 700), 1.0, &doc);
        let r = rendre(&vue, &doc, &EtatAffichage::new(Theme::Sombre));
        assert_eq!((r.toile.largeur(), r.toile.hauteur()), (600, 200));
        assert!(r.textes.iter().all(|t| t.x >= 0 && t.y >= 0 && t.x <= 600 && t.y <= 200), "textes dans le repère de la toile");
    }

    #[test]
    fn elements_visibles() {
        for theme in [Theme::Sombre, Theme::Clair] {
            let (r, vue, doc) = rendu(900, 260, 1.0, theme);
            let p = palette_accentuee(theme, None);
            // Image clé choisie remplie d'accent en son centre.
            let (x, y) = vue.position_image(&doc, SelImage { cible: Cible::Echelle, index: 1 }).expect("position");
            let px = r.toile.pixel(x as u32, y as u32).expect("pixel");
            assert_eq!((px[2], px[1], px[0]), (p.accent.r, p.accent.g, p.accent.b));
            // Tête de lecture : trait d'accent dans les pistes.
            let xt = vue.temps.temps_vers_x(210.0) as u32;
            let yt = (vue.disp.pistes.bas - 3) as u32;
            let pt_ = r.toile.pixel(xt, yt).expect("tête");
            assert_eq!((pt_[2], pt_[1], pt_[0]), (p.accent.r, p.accent.g, p.accent.b));
            // Colonne des étiquettes : fond de barre (hors ligne choisie).
            let e = r.toile.pixel(4, (vue.disp.pistes.haut + vue.disp.hauteur_piste + 20) as u32).expect("étiquette");
            assert_eq!((e[2], e[1], e[0]), (p.fond_barre.r, p.fond_barre.g, p.fond_barre.b));
            // Textes : noms des pistes, graduations, temps de la tête.
            let t: Vec<&str> = r.textes.iter().map(|t| t.texte.as_str()).collect();
            assert!(t.contains(&"Échelle") && t.contains(&"Opacité"), "{t:?}");
            assert!(t.contains(&"0") && t.iter().any(|s| s.ends_with(" ms")), "{t:?}");
            assert!(t.contains(&"210 ms"), "{t:?}");
            // La courbe de l'opacité passe par sa couleur quelque part.
            let c = couleur_piste(theme, Cible::Opacite);
            assert!(r.toile.octets().chunks(4).any(|o| (o[2], o[1], o[0]) == (c.r, c.g, c.b)));
        }
    }

    #[test]
    fn sans_piste_message() {
        let mut doc = Gabarit::Dissolution.document();
        for c in doc.pistes() {
            doc.supprimer_piste(c).expect("suppr");
        }
        let vue = VueChrono::new(Rect::new(0, 0, 500, 200), 1.0, &doc);
        let r = rendre(&vue, &doc, &EtatAffichage::new(Theme::Sombre));
        assert!(r.textes.iter().any(|t| t.texte.starts_with("Aucune piste")));
    }

    #[test]
    fn formes_et_valeurs() {
        assert!(matches!(forme_image(Interp::Palier, 0.0, 0.0, 4.0), Forme::RectArrondi { .. }));
        assert!(matches!(forme_image(Interp::Entree, 0.0, 0.0, 4.0), Forme::Disque { .. }));
        assert!(matches!(forme_image(Interp::Lineaire, 0.0, 0.0, 4.0), Forme::Polygone { .. }));
        assert_eq!(texte_valeur(Cible::Rotation, 90.0), "90 °");
        assert_eq!(texte_valeur(Cible::Echelle, 1.06), "1,06");
        assert_eq!(texte_valeur(Cible::Flou, 12.5), "12,5 px");
        assert_eq!(texte_valeur(Cible::DecalageX, -0.25), "-0,25");
    }
}
