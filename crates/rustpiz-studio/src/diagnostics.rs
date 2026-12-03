//! Onglet « Shader » (logique pure) : texte du contrôle d'édition Windows,
//! diagnostics du vérificateur lexical et du compilateur, textes des
//! messages d'installation.
//!
//! - Le contrôle EDIT de Windows travaille en fins de ligne CRLF ; le
//!   document garde des fins de ligne LF (le format accepte LF et CRLF, mais
//!   refuse un retour chariot isolé). [`vers_edit`] et [`depuis_edit`] font
//!   la conversion dans les deux sens (aller-retour exact, testé).
//! - Diagnostics : le vérificateur de `rustpiz-rpfx` ne renvoie que le
//!   PREMIER refus, avec sa ligne (sans colonne) ; le compilateur
//!   (`D3DCompile`) renvoie des lignes `shader.hlsl(L,C[-C2]): error X…:
//!   message`, la source composée par RustPiz contenant `#line 1
//!   "shader.hlsl"` juste avant le code de l'auteur (les numéros sont donc
//!   ceux de l'éditeur). Une ligne hors du shader (prélude, épilogue) est
//!   gardée sans numéro (pas de « aller à la ligne »).

use rustpiz_rpfx::hlsl::ErreurHlsl;

/// Nombre maximal de diagnostics affichés.
pub const DIAGNOSTICS_MAX: usize = 100;
/// Longueur maximale d'un diagnostic (caractères).
pub const DIAGNOSTIC_MAX_CAR: usize = 400;

/// Gravité d'un diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraviteDiag {
    Erreur,
    Avertissement,
    Info,
}

/// Une ligne de la liste des diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub gravite: GraviteDiag,
    /// Ligne du shader (1..), si elle est dans le code de l'auteur.
    pub ligne: Option<u32>,
    /// Colonne (1..), si le compilateur la donne.
    pub colonne: Option<u32>,
    pub texte: String,
}

impl Diagnostic {
    /// Diagnostic sans position.
    pub fn info(texte: impl Into<String>) -> Diagnostic {
        Diagnostic { gravite: GraviteDiag::Info, ligne: None, colonne: None, texte: borner(&texte.into()) }
    }

    /// Texte affiché dans la liste : « Ligne 5, colonne 12 — erreur : … ».
    pub fn libelle(&self) -> String {
        let genre = match self.gravite {
            GraviteDiag::Erreur => "Erreur",
            GraviteDiag::Avertissement => "Avertissement",
            GraviteDiag::Info => "Info",
        };
        match (self.ligne, self.colonne) {
            (Some(l), Some(c)) => format!("Ligne {l}, colonne {c} — {genre} : {}", self.texte),
            (Some(l), None) => format!("Ligne {l} — {genre} : {}", self.texte),
            _ => format!("{genre} : {}", self.texte),
        }
    }
}

/// Coupe un texte à [`DIAGNOSTIC_MAX_CAR`] caractères, sur une ligne.
fn borner(t: &str) -> String {
    let une_ligne: String = t.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let mut s: String = une_ligne.trim().chars().take(DIAGNOSTIC_MAX_CAR).collect();
    if une_ligne.trim().chars().count() > DIAGNOSTIC_MAX_CAR {
        s.push('…');
    }
    s
}

/// Texte du document -> texte du contrôle EDIT (LF -> CRLF ; un CRLF déjà
/// présent n'est pas doublé ; un CR isolé devient CRLF).
pub fn vers_edit(texte: &str) -> String {
    let mut s = String::with_capacity(texte.len() + texte.len() / 16);
    let mut iter = texte.chars().peekable();
    while let Some(c) = iter.next() {
        match c {
            '\r' => {
                if iter.peek() == Some(&'\n') {
                    iter.next();
                }
                s.push_str("\r\n");
            }
            '\n' => s.push_str("\r\n"),
            _ => s.push(c),
        }
    }
    s
}

/// Texte du contrôle EDIT -> texte du document (CRLF et CR isolé -> LF).
pub fn depuis_edit(texte: &str) -> String {
    let mut s = String::with_capacity(texte.len());
    let mut iter = texte.chars().peekable();
    while let Some(c) = iter.next() {
        if c == '\r' {
            if iter.peek() == Some(&'\n') {
                iter.next();
            }
            s.push('\n');
        } else {
            s.push(c);
        }
    }
    s
}

/// Nombre de lignes d'un texte (au moins 1).
pub fn nombre_lignes(texte: &str) -> u32 {
    let n = texte.bytes().filter(|b| *b == b'\n').count() as u64 + 1;
    n.min(u32::MAX as u64) as u32
}

/// Diagnostic du vérificateur lexical (premier refus seulement).
pub fn diagnostic_verificateur(e: &ErreurHlsl) -> Diagnostic {
    Diagnostic { gravite: GraviteDiag::Erreur, ligne: e.ligne, colonne: None, texte: borner(&format!("vérificateur RustPiz : {}", e.motif)) }
}

/// Analyse `nom(L,C…): reste` ; renvoie (nom, ligne, colonne, reste).
fn decouper_position(ligne: &str) -> Option<(&str, u32, Option<u32>, &str)> {
    let ouvre = ligne.find('(')?;
    let ferme = ouvre + ligne[ouvre..].find("):")?;
    let nom = ligne[..ouvre].trim();
    let dedans = &ligne[ouvre + 1..ferme];
    let mut parties = dedans.split(',');
    let l: u32 = parties.next()?.trim().parse().ok()?;
    let c = parties.next().and_then(|p| p.split('-').next()).and_then(|p| p.trim().parse().ok());
    Some((nom, l, c, ligne[ferme + 2..].trim()))
}

/// Gravité d'après le début du message (« error », « warning »).
fn gravite_de(reste: &str) -> GraviteDiag {
    let r = reste.trim_start().to_ascii_lowercase();
    if r.starts_with("error") {
        GraviteDiag::Erreur
    } else if r.starts_with("warning") {
        GraviteDiag::Avertissement
    } else {
        GraviteDiag::Info
    }
}

/// Diagnostics des messages du compilateur. `lignes_shader` : nombre de
/// lignes du code de l'auteur (une position au-delà, ou dans un autre
/// fichier que `shader.hlsl`, est gardée sans numéro).
pub fn diagnostics_compilateur(messages: &str, lignes_shader: u32) -> Vec<Diagnostic> {
    let mut v = Vec::new();
    for brute in messages.lines() {
        let brute = brute.trim();
        if brute.is_empty() {
            continue;
        }
        if v.len() >= DIAGNOSTICS_MAX {
            v.push(Diagnostic::info("… (messages suivants non affichés)"));
            break;
        }
        let d = match decouper_position(brute) {
            Some((nom, l, c, reste)) => {
                let dans_shader = nom.to_ascii_lowercase().ends_with("shader.hlsl") && l >= 1 && l <= lignes_shader;
                let texte = if dans_shader { reste.to_string() } else { format!("{nom} ({l}) : {reste}") };
                Diagnostic {
                    gravite: gravite_de(reste),
                    ligne: dans_shader.then_some(l),
                    colonne: if dans_shader { c } else { None },
                    texte: borner(&texte),
                }
            }
            None => Diagnostic { gravite: gravite_de(brute), ligne: None, colonne: None, texte: borner(brute) },
        };
        v.push(d);
    }
    v
}

/// Texte de la boîte de succès de « Installer dans RustPiz ». Dit vrai sur
/// la façon dont RustPiz relit ses effets : le dossier est relu au
/// démarrage de RustPiz et par « Recharger la configuration » (menu de son
/// icône) ; la fenêtre Paramètres ne relit pas le dossier à son ouverture.
pub fn message_installation(nom: &str, id: &str, remplace: bool) -> String {
    let mut s = format!(
        "« {nom} » est installé dans le dossier des effets de RustPiz (fichier {id}.rpfx).\n\n\
         RustPiz relit ce dossier à son démarrage et par la commande « Recharger la configuration » \
         du menu de son icône (zone de notification). Ensuite : Paramètres > Effets Ouverture/Fermeture, \
         choisissez « {nom} (perso) » dans la liste des effets, cochez l'ouverture et/ou la fermeture, \
         puis Tester ou Valider."
    );
    if remplace {
        s.push_str(
            "\n\nUn effet de même identifiant a été remplacé : si RustPiz l'utilisait déjà, il garde \
             l'ancienne version jusqu'à « Recharger la configuration » ou son redémarrage.",
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions_edit() {
        assert_eq!(vers_edit("a\nb\n"), "a\r\nb\r\n");
        assert_eq!(vers_edit("a\r\nb"), "a\r\nb");
        assert_eq!(vers_edit("a\rb"), "a\r\nb");
        assert_eq!(depuis_edit("a\r\nb\r\n"), "a\nb\n");
        assert_eq!(depuis_edit("a\rb\nc"), "a\nb\nc");
        for t in ["", "x", "a\nb", "\n\n", "float4 effet(float2 uv, float2 px)\n{\n\treturn lire(uv);\n}\n"] {
            assert_eq!(depuis_edit(&vers_edit(t)), t);
        }
        assert_eq!(nombre_lignes(""), 1);
        assert_eq!(nombre_lignes("a\nb\n"), 3);
    }

    #[test]
    fn messages_du_compilateur() {
        let m = "shader.hlsl(5,12-20): error X3004: undeclared identifier 'foo'\n\
                 shader.hlsl(3,1): warning X3206: implicit truncation\n\
                 epilogue_rustpiz.hlsl(2,5): error X3000: syntax error\n\
                 shader.hlsl(90,1): error X1: hors du code\n\
                 \n\
                 compilation failed; no code produced";
        let d = diagnostics_compilateur(m, 20);
        assert_eq!(d.len(), 5);
        assert_eq!((d[0].gravite, d[0].ligne, d[0].colonne), (GraviteDiag::Erreur, Some(5), Some(12)));
        assert!(d[0].texte.contains("X3004"));
        assert_eq!((d[1].gravite, d[1].ligne), (GraviteDiag::Avertissement, Some(3)));
        assert_eq!((d[2].ligne, d[2].colonne), (None, None));
        assert!(d[2].texte.contains("epilogue_rustpiz.hlsl"));
        assert_eq!(d[3].ligne, None);
        assert_eq!((d[4].gravite, d[4].ligne), (GraviteDiag::Info, None));
        assert_eq!(d[0].libelle(), "Ligne 5, colonne 12 — Erreur : error X3004: undeclared identifier 'foo'");
        // Entrées hostiles : jamais de panique, bornées.
        for t in ["(", "a(b", "a(1,", "a(x,y): z", "():", "shader.hlsl(4294967296,1): e", "\u{0}\u{1}"] {
            let _ = diagnostics_compilateur(t, 10);
        }
        let long = "e\n".repeat(500);
        assert_eq!(diagnostics_compilateur(&long, 1).len(), DIAGNOSTICS_MAX + 1);
        let d = diagnostics_compilateur(&"x".repeat(5000), 1);
        assert!(d[0].texte.chars().count() <= DIAGNOSTIC_MAX_CAR + 1);
    }

    #[test]
    fn verificateur_et_installation() {
        let e = rustpiz_rpfx::hlsl::verifier("#define X\nfloat4 effet(float2 uv, float2 px) { return 0; }").expect_err("refus");
        let d = diagnostic_verificateur(&e);
        assert_eq!(d.gravite, GraviteDiag::Erreur);
        assert_eq!(d.ligne, Some(1));
        assert!(d.libelle().starts_with("Ligne 1 — Erreur"));
        let m = message_installation("Rebond", "rebond", false);
        assert!(m.contains("rebond.rpfx") && m.contains("Recharger la configuration") && m.contains("Rebond (perso)"));
        assert!(!m.contains("remplacé"));
        assert!(message_installation("R", "r", true).contains("remplacé"));
    }
}
