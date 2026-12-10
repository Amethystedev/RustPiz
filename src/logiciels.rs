//! Liste des logiciels rendus transparents (clé `logiciels_transparents` de
//! `config.toml`) : normalisation, ajout, retrait. Logique pure.

/// Nombre maximal de logiciels dans la liste.
pub const MAX_LOGICIELS: usize = 100;

/// Pourquoi un logiciel ne peut pas être ajouté.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refus {
    /// Ce n'est pas un nom d'exécutable (`*.exe`, sans chemin).
    NomInvalide,
    /// Hôte commun à toutes les applications du Microsoft Store.
    HoteApplications,
    DejaPresent,
    ListePleine,
}

/// Nom d'exécutable en minuscules, ou refus.
pub fn normaliser(nom: &str) -> Result<String, Refus> {
    let nom = nom.trim().to_lowercase();
    if nom.len() <= 4
        || !nom.ends_with(".exe")
        || nom.chars().any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
    {
        return Err(Refus::NomInvalide);
    }
    match nom.as_str() {
        "applicationframehost.exe" => Err(Refus::HoteApplications),
        _ => Ok(nom),
    }
}

/// Liste par défaut : l'Explorateur Windows seul.
pub const PAR_DEFAUT: [&str; 1] = ["explorer.exe"];

/// Explorateurs de fichiers à critère de fenêtre propre
/// (`explorer::regle_integree`), qu'ils soient ajoutés ou par défaut.
pub const EXPLORATEURS: [&str; 2] = ["explorer.exe", "arke.exe"];

/// Texte affiché dans le tableau pour un exécutable de la liste.
pub fn libelle(nom: &str) -> String {
    match nom {
        "explorer.exe" => "Explorateur Windows (explorer.exe)".to_string(),
        "arke.exe" => "Arke (arke.exe)".to_string(),
        _ => nom.to_string(),
    }
}

/// Reprise de l'ancienne clé `transparence_explorateur` (jusqu'à la v0.9.2) :
/// vraie, les logiciels de [`PAR_DEFAUT`] sont dans la liste ; fausse, ils
/// n'y sont pas ; absente, la liste fait foi.
pub fn migrer(mut liste: Vec<String>, ancienne_cle: Option<bool>) -> Vec<String> {
    match ancienne_cle {
        Some(true) => {
            for nom in PAR_DEFAUT {
                let _ = ajouter(&mut liste, nom);
            }
        }
        Some(false) => liste.retain(|n| !PAR_DEFAUT.contains(&n.as_str())),
        None => {}
    }
    liste
}

/// Liste assainie : entrées invalides et doublons retirés, taille bornée.
pub fn assainir(liste: &[String]) -> Vec<String> {
    let mut propre = Vec::new();
    for nom in liste {
        let _ = ajouter(&mut propre, nom);
    }
    propre
}

/// Ajoute `nom` à la fin de la liste et renvoie sa forme enregistrée.
pub fn ajouter(liste: &mut Vec<String>, nom: &str) -> Result<String, Refus> {
    let nom = normaliser(nom)?;
    if contient(liste, &nom) {
        return Err(Refus::DejaPresent);
    }
    if liste.len() >= MAX_LOGICIELS {
        return Err(Refus::ListePleine);
    }
    liste.push(nom.clone());
    Ok(nom)
}

/// Vrai si la liste contient ce nom (casse ignorée).
pub fn contient(liste: &[String], nom: &str) -> bool {
    liste.iter().any(|n| n.eq_ignore_ascii_case(nom))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ajout_normalise_et_sans_doublon() {
        let mut l = Vec::new();
        assert_eq!(ajouter(&mut l, " Notepad.EXE "), Ok("notepad.exe".into()));
        assert_eq!(ajouter(&mut l, "NOTEPAD.exe"), Err(Refus::DejaPresent));
        assert!(contient(&l, "Notepad.exe"));
        assert_eq!(l.len(), 1);
    }

    #[test]
    fn noms_refuses() {
        for n in ["", ".exe", "notepad", "C:\\a\\b.exe", "a/b.exe", "a\n.exe"] {
            assert_eq!(normaliser(n), Err(Refus::NomInvalide), "{n:?}");
        }
        assert_eq!(normaliser("Explorer.exe"), Ok("explorer.exe".into()));
        assert_eq!(normaliser("ApplicationFrameHost.exe"), Err(Refus::HoteApplications));
    }

    #[test]
    fn reprise_de_l_ancienne_cle() {
        let l = vec!["a.exe".to_string()];
        assert_eq!(migrer(l.clone(), Some(true)), ["a.exe", "explorer.exe"]);
        assert_eq!(migrer(l.clone(), None), ["a.exe"]);
        let avec = migrer(l, Some(true));
        assert_eq!(migrer(avec, Some(false)), ["a.exe"]);
        assert_eq!(libelle("a.exe"), "a.exe");
    }

    #[test]
    fn liste_assainie_et_bornee() {
        let brute: Vec<String> = ["a.exe", "x", "A.exe", "b.exe"].map(String::from).into();
        assert_eq!(assainir(&brute), ["a.exe", "b.exe"]);
        let mut l: Vec<String> = (0..MAX_LOGICIELS).map(|i| format!("{i}.exe")).collect();
        assert_eq!(ajouter(&mut l, "z.exe"), Err(Refus::ListePleine));
    }
}
