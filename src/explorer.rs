//! Exclusions liées au shell Windows (barre des tâches, menu Démarrer, etc.).
//!
//! Ces listes évitent de rendre transparentes des fenêtres système sensibles,
//! ce qui rendrait le système difficilement utilisable. En v0.1, il s'agit
//! uniquement de listes de noms de classes de fenêtres et de noms de
//! processus : aucune injection dans `explorer.exe` n'est effectuée.

/// Noms de classes de fenêtres exclues par défaut.
///
/// - `Shell_TrayWnd` / `Shell_SecondaryTrayWnd` : barre des tâches ;
/// - `Windows.UI.Core.CoreWindow` : menu Démarrer, centre de notifications,
///   zone de recherche (hôtes XAML/WinUI) ;
/// - `XamlExplorerHostIslandWindow`, `Windows.UI.Composition.DesktopWindowContentBridge`,
///   `TopLevelWindowForOverflowXamlIsland` : hôtes d'îlots XAML du shell ;
/// - `DV2ControlHost` : menus contextuels du shell ;
/// - `NotifyIconOverflowWindow` : débordement de la zone de notification ;
/// - `Progman` / `WorkerW` : bureau ;
/// - `LockScreenFrame` : écran de verrouillage.
pub fn classes_exclues_defaut() -> Vec<String> {
    [
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "Windows.UI.Core.CoreWindow",
        "XamlExplorerHostIslandWindow",
        "Windows.UI.Composition.DesktopWindowContentBridge",
        "TopLevelWindowForOverflowXamlIsland",
        "DV2ControlHost",
        "NotifyIconOverflowWindow",
        "Progman",
        "WorkerW",
        "LockScreenFrame",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Noms de processus exclus par défaut (toujours en minuscules).
///
/// - `lockapp.exe` : écran de verrouillage ;
/// - `startmenuexperiencehost.exe`, `searchhost.exe`, `searchapp.exe` :
///   menu Démarrer et recherche Windows 11 ;
/// - `shellexperiencehost.exe` : centre de notifications, horloge ;
/// - `shellinfrastructurehost.exe`, `sihost.exe` : infrastructure du shell ;
/// - `textinputhost.exe` : panneau de saisie (émojis, clavier tactile).
///
/// Remarque : la plupart des jeux tournent en plein écran et sont donc déjà
/// exclus par la détection de fenêtres plein écran (voir `window.rs`).
pub fn processus_exclus_defaut() -> Vec<String> {
    [
        "lockapp.exe",
        "startmenuexperiencehost.exe",
        "searchhost.exe",
        "searchapp.exe",
        "shellexperiencehost.exe",
        "shellinfrastructurehost.exe",
        "sihost.exe",
        "textinputhost.exe",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Indique si un nom de classe figure dans la liste d'exclusions
/// (comparaison insensible à la casse).
pub fn classe_est_exclue(classe: &str, exclusions: &[String]) -> bool {
    exclusions
        .iter()
        .any(|exclue| exclue.eq_ignore_ascii_case(classe))
}

/// Indique si un nom de processus (exe) figure dans la liste d'exclusions
/// (comparaison insensible à la casse).
pub fn processus_est_exclu(processus: &str, exclusions: &[String]) -> bool {
    let processus = processus.to_lowercase();
    exclusions
        .iter()
        .any(|exclue| exclue.to_lowercase() == processus)
}

/// Bit `WS_EX_TOOLWINDOW` (fenêtre outil : menus, popups).
const EXSTYLE_TOOLWINDOW: u32 = 0x0000_0080;
/// Bit `WS_EX_APPWINDOW` (fenêtre applicative, présente dans la barre des tâches).
const EXSTYLE_APPWINDOW: u32 = 0x0004_0000;
/// Bit `WS_EX_NOACTIVATE` (fenêtre jamais activée : menus).
const EXSTYLE_NOACTIVATE: u32 = 0x0800_0000;

/// Explorateur de fichiers visé par la règle intégrée de transparence
/// (entrées `explorer.exe` et `arke.exe` de `logiciels_transparents`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegleIntegree {
    /// Explorateur Windows.
    Explorateur,
    /// Arke, explorateur de fichiers tiers (`arke.exe`).
    Arke,
}

/// Règle intégrée applicable à une fenêtre, d'après le nom de son processus
/// (sans chemin), sa classe et son style étendu.
///
/// - Explorateur : `explorer.exe` et classe `CabinetWClass` ou
///   `ExploreWClass` ;
/// - Arke : `arke.exe`, quelle que soit la classe, seulement pour les
///   fenêtres applicatives (`WS_EX_APPWINDOW` sans `WS_EX_TOOLWINDOW` ni
///   `WS_EX_NOACTIVATE`) : ses menus et popups sont ainsi écartés.
pub fn regle_integree(processus: &str, classe: &str, exstyle: u32) -> Option<RegleIntegree> {
    if processus.eq_ignore_ascii_case("explorer.exe")
        && (classe.eq_ignore_ascii_case("CabinetWClass")
            || classe.eq_ignore_ascii_case("ExploreWClass"))
    {
        Some(RegleIntegree::Explorateur)
    } else if processus.eq_ignore_ascii_case("arke.exe")
        && exstyle & EXSTYLE_APPWINDOW != 0
        && exstyle & (EXSTYLE_TOOLWINDOW | EXSTYLE_NOACTIVATE) == 0
    {
        Some(RegleIntegree::Arke)
    } else {
        None
    }
}

/// Bit `WS_POPUP`.
const STYLE_POPUP: u32 = 0x8000_0000;
/// Bit `WS_CAPTION` (barre de titre : deux bits).
const STYLE_CAPTION: u32 = 0x00C0_0000;
/// Bit `WS_THICKFRAME` (cadre redimensionnable).
const STYLE_THICKFRAME: u32 = 0x0004_0000;

/// Vrai pour une fenêtre « normale » d'un logiciel de la liste : ni menu, ni
/// infobulle, ni popup, ni boîte de dialogue appartenant à une autre fenêtre.
pub fn fenetre_de_logiciel(classe: &str, style: u32, exstyle: u32, a_proprietaire: bool) -> bool {
    if exstyle & (EXSTYLE_TOOLWINDOW | EXSTYLE_NOACTIVATE) != 0
        || classe == "#32768"
        || classe.eq_ignore_ascii_case("tooltips_class32")
    {
        return false;
    }
    if exstyle & EXSTYLE_APPWINDOW != 0 {
        return true;
    }
    if a_proprietaire {
        return false;
    }
    style & STYLE_POPUP == 0
        || style & STYLE_CAPTION == STYLE_CAPTION
        || style & STYLE_THICKFRAME != 0
}

/// Indique si une fenêtre est actuellement transparente par nos soins (pour
/// les raccourcis). `layered_ajoute` seul ne suffit pas : une fenêtre peut
/// être déjà layered (laissée ainsi par une animation ou le Jelly). Une
/// entrée limitée à un effet DWM (100 %, style non ajouté) ne compte pas.
pub fn transparente_par_nous(layered_ajoute: bool, opacite: u8) -> bool {
    layered_ajoute || opacite < 100
}

#[cfg(test)]
mod tests {
    #[test]
    fn transparence_reconnue_meme_si_deja_layered() {
        use super::transparente_par_nous;
        // Style ajouté par nous, ou déjà présent (animation, Jelly).
        assert!(transparente_par_nous(true, 90));
        assert!(transparente_par_nous(true, 100));
        assert!(transparente_par_nous(false, 90));
        // Effet DWM seul.
        assert!(!transparente_par_nous(false, 100));
    }

    use super::*;

    #[test]
    fn fenetres_des_logiciels_de_la_liste() {
        // Fenêtre ordinaire, application sans cadre (redimensionnable).
        assert!(fenetre_de_logiciel("Notepad", STYLE_CAPTION, 0, false));
        assert!(fenetre_de_logiciel("Chrome_WidgetWin_1", STYLE_POPUP | STYLE_THICKFRAME, 0, false));
        assert!(fenetre_de_logiciel("x", STYLE_POPUP, EXSTYLE_APPWINDOW, true));
        // Menus, infobulles, popups nus, dialogues possédés.
        assert!(!fenetre_de_logiciel("#32768", STYLE_CAPTION, 0, false));
        assert!(!fenetre_de_logiciel("x", STYLE_CAPTION, EXSTYLE_TOOLWINDOW, false));
        assert!(!fenetre_de_logiciel("x", STYLE_POPUP, 0, false));
        assert!(!fenetre_de_logiciel("#32770", STYLE_CAPTION, 0, true));
    }

    /// Style des fenêtres normales d'Arke (APPWINDOW | NOREDIRECTIONBITMAP).
    const ARKE_NORMALE: u32 = EXSTYLE_APPWINDOW | 0x0020_0000;

    #[test]
    fn arke_fenetre_applicative_acceptee() {
        assert_eq!(
            regle_integree("arke.exe", "Quelconque", ARKE_NORMALE),
            Some(RegleIntegree::Arke)
        );
    }

    #[test]
    fn arke_casse_et_classe_indifferentes() {
        for classe in ["", "CabinetWClass", "#32770", "Zed::Window"] {
            assert_eq!(
                regle_integree("ARKE.Exe", classe, ARKE_NORMALE),
                Some(RegleIntegree::Arke)
            );
        }
    }

    #[test]
    fn arke_fenetres_auxiliaires_refusees() {
        for exstyle in [
            0,
            0x0020_0000,
            // Menu.
            EXSTYLE_TOOLWINDOW | EXSTYLE_NOACTIVATE,
            // PopUp (WS_EX_TOPMOST).
            EXSTYLE_TOOLWINDOW | 0x0000_0008,
            // Dialogue (WS_EX_DLGMODALFRAME) sans APPWINDOW.
            0x0000_0001,
            EXSTYLE_APPWINDOW | EXSTYLE_TOOLWINDOW,
            EXSTYLE_APPWINDOW | EXSTYLE_NOACTIVATE,
        ] {
            assert_eq!(regle_integree("arke.exe", "x", exstyle), None, "{exstyle:#x}");
        }
    }

    #[test]
    fn explorateur_inchange() {
        for classe in ["CabinetWClass", "ExploreWClass", "cabinetwclass"] {
            // Le style étendu n'entre pas en compte pour l'Explorateur.
            for exstyle in [0, EXSTYLE_TOOLWINDOW, ARKE_NORMALE] {
                assert_eq!(
                    regle_integree("Explorer.EXE", classe, exstyle),
                    Some(RegleIntegree::Explorateur)
                );
            }
        }
        assert_eq!(regle_integree("explorer.exe", "Progman", ARKE_NORMALE), None);
    }

    #[test]
    fn autre_processus_refuse() {
        for processus in ["notepad.exe", "", "arke", "monarke.exe", "C:\\x\\arke.exe"] {
            assert_eq!(regle_integree(processus, "CabinetWClass", ARKE_NORMALE), None);
        }
    }
}
