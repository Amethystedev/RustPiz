//! TESTS SEULEMENT : encodeur PNG minimal (zlib « stocké », sans
//! compression) et export d'images de contrôle visuel de l'aperçu et de la
//! timeline.
//!
//! L'export est un test ignoré : il écrit dans le dossier donné par la
//! variable `RUSTPIZ_STUDIO_RENDUS` (rien n'est écrit sans elle) :
//! `RUSTPIZ_STUDIO_RENDUS=/chemin cargo test -p rustpiz-studio --lib
//! --target x86_64-unknown-linux-gnu -- --ignored exporter_rendus`.
//! Les textes (dessinés par GDI dans la coque) y sont figurés par des
//! rectangles translucides de la taille ESTIMÉE du texte.

use crate::apercu::{legende, Apercu, Fond, OptionsApercu};
use crate::apparence::Theme;
use crate::chrono_vue::{Touche, VueChrono};
use crate::edition::SelImage;
use crate::gabarits::Gabarit;
use crate::geometrie::Rect;
use crate::rendu_timeline::{rendre, EtatAffichage};
use crate::texte::{largeur_estimee, AlignH, AlignV, ImageRendue};
use crate::vectoriel::{CouleurA, Toile};
use rustpiz_rpfx::{Cible, Sens};

fn crc32(octets: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for o in octets {
        crc ^= *o as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn adler32(octets: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for o in octets {
        a = (a + *o as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

fn bloc(sortie: &mut Vec<u8>, genre: &[u8; 4], donnees: &[u8]) {
    sortie.extend_from_slice(&(donnees.len() as u32).to_be_bytes());
    let mut c = genre.to_vec();
    c.extend_from_slice(donnees);
    sortie.extend_from_slice(&c);
    sortie.extend_from_slice(&crc32(&c).to_be_bytes());
}

/// PNG RVBA 8 bits d'une toile (alpha dé-prémultiplié).
pub fn encoder_png(t: &Toile) -> Vec<u8> {
    let (l, h) = (t.largeur() as usize, t.hauteur() as usize);
    let mut brut = Vec::with_capacity(h * (l * 4 + 1));
    for y in 0..h {
        brut.push(0);
        for x in 0..l {
            let i = (y * l + x) * 4;
            let o = &t.octets()[i..i + 4];
            let a = o[3];
            let d = |v: u8| if a == 0 { 0 } else { ((v as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8 };
            brut.extend_from_slice(&[d(o[2]), d(o[1]), d(o[0]), a]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let morceaux: Vec<&[u8]> = brut.chunks(65_535).collect();
    if morceaux.is_empty() {
        z.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    for (k, m) in morceaux.iter().enumerate() {
        z.push(u8::from(k + 1 == morceaux.len()));
        let n = m.len() as u16;
        z.extend_from_slice(&n.to_le_bytes());
        z.extend_from_slice(&(!n).to_le_bytes());
        z.extend_from_slice(m);
    }
    z.extend_from_slice(&adler32(&brut).to_be_bytes());
    let mut png = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(l as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    bloc(&mut png, b"IHDR", &ihdr);
    bloc(&mut png, b"IDAT", &z);
    bloc(&mut png, b"IEND", &[]);
    png
}

/// Toile + textes figurés par des rectangles.
fn avec_textes(r: &ImageRendue, facteur: f32) -> Toile {
    let mut t = r.toile.clone();
    for c in &r.textes {
        let mut l = largeur_estimee(&c.texte, c.taille, facteur);
        if let Some(m) = c.largeur_max {
            l = l.min(m);
        }
        let h = (c.taille.hauteur_logique() * facteur).round() as i32;
        let x0 = match c.align_h {
            AlignH::Gauche => c.x,
            AlignH::Centre => c.x - l / 2,
            AlignH::Droite => c.x - l,
        };
        let y0 = match c.align_v {
            AlignV::Haut => c.y,
            AlignV::Milieu => c.y - h / 2,
            AlignV::Bas => c.y - h,
        };
        t.remplir_rect(x0, y0 + h / 5, x0 + l, y0 + h - h / 5, CouleurA::avec_alpha(c.couleur, 150));
    }
    t
}

#[test]
fn png_valide() {
    let mut t = Toile::new(3, 2);
    t.effacer(crate::apparence::Couleur::hex(0x336699));
    let png = encoder_png(&t);
    assert!(png.starts_with(&rustpiz_rpfx::paquet::SIGNATURE_PNG));
    assert_eq!(&png[12..16], b"IHDR");
    assert!(png.ends_with(&[0xAE, 0x42, 0x60, 0x82]), "CRC d'IEND connu");
    assert_eq!(crc32(b"IEND"), 0xAE42_6082);
    assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    // Une toile vide donne quand même un PNG lisible.
    assert!(encoder_png(&Toile::new(0, 0)).len() > 40);
}

#[test]
#[ignore = "export de PNG de contrôle : RUSTPIZ_STUDIO_RENDUS=<dossier>"]
fn exporter_rendus() {
    let Some(dossier) = std::env::var_os("RUSTPIZ_STUDIO_RENDUS") else {
        eprintln!("RUSTPIZ_STUDIO_RENDUS absent : rien n'est exporté");
        return;
    };
    let dossier = std::path::PathBuf::from(dossier);
    std::fs::create_dir_all(&dossier).expect("dossier");
    let ecrire = |nom: &str, t: &Toile| std::fs::write(dossier.join(nom), encoder_png(t)).expect("écriture");

    // Aperçu : Rebond (fermeture) à plusieurs instants, deux thèmes.
    for (theme, nom_theme) in [(Theme::Sombre, "sombre"), (Theme::Clair, "clair")] {
        let doc = Gabarit::Rebond.document();
        let e = doc.evaluateur();
        let mut a = Apercu::new();
        let o = OptionsApercu::new(theme);
        for t in [0.0, 105.0, 250.0, 380.0] {
            let r = a.rendre(640, 400, &e.etat(t), (0.5, 0.5), &o, Some(&legende(Sens::Fermeture, t, 420.0)));
            ecrire(&format!("apercu-rebond-{nom_theme}-{t:03}.png"), &avec_textes(&r, 1.0));
        }
    }
    // Effet composé : rotation, décalage, flou, centre déplacé ;
    // ouverture (temps inversé) et fermeture, fond uni et damier.
    let mut doc = Gabarit::Vide.document();
    doc.ajouter_piste(Cible::Rotation).expect("rotation");
    doc.deplacer_image(SelImage { cible: Cible::Rotation, index: 1 }, 300.0, 45.0, None).expect("r");
    doc.ajouter_piste(Cible::DecalageX).expect("dx");
    doc.deplacer_image(SelImage { cible: Cible::DecalageX, index: 1 }, 300.0, 0.3, None).expect("dx");
    doc.ajouter_piste(Cible::Flou).expect("flou");
    doc.deplacer_image(SelImage { cible: Cible::Flou, index: 1 }, 300.0, 20.0, None).expect("f");
    doc.ajouter_piste(Cible::Echelle).expect("échelle");
    doc.deplacer_image(SelImage { cible: Cible::Echelle, index: 1 }, 300.0, 0.6, None).expect("e");
    doc.definir_centre(Some([0.0, 0.0])).expect("centre");
    let e = doc.evaluateur();
    let centre = crate::apercu::centre_du_modele(doc.modele());
    let mut a = Apercu::new();
    for (sens, nom_sens) in [(Sens::Fermeture, "fermeture"), (Sens::Ouverture, "ouverture")] {
        let mut lecture = crate::lecture::Lecture::new(doc.duree_ms());
        lecture.definir_sens(sens);
        for u in [0.0, 100.0, 200.0] {
            lecture.aller_animation(u);
            let t = lecture.temps_chronologie_ms();
            let mut o = OptionsApercu::new(Theme::Sombre);
            o.fond = if sens == Sens::Ouverture { Fond::Uni } else { Fond::Damier };
            let r = a.rendre(640, 400, &e.etat(t), centre, &o, Some(&legende(sens, u, doc.duree_ms())));
            ecrire(&format!("apercu-compose-{nom_sens}-{u:03}.png"), &avec_textes(&r, 1.0));
        }
    }
    // Aperçu à 200 % (DPI) et très petit.
    let o2 = OptionsApercu { facteur_dpi: 2.0, ..OptionsApercu::new(Theme::Clair) };
    let r = a.rendre(1280, 800, &e.etat(150.0), centre, &o2, Some("Fermeture · 150 / 300 ms"));
    ecrire("apercu-dpi200.png", &avec_textes(&r, 2.0));
    let r = a.rendre(96, 60, &e.etat(0.0), centre, &OptionsApercu::new(Theme::Sombre), None);
    ecrire("apercu-minuscule.png", &avec_textes(&r, 1.0));

    // Timeline : Rebond (sélection, survol, tête), Vague (shader, p0/p1),
    // effet composé (6 pistes, défilement), thèmes, DPI 100 % et 150 %.
    for (theme, nom_theme) in [(Theme::Sombre, "sombre"), (Theme::Clair, "clair")] {
        for (g, nom_g) in [(Gabarit::Rebond, "rebond"), (Gabarit::Vague, "vague")] {
            let doc = g.document();
            let vue = VueChrono::new(Rect::new(0, 0, 960, 220), 1.0, &doc);
            let mut etat = EtatAffichage::new(theme);
            etat.tete_ms = doc.duree_ms() * 0.4;
            etat.selection = doc.pistes().first().map(|c| SelImage { cible: *c, index: 1 });
            etat.piste_choisie = doc.pistes().first().copied();
            etat.focus = true;
            if let Some(c) = doc.pistes().get(1) {
                etat.survol = Touche::ImageCle(SelImage { cible: *c, index: 1 });
            }
            let r = rendre(&vue, &doc, &etat);
            ecrire(&format!("timeline-{nom_g}-{nom_theme}.png"), &avec_textes(&r, 1.0));
        }
    }
    let mut vue = VueChrono::new(Rect::new(0, 0, 1440, 330), 1.5, &doc);
    let mut etat = EtatAffichage::new(Theme::Sombre);
    etat.tete_ms = 150.0;
    etat.selection = Some(SelImage { cible: Cible::Rotation, index: 1 });
    let r = rendre(&vue, &doc, &etat);
    ecrire("timeline-compose-dpi150.png", &avec_textes(&r, 1.5));
    vue.temps.zoomer(6.0, vue.temps.temps_vers_x(150.0));
    let r = rendre(&vue, &doc, &etat);
    ecrire("timeline-compose-zoom.png", &avec_textes(&r, 1.5));
    // Palier et courbes d'accélération.
    let mut d = Gabarit::Vide.document();
    d.ajouter_image(Cible::Opacite, 100.0).expect("i");
    d.deplacer_image(SelImage { cible: Cible::Opacite, index: 1 }, 100.0, 0.8, None).expect("v");
    d.definir_interp(SelImage { cible: Cible::Opacite, index: 1 }, rustpiz_rpfx::Interp::Palier).expect("p");
    d.definir_interp(SelImage { cible: Cible::Opacite, index: 2 }, rustpiz_rpfx::Interp::EntreeSortie).expect("es");
    let vue = VueChrono::new(Rect::new(0, 0, 800, 120), 1.0, &d);
    let r = rendre(&vue, &d, &EtatAffichage::new(Theme::Clair));
    ecrire("timeline-palier-clair.png", &avec_textes(&r, 1.0));
}
