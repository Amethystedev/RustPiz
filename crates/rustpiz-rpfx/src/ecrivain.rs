//! Écriture d'un paquet d'effet `.rpfx` (module pur, sans Win32).
//!
//! L'écrivain produit le même SOUS-ENSEMBLE de ZIP que celui accepté par
//! le lecteur [`paquet::lire`](crate::paquet::lire), et REFUSE d'écrire un
//! paquet que le lecteur refuserait :
//! 1. le contenu est d'abord validé par les mêmes règles que la lecture
//!    ([`validation::valider_contenu`](crate::validation::valider_contenu) :
//!    bornes des entrées, aperçu PNG, manifeste, shader) ;
//! 2. l'archive est construite de façon déterministe : entrées de la liste
//!    blanche seulement, dans l'ordre `effet.toml`, `shader.hlsl`,
//!    `apercu.png`, `LISEZMOI.txt` ; date fixe (1980-01-01 00:00), hôte
//!    MS-DOS, attributs nuls, ni champ « extra » ni commentaire, CRC-32 ;
//!    chaque entrée est compressée en Deflate (niveau 9, `miniz_oxide`)
//!    si c'est plus petit ET si le rapport décompressé / compressé reste
//!    dans la borne du lecteur, sinon stockée ;
//! 3. l'archive produite est relue par [`paquet::lire`](crate::paquet::lire)
//!    et revalidée : contenu relu identique et validation identique, sinon
//!    refus (filet de sécurité, ne devrait jamais arriver).
//!
//! Les textes sont écrits sans marque d'ordre des octets initiale (le
//! lecteur la retire de toute façon).

use std::fmt;

use crate::paquet::{
    self, crc32, entrees_a_ecrire, ErreurPaquet, Paquet, RATIO_MAX, SEUIL_RATIO, SIG_CENTRAL,
    SIG_EOCD, SIG_LOCAL, TAILLE_MAX_PAQUET,
};
use crate::validation::{self, ErreurEffet};

/// Niveau de compression Deflate (le plus fort de `miniz_oxide` hors
/// « niveau 10 » non standard).
const NIVEAU_DEFLATE: u8 = 9;
/// Date DOS fixe : 1980-01-01 (jour 1, mois 1, année 1980 + 0).
const DATE_DOS: u16 = 0x0021;
/// Heure DOS fixe : 00:00:00.
const HEURE_DOS: u16 = 0;
/// Version « fabriqué par » : 2.0, hôte 0 (MS-DOS : aucun attribut Unix,
/// donc jamais pris pour un lien symbolique).
const VERSION_AUTEUR: u16 = 20;
/// Version nécessaire : 1.0 (stockée) ou 2.0 (Deflate).
const VERSION_STOCKEE: u16 = 10;
const VERSION_DEFLATE: u16 = 20;
const METHODE_STOCKEE: u16 = 0;
const METHODE_DEFLATE: u16 = 8;

/// Motif de refus de l'écrivain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurEcriture {
    /// Contenu refusé par les règles du format (le lecteur le refuserait).
    Refus(ErreurEffet),
    /// L'archive produite n'est pas relue à l'identique (erreur interne :
    /// rien n'est renvoyé).
    Incoherence(String),
}

impl From<ErreurEffet> for ErreurEcriture {
    fn from(e: ErreurEffet) -> Self {
        ErreurEcriture::Refus(e)
    }
}

impl From<ErreurPaquet> for ErreurEcriture {
    fn from(e: ErreurPaquet) -> Self {
        ErreurEcriture::Refus(ErreurEffet::Paquet(e))
    }
}

impl fmt::Display for ErreurEcriture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErreurEcriture::Refus(e) => write!(f, "{e}"),
            ErreurEcriture::Incoherence(m) => {
                write!(f, "écriture du paquet incohérente (erreur interne) : {m}")
            }
        }
    }
}

impl std::error::Error for ErreurEcriture {}

/// Entrée préparée (données telles qu'écrites dans l'archive).
struct Preparee<'a> {
    nom: &'static str,
    crc: u32,
    taille: u32,
    methode: u16,
    donnees: std::borrow::Cow<'a, [u8]>,
}

/// Choisit la représentation d'une entrée : Deflate si plus petit et si
/// le rapport reste accepté par le lecteur, sinon stockée.
fn preparer<'a>(nom: &'static str, octets: &'a [u8]) -> Result<Preparee<'a>, ErreurEcriture> {
    let taille = u32::try_from(octets.len()).map_err(|_| ErreurPaquet::TailleEntree {
        nom: nom.to_string(),
        taille: octets.len() as u64,
        max: u32::MAX as u64,
    })?;
    let crc = crc32(octets);
    if !octets.is_empty() {
        let compresse = miniz_oxide::deflate::compress_to_vec(octets, NIVEAU_DEFLATE);
        let t = octets.len() as u64;
        let c = compresse.len() as u64;
        let ratio_ok = t <= SEUIL_RATIO || t <= c.saturating_mul(RATIO_MAX);
        if c < t && ratio_ok {
            return Ok(Preparee {
                nom,
                crc,
                taille,
                methode: METHODE_DEFLATE,
                donnees: compresse.into(),
            });
        }
    }
    Ok(Preparee {
        nom,
        crc,
        taille,
        methode: METHODE_STOCKEE,
        donnees: octets.into(),
    })
}

fn p16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}

fn p32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}

/// Conversion bornée vers u32 (toute taille dépassant u32 dépasse déjà
/// largement [`TAILLE_MAX_PAQUET`]).
fn u32_de(n: usize) -> Result<u32, ErreurEcriture> {
    u32::try_from(n).map_err(|_| {
        ErreurEcriture::from(ErreurPaquet::TropGros {
            taille: n,
            max: TAILLE_MAX_PAQUET,
        })
    })
}

/// Construit l'archive (sans contrôle de contenu).
fn assembler(entrees: &[Preparee<'_>]) -> Result<Vec<u8>, ErreurEcriture> {
    let mut sortie: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for e in entrees {
        let offset = u32_de(sortie.len())?;
        let compresse = u32_de(e.donnees.len())?;
        let nom = e.nom.as_bytes();
        let l_nom = u16::try_from(nom.len()).map_err(|_| {
            ErreurEcriture::Incoherence(format!("nom d'entrée trop long : {}", e.nom))
        })?;
        let version = if e.methode == METHODE_DEFLATE {
            VERSION_DEFLATE
        } else {
            VERSION_STOCKEE
        };
        // En-tête local.
        p32(&mut sortie, SIG_LOCAL);
        p16(&mut sortie, version);
        p16(&mut sortie, 0); // drapeaux
        p16(&mut sortie, e.methode);
        p16(&mut sortie, HEURE_DOS);
        p16(&mut sortie, DATE_DOS);
        p32(&mut sortie, e.crc);
        p32(&mut sortie, compresse);
        p32(&mut sortie, e.taille);
        p16(&mut sortie, l_nom);
        p16(&mut sortie, 0); // extra
        sortie.extend_from_slice(nom);
        sortie.extend_from_slice(&e.donnees);
        // Répertoire central.
        p32(&mut central, SIG_CENTRAL);
        p16(&mut central, VERSION_AUTEUR);
        p16(&mut central, version);
        p16(&mut central, 0); // drapeaux
        p16(&mut central, e.methode);
        p16(&mut central, HEURE_DOS);
        p16(&mut central, DATE_DOS);
        p32(&mut central, e.crc);
        p32(&mut central, compresse);
        p32(&mut central, e.taille);
        p16(&mut central, l_nom);
        p16(&mut central, 0); // extra
        p16(&mut central, 0); // commentaire
        p16(&mut central, 0); // disque de début
        p16(&mut central, 0); // attributs internes
        p32(&mut central, 0); // attributs externes
        p32(&mut central, offset);
        central.extend_from_slice(nom);
    }
    let offset_cd = u32_de(sortie.len())?;
    let taille_cd = u32_de(central.len())?;
    let n = u16::try_from(entrees.len())
        .map_err(|_| ErreurEcriture::Incoherence("trop d'entrées".to_string()))?;
    sortie.extend_from_slice(&central);
    p32(&mut sortie, SIG_EOCD);
    p16(&mut sortie, 0); // disque
    p16(&mut sortie, 0); // disque du répertoire central
    p16(&mut sortie, n);
    p16(&mut sortie, n);
    p32(&mut sortie, taille_cd);
    p32(&mut sortie, offset_cd);
    p16(&mut sortie, 0); // commentaire de l'archive
    Ok(sortie)
}

/// Contenu tel qu'il sera relu (textes sans BOM initial).
fn normalise(contenu: &Paquet) -> Paquet {
    let sans_bom = |t: &str| t.strip_prefix('\u{feff}').unwrap_or(t).to_string();
    Paquet {
        effet_toml: sans_bom(&contenu.effet_toml),
        shader: contenu.shader.as_deref().map(sans_bom),
        apercu: contenu.apercu.clone(),
        lisezmoi: contenu.lisezmoi.clone(),
    }
}

/// Écrit un paquet `.rpfx` (octets du fichier) à partir de son contenu,
/// après l'avoir validé par les règles du lecteur (voir l'en-tête du
/// module). Déterministe : le même contenu donne toujours les mêmes octets.
pub fn ecrire(contenu: &Paquet) -> Result<Vec<u8>, ErreurEcriture> {
    let contenu = normalise(contenu);
    let attendu = validation::valider_contenu(&contenu)?;
    let entrees = entrees_a_ecrire(&contenu)
        .into_iter()
        .map(|(nom, octets)| preparer(nom, octets))
        .collect::<Result<Vec<_>, _>>()?;
    let octets = assembler(&entrees)?;
    if octets.len() > TAILLE_MAX_PAQUET {
        return Err(ErreurPaquet::TropGros {
            taille: octets.len(),
            max: TAILLE_MAX_PAQUET,
        }
        .into());
    }
    // Filet de sécurité : relecture par le lecteur et revalidation.
    let relu = paquet::lire(&octets).map_err(|e| {
        ErreurEcriture::Incoherence(format!("archive refusée à la relecture : {e}"))
    })?;
    if relu != contenu {
        return Err(ErreurEcriture::Incoherence(
            "contenu relu différent du contenu écrit".to_string(),
        ));
    }
    let revalide = validation::analyser(&octets)
        .map_err(|e| ErreurEcriture::Incoherence(format!("paquet refusé à la relecture : {e}")))?;
    if revalide != attendu {
        return Err(ErreurEcriture::Incoherence(
            "validation différente à la relecture".to_string(),
        ));
    }
    Ok(octets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifeste::exemples::{REBOND, VAGUE};
    use crate::paquet::{
        lire, APERCU_MAX, EFFET_TOML_MAX, ENTREES_AUTORISEES, LISEZMOI_MAX, SHADER_MAX,
        SIGNATURE_PNG, TOTAL_DECOMPRESSE_MAX,
    };

    fn png(taille: usize) -> Vec<u8> {
        let mut v = SIGNATURE_PNG.to_vec();
        v.resize(taille.max(SIGNATURE_PNG.len()), 0x42);
        v
    }

    fn rebond() -> Paquet {
        Paquet {
            effet_toml: REBOND.to_string(),
            ..Paquet::default()
        }
    }

    fn vague() -> Paquet {
        Paquet {
            effet_toml: VAGUE.to_string(),
            shader: Some(crate::hlsl::exemples::VAGUE.to_string()),
            apercu: Some(png(100)),
            lisezmoi: Some(b"Lisez-moi".to_vec()),
        }
    }

    #[test]
    fn aller_retour_complet() {
        for p in [rebond(), vague()] {
            let octets = ecrire(&p).expect("écriture");
            assert_eq!(lire(&octets).expect("relecture"), p);
            let v = validation::analyser(&octets).expect("validation");
            assert_eq!(v, validation::valider_contenu(&p).expect("contenu"));
        }
    }

    #[test]
    fn deterministe_et_ordonne() {
        let a = ecrire(&vague()).expect("a");
        let b = ecrire(&vague()).expect("b");
        assert_eq!(a, b);
        // Ordre des en-têtes locaux : effet.toml, shader.hlsl, apercu.png,
        // LISEZMOI.txt ; aucun autre nom.
        let pos = |n: &str| a.windows(n.len()).position(|w| w == n.as_bytes()).expect(n);
        assert!(pos("effet.toml") < pos("shader.hlsl"));
        assert!(pos("shader.hlsl") < pos("apercu.png"));
        assert!(pos("apercu.png") < pos("LISEZMOI.txt"));
        // Date fixe et hôte MS-DOS dans le répertoire central.
        let cd = a
            .windows(4)
            .position(|w| w == SIG_CENTRAL.to_le_bytes())
            .expect("central");
        assert_eq!(u16::from_le_bytes([a[cd + 4], a[cd + 5]]), VERSION_AUTEUR);
        assert_eq!(u16::from_le_bytes([a[cd + 14], a[cd + 15]]), DATE_DOS);
    }

    #[test]
    fn bom_retire() {
        let mut p = rebond();
        p.effet_toml = format!("\u{feff}{}", p.effet_toml);
        let octets = ecrire(&p).expect("écriture");
        assert_eq!(lire(&octets).expect("relecture"), rebond());
    }

    #[test]
    fn methode_selon_le_contenu() {
        // Données incompressibles (pseudo-aléatoires) : stockées.
        let mut x: u32 = 0x1234_5678;
        let mut bruit = SIGNATURE_PNG.to_vec();
        while bruit.len() < 20_000 {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            bruit.push(x as u8);
        }
        let mut p = rebond();
        p.apercu = Some(bruit.clone());
        let octets = ecrire(&p).expect("écriture");
        assert_eq!(lire(&octets).expect("relecture").apercu, Some(bruit));
        // Texte très répétitif au-delà de 4 096 octets : le rapport Deflate
        // dépasserait 200, l'entrée est donc stockée et reste lisible.
        let mut p = rebond();
        p.lisezmoi = Some(vec![b' '; LISEZMOI_MAX as usize]);
        let octets = ecrire(&p).expect("écriture");
        assert!(octets.len() > LISEZMOI_MAX as usize);
        assert_eq!(lire(&octets).expect("relecture"), p);
        // Petit texte répétitif (< 4 096 octets) : Deflate permis.
        let mut p = rebond();
        p.lisezmoi = Some(vec![b'a'; 4000]);
        let octets = ecrire(&p).expect("écriture");
        assert!(octets.len() < 2000, "{}", octets.len());
        assert_eq!(lire(&octets).expect("relecture"), p);
    }

    #[test]
    fn bornes_des_entrees_a_la_limite() {
        let mut p = rebond();
        p.apercu = Some(png(APERCU_MAX as usize));
        p.lisezmoi = Some(vec![b'x'; LISEZMOI_MAX as usize]);
        let octets = ecrire(&p).expect("bornes exactes");
        assert!(octets.len() <= TAILLE_MAX_PAQUET);
        assert_eq!(lire(&octets).expect("relecture"), p);
        // Les constantes nommées sont celles de la liste blanche.
        assert_eq!(
            ENTREES_AUTORISEES.map(|(_, m)| m),
            [EFFET_TOML_MAX, SHADER_MAX, APERCU_MAX, LISEZMOI_MAX]
        );
        const {
            assert!(
                APERCU_MAX + LISEZMOI_MAX + EFFET_TOML_MAX + SHADER_MAX <= TOTAL_DECOMPRESSE_MAX
            )
        };
    }

    /// Générateur xorshift64 (déterministe).
    struct Alea(u64);
    impl Alea {
        fn suivant(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
    }

    /// Fuzz léger : paquets produits par l'écrivain, mutés, tronqués ou
    /// remplacés par du bruit ; textes aléatoires pour le manifeste et le
    /// shader. Rien ne doit paniquer.
    #[test]
    fn fuzz_leger_sans_panique() {
        let modeles: Vec<Vec<u8>> = crate::exemples::TOUS
            .iter()
            .map(|e| e.ecrire_rpfx().expect("exemple"))
            .chain([ecrire(&vague()).expect("vague")])
            .collect();
        let mut r = Alea(0xD1B5_4A32_D192_ED03);
        for modele in &modeles {
            // Toutes les troncatures.
            for n in 0..modele.len() {
                assert!(validation::analyser(&modele[..n]).is_err(), "tronqué à {n}");
                let _ = crate::EffetEdition::depuis_rpfx(&modele[..n]);
            }
            // Mutations aléatoires.
            for _ in 0..3000 {
                let mut v = modele.clone();
                for _ in 0..1 + r.suivant() % 6 {
                    let i = (r.suivant() % v.len() as u64) as usize;
                    v[i] = r.suivant() as u8;
                }
                if r.suivant().is_multiple_of(5) {
                    let i = (r.suivant() % v.len() as u64) as usize;
                    v.insert(i, r.suivant() as u8);
                }
                let _ = validation::analyser(&v);
                let _ = crate::EffetEdition::depuis_rpfx(&v);
            }
        }
        // Bruit pur, avec ou sans signature de fin de répertoire.
        for _ in 0..2000 {
            let n = (r.suivant() % 600) as usize;
            let mut v: Vec<u8> = (0..n).map(|_| r.suivant() as u8).collect();
            if r.suivant().is_multiple_of(2) {
                v.extend_from_slice(&SIG_EOCD.to_le_bytes());
                v.extend((0..18).map(|_| r.suivant() as u8));
            }
            assert!(lire(&v).is_err());
        }
        // Textes aléatoires (alphabet du TOML et du HLSL).
        const ALPHABET: &[u8] = b"abcdefpt_=[]{}(),.;:\"'#/*\n 0123456789-+eE<>!&|";
        let pistes = crate::exemples::VAGUE.effet_toml;
        for _ in 0..3000 {
            let n = (r.suivant() % 200) as usize;
            let bruit: String = (0..n)
                .map(|_| ALPHABET[(r.suivant() % ALPHABET.len() as u64) as usize] as char)
                .collect();
            let _ = crate::manifeste::analyser(&bruit, true);
            let _ = crate::ModeleEffet::depuis_toml(&bruit);
            let _ = crate::hlsl::verifier(&bruit);
            let coupe = (r.suivant() % pistes.len() as u64) as usize;
            if let Some(debut) = pistes.get(..coupe) {
                let texte = format!("{debut}{bruit}");
                let _ = crate::manifeste::analyser(&texte, true);
                let _ = crate::ModeleEffet::depuis_toml(&texte);
            }
        }
    }

    #[test]
    fn refus_hors_bornes() {
        let refus = |p: Paquet| match ecrire(&p) {
            Err(ErreurEcriture::Refus(e)) => e,
            autre => panic!("refus attendu : {autre:?}"),
        };
        // Aperçu trop gros.
        let mut p = rebond();
        p.apercu = Some(png(APERCU_MAX as usize + 1));
        assert!(matches!(
            refus(p),
            ErreurEffet::Paquet(ErreurPaquet::TailleEntree { .. })
        ));
        // Aperçu qui n'est pas un PNG.
        let mut p = rebond();
        p.apercu = Some(b"GIF89a".to_vec());
        assert_eq!(refus(p), ErreurEffet::Paquet(ErreurPaquet::ApercuInvalide));
        // LISEZMOI trop gros.
        let mut p = rebond();
        p.lisezmoi = Some(vec![b'a'; LISEZMOI_MAX as usize + 1]);
        assert!(matches!(
            refus(p),
            ErreurEffet::Paquet(ErreurPaquet::TailleEntree { .. })
        ));
        // effet.toml trop gros (commentaire géant).
        let mut p = rebond();
        p.effet_toml
            .push_str(&format!("# {}\n", "x".repeat(EFFET_TOML_MAX as usize)));
        assert!(matches!(
            refus(p),
            ErreurEffet::Paquet(ErreurPaquet::TailleEntree { .. })
        ));
        // Shader trop gros.
        let mut p = vague();
        p.shader = Some(" ".repeat(SHADER_MAX as usize + 1));
        assert!(matches!(
            refus(p),
            ErreurEffet::Paquet(ErreurPaquet::TailleEntree { .. })
        ));
        // Manifeste refusé.
        let mut p = rebond();
        p.effet_toml = p.effet_toml.replace("duree_ms = 420", "duree_ms = 5");
        assert!(matches!(refus(p), ErreurEffet::Manifeste(_)));
        // Shader refusé.
        let mut p = vague();
        p.shader = Some("#define X\n".to_string());
        assert!(matches!(refus(p), ErreurEffet::Hlsl(_)));
        // Manifeste à shader sans shader.
        let mut p = vague();
        p.shader = None;
        assert!(matches!(refus(p), ErreurEffet::Manifeste(_)));
        // Message en français.
        let mut p = rebond();
        p.apercu = Some(b"x".to_vec());
        let e = ecrire(&p).expect_err("refus");
        assert!(
            e.to_string().contains("aperçu") || e.to_string().contains("PNG"),
            "{e}"
        );
    }
}
