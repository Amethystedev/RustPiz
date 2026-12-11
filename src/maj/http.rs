//! Requêtes HTTPS de la mise à jour par WinHTTP (v0.8.0), en mode
//! synchrone, depuis les fils dédiés de `maj/mod.rs` (jamais le fil de
//! l'interface).
//!
//! Durcissement (toute option de durcissement refusée = requête
//! abandonnée) :
//! - session : agent `RustPiz/<version>`, proxy automatique
//!   (`WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY`), délais 10/10/15/20 s, TLS 1.2
//!   et 1.3 (repli TLS 1.2 seul si 1.3 n'est pas pris en charge) ;
//! - requête : `WINHTTP_FLAG_SECURE | ESCAPE_DISABLE | ESCAPE_DISABLE_QUERY`
//!   (le chemin validé par `url.rs` est transmis tel quel), redirections
//!   automatiques désactivées (`REDIRECT_POLICY_NEVER` ET
//!   `WINHTTP_DISABLE_REDIRECTS` : chaque saut est revalidé par `url.rs`),
//!   cookies désactivés, connexion automatique avec les identifiants Windows
//!   au niveau le plus restrictif (`AUTOLOGON_SECURITY_LEVEL_HIGH`) ;
//! - aucun en-tête d'authentification ni de cookie n'est jamais envoyé ;
//!   aucune option ne désactive la vérification des certificats.
//!
//! Corps lu SEULEMENT pour un statut 200, par blocs de 64 Kio au plus, borné
//! (taille maximale + 1 = erreur), arrêt et échéance contrôlés à chaque
//! tour ; `Content-Length`, s'il existe, doit valoir la taille attendue ;
//! corps plus court qu'attendu = erreur. Poignées fermées par RAII. Le
//! journal ne cite que les HÔTES (les adresses de redirection sont signées).

use std::ffi::c_void;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use windows::core::{w, Error, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_INSUFFICIENT_BUFFER};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts, ERROR_WINHTTP_HEADER_NOT_FOUND,
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH,
    WINHTTP_DISABLE_COOKIES, WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_ESCAPE_DISABLE, WINHTTP_FLAG_ESCAPE_DISABLE_QUERY,
    WINHTTP_FLAG_SECURE, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3,
    WINHTTP_OPTION_AUTOLOGON_POLICY, WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_OPTION_REDIRECT_POLICY,
    WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_OPTION_SECURE_PROTOCOLS, WINHTTP_QUERY_CONTENT_LENGTH,
    WINHTTP_QUERY_CUSTOM, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_FLAG_NUMBER64, WINHTTP_QUERY_LOCATION,
    WINHTTP_QUERY_STATUS_CODE,
};

use super::github::{CHEMIN_API, HOTES_REDIRECTION, HOTE_API, TAILLE_MAX_JSON};
use super::politique::{classer_http, classer_winhttp, Classe};
use super::url::{decision_api, decision_saut, RefusReponse, Saut, UrlHttps};
use crate::logging;

/// Taille d'un bloc de lecture du corps.
const BLOC: usize = 64 * 1024;
/// Délais de WinHTTP (ms) : résolution, connexion, envoi, réception.
const DELAIS_MS: (i32, i32, i32, i32) = (10_000, 10_000, 15_000, 20_000);
/// En-têtes de la requête de l'API.
const ENTETES_API: &str = "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28";
/// En-têtes du téléchargement.
const ENTETES_BINAIRE: &str = "Accept: application/octet-stream";
/// Longueur maximale lue d'un en-tête `Location` (unités UTF-16).
const LOCATION_MAX: usize = super::url::LONGUEUR_MAX;

/// Erreur d'une requête.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurHttp {
    /// Appel WinHTTP en échec (code Win32, souvent 12xxx).
    WinHttp { etape: &'static str, code: u32 },
    /// Option de durcissement refusée : requête abandonnée.
    Durcissement { option: &'static str, code: u32 },
    /// Statut refusé (`restant` : `x-ratelimit-remaining`).
    Statut { statut: u32, restant: Option<String> },
    /// Redirection refusée.
    Redirection(RefusReponse),
    /// En-tête trop long.
    EnTeteTropLong(&'static str),
    /// `Content-Length` différent de la taille attendue (ou trop grand).
    LongueurAnnoncee { annoncee: u64 },
    /// Corps plus grand que la taille maximale.
    TropGrand { max: usize },
    /// Corps plus court que la taille attendue.
    Tronque { recu: u64, attendu: u64 },
    Echeance,
    Arret,
}

impl ErreurHttp {
    /// Classe de l'erreur (nouvelles tentatives, `politique.rs`).
    pub fn classe(&self) -> Classe {
        match self {
            ErreurHttp::WinHttp { code, .. } => classer_winhttp(*code),
            ErreurHttp::Statut { statut, restant } => classer_http(*statut, restant.as_deref()),
            // Connexion coupée par le serveur avant la fin.
            ErreurHttp::Tronque { .. } => Classe::Transitoire,
            _ => Classe::Definitive,
        }
    }
}

impl fmt::Display for ErreurHttp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErreurHttp::WinHttp { etape, code } => {
                write!(f, "{etape} a échoué (erreur {code}{})", description_winhttp(*code))
            }
            ErreurHttp::Durcissement { option, code } => {
                write!(f, "option de sécurité {option} refusée par WinHTTP (erreur {code}) : requête abandonnée")
            }
            ErreurHttp::Statut { statut, restant } => match (statut, restant.as_deref()) {
                (429, _) | (403, Some("0")) => write!(f, "limite de requêtes de GitHub atteinte (HTTP {statut})"),
                _ => write!(f, "réponse HTTP {statut} inattendue"),
            },
            ErreurHttp::Redirection(r) => write!(f, "{r}"),
            ErreurHttp::EnTeteTropLong(nom) => write!(f, "en-tête {nom} trop long"),
            ErreurHttp::LongueurAnnoncee { annoncee } => {
                write!(f, "taille annoncée par le serveur inattendue ({annoncee} octets)")
            }
            ErreurHttp::TropGrand { max } => write!(f, "réponse plus grande que prévu (plus de {max} octets)"),
            ErreurHttp::Tronque { recu, attendu } => write!(f, "réponse incomplète ({recu} octets sur {attendu})"),
            ErreurHttp::Echeance => f.write_str("délai total dépassé"),
            ErreurHttp::Arret => f.write_str("arrêt de RustPiz demandé"),
        }
    }
}

/// Précision lisible des codes WinHTTP les plus courants.
fn description_winhttp(code: u32) -> &'static str {
    match code {
        12002 => " : délai dépassé",
        12007 => " : nom de serveur introuvable (pas de connexion Internet ?)",
        12029 => " : connexion impossible",
        12030 => " : connexion interrompue",
        12152 => " : réponse du serveur invalide",
        12037 | 12038 | 12044 | 12045 | 12057 | 12157 | 12169 | 12175 => {
            " : erreur de sécurité TLS ou de certificat (horloge, proxy ou antivirus qui inspecte HTTPS ?)"
        }
        _ => "",
    }
}

/// Code Win32 d'une erreur Windows (HRESULT 0x8007xxxx), sinon le HRESULT.
fn code_win32(e: &Error) -> u32 {
    let h = e.code().0 as u32;
    if h & 0xFFFF_0000 == 0x8007_0000 {
        h & 0xFFFF
    } else {
        h
    }
}

fn echec(etape: &'static str) -> impl Fn(Error) -> ErreurHttp {
    move |e| ErreurHttp::WinHttp { etape, code: code_win32(&e) }
}

/// Dernière erreur Win32 du fil (fonctions qui renvoient une poignée nulle).
fn derniere_erreur(etape: &'static str) -> ErreurHttp {
    // SÛRETÉ : lecture de la dernière erreur du fil courant, sans paramètre.
    ErreurHttp::WinHttp { etape, code: unsafe { GetLastError() }.0 }
}

fn large(t: &str) -> Vec<u16> {
    t.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Poignée WinHTTP fermée à la destruction.
struct Poignee(*mut c_void);

impl Poignee {
    fn nouvelle(h: *mut c_void, etape: &'static str) -> Result<Poignee, ErreurHttp> {
        if h.is_null() {
            Err(derniere_erreur(etape))
        } else {
            Ok(Poignee(h))
        }
    }
}

impl Drop for Poignee {
    fn drop(&mut self) {
        // SÛRETÉ : poignée non nulle obtenue de WinHTTP, fermée une seule
        // fois (propriété exclusive de cette valeur).
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

/// Pose une option DWORD (tampon de 4 octets, `dwBufferLength = 4`).
fn option_dword(h: &Poignee, option: u32, valeur: u32) -> Result<(), Error> {
    let octets = valeur.to_ne_bytes();
    // SÛRETÉ : poignée WinHTTP valide ; tampon de 4 octets vivant pendant
    // l'appel, longueur transmise par la crate (sizeof(DWORD)).
    unsafe { WinHttpSetOption(Some(h.0 as *const c_void), option, Some(&octets)) }
}

/// Option de durcissement : tout refus abandonne la requête.
fn durcir(h: &Poignee, option: u32, nom: &'static str, valeur: u32) -> Result<(), ErreurHttp> {
    option_dword(h, option, valeur).map_err(|e| ErreurHttp::Durcissement { option: nom, code: code_win32(&e) })
}

/// Contrôle d'arrêt et d'échéance.
fn controler(arret: &AtomicBool, echeance: Instant) -> Result<(), ErreurHttp> {
    if arret.load(Ordering::SeqCst) {
        Err(ErreurHttp::Arret)
    } else if Instant::now() >= echeance {
        Err(ErreurHttp::Echeance)
    } else {
        Ok(())
    }
}

/// Session WinHTTP durcie.
pub struct Session {
    h: Poignee,
}

/// Réponse reçue (poignées de la requête et de la connexion ; champs
/// détruits dans l'ordre de déclaration : requête d'abord).
struct Reponse {
    requete: Poignee,
    _connexion: Poignee,
    statut: u32,
}

impl Session {
    /// Ouvre une session (agent, proxy automatique, délais, TLS 1.2/1.3).
    pub fn ouvrir() -> Result<Session, ErreurHttp> {
        let agent = large(&format!("RustPiz/{}", env!("CARGO_PKG_VERSION")));
        // SÛRETÉ : chaîne large terminée par NUL vivante pendant l'appel ;
        // proxy et liste d'exclusion nuls (WINHTTP_NO_PROXY_NAME/BYPASS),
        // exigés avec AUTOMATIC_PROXY ; drapeaux 0 = mode synchrone.
        let h = unsafe {
            WinHttpOpen(PCWSTR(agent.as_ptr()), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0)
        };
        let h = Poignee::nouvelle(h, "WinHttpOpen")?;
        let (resolution, connexion, envoi, reception) = DELAIS_MS;
        // SÛRETÉ : poignée de session valide.
        unsafe { WinHttpSetTimeouts(h.0, resolution, connexion, envoi, reception) }
            .map_err(echec("WinHttpSetTimeouts"))?;
        let tls = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
        if let Err(e) = option_dword(&h, WINHTTP_OPTION_SECURE_PROTOCOLS, tls) {
            logging::info(&format!(
                "Mise à jour : TLS 1.3 non accepté par WinHTTP (erreur {}), TLS 1.2 seul.",
                code_win32(&e)
            ));
            durcir(&h, WINHTTP_OPTION_SECURE_PROTOCOLS, "SECURE_PROTOCOLS", WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2)?;
        }
        Ok(Session { h })
    }

    /// Envoie un GET durci vers `hote` (port 443) / `chemin` et reçoit les
    /// en-têtes de la réponse.
    fn requete(
        &self,
        hote: &str,
        chemin: &str,
        entetes: &str,
        arret: &AtomicBool,
        echeance: Instant,
    ) -> Result<Reponse, ErreurHttp> {
        controler(arret, echeance)?;
        let hote_large = large(hote);
        // SÛRETÉ : session valide, nom d'hôte terminé par NUL vivant pendant
        // l'appel, réservé = 0.
        let connexion = unsafe { WinHttpConnect(self.h.0, PCWSTR(hote_large.as_ptr()), INTERNET_DEFAULT_HTTPS_PORT, 0) };
        let connexion = Poignee::nouvelle(connexion, "WinHttpConnect")?;
        let chemin_large = large(chemin);
        let drapeaux = WINHTTP_FLAG_SECURE | WINHTTP_FLAG_ESCAPE_DISABLE | WINHTTP_FLAG_ESCAPE_DISABLE_QUERY;
        // SÛRETÉ : connexion valide ; verbe et objet terminés par NUL vivants
        // pendant l'appel ; version nulle (HTTP/1.1 par défaut), aucun
        // référent (WINHTTP_NO_REFERER), aucun type accepté
        // (WINHTTP_DEFAULT_ACCEPT_TYPES) : Accept est ajouté à l'envoi.
        let requete = unsafe {
            WinHttpOpenRequest(
                connexion.0,
                w!("GET"),
                PCWSTR(chemin_large.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                drapeaux,
            )
        };
        let requete = Poignee::nouvelle(requete, "WinHttpOpenRequest")?;
        durcir(&requete, WINHTTP_OPTION_REDIRECT_POLICY, "REDIRECT_POLICY", WINHTTP_OPTION_REDIRECT_POLICY_NEVER)?;
        durcir(
            &requete,
            WINHTTP_OPTION_DISABLE_FEATURE,
            "DISABLE_FEATURE",
            WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS,
        )?;
        durcir(&requete, WINHTTP_OPTION_AUTOLOGON_POLICY, "AUTOLOGON_POLICY", WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH)?;
        controler(arret, echeance)?;
        let entetes: Vec<u16> = entetes.encode_utf16().collect();
        // SÛRETÉ : requête valide ; en-têtes sans NUL, longueur exacte en
        // caractères transmise par la crate ; aucun corps envoyé.
        unsafe { WinHttpSendRequest(requete.0, Some(&entetes), None, 0, 0, 0) }.map_err(echec("WinHttpSendRequest"))?;
        // SÛRETÉ : requête valide envoyée ; paramètre réservé nul.
        unsafe { WinHttpReceiveResponse(requete.0, std::ptr::null_mut()) }
            .map_err(echec("WinHttpReceiveResponse"))?;
        let statut = statut(&requete)?;
        Ok(Reponse { requete, _connexion: connexion, statut })
    }

    /// Dernière release publiée (corps JSON brut, au plus
    /// [`TAILLE_MAX_JSON`] octets) ; seul 200 est accepté.
    pub fn obtenir_api(&self, arret: &AtomicBool, echeance: Instant) -> Result<Vec<u8>, ErreurHttp> {
        let r = self.requete(HOTE_API, CHEMIN_API, ENTETES_API, arret, echeance)?;
        logging::info(&format!("Mise à jour : {HOTE_API} a répondu HTTP {}.", r.statut));
        if decision_api(r.statut).is_err() {
            return Err(erreur_statut(&r));
        }
        lire_corps(&r.requete, TAILLE_MAX_JSON, None, arret, echeance)
    }

    /// Corps d'un GET vers une adresse fixe (liste et fichiers de langue) :
    /// seul 200 est accepté (aucune redirection suivie), au plus `max`
    /// octets. Rien n'est journalisé ici.
    pub fn obtenir_texte(
        &self,
        url: &UrlHttps,
        max: usize,
        arret: &AtomicBool,
        echeance: Instant,
    ) -> Result<Vec<u8>, ErreurHttp> {
        // `Accept` de l'API, accepté aussi par raw.githubusercontent.com.
        let r = self.requete(url.hote(), url.chemin(), ENTETES_API, arret, echeance)?;
        if decision_api(r.statut).is_err() {
            return Err(erreur_statut(&r));
        }
        lire_corps(&r.requete, max, None, arret, echeance)
    }

    /// Télécharge exactement `taille` octets depuis `depart`, en suivant au
    /// plus 3 redirections revalidées contre [`HOTES_REDIRECTION`].
    pub fn telecharger(
        &self,
        depart: &UrlHttps,
        taille: u64,
        arret: &AtomicBool,
        echeance: Instant,
    ) -> Result<Vec<u8>, ErreurHttp> {
        let max = usize::try_from(taille).map_err(|_| ErreurHttp::TropGrand { max: usize::MAX })?;
        let mut url = depart.clone();
        let mut sauts = 0;
        loop {
            let r = self.requete(url.hote(), url.chemin(), ENTETES_BINAIRE, arret, echeance)?;
            logging::info(&format!("Mise à jour : {} a répondu HTTP {}.", url.hote(), r.statut));
            let location = if r.statut == 200 { None } else { entete_texte(&r.requete, WINHTTP_QUERY_LOCATION, PCWSTR::null(), LOCATION_MAX, "Location")? };
            match decision_saut(r.statut, location.as_deref(), sauts, &HOTES_REDIRECTION) {
                Ok(Saut::Final) => return lire_corps(&r.requete, max, Some(taille), arret, echeance),
                Ok(Saut::Suivre(suivante)) => {
                    // Adresse signée : seul l'hôte est journalisé.
                    logging::info(&format!("Mise à jour : redirection vers {}.", suivante.hote()));
                    url = suivante;
                    sauts += 1;
                }
                Err(RefusReponse::Statut(_)) => return Err(erreur_statut(&r)),
                Err(refus) => return Err(ErreurHttp::Redirection(refus)),
            }
        }
    }
}

/// Erreur de statut (avec `x-ratelimit-remaining` pour 403/429).
fn erreur_statut(r: &Reponse) -> ErreurHttp {
    let restant = if matches!(r.statut, 403 | 429) {
        entete_texte(&r.requete, WINHTTP_QUERY_CUSTOM, w!("x-ratelimit-remaining"), 32, "x-ratelimit-remaining")
            .ok()
            .flatten()
    } else {
        None
    };
    ErreurHttp::Statut { statut: r.statut, restant }
}

/// Statut HTTP de la réponse.
fn statut(requete: &Poignee) -> Result<u32, ErreurHttp> {
    let mut valeur = 0u32;
    let mut taille = std::mem::size_of::<u32>() as u32;
    // SÛRETÉ : requête valide dont la réponse est reçue ; tampon de 4 octets
    // (FLAG_NUMBER : DWORD) et sa taille ; nom nul (WINHTTP_HEADER_NAME_BY_INDEX),
    // index nul (WINHTTP_NO_HEADER_INDEX).
    unsafe {
        WinHttpQueryHeaders(
            requete.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut valeur as *mut u32 as *mut c_void),
            &mut taille,
            std::ptr::null_mut(),
        )
    }
    .map_err(echec("lecture du statut HTTP"))?;
    Ok(valeur)
}

/// `Content-Length` de la réponse (`None` : absent).
fn longueur_annoncee(requete: &Poignee) -> Result<Option<u64>, ErreurHttp> {
    let mut valeur = 0u64;
    let mut taille = std::mem::size_of::<u64>() as u32;
    // SÛRETÉ : comme `statut`, tampon de 8 octets (FLAG_NUMBER64 : entier
    // 64 bits) et sa taille.
    let r = unsafe {
        WinHttpQueryHeaders(
            requete.0,
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER64,
            PCWSTR::null(),
            Some(&mut valeur as *mut u64 as *mut c_void),
            &mut taille,
            std::ptr::null_mut(),
        )
    };
    match r {
        Ok(()) => Ok(Some(valeur)),
        Err(e) if code_win32(&e) == ERROR_WINHTTP_HEADER_NOT_FOUND => Ok(None),
        Err(e) => Err(ErreurHttp::WinHttp { etape: "lecture de Content-Length", code: code_win32(&e) }),
    }
}

/// En-tête texte (`None` : absent), au plus `max` unités UTF-16.
fn entete_texte(
    requete: &Poignee,
    niveau: u32,
    nom: PCWSTR,
    max: usize,
    libelle: &'static str,
) -> Result<Option<String>, ErreurHttp> {
    let mut octets = 0u32;
    // SÛRETÉ : sondage de la taille : tampon nul, la taille requise (octets,
    // NUL compris) est rendue avec ERROR_INSUFFICIENT_BUFFER ; `nom` est nul
    // ou une chaîne constante terminée par NUL.
    let sonde =
        unsafe { WinHttpQueryHeaders(requete.0, niveau, nom, None, &mut octets, std::ptr::null_mut()) };
    match sonde {
        Ok(()) => return Ok(Some(String::new())),
        Err(e) if code_win32(&e) == ERROR_WINHTTP_HEADER_NOT_FOUND => return Ok(None),
        Err(e) if code_win32(&e) == ERROR_INSUFFICIENT_BUFFER.0 => {}
        Err(e) => return Err(ErreurHttp::WinHttp { etape: "lecture d'un en-tête", code: code_win32(&e) }),
    }
    let octets = octets as usize;
    if octets > (max + 1) * 2 {
        return Err(ErreurHttp::EnTeteTropLong(libelle));
    }
    let mut tampon = vec![0u16; octets / 2 + 1];
    let mut taille = (tampon.len() * 2) as u32;
    // SÛRETÉ : tampon de `taille` octets vivant pendant l'appel ; au retour,
    // `taille` = octets écrits sans le NUL final (bornés ci-dessous).
    unsafe {
        WinHttpQueryHeaders(
            requete.0,
            niveau,
            nom,
            Some(tampon.as_mut_ptr() as *mut c_void),
            &mut taille,
            std::ptr::null_mut(),
        )
    }
    .map_err(echec("lecture d'un en-tête"))?;
    let n = (taille as usize / 2).min(tampon.len());
    Ok(Some(String::from_utf16_lossy(&tampon[..n])))
}

/// Lit le corps d'une réponse 200 : au plus `max` octets (max + 1 =
/// erreur) ; `attendu` : taille exacte exigée (Content-Length compris).
fn lire_corps(
    requete: &Poignee,
    max: usize,
    attendu: Option<u64>,
    arret: &AtomicBool,
    echeance: Instant,
) -> Result<Vec<u8>, ErreurHttp> {
    if let Some(annoncee) = longueur_annoncee(requete)? {
        let acceptee = match attendu {
            Some(a) => annoncee == a,
            None => annoncee <= max as u64,
        };
        if !acceptee {
            return Err(ErreurHttp::LongueurAnnoncee { annoncee });
        }
    }
    let mut corps: Vec<u8> = Vec::with_capacity(attendu.map_or(0, |a| a as usize).min(max));
    let mut bloc = vec![0u8; BLOC];
    loop {
        controler(arret, echeance)?;
        // Invariant : corps.len() <= max, donc au moins 1 octet à demander.
        let a_lire = (max - corps.len()).saturating_add(1).min(BLOC);
        let mut lus = 0u32;
        // SÛRETÉ : tampon de BLOC octets vivant pendant l'appel, `a_lire`
        // <= BLOC ; WinHTTP écrit au plus `a_lire` octets et leur nombre.
        unsafe { WinHttpReadData(requete.0, bloc.as_mut_ptr() as *mut c_void, a_lire as u32, &mut lus) }
            .map_err(echec("lecture de la réponse"))?;
        let lus = (lus as usize).min(a_lire);
        if lus == 0 {
            break;
        }
        corps.extend_from_slice(&bloc[..lus]);
        if corps.len() > max {
            return Err(ErreurHttp::TropGrand { max });
        }
    }
    if let Some(a) = attendu {
        if corps.len() as u64 != a {
            return Err(ErreurHttp::Tronque { recu: corps.len() as u64, attendu: a });
        }
    }
    Ok(corps)
}
