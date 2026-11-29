//! Adresses HTTPS de la mise à jour et règles de redirection (v0.8.0, module
//! PUR : aucun type Windows, testé hors de Windows).
//!
//! [`UrlHttps`] ne se construit QUE par [`UrlHttps::analyser`], qui valide
//! contre une liste d'hôtes fournie par l'appelant (constantes de
//! `github.rs`, jamais configurables) :
//! - schéma `https://` exact (minuscules) ;
//! - ni identifiants (`@` dans l'autorité), ni fragment (`#` n'importe où) ;
//! - port absent ou `:443` ;
//! - hôte ASCII minuscule, ÉGAL à un élément de la liste (pas de suffixe :
//!   `release-assets.githubusercontent.com.evil.tld` est refusé, comme un
//!   point final) ;
//! - l'autorité se termine au premier `/` : un `?` avant le premier `/` est
//!   refusé (pas de chemin) ;
//! - ASCII imprimable sans espace, sans `\`, 8 192 octets au plus.
//!
//! Requête de l'API : aucune redirection, seul 200 est accepté.
//! Téléchargement : au plus [`MAX_SAUTS`] redirections 301/302/303/307/308,
//! chacune avec un en-tête `Location` ABSOLU revalidé contre la seule liste
//! des hôtes de redirection ; 200 = réponse finale ; tout autre statut est
//! refusé.

use std::fmt;

/// Longueur maximale d'une adresse (octets).
pub const LONGUEUR_MAX: usize = 8192;
/// Nombre maximal de redirections suivies pour le téléchargement.
pub const MAX_SAUTS: u32 = 3;
/// Statuts de redirection suivis (téléchargement seulement).
pub const STATUTS_REDIRECTION: [u32; 5] = [301, 302, 303, 307, 308];

/// Adresse HTTPS validée (champs privés : construction par
/// [`UrlHttps::analyser`] uniquement).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlHttps {
    hote: String,
    /// Chemin ET requête (`/a/b?x=y`), tels quels (objet de la requête).
    chemin: String,
}

/// Raison du refus d'une adresse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusUrl {
    TropLongue,
    CaractereInterdit,
    SchemaNonHttps,
    Identifiants,
    Fragment,
    SansChemin,
    PortInterdit,
    HoteVide,
    HoteNonAutorise,
}

impl fmt::Display for RefusUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            RefusUrl::TropLongue => "adresse trop longue",
            RefusUrl::CaractereInterdit => "caractère interdit dans l'adresse",
            RefusUrl::SchemaNonHttps => "adresse non HTTPS (ou relative)",
            RefusUrl::Identifiants => "identifiants dans l'adresse",
            RefusUrl::Fragment => "fragment dans l'adresse",
            RefusUrl::SansChemin => "adresse sans chemin",
            RefusUrl::PortInterdit => "port autre que 443",
            RefusUrl::HoteVide => "hôte vide",
            RefusUrl::HoteNonAutorise => "hôte non autorisé",
        })
    }
}

impl UrlHttps {
    /// Valide `texte` contre la liste d'hôtes `hotes` (voir l'en-tête).
    pub fn analyser(texte: &str, hotes: &[&str]) -> Result<UrlHttps, RefusUrl> {
        if texte.len() > LONGUEUR_MAX {
            return Err(RefusUrl::TropLongue);
        }
        if !texte.bytes().all(|o| (0x21..=0x7E).contains(&o) && o != b'\\') {
            return Err(RefusUrl::CaractereInterdit);
        }
        let reste = texte.strip_prefix("https://").ok_or(RefusUrl::SchemaNonHttps)?;
        if texte.contains('#') {
            return Err(RefusUrl::Fragment);
        }
        // Autorité : jusqu'au premier séparateur ; ce doit être un `/`.
        let fin = reste.find(['/', '?']).ok_or(RefusUrl::SansChemin)?;
        let (autorite, chemin) = reste.split_at(fin);
        if autorite.contains('@') {
            return Err(RefusUrl::Identifiants);
        }
        if !chemin.starts_with('/') {
            return Err(RefusUrl::SansChemin);
        }
        let hote = match autorite.split_once(':') {
            Some((h, "443")) => h,
            Some(_) => return Err(RefusUrl::PortInterdit),
            None => autorite,
        };
        if hote.is_empty() {
            return Err(RefusUrl::HoteVide);
        }
        if !hotes.contains(&hote) {
            return Err(RefusUrl::HoteNonAutorise);
        }
        Ok(UrlHttps { hote: hote.to_string(), chemin: chemin.to_string() })
    }

    /// Hôte (seule partie journalisable d'une adresse signée).
    pub fn hote(&self) -> &str {
        &self.hote
    }

    /// Chemin et requête (objet de la requête HTTP).
    pub fn chemin(&self) -> &str {
        &self.chemin
    }
}

/// Refus d'une réponse HTTP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusReponse {
    /// Statut non accepté à cette étape (classé par `politique.rs`).
    Statut(u32),
    /// Redirection sans en-tête `Location`.
    LocationAbsente,
    /// `Location` refusée (relative, hôte hors liste…).
    LocationRefusee(RefusUrl),
    /// Plus de [`MAX_SAUTS`] redirections.
    TropDeRedirections,
}

impl fmt::Display for RefusReponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RefusReponse::Statut(s) => write!(f, "réponse HTTP {s} inattendue"),
            RefusReponse::LocationAbsente => f.write_str("redirection sans adresse"),
            RefusReponse::LocationRefusee(r) => write!(f, "redirection refusée ({r})"),
            RefusReponse::TropDeRedirections => {
                write!(f, "plus de {MAX_SAUTS} redirections")
            }
        }
    }
}

/// Réponse de l'API : seul 200 est accepté (aucune redirection suivie).
pub fn decision_api(statut: u32) -> Result<(), RefusReponse> {
    if statut == 200 {
        Ok(())
    } else {
        Err(RefusReponse::Statut(statut))
    }
}

/// Suite d'une réponse du téléchargement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saut {
    /// 200 : corps à lire.
    Final,
    /// Redirection validée vers cette adresse.
    Suivre(UrlHttps),
}

/// Décision pour une réponse du téléchargement : `sauts_faits` redirections
/// déjà suivies, `location` = en-tête `Location` (s'il existe),
/// `hotes_redirection` = liste FIXE des hôtes de redirection.
pub fn decision_saut(
    statut: u32,
    location: Option<&str>,
    sauts_faits: u32,
    hotes_redirection: &[&str],
) -> Result<Saut, RefusReponse> {
    if statut == 200 {
        return Ok(Saut::Final);
    }
    if !STATUTS_REDIRECTION.contains(&statut) {
        return Err(RefusReponse::Statut(statut));
    }
    if sauts_faits >= MAX_SAUTS {
        return Err(RefusReponse::TropDeRedirections);
    }
    let location = location.ok_or(RefusReponse::LocationAbsente)?;
    UrlHttps::analyser(location, hotes_redirection)
        .map(Saut::Suivre)
        .map_err(RefusReponse::LocationRefusee)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REDIR: [&str; 2] = ["release-assets.githubusercontent.com", "objects.githubusercontent.com"];
    const GH: [&str; 1] = ["github.com"];

    /// Forme réelle d'une redirection de GitHub (jeton factice).
    const REELLE: &str = "https://release-assets.githubusercontent.com/github-production-release-asset/1083162169/\
        5f1e2d3c-0000-4000-8000-000000000000?sp=r&sv=2018-11-09&sr=b&spr=https&se=2026-11-29T02%3A00%3A00Z\
        &rscd=attachment%3B+filename%3Drustpiz-v0.6.2-windows-x64.exe&rsct=application%2Foctet-stream\
        &skoid=abc&sktid=def&skt=2026-11-29T01%3A00%3A00Z&ske=2026-11-29T02%3A00%3A00Z&sks=b&skv=2018-11-09\
        &sig=AbCdEf%2BgH%3D&jwt=eyJhbGciOiJIUzI1NiJ9.eyJ4Ijp0cnVlfQ.c2lnbmF0dXJl&response-content-disposition=\
        attachment%3B%20filename%3Drustpiz-v0.6.2-windows-x64.exe&response-content-type=application%2Foctet-stream";

    #[test]
    fn redirection_reelle_acceptee() {
        let u = UrlHttps::analyser(REELLE, &REDIR).expect("acceptée");
        assert_eq!(u.hote(), "release-assets.githubusercontent.com");
        assert!(u.chemin().starts_with("/github-production-release-asset/"));
        assert!(u.chemin().contains("?sp=r&") && u.chemin().contains("&jwt="));
        let u = UrlHttps::analyser("https://objects.githubusercontent.com:443/x?y=1", &REDIR).expect("ok");
        assert_eq!((u.hote(), u.chemin()), ("objects.githubusercontent.com", "/x?y=1"));
        let u = UrlHttps::analyser(
            "https://github.com/Amethystedev/RustPiz/releases/download/v0.6.2/rustpiz-v0.6.2-windows-x64.exe",
            &GH,
        )
        .expect("ok");
        assert_eq!(u.chemin(), "/Amethystedev/RustPiz/releases/download/v0.6.2/rustpiz-v0.6.2-windows-x64.exe");
        assert_eq!(UrlHttps::analyser("https://github.com/", &GH).map(|u| u.chemin().to_string()), Ok("/".into()));
    }

    #[test]
    fn refus_et_pieges() {
        let long = format!("https://github.com/{}", "a".repeat(LONGUEUR_MAX));
        let cas: &[(&str, RefusUrl)] = &[
            ("http://github.com/x", RefusUrl::SchemaNonHttps),
            ("HTTPS://github.com/x", RefusUrl::SchemaNonHttps),
            ("https:/github.com/x", RefusUrl::SchemaNonHttps),
            ("//github.com/x", RefusUrl::SchemaNonHttps),
            ("/x/y", RefusUrl::SchemaNonHttps),
            ("ftp://github.com/x", RefusUrl::SchemaNonHttps),
            ("https://github.com.evil.tld/x", RefusUrl::HoteNonAutorise),
            ("https://evil.tld/github.com/x", RefusUrl::HoteNonAutorise),
            ("https://evilgithub.com/x", RefusUrl::HoteNonAutorise),
            ("https://github.com./x", RefusUrl::HoteNonAutorise),
            ("https://GitHub.com/x", RefusUrl::HoteNonAutorise),
            ("https://api.github.com/x", RefusUrl::HoteNonAutorise),
            ("https://github.com@evil.tld/x", RefusUrl::Identifiants),
            ("https://user:pass@github.com/x", RefusUrl::Identifiants),
            ("https://evil.tld?@github.com/x", RefusUrl::SansChemin),
            ("https://github.com?x=/y", RefusUrl::SansChemin),
            ("https://github.com", RefusUrl::SansChemin),
            ("https://github.com/x#frag", RefusUrl::Fragment),
            ("https://evil.tld#@github.com/x", RefusUrl::Fragment),
            ("https://github.com:8443/x", RefusUrl::PortInterdit),
            ("https://github.com:/x", RefusUrl::PortInterdit),
            ("https://github.com:443:443/x", RefusUrl::PortInterdit),
            ("https://github.com:0443/x", RefusUrl::PortInterdit),
            ("https://:443/x", RefusUrl::HoteVide),
            ("https:///x", RefusUrl::HoteVide),
            ("https://github.com/a b", RefusUrl::CaractereInterdit),
            ("https://github.com/a\\b", RefusUrl::CaractereInterdit),
            ("https://github.com\\@evil.tld/x", RefusUrl::CaractereInterdit),
            ("https://github.com/a\tb", RefusUrl::CaractereInterdit),
            ("https://github.com/é", RefusUrl::CaractereInterdit),
            ("https://github.com/\r\nX: y", RefusUrl::CaractereInterdit),
            ("", RefusUrl::SchemaNonHttps),
        ];
        for (texte, attendu) in cas {
            assert_eq!(UrlHttps::analyser(texte, &GH), Err(*attendu), "{texte:?}");
        }
        assert_eq!(UrlHttps::analyser(&long, &GH), Err(RefusUrl::TropLongue));
        // Un hôte de redirection n'est pas un hôte de départ, et inversement.
        assert_eq!(UrlHttps::analyser(REELLE, &GH), Err(RefusUrl::HoteNonAutorise));
        assert_eq!(UrlHttps::analyser("https://github.com/x", &REDIR), Err(RefusUrl::HoteNonAutorise));
        assert_eq!(UrlHttps::analyser("https://github.com/x", &[]), Err(RefusUrl::HoteNonAutorise));
    }

    #[test]
    fn decisions_api() {
        assert_eq!(decision_api(200), Ok(()));
        for s in [301, 302, 304, 403, 404, 429, 500, 503, 0] {
            assert_eq!(decision_api(s), Err(RefusReponse::Statut(s)), "{s}");
        }
    }

    #[test]
    fn decisions_saut() {
        assert_eq!(decision_saut(200, None, 0, &REDIR), Ok(Saut::Final));
        assert_eq!(decision_saut(200, Some("https://evil.tld/"), 3, &REDIR), Ok(Saut::Final));
        for s in STATUTS_REDIRECTION {
            let r = decision_saut(s, Some(REELLE), 0, &REDIR);
            assert!(matches!(r, Ok(Saut::Suivre(ref u)) if u.hote() == REDIR[0]), "{s}");
            assert_eq!(decision_saut(s, None, 0, &REDIR), Err(RefusReponse::LocationAbsente));
            assert_eq!(
                decision_saut(s, Some("/relative?x"), 0, &REDIR),
                Err(RefusReponse::LocationRefusee(RefusUrl::SchemaNonHttps))
            );
            assert_eq!(
                decision_saut(s, Some("https://github.com/x"), 0, &REDIR),
                Err(RefusReponse::LocationRefusee(RefusUrl::HoteNonAutorise))
            );
            assert_eq!(
                decision_saut(s, Some("http://objects.githubusercontent.com/x"), 0, &REDIR),
                Err(RefusReponse::LocationRefusee(RefusUrl::SchemaNonHttps))
            );
        }
        // Au plus 3 sauts.
        assert!(matches!(decision_saut(302, Some(REELLE), 2, &REDIR), Ok(Saut::Suivre(_))));
        assert_eq!(decision_saut(302, Some(REELLE), 3, &REDIR), Err(RefusReponse::TropDeRedirections));
        for s in [100, 201, 204, 206, 300, 304, 305, 306, 400, 403, 404, 429, 500, 502] {
            assert_eq!(decision_saut(s, Some(REELLE), 0, &REDIR), Err(RefusReponse::Statut(s)), "{s}");
        }
    }
}
