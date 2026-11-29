//! Politique de la mise à jour (v0.8.0, module PUR : aucun type Windows,
//! testé hors de Windows) : classement des erreurs, nouvelles tentatives,
//! échéances, délais de la proposition et textes affichés.
//!
//! - Vérification (fil `rustpiz-maj-verif`, toujours silencieuse côté
//!   interface, journalisée) : premier essai immédiat, puis nouvelles
//!   tentatives après 5 s, 30 s, 120 s et 300 s, SEULEMENT sur erreur
//!   transitoire (WinHTTP 12002, 12007, 12029, 12030, 12152 ; HTTP 5xx).
//! - Erreurs TLS / certificat (12037, 12038, 12044, 12045, 12057, 12157,
//!   12169, 12175) : avertissement, aucune nouvelle tentative.
//! - Limite de débit (429, ou 403 avec `x-ratelimit-remaining: 0`) : aucune
//!   nouvelle tentative (reproposé au prochain démarrage).
//! - Téléchargement : échéance totale de 5 min, au plus 2 tentatives.

use std::time::Duration;

use super::version::Version;

/// Attentes avant les nouvelles tentatives de la vérification (s).
pub const ATTENTES_VERIFICATION_S: [u64; 4] = [5, 30, 120, 300];
/// Échéance totale du téléchargement (tentatives comprises).
pub const ECHEANCE_TELECHARGEMENT: Duration = Duration::from_secs(300);
/// Nombre maximal de tentatives de téléchargement.
pub const TENTATIVES_TELECHARGEMENT: u32 = 2;
/// Attente avant la seconde tentative de téléchargement.
pub const ATTENTE_TELECHARGEMENT: Duration = Duration::from_secs(5);
/// Marge sous laquelle une nouvelle tentative de téléchargement n'est plus
/// lancée (temps restant avant l'échéance).
pub const MARGE_TELECHARGEMENT: Duration = Duration::from_secs(30);
/// Proposition bloquée (paramètres ouverts…) : nouvel essai toutes les 5 s.
pub const PERIODE_PROPOSITION_MS: u32 = 5_000;
/// Proposition bloquée depuis plus de 30 min : abandon (reproposée au
/// prochain démarrage).
pub const ABANDON_PROPOSITION: Duration = Duration::from_secs(30 * 60);
/// Téléchargement sans résultat au-delà de cette durée : abandonné par le
/// fil principal (garde relâchée), même si le fil ne répond plus.
pub const GARDE_FOU_TELECHARGEMENT: Duration = Duration::from_secs(360);

/// Codes WinHTTP transitoires (délai, nom non résolu, connexion…).
const WINHTTP_TRANSITOIRES: [u32; 5] = [12002, 12007, 12029, 12030, 12152];
/// Codes WinHTTP liés à TLS / aux certificats.
const WINHTTP_TLS: [u32; 8] = [12037, 12038, 12044, 12045, 12057, 12157, 12169, 12175];

/// Classe d'une erreur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Classe {
    /// Réseau momentanément indisponible, serveur en erreur 5xx.
    Transitoire,
    /// Échec TLS / certificat (proxy d'inspection, horloge fausse…).
    Tls,
    /// Limite de débit de l'API atteinte.
    LimiteDebit,
    /// Refus définitif (réponse invalide, statut inattendu…).
    Definitive,
}

/// Classe d'une erreur WinHTTP (code Win32 12xxx).
pub fn classer_winhttp(code: u32) -> Classe {
    if WINHTTP_TRANSITOIRES.contains(&code) {
        Classe::Transitoire
    } else if WINHTTP_TLS.contains(&code) {
        Classe::Tls
    } else {
        Classe::Definitive
    }
}

/// Classe d'un statut HTTP refusé ; `restant` : valeur de l'en-tête
/// `x-ratelimit-remaining`, s'il existe.
pub fn classer_http(statut: u32, restant: Option<&str>) -> Classe {
    match statut {
        429 => Classe::LimiteDebit,
        403 if restant.map(str::trim) == Some("0") => Classe::LimiteDebit,
        500..=599 => Classe::Transitoire,
        _ => Classe::Definitive,
    }
}

/// Attente avant une nouvelle tentative de la vérification après
/// `echecs` échecs (1 = premier échec) de classe `classe` ; `None` : arrêt.
pub fn attente_verification(echecs: u32, classe: Classe) -> Option<Duration> {
    if classe != Classe::Transitoire || echecs == 0 {
        return None;
    }
    ATTENTES_VERIFICATION_S.get(echecs as usize - 1).map(|&s| Duration::from_secs(s))
}

/// Attente avant une nouvelle tentative du téléchargement après
/// `tentatives` tentatives (toutes en échec, la dernière de classe
/// `classe`), `restant` = temps restant avant l'échéance ; `None` : arrêt.
pub fn attente_telechargement(tentatives: u32, classe: Classe, restant: Duration) -> Option<Duration> {
    if classe != Classe::Transitoire || tentatives >= TENTATIVES_TELECHARGEMENT {
        return None;
    }
    (restant >= ATTENTE_TELECHARGEMENT + MARGE_TELECHARGEMENT).then_some(ATTENTE_TELECHARGEMENT)
}

/// Raison de reporter la proposition (premier motif trouvé, dans cet
/// ordre).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocage {
    FinSession,
    FenetreDetruite,
    OperationEnCours,
    ParametresOuverts,
    BoiteIcone,
    PropositionAffichee,
}

/// État observé au moment de proposer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EtatProposition {
    pub fin_session: bool,
    pub fenetre_detruite: bool,
    pub operation_en_cours: bool,
    pub parametres_ouverts: bool,
    pub boite_icone: bool,
    pub proposition_affichee: bool,
}

/// Décision de proposition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proposition {
    /// Afficher maintenant.
    Afficher,
    /// Reporter (nouvel essai dans [`PERIODE_PROPOSITION_MS`]).
    Reporter(Blocage),
    /// Abandonner (fin de session, fenêtre détruite, ou bloquée depuis plus
    /// de [`ABANDON_PROPOSITION`]).
    Abandonner(Option<Blocage>),
}

/// Décide de la proposition ; `attente` : durée écoulée depuis la première
/// tentative de proposition.
pub fn decider_proposition(e: EtatProposition, attente: Duration) -> Proposition {
    let blocage = if e.fin_session {
        Some(Blocage::FinSession)
    } else if e.fenetre_detruite {
        Some(Blocage::FenetreDetruite)
    } else if e.operation_en_cours {
        Some(Blocage::OperationEnCours)
    } else if e.parametres_ouverts {
        Some(Blocage::ParametresOuverts)
    } else if e.boite_icone {
        Some(Blocage::BoiteIcone)
    } else if e.proposition_affichee {
        Some(Blocage::PropositionAffichee)
    } else {
        None
    };
    match blocage {
        None => Proposition::Afficher,
        Some(b @ (Blocage::FinSession | Blocage::FenetreDetruite)) => Proposition::Abandonner(Some(b)),
        Some(b) if attente >= ABANDON_PROPOSITION => Proposition::Abandonner(Some(b)),
        Some(b) => Proposition::Reporter(b),
    }
}

/// Texte de la proposition. `ancien` : chemin de l'exécutable actuel s'il
/// n'est PAS `C:\scripts\RustPiz.exe` (mode « ailleurs » : il sera supprimé
/// après le démarrage de la nouvelle version).
pub fn message_proposition(courante: Version, nouvelle: Version, ancien: Option<&str>) -> String {
    let mut texte = format!(
        "Une nouvelle version de RustPiz est disponible.\n\n\
         Version actuelle : v{courante}\n\
         Nouvelle version : v{nouvelle}\n\n\
         Si vous acceptez, RustPiz va :\n\
         • télécharger la nouvelle version depuis GitHub (github.com/Amethystedev/RustPiz) ;\n\
         • contrôler sa taille et son empreinte SHA-256 ;\n\
         • l'installer dans C:\\scripts\\RustPiz.exe ;\n\
         • redémarrer sur la nouvelle version.\n\n\
         L'ancienne version est gardée jusqu'au bon démarrage de la nouvelle."
    );
    if let Some(chemin) = ancien {
        texte.push_str(&format!(
            "\nAprès ce démarrage, l'exécutable actuel sera supprimé :\n{chemin}"
        ));
    }
    texte.push_str(
        "\n\nNon : RustPiz démarre normalement ; la mise à jour sera reproposée au prochain \
         démarrage.\n\nInstaller la mise à jour maintenant ?",
    );
    texte
}

/// Texte de l'erreur affichée après « Oui » (l'application continue).
pub fn message_echec_telechargement(nouvelle: Version, detail: &str) -> String {
    format!(
        "La mise à jour vers RustPiz v{nouvelle} n'a pas pu être téléchargée ou vérifiée.\n\n\
         Détail : {}\n\n\
         Rien n'a été installé ni modifié : RustPiz continue de fonctionner normalement. La mise \
         à jour sera reproposée au prochain démarrage. Détails dans journal.log.",
        detail.trim()
    )
}

/// Notification de début du téléchargement.
pub fn notification_telechargement(nouvelle: Version) -> String {
    format!("Téléchargement de RustPiz v{nouvelle}…")
}

/// Notification : paramètres demandés pendant le téléchargement.
pub fn notification_parametres_pendant_telechargement(nouvelle: Version) -> String {
    format!(
        "Téléchargement de RustPiz v{nouvelle} en cours : les paramètres seront disponibles à la \
         fin (« Quitter » reste possible et annule la mise à jour)."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classement() {
        for c in [12002, 12007, 12029, 12030, 12152] {
            assert_eq!(classer_winhttp(c), Classe::Transitoire, "{c}");
        }
        for c in [12037, 12038, 12044, 12045, 12057, 12157, 12169, 12175] {
            assert_eq!(classer_winhttp(c), Classe::Tls, "{c}");
        }
        for c in [0, 5, 12001, 12005, 12150, 12156, 12178] {
            assert_eq!(classer_winhttp(c), Classe::Definitive, "{c}");
        }
        assert_eq!(classer_http(429, None), Classe::LimiteDebit);
        assert_eq!(classer_http(403, Some("0")), Classe::LimiteDebit);
        assert_eq!(classer_http(403, Some(" 0 ")), Classe::LimiteDebit);
        assert_eq!(classer_http(403, Some("12")), Classe::Definitive);
        assert_eq!(classer_http(403, None), Classe::Definitive);
        for s in [500, 502, 503, 504, 599] {
            assert_eq!(classer_http(s, None), Classe::Transitoire, "{s}");
        }
        for s in [301, 302, 304, 400, 401, 404, 410, 600] {
            assert_eq!(classer_http(s, Some("0")), Classe::Definitive, "{s}");
        }
    }

    #[test]
    fn tentatives_de_verification() {
        let attentes: Vec<u64> =
            (1..10).map_while(|n| attente_verification(n, Classe::Transitoire)).map(|d| d.as_secs()).collect();
        assert_eq!(attentes, vec![5, 30, 120, 300]);
        assert_eq!(attente_verification(0, Classe::Transitoire), None);
        for c in [Classe::Tls, Classe::LimiteDebit, Classe::Definitive] {
            for n in 0..6 {
                assert_eq!(attente_verification(n, c), None, "{c:?} {n}");
            }
        }
    }

    #[test]
    fn tentatives_de_telechargement() {
        let large = ECHEANCE_TELECHARGEMENT;
        assert_eq!(attente_telechargement(1, Classe::Transitoire, large), Some(ATTENTE_TELECHARGEMENT));
        assert_eq!(attente_telechargement(2, Classe::Transitoire, large), None);
        for c in [Classe::Tls, Classe::LimiteDebit, Classe::Definitive] {
            assert_eq!(attente_telechargement(1, c, large), None);
        }
        // Plus assez de temps avant l'échéance.
        assert_eq!(attente_telechargement(1, Classe::Transitoire, Duration::from_secs(34)), None);
        assert!(attente_telechargement(1, Classe::Transitoire, Duration::from_secs(35)).is_some());
        assert!(ECHEANCE_TELECHARGEMENT < GARDE_FOU_TELECHARGEMENT);
    }

    #[test]
    fn decisions_de_proposition() {
        let zero = Duration::ZERO;
        assert_eq!(decider_proposition(EtatProposition::default(), zero), Proposition::Afficher);
        let cas = [
            (EtatProposition { operation_en_cours: true, ..Default::default() }, Blocage::OperationEnCours),
            (EtatProposition { parametres_ouverts: true, ..Default::default() }, Blocage::ParametresOuverts),
            (EtatProposition { boite_icone: true, ..Default::default() }, Blocage::BoiteIcone),
            (EtatProposition { proposition_affichee: true, ..Default::default() }, Blocage::PropositionAffichee),
        ];
        for (e, b) in cas {
            assert_eq!(decider_proposition(e, zero), Proposition::Reporter(b));
            assert_eq!(decider_proposition(e, ABANDON_PROPOSITION - Duration::from_secs(1)), Proposition::Reporter(b));
            assert_eq!(decider_proposition(e, ABANDON_PROPOSITION), Proposition::Abandonner(Some(b)));
        }
        let tout = EtatProposition {
            fin_session: true,
            fenetre_detruite: true,
            operation_en_cours: true,
            parametres_ouverts: true,
            boite_icone: true,
            proposition_affichee: true,
        };
        assert_eq!(decider_proposition(tout, zero), Proposition::Abandonner(Some(Blocage::FinSession)));
        let e = EtatProposition { fin_session: false, ..tout };
        assert_eq!(decider_proposition(e, zero), Proposition::Abandonner(Some(Blocage::FenetreDetruite)));
        let e = EtatProposition { fenetre_detruite: false, ..e };
        assert_eq!(decider_proposition(e, zero), Proposition::Reporter(Blocage::OperationEnCours));
    }

    #[test]
    fn textes() {
        let (a, b) = (Version::new(0, 8, 0), Version::new(0, 8, 1));
        let m = message_proposition(a, b, None);
        for attendu in ["v0.8.0", "v0.8.1", "GitHub", "SHA-256", r"C:\scripts\RustPiz.exe", "redémarrer", "gardée", "Non :", "reproposée"] {
            assert!(m.contains(attendu), "{attendu} : {m}");
        }
        assert!(!m.contains("supprimé"));
        let m = message_proposition(a, b, Some(r"D:\Téléchargements\rustpiz v0.8.0.exe"));
        assert!(m.contains("supprimé") && m.contains(r"D:\Téléchargements\rustpiz v0.8.0.exe"));
        let e = message_echec_telechargement(b, "  délai dépassé ");
        assert!(e.contains("v0.8.1") && e.contains("Détail : délai dépassé\n") && e.contains("continue"));
        assert_eq!(notification_telechargement(b), "Téléchargement de RustPiz v0.8.1…");
        assert!(notification_parametres_pendant_telechargement(b).encode_utf16().count() <= 255);
    }
}
