//! Vérification et composition du shader d'un effet perso (module pur).
//!
//! `shader.hlsl` vient d'un tiers. Il ne fournit QUE la fonction
//! `float4 effet(float2 uv, float2 px)` (couleur en alpha PRÉMULTIPLIÉ,
//! fenêtre intacte à progression 0, transparente à 1) ; RustPiz l'entoure de
//! ses propres déclarations (tampon de constantes, image, échantillonneur,
//! utilitaires) et de son point d'entrée. La vérification est lexicale et
//! volontairement restrictive :
//! - ASCII imprimable, tabulation et fins de ligne seulement (`\r` seul
//!   refusé) ; ni `#` (préprocesseur), ni guillemets, ni apostrophe, ni
//!   barre oblique inverse (continuation de ligne), ni trigraphe `??` ; un
//!   commentaire `/* */` ne touche ni un caractère d'identifiant ou de
//!   nombre, ni deux jetons à la fois (aucun collage possible) : le
//!   découpage des commentaires fait ici est donc exactement celui du
//!   compilateur ;
//! - parenthèses, crochets et accolades équilibrés, 32 niveaux au plus ;
//! - au niveau global : seulement des fonctions (16 au plus, sans
//!   déclaration anticipée, sans appel d'une fonction de même nom : pas de
//!   récursion), des `struct` (sans fonction membre) et des déclarations
//!   `static` (une globale non `static` serait une constante du tampon
//!   implicite `$Globals`, jamais lié : elle vaudrait 0) ;
//! - aucune déclaration de ressource ni de tampon, aucun registre ;
//! - pas de `while`/`do`/`goto` ; chaque `for` est précédé de
//!   `[unroll(N)]` (1 <= N <= 64, 16 boucles et somme des N <= 256 au plus),
//!   a l'en-tête exact `for (int v = 0; v < L; v++)` (L entier <= N), un
//!   corps entre accolades sans `break`/`continue` ni modification de `v`,
//!   et ne contient aucune autre boucle (ni directement, ni par l'appel
//!   d'une fonction qui en contient une) ;
//! - code « déplié » (boucles multipliées par N, appels de fonctions
//!   remplacés par leur corps) d'au plus [`COUT_DEPLIE_MAX`] jetons, ce qui
//!   borne la durée de compilation et le coût par pixel (risque de TDR) ;
//! - `float4 effet (` exactement une fois.

use std::fmt;

/// Taille maximale de `shader.hlsl` (octets).
pub const TAILLE_MAX_SHADER: usize = 32_768;
/// Nombre maximal de boucles `for`.
pub const BOUCLES_MAX: usize = 16;
/// N maximal de `[unroll(N)]`.
pub const UNROLL_MAX: u32 = 64;
/// Somme maximale des N.
pub const SOMME_UNROLL_MAX: u32 = 256;
/// Taille maximale du code compilé (octets).
pub const BYTECODE_MAX: usize = 65_536;
/// Durée maximale de la compilation de contrôle à l'import (ms).
pub const COMPILATION_MAX_MS: u128 = 3000;
/// Profondeur maximale d'imbrication des `(`, `[` et `{`.
pub const PROFONDEUR_MAX: usize = 32;
/// Nombre maximal de fonctions définies par l'auteur (`effet` comprise).
pub const FONCTIONS_MAX: usize = 16;
/// Taille maximale du code « déplié » (jetons).
pub const COUT_DEPLIE_MAX: u64 = 65_536;
/// Longueur maximale d'un message destiné au journal (caractères).
pub const MESSAGE_JOURNAL_MAX: usize = 300;
/// Longueur maximale d'un mot cité dans un motif de refus (caractères).
const MOT_CITE_MAX: usize = 40;

/// Identifiants interdits (déclarations de ressources, registres, points
/// d'entrée de RustPiz, boucles non bornées, constructions inutiles).
const IDENTIFIANTS_INTERDITS: [&str; 33] = [
    "cbuffer",
    "tbuffer",
    "register",
    "packoffset",
    "Texture1D",
    "Texture2D",
    "Texture3D",
    "TextureCube",
    "Texture2DArray",
    "Texture2DMS",
    "RWTexture1D",
    "RWTexture2D",
    "RWTexture3D",
    "Buffer",
    "RWBuffer",
    "StructuredBuffer",
    "RWStructuredBuffer",
    "ByteAddressBuffer",
    "RWByteAddressBuffer",
    "SamplerState",
    "SamplerComparisonState",
    "ps_effet",
    "vs_plein_ecran",
    "while",
    "do",
    "goto",
    "interface",
    "class",
    "groupshared",
    "technique",
    "technique10",
    "technique11",
    "pass",
];

/// Préfixes interdits, sans tenir compte de la casse (types de ressources
/// et échantillonneurs, y compris les anciennes formes `texture`, `sampler2D`).
const PREFIXES_INTERDITS: [&str; 6] = [
    "texture",
    "rwtexture",
    "sampler",
    "rasterizerordered",
    "feedbacktexture",
    "appendstructured",
];

/// Attributs interdits (`[loop]`...).
const ATTRIBUTS_INTERDITS: [&str; 3] = ["loop", "fastopt", "allow_uav_condition"];

/// Shader vérifié (texte d'origine, commentaires compris).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShaderValide(String);

impl ShaderValide {
    /// Texte d'origine (tel que vérifié, commentaires compris).
    pub fn source(&self) -> &str {
        &self.0
    }
}

/// Motif de refus d'un shader (`ligne` : numéro 1.. dans shader.hlsl).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErreurHlsl {
    pub ligne: Option<u32>,
    pub motif: String,
}

impl ErreurHlsl {
    fn new(ligne: Option<u32>, motif: impl Into<String>) -> ErreurHlsl {
        ErreurHlsl {
            ligne,
            motif: motif.into(),
        }
    }
}

impl fmt::Display for ErreurHlsl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.ligne {
            Some(l) => write!(f, "shader.hlsl, ligne {l} : {}", self.motif),
            None => write!(f, "shader.hlsl : {}", self.motif),
        }
    }
}

impl std::error::Error for ErreurHlsl {}

/// Jeton lexical.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Jeton {
    Ident(String),
    Nombre(String),
    Ponct(char),
}

/// Caractère qui peut prolonger un identifiant ou un nombre.
fn colle_aux_jetons(o: u8) -> bool {
    o.is_ascii_alphanumeric() || o == b'_' || o == b'.'
}

/// Remplace les commentaires par des espaces (fins de ligne conservées).
/// Un commentaire `/* */` collé à un caractère d'identifiant ou de nombre,
/// ou placé entre deux caractères non blancs, est refusé : selon que le
/// compilateur le remplace par une espace ou par rien, les jetons voisins
/// pourraient être recollés (`a/**/b`, `+/**/+`).
fn retirer_commentaires(src: &str) -> Result<String, ErreurHlsl> {
    let octets = src.as_bytes();
    let mut sortie = String::with_capacity(src.len());
    let mut i = 0usize;
    let mut ligne: u32 = 1;
    while let Some(&o) = octets.get(i) {
        let suivant = octets.get(i + 1).copied();
        if o == b'/' && suivant == Some(b'/') {
            while let Some(&c) = octets.get(i) {
                if c == b'\n' {
                    break;
                }
                sortie.push(' ');
                i += 1;
            }
        } else if o == b'/' && suivant == Some(b'*') {
            let debut = ligne;
            let avant = i.checked_sub(1).and_then(|p| octets.get(p)).copied();
            sortie.push_str("  ");
            i += 2;
            loop {
                match (octets.get(i), octets.get(i + 1)) {
                    (Some(b'*'), Some(b'/')) => {
                        sortie.push_str("  ");
                        i += 2;
                        let apres = octets.get(i).copied();
                        let blanc = |c: Option<u8>| c.is_none_or(|c| c.is_ascii_whitespace());
                        if avant.is_some_and(colle_aux_jetons)
                            || apres.is_some_and(colle_aux_jetons)
                            || (!blanc(avant) && !blanc(apres))
                        {
                            return Err(ErreurHlsl::new(
                                Some(debut),
                                "commentaire « /* */ » collé au code : séparez-le par une espace \
                                 (au moins d'un côté, et des deux côtés d'un nom ou d'un nombre)",
                            ));
                        }
                        break;
                    }
                    (Some(b'\n'), _) => {
                        sortie.push('\n');
                        ligne = ligne.saturating_add(1);
                        i += 1;
                    }
                    (Some(_), _) => {
                        sortie.push(' ');
                        i += 1;
                    }
                    (None, _) => {
                        return Err(ErreurHlsl::new(
                            Some(debut),
                            "commentaire « /* » jamais fermé",
                        ))
                    }
                }
            }
        } else {
            if o == b'\n' {
                ligne = ligne.saturating_add(1);
            }
            sortie.push(o as char);
            i += 1;
        }
    }
    Ok(sortie)
}

/// Découpe le texte (sans commentaires, ASCII) en jetons avec leur ligne.
fn jetons(texte: &str) -> Vec<(Jeton, u32)> {
    let octets = texte.as_bytes();
    let mut sortie = Vec::new();
    let mut i = 0usize;
    let mut ligne: u32 = 1;
    while let Some(&o) = octets.get(i) {
        if o == b'\n' {
            ligne = ligne.saturating_add(1);
            i += 1;
        } else if o.is_ascii_whitespace() {
            i += 1;
        } else if o.is_ascii_alphabetic() || o == b'_' {
            let debut = i;
            while octets
                .get(i)
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
            {
                i += 1;
            }
            let mot = texte.get(debut..i).unwrap_or_default().to_string();
            sortie.push((Jeton::Ident(mot), ligne));
        } else if o.is_ascii_digit()
            || (o == b'.' && octets.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            let debut = i;
            let mut precedent = 0u8;
            while let Some(&c) = octets.get(i) {
                let exposant = (c == b'+' || c == b'-') && (precedent == b'e' || precedent == b'E');
                if c.is_ascii_alphanumeric() || c == b'.' || exposant {
                    precedent = c;
                    i += 1;
                } else {
                    break;
                }
            }
            let nombre = texte.get(debut..i).unwrap_or_default().to_string();
            sortie.push((Jeton::Nombre(nombre), ligne));
        } else {
            sortie.push((Jeton::Ponct(o as char), ligne));
            i += 1;
        }
    }
    sortie
}

fn est_ident(j: Option<&(Jeton, u32)>, mot: &str) -> bool {
    matches!(j, Some((Jeton::Ident(m), _)) if m == mot)
}

fn est_ponct(j: Option<&(Jeton, u32)>, c: char) -> bool {
    matches!(j, Some((Jeton::Ponct(p), _)) if *p == c)
}

/// Vérifie `shader.hlsl` (voir l'en-tête du module).
pub fn verifier(source: &str) -> Result<ShaderValide, ErreurHlsl> {
    if source.len() > TAILLE_MAX_SHADER {
        return Err(ErreurHlsl::new(
            None,
            format!(
                "trop long ({} octets, {TAILLE_MAX_SHADER} au plus)",
                source.len()
            ),
        ));
    }
    // Caractères permis.
    let mut ligne: u32 = 1;
    let mut precedent = 0u8;
    let octets = source.as_bytes();
    for (i, &o) in octets.iter().enumerate() {
        let permis = matches!(o, 0x20..=0x7E | b'\t' | b'\r' | b'\n');
        if !permis {
            return Err(ErreurHlsl::new(
                Some(ligne),
                "caractère non permis (ASCII imprimable uniquement, sans accent)",
            ));
        }
        let motif = match o {
            b'#' => Some("directive de préprocesseur ou « # » interdit"),
            b'"' | b'\'' => Some("guillemets et apostrophes interdits"),
            b'\\' => Some("barre oblique inverse « \\ » interdite"),
            b'?' if precedent == b'?' => Some("séquence « ?? » interdite (trigraphe)"),
            b'\r' if octets.get(i + 1) != Some(&b'\n') => {
                Some("retour chariot isolé interdit (fins de ligne LF ou CRLF uniquement)")
            }
            _ => None,
        };
        if let Some(m) = motif {
            return Err(ErreurHlsl::new(Some(ligne), m));
        }
        if o == b'\n' {
            ligne = ligne.saturating_add(1);
        }
        precedent = o;
    }
    let sans_commentaires = retirer_commentaires(source)?;
    // Lignes de préprocesseur (déjà couvertes par le refus de « # » ; gardé
    // comme seconde barrière explicite).
    for (k, l) in sans_commentaires.lines().enumerate() {
        if l.trim_start().starts_with('#') {
            return Err(ErreurHlsl::new(
                Some(u32::try_from(k + 1).unwrap_or(u32::MAX)),
                "directive de préprocesseur interdite",
            ));
        }
    }

    let jetons = jetons(&sans_commentaires);
    let paires = appariement(&jetons)?;
    let mut boucles: Vec<Boucle> = Vec::new();
    let mut somme_unroll = 0u32;
    let mut points_entree = 0usize;
    for (k, (jeton, ligne)) in jetons.iter().enumerate() {
        let ligne = Some(*ligne);
        let Jeton::Ident(mot) = jeton else {
            continue;
        };
        if IDENTIFIANTS_INTERDITS.contains(&mot.as_str()) {
            return Err(ErreurHlsl::new(ligne, format!("mot « {mot} » interdit")));
        }
        let minuscules = mot.to_ascii_lowercase();
        if PREFIXES_INTERDITS.iter().any(|p| minuscules.starts_with(p)) || mot.ends_with("Buffer") {
            return Err(ErreurHlsl::new(
                ligne,
                format!("« {} » : déclaration de ressource interdite", cite(mot)),
            ));
        }
        let avant = k.checked_sub(1).and_then(|p| jetons.get(p));
        if ATTRIBUTS_INTERDITS.contains(&mot.as_str()) && est_ponct(avant, '[') {
            return Err(ErreurHlsl::new(
                ligne,
                format!("attribut « [{mot}] » interdit"),
            ));
        }
        if mot == "float4"
            && est_ident(jetons.get(k + 1), "effet")
            && est_ponct(jetons.get(k + 2), '(')
        {
            points_entree += 1;
        }
        if mot == "for" {
            if boucles.len() >= BOUCLES_MAX {
                return Err(ErreurHlsl::new(
                    ligne,
                    format!("trop de boucles « for » ({BOUCLES_MAX} au plus)"),
                ));
            }
            let n = nombre_unroll(&jetons, k, ligne)?;
            somme_unroll = somme_unroll.saturating_add(n);
            if somme_unroll > SOMME_UNROLL_MAX {
                return Err(ErreurHlsl::new(
                    ligne,
                    format!("somme des « [unroll(N)] » supérieure à {SOMME_UNROLL_MAX}"),
                ));
            }
            boucles.push(analyser_boucle(&jetons, &paires, k, n, ligne)?);
        }
    }
    verifier_boucles(&jetons, &boucles)?;
    let fonctions = elements_globaux(&jetons, &paires)?;
    verifier_fonctions(&jetons, &fonctions, &boucles)?;
    if points_entree != 1 {
        return Err(ErreurHlsl::new(
            None,
            format!(
                "la fonction « float4 effet(float2 uv, float2 px) » doit être définie exactement \
                 une fois (trouvée {points_entree} fois)"
            ),
        ));
    }
    Ok(ShaderValide(source.to_string()))
}

/// Mot cité dans un motif, tronqué à [`MOT_CITE_MAX`] caractères.
fn cite(mot: &str) -> String {
    let mut s: String = mot.chars().take(MOT_CITE_MAX).collect();
    if mot.chars().nth(MOT_CITE_MAX).is_some() {
        s.push('…');
    }
    s
}

/// Ligne d'un jeton (repli : ligne inconnue).
fn ligne_jeton(jetons: &[(Jeton, u32)], k: usize) -> Option<u32> {
    jetons.get(k).map(|(_, l)| *l)
}

/// Pour chaque `(`, `[` ou `{`, l'indice du jeton fermant correspondant.
/// Refus : fermant sans ouvrant, fermant d'un autre genre, ouvrant jamais
/// fermé, profondeur supérieure à [`PROFONDEUR_MAX`].
fn appariement(jetons: &[(Jeton, u32)]) -> Result<Vec<Option<usize>>, ErreurHlsl> {
    let mut paires = vec![None; jetons.len()];
    let mut pile: Vec<(char, usize)> = Vec::new();
    for (k, (jeton, ligne)) in jetons.iter().enumerate() {
        let Jeton::Ponct(c) = jeton else {
            continue;
        };
        match c {
            '(' | '[' | '{' => {
                if pile.len() >= PROFONDEUR_MAX {
                    return Err(ErreurHlsl::new(
                        Some(*ligne),
                        format!(
                            "imbrication trop profonde ({PROFONDEUR_MAX} niveaux de parenthèses, \
                             crochets et accolades au plus)"
                        ),
                    ));
                }
                pile.push((*c, k));
            }
            ')' | ']' | '}' => {
                let attendu = match c {
                    ')' => '(',
                    ']' => '[',
                    _ => '{',
                };
                match pile.pop() {
                    Some((o, debut)) if o == attendu => {
                        if let Some(p) = paires.get_mut(debut) {
                            *p = Some(k);
                        }
                    }
                    _ => {
                        return Err(ErreurHlsl::new(
                            Some(*ligne),
                            format!("« {c} » sans « {attendu} » correspondant"),
                        ))
                    }
                }
            }
            _ => {}
        }
    }
    if let Some((c, k)) = pile.pop() {
        return Err(ErreurHlsl::new(
            ligne_jeton(jetons, k),
            format!("« {c} » jamais fermé"),
        ));
    }
    Ok(paires)
}

/// Fermant apparié à l'ouvrant d'indice `k`.
fn fermant(paires: &[Option<usize>], k: usize) -> Option<usize> {
    paires.get(k).copied().flatten()
}

/// N de `[unroll(N)]` placé juste avant le `for` d'indice `k`.
fn nombre_unroll(jetons: &[(Jeton, u32)], k: usize, ligne: Option<u32>) -> Result<u32, ErreurHlsl> {
    // Attendu juste avant : [ unroll ( N ) ]
    let n = k
        .checked_sub(6)
        .and_then(|d| jetons.get(d..k))
        .and_then(|t| match t {
            [(Jeton::Ponct('['), _), (Jeton::Ident(u), _), (Jeton::Ponct('('), _), (Jeton::Nombre(n), _), (Jeton::Ponct(')'), _), (Jeton::Ponct(']'), _)]
                if u == "unroll" =>
            {
                Some(n.as_str())
            }
            _ => None,
        });
    let Some(n) = n else {
        return Err(ErreurHlsl::new(
            ligne,
            "chaque « for » doit être précédé de « [unroll(N)] » (N de 1 à 64)",
        ));
    };
    entier_court(n)
        .filter(|n| (1..=UNROLL_MAX).contains(n))
        .ok_or_else(|| {
            ErreurHlsl::new(
                ligne,
                format!("« [unroll(N)] » : N entier de 1 à {UNROLL_MAX} attendu"),
            )
        })
}

/// Entier décimal d'au plus 4 chiffres, sans suffixe.
fn entier_court(n: &str) -> Option<u32> {
    if !n.is_empty() && n.len() <= 4 && n.bytes().all(|o| o.is_ascii_digit()) {
        n.parse::<u32>().ok()
    } else {
        None
    }
}

/// Boucle `for` vérifiée.
#[derive(Debug, Clone)]
struct Boucle {
    /// Indice du jeton `for`.
    debut: usize,
    /// Indices de l'accolade ouvrante et de l'accolade fermante du corps.
    corps: (usize, usize),
    /// N de `[unroll(N)]`.
    n: u32,
    /// Variable de boucle.
    variable: String,
    ligne: Option<u32>,
}

/// Vérifie l'en-tête exact `for ( int|uint v = 0 ; v < L ; v++ | ++v |
/// v += 1 ) {` (L entier <= N) et localise le corps.
fn analyser_boucle(
    jetons: &[(Jeton, u32)],
    paires: &[Option<usize>],
    k: usize,
    n: u32,
    ligne: Option<u32>,
) -> Result<Boucle, ErreurHlsl> {
    let erreur = || {
        ErreurHlsl::new(
            ligne,
            "en-tête de boucle attendu : « for (int i = 0; i < L; i++) { … } » (int ou uint, \
             même variable partout, L entier au plus égal au N de « [unroll(N)] », incrément \
             i++, ++i ou i += 1, corps entre accolades)",
        )
    };
    let ouvrante = k + 1;
    if !est_ponct(jetons.get(ouvrante), '(') {
        return Err(erreur());
    }
    let fermante = fermant(paires, ouvrante).ok_or_else(erreur)?;
    let entete = jetons.get(ouvrante + 1..fermante).ok_or_else(erreur)?;
    let (variable, limite) = match entete {
        [(Jeton::Ident(t), _), (Jeton::Ident(v), _), (Jeton::Ponct('='), _), (Jeton::Nombre(zero), _), (Jeton::Ponct(';'), _), (Jeton::Ident(v2), _), (Jeton::Ponct('<'), _), (Jeton::Nombre(l), _), (Jeton::Ponct(';'), _), increment @ ..]
            if (t == "int" || t == "uint") && zero == "0" && v == v2 =>
        {
            let correct = match increment {
                [(Jeton::Ident(v3), _), (Jeton::Ponct('+'), _), (Jeton::Ponct('+'), _)]
                | [(Jeton::Ponct('+'), _), (Jeton::Ponct('+'), _), (Jeton::Ident(v3), _)] => {
                    v3 == v
                }
                [(Jeton::Ident(v3), _), (Jeton::Ponct('+'), _), (Jeton::Ponct('='), _), (Jeton::Nombre(un), _)] => {
                    v3 == v && un == "1"
                }
                _ => false,
            };
            if !correct {
                return Err(erreur());
            }
            (v.clone(), l.as_str())
        }
        _ => return Err(erreur()),
    };
    if entier_court(limite).is_none_or(|l| l > n) {
        return Err(ErreurHlsl::new(
            ligne,
            format!("borne de la boucle : entier au plus égal au N de « [unroll({n})] » attendu"),
        ));
    }
    let debut_corps = fermante + 1;
    if !est_ponct(jetons.get(debut_corps), '{') {
        return Err(erreur());
    }
    let fin_corps = fermant(paires, debut_corps).ok_or_else(erreur)?;
    Ok(Boucle {
        debut: k,
        corps: (debut_corps, fin_corps),
        n,
        variable,
        ligne,
    })
}

/// Boucle (en-tête ou corps) contenant le jeton `t`.
fn boucle_de(boucles: &[Boucle], t: usize) -> Option<&Boucle> {
    boucles.iter().find(|b| t > b.debut && t < b.corps.1)
}

/// Pas de boucle imbriquée ; ni `break` ni `continue` ni modification de la
/// variable dans le corps.
fn verifier_boucles(jetons: &[(Jeton, u32)], boucles: &[Boucle]) -> Result<(), ErreurHlsl> {
    for b in boucles {
        if let Some(englobante) = boucle_de(boucles, b.debut) {
            return Err(ErreurHlsl::new(
                b.ligne,
                format!(
                    "boucles imbriquées interdites (cette boucle est dans celle de la ligne {})",
                    englobante.ligne.unwrap_or(0)
                ),
            ));
        }
        let (debut, fin) = b.corps;
        for t in debut + 1..fin {
            let Some((Jeton::Ident(mot), ligne)) = jetons.get(t) else {
                continue;
            };
            if mot == "break" || mot == "continue" {
                return Err(ErreurHlsl::new(
                    Some(*ligne),
                    format!("« {mot} » interdit dans une boucle"),
                ));
            }
            if *mot == b.variable && modifie(jetons, t) {
                return Err(ErreurHlsl::new(
                    Some(*ligne),
                    format!(
                        "la variable de boucle « {} » ne doit pas être modifiée",
                        cite(mot)
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// Vrai si l'identifiant d'indice `t` est modifié : `v =` (pas `==`),
/// `v += -= *= /= %= &= |= ^=`, `v++`, `v--`, `++v`, `--v`.
fn modifie(jetons: &[(Jeton, u32)], t: usize) -> bool {
    let p = |d: usize| match jetons.get(d) {
        Some((Jeton::Ponct(c), _)) => Some(*c),
        _ => None,
    };
    let (a, b) = (p(t + 1), p(t + 2));
    let apres = match (a, b) {
        (Some('='), Some('=')) => false,
        (Some('='), _) => true,
        (Some('+'), Some('+')) | (Some('-'), Some('-')) => true,
        (Some('+' | '-' | '*' | '/' | '%' | '&' | '|' | '^'), Some('=')) => true,
        _ => false,
    };
    let avant = t >= 2
        && matches!(
            (p(t - 2), p(t - 1)),
            (Some('+'), Some('+')) | (Some('-'), Some('-'))
        );
    apres || avant
}

/// Fonction définie par l'auteur.
#[derive(Debug, Clone)]
struct Fonction {
    nom: String,
    ligne: Option<u32>,
    /// Indices de l'accolade ouvrante et de l'accolade fermante du corps.
    corps: (usize, usize),
}

/// Éléments du niveau global : fonctions (renvoyées), `struct` sans
/// fonction membre, déclarations `static` ; tout le reste est refusé
/// (globales non `static`, déclarations anticipées, constructions
/// inconnues).
fn elements_globaux(
    jetons: &[(Jeton, u32)],
    paires: &[Option<usize>],
) -> Result<Vec<Fonction>, ErreurHlsl> {
    let mut fonctions: Vec<Fonction> = Vec::new();
    let mut i = 0usize;
    while let Some((jeton, ligne)) = jetons.get(i) {
        let ligne = Some(*ligne);
        if matches!(jeton, Jeton::Ponct(';')) {
            i += 1;
            continue;
        }
        if matches!(jeton, Jeton::Ident(m) if m == "struct") {
            let ouvrante = i + 2;
            let fin = match (jetons.get(i + 1), jetons.get(ouvrante)) {
                (Some((Jeton::Ident(_), _)), Some((Jeton::Ponct('{'), _))) => {
                    fermant(paires, ouvrante)
                }
                _ => None,
            };
            let Some(fin) = fin else {
                return Err(ErreurHlsl::new(
                    ligne,
                    "structure attendue sous la forme « struct Nom { … }; »",
                ));
            };
            if jetons
                .get(ouvrante..fin)
                .is_some_and(|t| t.iter().any(|(j, _)| *j == Jeton::Ponct('(')))
            {
                return Err(ErreurHlsl::new(
                    ligne,
                    "fonction membre ou parenthèse interdite dans une structure",
                ));
            }
            if !est_ponct(jetons.get(fin + 1), ';') {
                return Err(ErreurHlsl::new(
                    ligne_jeton(jetons, fin),
                    "« ; » attendu juste après l'accolade fermante de la structure",
                ));
            }
            i = fin + 2;
            continue;
        }
        // Déclaration (jusqu'à « ; ») ou fonction (jusqu'au corps).
        let mut k = i;
        let mut egal = false;
        let mut parenthese: Option<usize> = None;
        loop {
            let Some((j, _)) = jetons.get(k) else {
                return Err(ErreurHlsl::new(
                    ligne,
                    "déclaration non terminée au niveau global (« ; » ou corps de fonction \
                     attendu)",
                ));
            };
            match j {
                Jeton::Ponct('(') | Jeton::Ponct('[') => {
                    if *j == Jeton::Ponct('(') && parenthese.is_none() && !egal {
                        parenthese = Some(k);
                    }
                    k = fermant(paires, k).map_or(jetons.len(), |f| f + 1);
                }
                Jeton::Ponct('=') => {
                    egal = true;
                    k += 1;
                }
                Jeton::Ponct('{') if egal => {
                    // Liste d'initialisation.
                    k = fermant(paires, k).map_or(jetons.len(), |f| f + 1);
                }
                Jeton::Ponct('{') => {
                    let fonction = parenthese.and_then(|p| {
                        let nom = match p.checked_sub(1).and_then(|d| jetons.get(d)) {
                            Some((Jeton::Ident(nom), _)) => nom.clone(),
                            _ => return None,
                        };
                        let apres = fermant(paires, p)? + 1;
                        let semantique = matches!(
                            jetons.get(apres..k)?,
                            [] | [(Jeton::Ponct(':'), _), (Jeton::Ident(_), _)]
                        );
                        semantique.then_some(nom)
                    });
                    let Some(nom) = fonction else {
                        return Err(ErreurHlsl::new(
                            ligne,
                            "construction non reconnue au niveau global (seulement des \
                             fonctions, des structures et des déclarations « static »)",
                        ));
                    };
                    let fin = fermant(paires, k).unwrap_or(k);
                    fonctions.push(Fonction {
                        nom,
                        ligne,
                        corps: (k, fin),
                    });
                    if fonctions.len() > FONCTIONS_MAX {
                        return Err(ErreurHlsl::new(
                            ligne,
                            format!("trop de fonctions ({FONCTIONS_MAX} au plus, effet comprise)"),
                        ));
                    }
                    i = fin + 1;
                    break;
                }
                Jeton::Ponct(';') => {
                    if parenthese.is_some() {
                        return Err(ErreurHlsl::new(
                            ligne,
                            "déclaration anticipée de fonction interdite : définissez la \
                             fonction (avec son corps) avant de l'appeler",
                        ));
                    }
                    if !matches!(jeton, Jeton::Ident(m) if m == "static") {
                        return Err(ErreurHlsl::new(
                            ligne,
                            "variable globale sans « static » interdite (elle vaudrait 0) : \
                             écrivez « static const float NOM = valeur; »",
                        ));
                    }
                    i = k + 1;
                    break;
                }
                _ => k += 1,
            }
        }
    }
    Ok(fonctions)
}

/// Pas de récursion (appel d'une fonction de même nom dans son corps),
/// pas de boucle dans une boucle par un appel de fonction, code déplié
/// d'au plus [`COUT_DEPLIE_MAX`] jetons. Une fonction ne peut appeler que
/// des fonctions définies AVANT elle (règle de HLSL, déclarations
/// anticipées refusées) : l'ordre de définition suffit.
fn verifier_fonctions(
    jetons: &[(Jeton, u32)],
    fonctions: &[Fonction],
    boucles: &[Boucle],
) -> Result<(), ErreurHlsl> {
    // (nom, coût déplié, contient une boucle) des fonctions déjà vues.
    let mut vues: Vec<(&str, u64, bool)> = Vec::new();
    for f in fonctions {
        let (debut, fin) = f.corps;
        let mut cout = 0u64;
        let mut boucle = boucles.iter().any(|b| b.debut > debut && b.debut < fin);
        for t in debut + 1..fin {
            let multiple = boucle_de(boucles, t).map_or(1, |b| u64::from(b.n));
            cout = cout.saturating_add(multiple);
            let Some((Jeton::Ident(mot), ligne)) = jetons.get(t) else {
                continue;
            };
            if !est_ponct(jetons.get(t + 1), '(') {
                continue;
            }
            if *mot == f.nom {
                return Err(ErreurHlsl::new(
                    Some(*ligne),
                    format!(
                        "la fonction « {} » s'appelle elle-même (ou une fonction de même nom) : \
                         récursion interdite",
                        cite(mot)
                    ),
                ));
            }
            // Fonction appelée : la plus coûteuse des définitions de ce nom.
            let appelee = vues.iter().filter(|(nom, _, _)| nom == mot).fold(
                None,
                |acc: Option<(u64, bool)>, (_, c, b)| {
                    let (c0, b0) = acc.unwrap_or((0, false));
                    Some((c0.max(*c), b0 || *b))
                },
            );
            let Some((cout_appel, avec_boucle)) = appelee else {
                continue;
            };
            if avec_boucle && boucle_de(boucles, t).is_some() {
                return Err(ErreurHlsl::new(
                    Some(*ligne),
                    format!(
                        "« {} » contient une boucle et ne peut pas être appelée dans une \
                         boucle (boucles imbriquées interdites)",
                        cite(mot)
                    ),
                ));
            }
            boucle |= avec_boucle;
            cout = cout.saturating_add(cout_appel.saturating_mul(multiple));
        }
        if cout > COUT_DEPLIE_MAX {
            return Err(ErreurHlsl::new(
                f.ligne,
                format!(
                    "code de « {} » trop gros une fois les boucles déroulées et les appels \
                     remplacés ({cout} jetons, {COUT_DEPLIE_MAX} au plus)",
                    cite(&f.nom)
                ),
            ));
        }
        vues.push((f.nom.as_str(), cout, boucle));
    }
    Ok(())
}

/// Texte d'un message destiné au journal (compilateur, shader) : fins de
/// ligne et autres caractères de contrôle remplacés par une espace, au
/// plus [`MESSAGE_JOURNAL_MAX`] caractères (suivis de « … » si tronqué).
pub fn texte_journal(message: &str) -> String {
    let mut s: String = message
        .chars()
        .take(MESSAGE_JOURNAL_MAX)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if message.chars().nth(MESSAGE_JOURNAL_MAX).is_some() {
        s.push('…');
    }
    s
}

/// Prélude commun des pixel shaders de RustPiz (effets intégrés ET effets
/// perso) : tampon de constantes de 48 octets, image, échantillonneur et
/// utilitaires (`masque_coins`, `lire`, `h21`, `bruit`, `fbm`, `remap`).
/// Déplacé de RustPiz `hlsl_effets.rs` en v0.9.1, texte inchangé ; RustPiz
/// le réexporte. Les effets perso n'en reprennent que les utilitaires (voir
/// [`composer`]).
pub const PRELUDE_HLSL: &str = r#"
cbuffer Constantes : register(b0)
{
    float2 taille_cible;   // swapchain size (pixels, margin included)
    float2 taille_image;   // window image size (pixels)
    float2 marge;          // margin (pixels) in X and Y
    float progression;     // 0 = intact, 1 = gone
    float graine;          // random seed, 0 <= graine < 1
    float rayon;           // rounded corner radius (pixels)
    float sens;            // 0 = closing, 1 = opening (information only)
    float opacite;         // global opacity
    float reserve;
};

Texture2D image : register(t0);
SamplerState ech : register(s0);

// Windows 11 rounded corners (image pixels), edge smoothed over 1 pixel.
float masque_coins(float2 px)
{
    float2 q = min(px, taille_image - px);
    float2 d = float2(rayon, rayon) - q;
    float m = 1.0;
    if (rayon > 0.0 && d.x > 0.0 && d.y > 0.0)
    {
        m = saturate(0.5 - (length(d) - rayon));
    }
    return m;
}

// Premultiplied window colour at uv; transparent outside [0, 1].
float4 lire(float2 uv)
{
    float4 c = float4(0.0, 0.0, 0.0, 0.0);
    if (uv.x >= 0.0 && uv.y >= 0.0 && uv.x <= 1.0 && uv.y <= 1.0)
    {
        c = image.SampleLevel(ech, uv, 0.0) * masque_coins(uv * taille_image);
    }
    return c;
}

// Hash of a 2D point, result in 0..1.
float h21(float2 p)
{
    float2 q = frac(p * float2(0.1031, 0.1173) + float2(0.31, 0.77));
    q += dot(q, q.yx + 19.19);
    return frac((q.x + q.y) * q.x);
}

// Smooth value noise in [0, 1].
float bruit(float2 p)
{
    float2 i = floor(p);
    float2 f = frac(p);
    float2 u = f * f * (3.0 - 2.0 * f);
    float a = h21(i);
    float b = h21(i + float2(1.0, 0.0));
    float c = h21(i + float2(0.0, 1.0));
    float d = h21(i + float2(1.0, 1.0));
    return lerp(lerp(a, b, u.x), lerp(c, d, u.x), u.y);
}

// Fractal noise (4 octaves), result in 0..1.
float fbm(float2 p)
{
    float v = 0.0;
    float a = 0.5;
    [unroll] for (int k = 0; k < 4; k++)
    {
        v += a * bruit(p);
        p = p * 2.03 + float2(17.0, 9.0);
        a *= 0.5;
    }
    return v;
}

// Linear remap of x from [a, b] to [0, 1], clamped.
float remap(float x, float a, float b)
{
    return saturate((x - a) / (b - a));
}
"#;

/// Épilogue commun : point d'entrée `ps_effet` du pixel shader (multiplie
/// la couleur de `effet` par `opacite`).
pub const EPILOGUE_HLSL: &str = r#"
float4 ps_effet(float4 pos : SV_POSITION) : SV_TARGET
{
    float2 px = pos.xy - marge;
    return effet(px / taille_image, px) * opacite;
}
"#;

const _: () = assert!(PRELUDE_HLSL.is_ascii());
const _: () = assert!(EPILOGUE_HLSL.is_ascii());

/// Tampon de constantes des effets perso (112 octets). Les 48 premiers
/// octets sont IDENTIQUES à ceux du prélude des effets intégrés.
pub const CBUFFER_PERSO_HLSL: &str = r#"
cbuffer Constantes : register(b0)
{
    float2 taille_cible;   // swapchain size (pixels, margin included)
    float2 taille_image;   // window image size (pixels)
    float2 marge;          // margin (pixels) in X and Y
    float progression;     // 0 = intact, 1 = gone
    float graine;          // random seed, 0 <= graine < 1
    float rayon;           // rounded corner radius (pixels)
    float sens;            // 0 = closing, 1 = opening (information only)
    float opacite;         // global opacity
    float reserve;
    float2 tl_decalage;    // offset 48: timeline offset (pixels)
    float2 tl_echelle;     // offset 56: timeline scale
    float2 tl_centre;      // offset 64: transform centre (image pixels)
    float tl_rotation;     // offset 72: radians, positive = clockwise
    float tl_t;            // offset 76: normalised closing time
    float4 tl_p0;          // offset 80: p0..p3
    float4 tl_p1;          // offset 96: p4..p7
};
"#;

/// Aides propres aux effets perso.
pub const AIDES_PERSO_HLSL: &str = r#"
// Window colour at image pixel px after the timeline transform
// (offset, rotation, scale around tl_centre), inverted to sample the image.
float4 lire_transforme(float2 px)
{
    float2 q = px - tl_decalage - tl_centre;
    float s = sin(-tl_rotation);
    float c = cos(-tl_rotation);
    q = float2(c * q.x - s * q.y, s * q.x + c * q.y);
    q = q / max(tl_echelle, float2(0.0001, 0.0001));
    q = q + tl_centre;
    return lire(q / taille_image);
}
"#;

const _: () = assert!(CBUFFER_PERSO_HLSL.is_ascii());
const _: () = assert!(AIDES_PERSO_HLSL.is_ascii());

/// Utilitaires du prélude intégré : tout ce qui suit la fin de son tampon
/// de constantes (première occurrence de `};`).
fn utilitaires_prelude() -> &'static str {
    PRELUDE_HLSL
        .find("};")
        .and_then(|i| PRELUDE_HLSL.get(i + 2..))
        .unwrap_or("")
}

/// Source complète du pixel shader d'un effet perso (point d'entrée
/// `ps_effet`, profil `ps_4_0`).
pub fn composer(shader: &ShaderValide) -> String {
    let utilitaires = utilitaires_prelude();
    let mut s = String::with_capacity(
        CBUFFER_PERSO_HLSL.len()
            + utilitaires.len()
            + AIDES_PERSO_HLSL.len()
            + shader.0.len()
            + EPILOGUE_HLSL.len()
            + 64,
    );
    s.push_str(CBUFFER_PERSO_HLSL);
    s.push_str(utilitaires);
    s.push_str(AIDES_PERSO_HLSL);
    s.push_str("#line 1 \"shader.hlsl\"\n");
    s.push_str(&shader.0);
    s.push_str("\n#line 1 \"epilogue_rustpiz.hlsl\"\n");
    s.push_str(EPILOGUE_HLSL);
    s
}

#[cfg(test)]
pub(crate) mod exemples {
    //! Shaders de référence (mêmes que `exemples-effets/`).

    pub const VAGUE: &str = "\
// Wave: horizontal ripple growing with p0 (amplitude, px) and p1 (frequency).
float4 effet(float2 uv, float2 px)
{
    float2 q = px;
    q.x += tl_p0.x * sin(px.y / taille_image.y * tl_p0.y * 6.2831853 + progression * 12.0);
    return lire_transforme(q);
}
";

    pub const DISSOLUTION: &str = "\
/* Dissolution: fbm noise threshold driven by progression,
   glowing edge of width p0 and colour p1..p3 (premultiplied). */
float4 effet(float2 uv, float2 px)
{
    float n = fbm(px / 48.0 + graine * 17.0);
    float seuil = progression * 1.2 - 0.1;
    float4 c = lire(uv);
    float largeur = max(tl_p0.x, 0.001);
    float bord = 1.0 - smoothstep(0.0, largeur, n - seuil);
    float vie = step(seuil, n);
    float3 couleur = float3(tl_p0.y, tl_p0.z, tl_p0.w);
    float a = c.a * vie;
    float3 rgb = c.rgb * vie;
    rgb = lerp(rgb, couleur * a, bord * vie);
    float total = 0.0;
    [unroll(4)] for (int k = 0; k < 4; k++)
    {
        total += 0.25;
    }
    return float4(rgb, a) * total;
}
";
}

#[cfg(test)]
mod tests {
    use super::exemples::{DISSOLUTION, VAGUE};
    use super::*;

    fn refus(src: &str) -> ErreurHlsl {
        match verifier(src) {
            Err(e) => e,
            Ok(_) => panic!("refus attendu :\n{src}"),
        }
    }

    fn avec_corps(corps: &str) -> String {
        format!("float4 effet(float2 uv, float2 px)\n{{\n{corps}\n    return lire(uv);\n}}\n")
    }

    #[test]
    fn accepte_exemples() {
        assert!(verifier(VAGUE).is_ok());
        assert!(verifier(DISSOLUTION).is_ok());
        // Espaces entre le nom et la parenthèse, CRLF, tabulations.
        assert!(verifier(
            "float4\teffet  (float2 uv, float2 px)\r\n{\r\n\treturn lire(uv);\r\n}\r\n"
        )
        .is_ok());
    }

    #[test]
    fn refuse_preprocesseur() {
        for src in [
            "#define X 1\nfloat4 effet(float2 uv, float2 px) { return lire(uv); }",
            "  #include x\nfloat4 effet(float2 uv, float2 px) { return lire(uv); }",
            "/**/#pragma x\nfloat4 effet(float2 uv, float2 px) { return lire(uv); }",
        ] {
            let e = refus(src);
            assert_eq!(e.ligne, Some(1), "{src}");
        }
        assert!(refus(&avec_corps("    float a = 1.0; // ok\n  # x"))
            .motif
            .contains('#'));
    }

    #[test]
    fn refuse_caracteres_dangereux() {
        assert!(refus(&avec_corps("    float s = \"a\";"))
            .motif
            .contains("guillemets"));
        assert!(refus(&avec_corps("    float s = 'a';"))
            .motif
            .contains("guillemets"));
        // Continuation de ligne qui ferait sortir d'un commentaire.
        assert!(refus(&avec_corps("    /* a *\\\n/ cbuffer X {}; */"))
            .motif
            .contains('\\'));
        assert!(refus(&avec_corps("    float a = b ??/ c;"))
            .motif
            .contains("??"));
        assert!(refus(&avec_corps("    float a = 1.0; // é"))
            .motif
            .contains("ASCII"));
        assert_eq!(
            refus("float4 effet(float2 uv, float2 px)\n{\0}").ligne,
            Some(2)
        );
    }

    #[test]
    fn refuse_commentaire_non_ferme() {
        let e = refus("float4 effet(float2 uv, float2 px)\n{ return lire(uv); }\n/* fin");
        assert_eq!(e.ligne, Some(3));
        assert!(e.motif.contains("jamais fermé"));
    }

    #[test]
    fn mots_interdits() {
        for mot in [
            "cbuffer B { float x; };",
            "Texture2D t;",
            "SamplerState s;",
            "texture t;",
            "sampler2D s;",
            "RWTexture2DArray<float4> t;",
            "AppendStructuredBuffer<float> b;",
            "ConstantBuffer<float> c;",
            "float x : register(c0);",
            "float4 ps_effet() { return 0; }",
            "while (true) {}",
            "do {} while (false);",
            "class A {};",
            "interface I {};",
        ] {
            let src = format!("{mot}\n{}", avec_corps(""));
            assert_eq!(refus(&src).ligne, Some(1), "{mot}");
        }
        // Les mots interdits dans un commentaire sont ignorés.
        assert!(verifier(&avec_corps("    // cbuffer while Texture2D\n    /* do */")).is_ok());
        // Identifiants qui contiennent un mot interdit : acceptés.
        assert!(verifier(&avec_corps(
            "    float double_do = 1.0; float whilex = 2.0;"
        ))
        .is_ok());
    }

    #[test]
    fn attributs_interdits() {
        for a in ["[loop]", "[fastopt]", "[allow_uav_condition]"] {
            let src = avec_corps(&format!(
                "    {a} [unroll(2)] for (int i = 0; i < 2; i++) {{}}"
            ));
            assert!(verifier(&src).is_err(), "{a}");
        }
        let src = avec_corps("    float loop = 1.0;");
        assert!(verifier(&src).is_ok());
    }

    #[test]
    fn boucles_for() {
        assert!(verifier(&avec_corps(
            "    [unroll(64)] for (int i = 0; i < 64; i++) {}"
        ))
        .is_ok());
        assert!(verifier(&avec_corps(
            "    [unroll( 8 )]\n    for (int i = 0; i < 8; i++) {}"
        ))
        .is_ok());
        // Sans unroll, unroll sans N, mauvais attribut.
        for corps in [
            "    for (int i = 0; i < 4; i++) {}",
            "    [unroll] for (int i = 0; i < 4; i++) {}",
            "    [branch] for (int i = 0; i < 4; i++) {}",
            "    [unroll(4)] float a; for (int i = 0; i < 4; i++) {}",
        ] {
            assert!(
                refus(&avec_corps(corps)).motif.contains("unroll"),
                "{corps}"
            );
        }
        // N hors bornes.
        for n in ["0", "65", "4.0", "0x4", "99999999999"] {
            let corps = format!("    [unroll({n})] for (int i = 0; i < 4; i++) {{}}");
            assert!(refus(&avec_corps(&corps)).motif.contains("unroll"), "{n}");
        }
    }

    #[test]
    fn somme_et_nombre_de_boucles() {
        let une = "    [unroll(64)] for (int i = 0; i < 64; i++) {}\n";
        assert!(verifier(&avec_corps(&une.repeat(4))).is_ok());
        assert!(refus(&avec_corps(&une.repeat(5))).motif.contains("256"));
        let petite = "    [unroll(1)] for (int i = 0; i < 1; i++) {}\n";
        assert!(verifier(&avec_corps(&petite.repeat(16))).is_ok());
        assert!(refus(&avec_corps(&petite.repeat(17))).motif.contains("16"));
    }

    #[test]
    fn point_entree_unique() {
        let e = refus("float4 autre(float2 uv, float2 px) { return lire(uv); }");
        assert!(e.motif.contains("0 fois"));
        let deux = format!("{}{}", avec_corps(""), avec_corps(""));
        assert!(refus(&deux).motif.contains("2 fois"));
    }

    #[test]
    fn non_ascii_et_trop_long() {
        assert!(refus(&avec_corps("    float café = 1.0;"))
            .motif
            .contains("ASCII"));
        let long = format!("{}{}", avec_corps(""), " ".repeat(TAILLE_MAX_SHADER));
        assert!(refus(&long).motif.contains("trop long"));
    }

    #[test]
    fn composition() {
        let s = composer(&verifier(VAGUE).expect("vague"));
        assert!(s.is_ascii());
        assert_eq!(s.matches("cbuffer").count(), 1);
        assert!(s.contains("float4 tl_p1;"));
        assert!(s.contains("float4 lire_transforme(float2 px)"));
        assert!(s.contains("Texture2D image : register(t0);"));
        assert!(s.contains("float fbm(float2 p)"));
        assert!(s.contains("#line 1 \"shader.hlsl\"\n"));
        assert!(s.ends_with(EPILOGUE_HLSL));
        assert!(s.contains("ps_effet"));
        assert_eq!(s.matches("float4 effet(").count(), 1);
        // Ordre : constantes, utilitaires, aides, shader, épilogue.
        let pos = |m: &str| s.find(m).expect(m);
        assert!(pos("cbuffer") < pos("Texture2D image"));
        assert!(pos("float remap(") < pos("lire_transforme"));
        assert!(pos("lire_transforme") < pos("#line 1 \"shader.hlsl\""));
        assert!(pos("float4 effet(") < pos("ps_effet"));
    }

    #[test]
    fn prelude_decoupe() {
        // Le prélude intégré commence par son tampon de constantes, fermé par
        // la PREMIÈRE occurrence de « }; » ; les utilitaires suivent.
        let i = PRELUDE_HLSL.find("};").expect("};");
        let entete = &PRELUDE_HLSL[..i];
        assert!(entete.contains("cbuffer Constantes : register(b0)"));
        assert!(!entete.contains("Texture2D"));
        let u = utilitaires_prelude();
        assert!(!u.is_empty());
        assert!(!u.contains("cbuffer"));
        for f in [
            "Texture2D image",
            "SamplerState ech",
            "float masque_coins(",
            "float4 lire(",
            "float h21(",
            "float bruit(",
            "float fbm(",
            "float remap(",
        ] {
            assert!(u.contains(f), "{f}");
        }
    }

    #[test]
    fn cbuffer_perso_prolonge_l_integre() {
        // Les déclarations du tampon intégré (48 octets) sont reprises à
        // l'identique et dans le même ordre en tête du tampon perso.
        fn champs(bloc: &str) -> Vec<String> {
            let debut = bloc.find('{').expect("{") + 1;
            let fin = bloc.find("};").expect("};");
            bloc[debut..fin]
                .lines()
                .map(|l| l.split("//").next().unwrap_or("").trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        }
        let integre = champs(PRELUDE_HLSL);
        let perso = champs(CBUFFER_PERSO_HLSL);
        assert_eq!(integre.len(), 9);
        assert_eq!(&perso[..integre.len()], &integre[..]);
        assert_eq!(
            &perso[integre.len()..],
            &[
                "float2 tl_decalage;",
                "float2 tl_echelle;",
                "float2 tl_centre;",
                "float tl_rotation;",
                "float tl_t;",
                "float4 tl_p0;",
                "float4 tl_p1;",
            ]
        );
        // Taille selon les règles d'empaquetage HLSL : 48 + 8 + 8 + 8 + 4 + 4
        // + 16 + 16 = 112 octets (aucun champ ne chevauche un registre de 16).
        let tailles = [8, 8, 8, 4, 4, 16, 16];
        let mut offset = 48;
        for t in tailles {
            assert!(
                offset / 16 == (offset + t - 1) / 16,
                "chevauchement à {offset}"
            );
            offset += t;
        }
        assert_eq!(offset, 112);
    }

    #[test]
    fn bornes_de_compilation() {
        assert_eq!(BYTECODE_MAX, 65_536);
        assert_eq!(COMPILATION_MAX_MS, 3000);
        assert_eq!(PROFONDEUR_MAX, 32);
        assert_eq!(FONCTIONS_MAX, 16);
        // Le pire cas permis par les boucles (256 itérations) laisse de la
        // place pour un corps raisonnable.
        const { assert!(COUT_DEPLIE_MAX >= 256 * 64) };
        assert_eq!(verifier(VAGUE).expect("vague").source(), VAGUE);
    }

    fn boucle(n: u32, entete: &str, corps: &str) -> String {
        format!("    float s = 0.0;\n    [unroll({n})] for ({entete})\n    {{\n{corps}\n    }}")
    }

    #[test]
    fn retour_chariot_isole() {
        let e = refus("float4 effet(float2 uv, float2 px)\r{ return lire(uv); }");
        assert_eq!(e.ligne, Some(1));
        assert!(e.motif.contains("retour chariot"));
        assert!(refus(&avec_corps("    float a = 1.0;\r    a += 1.0;"))
            .motif
            .contains("retour chariot"));
        // CRLF reste permis.
        assert!(verifier(&avec_corps("    float a = 1.0;\r\n    a += 1.0;\r\n")).is_ok());
    }

    #[test]
    fn commentaires_colles() {
        for corps in [
            "    float a/**/b = 1.0;",
            "    float ab = 1/**/.5;",
            "    float c = 1.0; c +/**/+ 1;",
            "    float d = 2.0/* x */;",
            "    float e = 2.0; e = e/* x */ + 1.0;",
            "    float f = /* x */1.0;",
        ] {
            assert!(refus(&avec_corps(corps)).motif.contains("collé"), "{corps}");
        }
        for corps in [
            "    float a = 1.0; /* x */",
            "    float b = 1.0 /* x */ + 2.0;",
            "    float c = (/* x */ 1.0);",
            "    /* x */\n    float d = 1.0;",
            "    float e = 1.0;// /*",
        ] {
            assert!(verifier(&avec_corps(corps)).is_ok(), "{corps}");
        }
        // En tête et en fin de fichier.
        assert!(verifier(&format!("/* debut */\n{}/* fin */", avec_corps(""))).is_ok());
    }

    #[test]
    fn profondeur_et_equilibre() {
        let ok = format!("    float a = {}1.0{};", "(".repeat(30), ")".repeat(30));
        assert!(verifier(&avec_corps(&ok)).is_ok());
        let trop = format!("    float a = {}1.0{};", "(".repeat(40), ")".repeat(40));
        assert!(refus(&avec_corps(&trop)).motif.contains("profonde"));
        assert!(refus(&format!("{}(", avec_corps("")))
            .motif
            .contains("jamais fermé"));
        assert!(refus(&avec_corps("    float a = 1.0);"))
            .motif
            .contains("sans"));
        assert!(refus(&avec_corps("    float a = (1.0];"))
            .motif
            .contains("sans"));
    }

    #[test]
    fn entete_de_boucle_impose() {
        for (n, entete) in [
            (4, "int i = 0; i < 4; i++"),
            (4, "uint i = 0; i < 4; ++i"),
            (8, "int k = 0; k < 3; k += 1"),
            (64, "int i = 0; i < 64; i++"),
        ] {
            let src = avec_corps(&boucle(n, entete, "        s += 1.0;"));
            assert!(verifier(&src).is_ok(), "{entete}");
        }
        for (n, entete) in [
            (4, "int i = 0; i < 5; i++"),
            (4, "int i = 1; i < 4; i++"),
            (4, "int i = 0; i <= 4; i++"),
            (4, "int i = 0; j < 4; i++"),
            (4, "int i = 0; i < 4; j++"),
            (4, "int i = 0; i < 4; i += 2"),
            (4, "int i = 0; i < 4; i--"),
            (4, "float i = 0; i < 4; i++"),
            (4, "int i = 0; i < 4.0; i++"),
            (4, "int i = 0; i < 0x4; i++"),
            (4, "int i = 0; i < N; i++"),
            (4, "int i = 0; i < 4; i++, s++"),
            (4, "; ;"),
        ] {
            let src = avec_corps(&boucle(n, entete, ""));
            let e = refus(&src);
            assert!(e.motif.contains("boucle"), "{entete} : {e}");
        }
        // Corps sans accolades.
        assert!(refus(&avec_corps(
            "    float s = 0.0;\n    [unroll(4)] for (int i = 0; i < 4; i++) s += 1.0;"
        ))
        .motif
        .contains("accolades"));
    }

    #[test]
    fn break_continue_et_variable() {
        for corps in [
            "        if (s > 1.0) { break; }",
            "        continue;",
            "        i = 0;",
            "        i += 1;",
            "        i--;",
            "        ++i;",
        ] {
            assert!(
                verifier(&avec_corps(&boucle(4, "int i = 0; i < 4; i++", corps))).is_err(),
                "{corps}"
            );
        }
        // Lecture et comparaison de la variable : permises.
        for corps in [
            "        s += float(i) * 0.5;",
            "        if (i == 2) { s += 1.0; }",
            "        if (i <= 2) { s -= 1.0; }",
        ] {
            assert!(
                verifier(&avec_corps(&boucle(4, "int i = 0; i < 4; i++", corps))).is_ok(),
                "{corps}"
            );
        }
        // « break » hors boucle (switch) : permis.
        assert!(verifier(&avec_corps(
            "    int m = 1;\n    switch (m) { case 1: m = 2; break; default: break; }"
        ))
        .is_ok());
    }

    #[test]
    fn boucles_imbriquees() {
        let interne = "        [unroll(2)] for (int j = 0; j < 2; j++) { s += 1.0; }";
        let e = refus(&avec_corps(&boucle(4, "int i = 0; i < 4; i++", interne)));
        assert!(e.motif.contains("imbriquées"), "{e}");
        // Par un appel de fonction (même indirect).
        let f =
            "float f(float x)\n{\n    float s = x;\n    [unroll(8)] for (int i = 0; i < 8; i++) \
                 { s += 1.0; }\n    return s;\n}\nfloat g(float x) { return f(x) * 2.0; }\n";
        let appel = boucle(4, "int i = 0; i < 4; i++", "        s += g(s);");
        let e = refus(&format!("{f}{}", avec_corps(&appel)));
        assert!(e.motif.contains("imbriquées"), "{e}");
        // Appel hors boucle : permis ; fonction sans boucle dans une boucle : permis.
        assert!(verifier(&format!("{f}{}", avec_corps("    float s = g(1.0);"))).is_ok());
        let h = "float h(float x) { return x * 2.0; }\n";
        let appel = boucle(4, "int i = 0; i < 4; i++", "        s += h(s);");
        assert!(verifier(&format!("{h}{}", avec_corps(&appel))).is_ok());
    }

    #[test]
    fn fonctions_et_recursion() {
        let aide = |k: usize| format!("float aide{k}(float x) {{ return x + {k}.0; }}\n");
        let quinze: String = (0..15).map(aide).collect();
        assert!(verifier(&format!("{quinze}{}", avec_corps(""))).is_ok());
        let seize: String = (0..16).map(aide).collect();
        assert!(refus(&format!("{seize}{}", avec_corps("")))
            .motif
            .contains("16"));
        // Récursion directe, et appel d'une surcharge de même nom.
        let r = "float r(float x) { return x > 1.0 ? r(x - 1.0) : x; }\n";
        assert!(refus(&format!("{r}{}", avec_corps("")))
            .motif
            .contains("récursion"));
        let s = "float s(float x) { return x; }\nfloat s(float2 x) { return s(x.x); }\n";
        assert!(refus(&format!("{s}{}", avec_corps("")))
            .motif
            .contains("récursion"));
        // Déclaration anticipée (récursion mutuelle impossible ensuite).
        let p = "float b(float x);\nfloat a(float x) { return b(x); }\nfloat b(float x) { return a(x); }\n";
        assert!(refus(&format!("{p}{}", avec_corps("")))
            .motif
            .contains("anticipée"));
        // Sémantique après les paramètres : acceptée.
        assert!(
            verifier("float4 effet(float2 uv, float2 px) : SV_Target { return lire(uv); }").is_ok()
        );
    }

    #[test]
    fn niveau_global() {
        for g in [
            "static const float K = 2.0;",
            "static float k2;",
            "static const float2 V = float2(1.0, 2.0);",
            "static const float T[2] = { 1.0, 2.0 };",
            "struct Point { float2 p; float r; };",
            ";",
        ] {
            assert!(verifier(&format!("{g}\n{}", avec_corps(""))).is_ok(), "{g}");
        }
        for (g, motif) in [
            ("float K = 2.0;", "static"),
            ("const float K = 2.0;", "static"),
            ("uniform float K;", "static"),
            ("float2 V = float2(1.0, 2.0);", "static"),
            ("struct P { float f() { return 1.0; } };", "structure"),
            ("struct P { float a; } p;", "structure"),
            ("struct { float a; };", "structure"),
            ("static float k", "non terminée"),
            ("namespace N { }", "non reconnue"),
        ] {
            let e = refus(&format!("{}{g}\n", avec_corps("")));
            assert!(e.motif.contains(motif), "{g} : {e}");
        }
    }

    #[test]
    fn cout_deplie_borne() {
        // f0 appelée deux fois par f1, f1 deux fois par f2... : explosion
        // exponentielle refusée.
        let mut src = String::from("float f0(float x) { return x * 1.0001 + 0.5; }\n");
        for k in 1..15 {
            src.push_str(&format!(
                "float f{k}(float x) {{ return f{p}(x) + f{p}(x * 0.5); }}\n",
                p = k - 1
            ));
        }
        let e = refus(&format!("{src}{}", avec_corps("    float s = f14(uv.x);")));
        assert!(e.motif.contains("trop gros"), "{e}");
        // Quelques niveaux : accepté.
        let mut petit = String::from("float f0(float x) { return x * 1.0001 + 0.5; }\n");
        for k in 1..5 {
            petit.push_str(&format!(
                "float f{k}(float x) {{ return f{p}(x) + f{p}(x * 0.5); }}\n",
                p = k - 1
            ));
        }
        assert!(verifier(&format!("{petit}{}", avec_corps("    float s = f4(uv.x);"))).is_ok());
    }

    #[test]
    fn motif_mot_tronque_et_journal() {
        let long = format!("Texture{}", "x".repeat(5000));
        let e = refus(&format!("{long} t;\n{}", avec_corps("")));
        assert!(e.motif.chars().count() < 120, "{}", e.motif.len());
        let j = texte_journal("ligne 1\r\nligne 2\nfin\t!");
        assert_eq!(j, "ligne 1  ligne 2 fin !");
        let j = texte_journal(&"é".repeat(1000));
        assert_eq!(j.chars().count(), MESSAGE_JOURNAL_MAX + 1);
        assert!(j.ends_with('…'));
        assert_eq!(texte_journal("court"), "court");
    }

    #[test]
    fn source_des_integres_inchangee() {
        // Le prélude intégré conserve son tampon de 48 octets (aucun champ tl_).
        assert!(!PRELUDE_HLSL.contains("tl_"));
        assert!(!EPILOGUE_HLSL.contains("tl_"));
        assert!(EPILOGUE_HLSL.contains("effet(px / taille_image, px) * opacite"));
    }
}
