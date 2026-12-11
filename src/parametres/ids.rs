//! Identifiants des contrôles de la fenêtre de paramètres et groupes de
//! contrôles (logique pure : aucun type Win32).

// Identifiants des contrôles. Valider = IDOK et Fermer = IDCANCEL :
// `IsDialogMessageW` envoie ces commandes pour Entrée et Echap.
pub(super) const ID_VALIDER: i32 = 1;
pub(super) const ID_FERMER: i32 = 2;
pub(super) const ID_TESTER: i32 = 3;
/// Menu latéral (un seul contrôle focusable, v0.7.0).
pub(super) const ID_MENU: i32 = 3001;
pub(super) const ID_MESSAGE: i32 = 3002;
/// Barre de défilement de la page (petits écrans seulement, non focusable).
pub(super) const ID_DEFILEMENT: i32 = 3003;
// Page 1 : transparence.
pub(super) const ID_SW_ACTIF: i32 = 3101;
pub(super) const ID_SW_DEMARRAGE: i32 = 3102;
pub(super) const ID_LBL_OPACITE: i32 = 3104;
pub(super) const ID_TB_OPACITE: i32 = 3105;
pub(super) const ID_VAL_OPACITE: i32 = 3106;
pub(super) const ID_LBL_DWM: i32 = 3107;
pub(super) const ID_CB_DWM: i32 = 3108;
pub(super) const ID_AIDE_DWM: i32 = 3109;
pub(super) const ID_LBL_BASCULE: i32 = 3110;
pub(super) const ID_ED_BASCULE: i32 = 3111;
pub(super) const ID_LBL_DIMINUER: i32 = 3112;
pub(super) const ID_ED_DIMINUER: i32 = 3113;
pub(super) const ID_LBL_AUGMENTER: i32 = 3114;
pub(super) const ID_ED_AUGMENTER: i32 = 3115;
pub(super) const ID_AIDE_RACCOURCIS: i32 = 3116;
pub(super) const ID_LBL_LOGICIELS: i32 = 3117;
pub(super) const ID_LISTE_LOGICIELS: i32 = 3118;
pub(super) const ID_BT_AJOUTER_LOGICIEL: i32 = 3119;
pub(super) const ID_BT_RETIRER_LOGICIEL: i32 = 3120;
// Page 2 : Jelly.
pub(super) const ID_SW_JELLY: i32 = 3201;
pub(super) const ID_LBL_JELLY: i32 = 3202;
pub(super) const ID_TB_JELLY: i32 = 3203;
pub(super) const ID_VAL_JELLY: i32 = 3204;
pub(super) const ID_ETAT_JELLY: i32 = 3205;
// Page 3 : effets d'ouverture / fermeture.
pub(super) const ID_SW_OUVERTURE: i32 = 3301;
pub(super) const ID_SW_FERMETURE: i32 = 3302;
pub(super) const ID_LBL_EFFET: i32 = 3303;
pub(super) const ID_CB_EFFET: i32 = 3304;
pub(super) const ID_ETAT_EFFETS: i32 = 3305;
/// Effets perso (v0.9.0) : import d'un fichier `.rpfx`, suppression de
/// l'effet perso sélectionné, note sur le format.
pub(super) const ID_BT_IMPORTER_EFFET: i32 = 3306;
pub(super) const ID_BT_SUPPRIMER_EFFET: i32 = 3307;
pub(super) const ID_NOTE_EFFETS_PERSO: i32 = 3308;
// Page 4 : barre des tâches (v0.6.0).
pub(super) const ID_SW_BARRE: i32 = 3401;
pub(super) const ID_LBL_THEME: i32 = 3402;
pub(super) const ID_CB_THEME: i32 = 3403;
pub(super) const ID_NOTE_BARRE: i32 = 3404;
// Page 5 : miniatures (v0.6.0).
pub(super) const ID_SW_MINIATURES: i32 = 3501;
pub(super) const ID_LBL_MINIATURES: i32 = 3502;
pub(super) const ID_TB_MINIATURES: i32 = 3503;
pub(super) const ID_VAL_MINIATURES: i32 = 3504;
pub(super) const ID_NOTE_MINIATURES: i32 = 3505;
// Page 6 : options (v0.7.0).
pub(super) const ID_LBL_MODE: i32 = 3601;
pub(super) const ID_CB_MODE: i32 = 3602;
pub(super) const ID_CASE_LANCER: i32 = 3603;
pub(super) const ID_NOTE_MODE: i32 = 3604;
pub(super) const ID_NOTE_LANCER: i32 = 3605;
// Couleur d'accentuation (v0.8.3, section Options).
pub(super) const ID_LBL_ACCENT: i32 = 3606;
/// Roue teinte / saturation (contrôle maison focusable).
pub(super) const ID_ROUE_ACCENT: i32 = 3607;
/// Barre de luminosité (valeur) (contrôle maison focusable).
pub(super) const ID_VALEUR_ACCENT: i32 = 3608;
/// Champ du code hexadécimal (EDIT modifiable, cadre peint par la fenêtre).
pub(super) const ID_ED_HEX: i32 = 3609;
/// Aperçu de la couleur choisie + « couleur du thème / personnalisée »
/// (contrôle maison non focusable).
pub(super) const ID_APERCU_ACCENT: i32 = 3610;
pub(super) const ID_LBL_FAVORIS: i32 = 3611;
/// Grille des favoris (contrôle maison focusable).
pub(super) const ID_FAVORIS: i32 = 3612;
pub(super) const ID_BT_FAVORI_AJOUTER: i32 = 3613;
pub(super) const ID_BT_FAVORI_RETIRER: i32 = 3614;
pub(super) const ID_BT_ACCENT_DEFAUT: i32 = 3615;
// Langue de l'interface (section Options).
pub(super) const ID_LBL_LANGUE: i32 = 3616;
pub(super) const ID_CB_LANGUE: i32 = 3617;
// Page 7 : à propos (v0.7.0).
pub(super) const ID_APROPOS: i32 = 3701;
pub(super) const ID_LIEN_GITHUB: i32 = 3702;
pub(super) const ID_LIEN_LICENCE: i32 = 3703;
/// Emplacement de l'exécutable (v0.7.1) : libellé, chemin, lien de copie.
pub(super) const ID_LBL_CHEMIN: i32 = 3704;
pub(super) const ID_CHEMIN_EXE: i32 = 3705;
pub(super) const ID_LIEN_COPIER: i32 = 3706;
/// « Journal des modifications » (v0.11.0), sous le copyright.
pub(super) const ID_LIEN_JOURNAL: i32 = 3707;

/// Contrôles de chaque page, dans l'ordre de [`super::sections::Section::TOUTES`]
/// et dans l'ordre de création (= ordre de tabulation) ; affichés seulement
/// quand leur section est choisie dans le menu latéral.
pub(super) const PAGES: [&[i32]; 7] = [
    &[
        ID_SW_ACTIF,
        ID_SW_DEMARRAGE,
        ID_LBL_LOGICIELS,
        ID_LISTE_LOGICIELS,
        ID_BT_AJOUTER_LOGICIEL,
        ID_BT_RETIRER_LOGICIEL,
        ID_LBL_OPACITE,
        ID_TB_OPACITE,
        ID_VAL_OPACITE,
        ID_LBL_DWM,
        ID_CB_DWM,
        ID_AIDE_DWM,
        ID_LBL_BASCULE,
        ID_ED_BASCULE,
        ID_LBL_DIMINUER,
        ID_ED_DIMINUER,
        ID_LBL_AUGMENTER,
        ID_ED_AUGMENTER,
        ID_AIDE_RACCOURCIS,
    ],
    &[ID_SW_JELLY, ID_LBL_JELLY, ID_TB_JELLY, ID_VAL_JELLY, ID_ETAT_JELLY],
    &[
        ID_SW_OUVERTURE,
        ID_SW_FERMETURE,
        ID_LBL_EFFET,
        ID_CB_EFFET,
        ID_BT_IMPORTER_EFFET,
        ID_BT_SUPPRIMER_EFFET,
        ID_NOTE_EFFETS_PERSO,
        ID_ETAT_EFFETS,
    ],
    &[ID_SW_BARRE, ID_LBL_THEME, ID_CB_THEME, ID_NOTE_BARRE],
    &[
        ID_SW_MINIATURES,
        ID_LBL_MINIATURES,
        ID_TB_MINIATURES,
        ID_VAL_MINIATURES,
        ID_NOTE_MINIATURES,
    ],
    &[
        ID_LBL_MODE,
        ID_CB_MODE,
        ID_LBL_LANGUE,
        ID_CB_LANGUE,
        ID_NOTE_MODE,
        ID_LBL_ACCENT,
        ID_ROUE_ACCENT,
        ID_VALEUR_ACCENT,
        ID_ED_HEX,
        ID_APERCU_ACCENT,
        ID_LBL_FAVORIS,
        ID_FAVORIS,
        ID_BT_FAVORI_AJOUTER,
        ID_BT_FAVORI_RETIRER,
        ID_BT_ACCENT_DEFAUT,
        ID_CASE_LANCER,
        ID_NOTE_LANCER,
    ],
    &[
        ID_APROPOS,
        ID_LIEN_JOURNAL,
        ID_LBL_CHEMIN,
        ID_CHEMIN_EXE,
        ID_LIEN_COPIER,
        ID_LIEN_GITHUB,
        ID_LIEN_LICENCE,
    ],
];

/// Bascules : boutons owner-draw dont l'état est dans `GWLP_USERDATA`
/// (bit 0 = activé, bit 1 = touché pendant cette ouverture, bit 2 = survolé).
/// Les huit interrupteurs, puis la case « Lancer au démarrage » (dessinée en
/// case à cocher).
pub(super) const BASCULES: [i32; 8] = [
    ID_SW_ACTIF,
    ID_SW_DEMARRAGE,
    ID_SW_JELLY,
    ID_SW_OUVERTURE,
    ID_SW_FERMETURE,
    ID_SW_BARRE,
    ID_SW_MINIATURES,
    ID_CASE_LANCER,
];

/// Curseurs (trackbars).
pub(super) const CURSEURS: [i32; 3] = [ID_TB_OPACITE, ID_TB_JELLY, ID_TB_MINIATURES];

/// Listes déroulantes (owner-draw).
pub(super) const LISTES: [i32; 5] = [ID_CB_DWM, ID_CB_EFFET, ID_CB_THEME, ID_CB_MODE, ID_CB_LANGUE];

/// Liens de la section « À propos » : « Journal des modifications » (éditeur
/// de texte) et « Copier le chemin » (presse-papiers), chacun seul dans son
/// groupe de navigation, puis les deux liens vers une URL.
pub(super) const LIENS: [i32; 4] = [ID_LIEN_JOURNAL, ID_LIEN_COPIER, ID_LIEN_GITHUB, ID_LIEN_LICENCE];

/// Liens vers une URL, dans l'ordre de `sections::Lien::TOUS` (groupe de
/// navigation aux flèches commun).
pub(super) const LIENS_URL: [i32; 2] = [ID_LIEN_GITHUB, ID_LIEN_LICENCE];

/// Champs de raccourci, dans l'ordre de `RACCOURCIS` : bascule, opacité -,
/// opacité +.
pub(super) const CHAMPS: [i32; 3] = [ID_ED_BASCULE, ID_ED_DIMINUER, ID_ED_AUGMENTER];

/// Champs dont le cadre est peint par la fenêtre (`CADRES`, même ordre) :
/// les trois champs de raccourci, puis le code hexadécimal (v0.8.3).
pub(super) const CADRES_PEINTS: [i32; 5] =
    [ID_ED_BASCULE, ID_ED_DIMINUER, ID_ED_AUGMENTER, ID_ED_HEX, ID_LISTE_LOGICIELS];

/// Boutons du tableau des logiciels transparents.
pub(super) const BOUTONS_LOGICIELS: [i32; 2] = [ID_BT_AJOUTER_LOGICIEL, ID_BT_RETIRER_LOGICIEL];

/// Contrôles maison du sélecteur de couleur (classe `RustPizCouleur`) :
/// roue, barre de luminosité, aperçu (non focusable), favoris.
pub(super) const COULEURS: [i32; 4] = [ID_ROUE_ACCENT, ID_VALEUR_ACCENT, ID_APERCU_ACCENT, ID_FAVORIS];

/// Boutons du sélecteur de couleur (owner-draw, style secondaire) : Entrée
/// sur l'un d'eux le déclenche (`DM_GETDEFID`), jamais « Valider ».
pub(super) const BOUTONS_ACCENT: [i32; 3] = [ID_BT_FAVORI_AJOUTER, ID_BT_FAVORI_RETIRER, ID_BT_ACCENT_DEFAUT];

/// Boutons des effets perso (owner-draw, style secondaire, v0.9.0) :
/// Entrée sur l'un d'eux le déclenche (`DM_GETDEFID`), jamais « Valider ».
pub(super) const BOUTONS_EFFETS: [i32; 2] = [ID_BT_IMPORTER_EFFET, ID_BT_SUPPRIMER_EFFET];

/// Vrai pour un bouton secondaire d'une page (sélecteur de couleur, effets
/// perso) : Entrée sur ce bouton focalisé le déclenche lui-même
/// (`DM_GETDEFID` renvoie son identifiant).
pub(super) fn bouton_de_page(id: i32) -> bool {
    BOUTONS_ACCENT.contains(&id)
        || BOUTONS_EFFETS.contains(&id)
        || BOUTONS_LOGICIELS.contains(&id)
}

/// Vrai si Entrée sur ce contrôle (ou sur un enfant de ce contrôle) ne doit
/// déclencher AUCUN bouton par défaut (`DM_GETDEFID`) : bascules, curseurs,
/// listes déroulantes, menu latéral, liens (un lien s'ouvre avec Entrée),
/// contrôles du sélecteur de couleur et champ hexadécimal (Entrée y confirme
/// le code, v0.8.3).
pub(super) fn sans_defaut(id: i32) -> bool {
    BASCULES.contains(&id)
        || CURSEURS.contains(&id)
        || LISTES.contains(&id)
        || LIENS.contains(&id)
        || (COULEURS.contains(&id) && id != ID_APERCU_ACCENT)
        || id == ID_ED_HEX
        || id == ID_LISTE_LOGICIELS
        || id == ID_MENU
}

/// Boutons du pied, dans l'ordre (gauche à droite, tabulation).
pub(super) const BOUTONS: [i32; 3] = [ID_TESTER, ID_VALIDER, ID_FERMER];

/// Vrai si le contrôle est atteignable au clavier (`WS_TABSTOP`).
pub(super) fn focusable(id: i32) -> bool {
    BASCULES.contains(&id)
        || CURSEURS.contains(&id)
        || LISTES.contains(&id)
        || CHAMPS.contains(&id)
        || LIENS.contains(&id)
        || BOUTONS.contains(&id)
        || BOUTONS_ACCENT.contains(&id)
        || BOUTONS_EFFETS.contains(&id)
        || BOUTONS_LOGICIELS.contains(&id)
        || id == ID_LISTE_LOGICIELS
        || (COULEURS.contains(&id) && id != ID_APERCU_ACCENT)
        || id == ID_ED_HEX
        || id == ID_MENU
}

/// Ordre de création des contrôles (= ordre de tabulation) : menu, pages,
/// message, boutons du pied, barre de défilement (si elle existe) ; c'est
/// l'ordre suivi par `pages::construire` (tests de navigation).
#[cfg(test)]
pub(super) fn ordre_creation() -> Vec<i32> {
    let mut ordre = vec![ID_MENU];
    ordre.extend(PAGES.iter().flat_map(|p| p.iter().copied()));
    ordre.push(ID_MESSAGE);
    ordre.extend(BOUTONS);
    ordre.push(ID_DEFILEMENT);
    ordre
}

/// Vrai si le contrôle `id`, créé juste après `precedent`, ouvre un groupe
/// (`WS_GROUP`) pour la navigation aux flèches d'`IsDialogMessageW` (qui
/// circule dans le groupe du contrôle focalisé, contrôles masqués exclus) :
/// - chaque contrôle focusable forme son propre groupe (les flèches ne
///   passent pas d'un réglage à l'autre), SAUF les boutons Valider et Fermer
///   (groupe de Tester : Gauche/Droite circulent entre les trois boutons) et
///   le lien « Licence GPL-3 » (groupe du lien GitHub ; « Journal des
///   modifications » et « Copier le chemin » restent seuls dans le leur) ;
/// - le premier contrôle NON focusable qui suit un focusable ouvre un
///   groupe sans aucun contrôle focusable : les flèches ne peuvent jamais
///   amener le focus sur un texte, un libellé ou le message.
pub(super) fn debut_de_groupe(precedent: Option<i32>, id: i32) -> bool {
    if focusable(id) {
        return !matches!(id, ID_VALIDER | ID_FERMER | ID_LIEN_LICENCE);
    }
    precedent.is_none_or(focusable)
}

/// Vrai si une commande « Valider » (IDOK) produite par Entrée doit être
/// IGNORÉE : le focus est sur un contrôle « sans défaut » (ou un enfant d'un
/// tel contrôle) et Entrée est enfoncée. Un clic sur Valider (qui prend le
/// focus) ou Entrée / Espace sur Valider focalisé ne sont jamais bloqués.
pub(super) fn ignorer_valider(id_focus: i32, id_parent_focus: i32, entree_enfoncee: bool) -> bool {
    entree_enfoncee && (sans_defaut(id_focus) || sans_defaut(id_parent_focus))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiants_uniques() {
        let mut tous: Vec<i32> = PAGES.iter().flat_map(|p| p.iter().copied()).collect();
        tous.extend([ID_VALIDER, ID_FERMER, ID_TESTER, ID_MENU, ID_MESSAGE, ID_DEFILEMENT]);
        let n = tous.len();
        tous.sort_unstable();
        tous.dedup();
        assert_eq!(tous.len(), n);
        // Valider = IDOK, Fermer = IDCANCEL (Entrée / Echap de IsDialogMessageW).
        assert_eq!((ID_VALIDER, ID_FERMER), (1, 2));
    }

    #[test]
    fn controles_dans_les_pages() {
        for id in BASCULES
            .iter()
            .chain(CHAMPS.iter())
            .chain(CURSEURS.iter())
            .chain(LISTES.iter())
            .chain(LIENS.iter())
            .chain(COULEURS.iter())
            .chain(BOUTONS_ACCENT.iter())
            .chain(BOUTONS_EFFETS.iter())
            .chain(CADRES_PEINTS.iter())
        {
            assert_eq!(PAGES.iter().filter(|p| p.contains(id)).count(), 1, "{id}");
        }
        // Sélecteur de couleur : dans Options, entre le mode et la case.
        let options = PAGES[5];
        let pos = |id| options.iter().position(|x| *x == id).expect("dans Options");
        assert!(pos(ID_NOTE_MODE) < pos(ID_LBL_ACCENT) && pos(ID_BT_ACCENT_DEFAUT) < pos(ID_CASE_LANCER));
        assert!(pos(ID_ROUE_ACCENT) < pos(ID_VALEUR_ACCENT) && pos(ID_VALEUR_ACCENT) < pos(ID_ED_HEX));
        assert!(pos(ID_ED_HEX) < pos(ID_FAVORIS) && pos(ID_FAVORIS) < pos(ID_BT_FAVORI_AJOUTER));
        assert!(!focusable(ID_APERCU_ACCENT) && !focusable(ID_LBL_ACCENT) && !focusable(ID_LBL_FAVORIS));
        for id in [ID_ROUE_ACCENT, ID_VALEUR_ACCENT, ID_FAVORIS, ID_ED_HEX] {
            assert!(focusable(id) && sans_defaut(id), "{id}");
        }
        for id in BOUTONS_ACCENT {
            assert!(focusable(id) && !sans_defaut(id), "{id}");
        }
        assert_eq!(&CADRES_PEINTS[..3], &CHAMPS);
        // Options et À propos : nouvelles pages.
        assert!(PAGES[5].contains(&ID_CB_MODE) && PAGES[5].contains(&ID_CASE_LANCER));
        assert_eq!(
            PAGES[6],
            &[
                ID_APROPOS,
                ID_LIEN_JOURNAL,
                ID_LBL_CHEMIN,
                ID_CHEMIN_EXE,
                ID_LIEN_COPIER,
                ID_LIEN_GITHUB,
                ID_LIEN_LICENCE
            ]
        );
        // Les liens vers une URL sont des liens.
        assert!(LIENS_URL.iter().all(|l| LIENS.contains(l)));
        // Chemin et libellé : textes non focusables ; lien de copie focusable.
        assert!(!focusable(ID_CHEMIN_EXE) && !focusable(ID_LBL_CHEMIN) && focusable(ID_LIEN_COPIER));
    }

    /// Effets perso (v0.9.0) : boutons focusables (chacun son groupe), dans
    /// la page des effets entre la liste et la note, note non focusable.
    #[test]
    fn boutons_effets_perso() {
        let effets = PAGES[2];
        let pos = |id| effets.iter().position(|x| *x == id).expect("dans Effets");
        assert!(pos(ID_CB_EFFET) < pos(ID_BT_IMPORTER_EFFET));
        assert!(pos(ID_BT_IMPORTER_EFFET) < pos(ID_BT_SUPPRIMER_EFFET));
        assert!(pos(ID_BT_SUPPRIMER_EFFET) < pos(ID_NOTE_EFFETS_PERSO));
        assert!(pos(ID_NOTE_EFFETS_PERSO) < pos(ID_ETAT_EFFETS));
        for id in BOUTONS_EFFETS {
            assert!(focusable(id) && !sans_defaut(id), "{id}");
            assert!(debut_de_groupe(Some(ID_CB_EFFET), id), "{id}");
        }
        assert!(!focusable(ID_NOTE_EFFETS_PERSO) && !sans_defaut(ID_NOTE_EFFETS_PERSO));
        assert_eq!((ID_BT_IMPORTER_EFFET, ID_BT_SUPPRIMER_EFFET, ID_NOTE_EFFETS_PERSO), (3306, 3307, 3308));
    }

    #[test]
    fn controles_sans_defaut() {
        for id in BASCULES {
            assert!(sans_defaut(id));
        }
        for id in [
            ID_TB_OPACITE,
            ID_TB_JELLY,
            ID_TB_MINIATURES,
            ID_CB_EFFET,
            ID_CB_DWM,
            ID_CB_THEME,
            ID_CB_MODE,
            ID_MENU,
            ID_LIEN_GITHUB,
            ID_LIEN_LICENCE,
            ID_LIEN_COPIER,
            ID_LIEN_JOURNAL,
        ] {
            assert!(sans_defaut(id));
        }
        for id in [ID_VALIDER, ID_FERMER, ID_TESTER, ID_ED_BASCULE, ID_MESSAGE, ID_APROPOS, ID_CHEMIN_EXE, 0] {
            assert!(!sans_defaut(id));
        }
    }

    /// Groupes (`WS_GROUP`) dans l'ordre de création.
    fn groupes() -> Vec<Vec<i32>> {
        let mut groupes: Vec<Vec<i32>> = Vec::new();
        let mut precedent = None;
        for id in ordre_creation() {
            if debut_de_groupe(precedent, id) || groupes.is_empty() {
                groupes.push(Vec::new());
            }
            if let Some(g) = groupes.last_mut() {
                g.push(id);
            }
            precedent = Some(id);
        }
        groupes
    }

    #[test]
    fn navigation_aux_fleches() {
        let groupes = groupes();
        for g in &groupes {
            let focusables: Vec<i32> = g.iter().copied().filter(|i| focusable(*i)).collect();
            // Un groupe : des focusables en tête, puis seulement des textes ;
            // aucun groupe ne commence par un texte suivi d'un focusable.
            if let Some(premier_texte) = g.iter().position(|i| !focusable(*i)) {
                assert!(g[premier_texte..].iter().all(|i| !focusable(*i)), "{g:?}");
            }
            // Groupes à plusieurs focusables : boutons du pied et liens URL.
            if focusables.len() > 1 {
                assert!(
                    focusables == BOUTONS || focusables == LIENS_URL,
                    "groupe inattendu {focusables:?}"
                );
            }
        }
        // Le message ouvre un groupe (il suit le dernier lien).
        assert!(groupes.iter().any(|g| g.first() == Some(&ID_MESSAGE)));
        assert!(groupes.iter().any(|g| g.as_slice() == BOUTONS.as_slice() || g.starts_with(&BOUTONS)));
        // Chaque focusable de page est seul dans son groupe (hors liens URL).
        for id in BASCULES
            .iter()
            .chain(&CURSEURS)
            .chain(&LISTES)
            .chain(&CHAMPS)
            .chain(&[ID_LIEN_JOURNAL, ID_LIEN_COPIER, ID_ROUE_ACCENT, ID_VALEUR_ACCENT, ID_ED_HEX, ID_FAVORIS])
            .chain(&BOUTONS_ACCENT)
            .chain(&BOUTONS_EFFETS)
        {
            let g = groupes.iter().find(|g| g.contains(id)).expect("groupe");
            assert_eq!(g.iter().filter(|i| focusable(**i)).count(), 1, "{id}");
        }
        // Les textes qui précèdent un focusable n'appartiennent pas à son groupe.
        assert!(debut_de_groupe(Some(ID_SW_DEMARRAGE), ID_LBL_OPACITE));
        assert!(!debut_de_groupe(Some(ID_LBL_OPACITE), ID_AIDE_DWM));
        assert!(debut_de_groupe(None, ID_MESSAGE));
    }

    #[test]
    fn entree_et_valider() {
        // Entrée sur une bascule, un curseur, une liste, le menu, un lien.
        for id in [
            ID_SW_ACTIF,
            ID_TB_JELLY,
            ID_CB_MODE,
            ID_MENU,
            ID_LIEN_GITHUB,
            ID_LIEN_COPIER,
            ID_LIEN_JOURNAL,
            ID_CASE_LANCER,
            ID_ROUE_ACCENT,
            ID_FAVORIS,
            ID_ED_HEX,
        ] {
            assert!(ignorer_valider(id, 0, true), "{id}");
            // Clic souris (Entrée non enfoncée) : jamais bloqué.
            assert!(!ignorer_valider(id, 0, false), "{id}");
        }
        // Enfant d'une liste (zone d'édition éventuelle).
        assert!(ignorer_valider(0, ID_CB_EFFET, true));
        // Boutons des pages (couleur, effets perso) : Entrée les déclenche
        // eux-mêmes (DM_GETDEFID), jamais bloquée ni changée en Valider.
        for id in BOUTONS_ACCENT.iter().chain(&BOUTONS_EFFETS) {
            assert!(bouton_de_page(*id) && !ignorer_valider(*id, 0, true), "{id}");
        }
        for id in [ID_VALIDER, ID_TESTER, ID_FERMER, ID_CB_EFFET, ID_NOTE_EFFETS_PERSO, 0] {
            assert!(!bouton_de_page(id), "{id}");
        }
        // Entrée sur Valider, Tester, Fermer, un champ de raccourci : permis.
        for id in [ID_VALIDER, ID_TESTER, ID_FERMER, ID_ED_BASCULE, 0] {
            assert!(!ignorer_valider(id, 0, true), "{id}");
        }
    }
}
