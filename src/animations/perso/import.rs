//! Import et suppression d'effets perso (Win32 / fichiers).
//!
//! Import en deux temps, pour que l'interface puisse demander confirmation
//! entre les deux (remplacement d'un effet existant) :
//! 1. [`preparer_import`] : fichier ordinaire `.rpfx` d'au plus 1 Mio,
//!    validation complète, compilation DE CONTRÔLE du shader dans un fil
//!    dédié (refus si le compilateur est absent, si le shader ne compile
//!    pas, si le code dépasse 64 Kio ou si le fil n'a pas répondu en 3 s :
//!    il est alors abandonné, laissé s'exécuter jusqu'à sa fin, et deux
//!    fils abandonnés encore actifs bloquent tout nouvel import), SHA-256,
//!    effet existant de même identifiant, limite de 64 effets ;
//! 2. [`installer`] : écriture atomique de `<id>.rpfx` (ancien temporaire
//!    supprimé, fichier temporaire `<id>.rpfx.tmp` créé EXCLUSIVEMENT,
//!    `sync_all`, renommage), chemin construit UNIQUEMENT depuis
//!    l'identifiant validé, puis rechargement du registre et nouvelle
//!    résolution de l'effet choisi.
//!
//! Rien n'est écrit dans `config.toml`. Le journal ne contient que
//! l'identifiant, le nom, la version, l'empreinte et le nom du fichier ;
//! les messages du compilateur y sont mis sur une ligne et tronqués
//! (`texte_journal`).

use rustpiz_rpfx::ErreurPaquet;
use crate::traduction::{t, tv};
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use rustpiz_rpfx::hlsl::{self, texte_journal, BYTECODE_MAX, COMPILATION_MAX_MS};
use rustpiz_rpfx::validation::{self, ErreurEffet};
use rustpiz_rpfx::{EffetValide, IdPerso};

use super::modele::{hex, ResumePerso};
use super::registre::{self, EFFETS_MAX};
use crate::animations::d3d_commun;
use crate::logging;

/// Longueur maximale du message du compilateur conservé (caractères).
const MAX_MESSAGE_COMPILATEUR: usize = 2000;
/// Nombre maximal de fils de compilation abandonnés encore actifs : au-delà,
/// tout nouvel import à shader est refusé jusqu'à leur fin.
const FILS_ABANDONNES_MAX: usize = 2;

/// Fils de compilation de contrôle en cours (abandonnés compris).
static FILS_COMPILATION: AtomicUsize = AtomicUsize::new(0);

/// Décompte d'un fil de compilation, relâché à sa fin (même sur panique).
struct JetonFil;

impl Drop for JetonFil {
    fn drop(&mut self) {
        FILS_COMPILATION.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Motif de refus d'un import ou d'une suppression.
#[derive(Debug)]
pub enum ErreurImport {
    /// Fichier illisible, pas un fichier ordinaire, mauvaise extension,
    /// trop gros.
    Fichier(String),
    /// Paquet, manifeste ou shader refusé.
    Effet(ErreurEffet),
    /// `d3dcompiler_47.dll` absente ou inutilisable.
    CompilateurIndisponible(String),
    /// Le shader ne compile pas (message du compilateur).
    Compilation(String),
    /// Code compilé trop gros (octets).
    Bytecode(usize),
    /// Compilation trop longue (ms) : fil abandonné.
    CompilationTropLongue(u128),
    /// Des compilations abandonnées sont encore en cours.
    CompilateurOccupe,
    /// Empreinte SHA-256 impossible.
    Empreinte(String),
    /// Déjà [`EFFETS_MAX`] effets installés.
    Limite,
    /// Écriture dans le dossier des effets impossible.
    Ecriture(String),
    /// Suppression impossible.
    Suppression(String),
}

impl fmt::Display for ErreurImport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErreurImport::Fichier(m) => write!(f, "fichier refusé : {m}"),
            ErreurImport::Effet(e) => write!(f, "effet refusé — {e}"),
            ErreurImport::CompilateurIndisponible(m) => write!(
                f,
                "compilateur de shaders indisponible ({m}) : un effet à shader ne peut pas être \
                 importé"
            ),
            ErreurImport::Compilation(m) => write!(f, "le shader ne compile pas : {m}"),
            ErreurImport::Bytecode(n) => write!(
                f,
                "shader compilé trop gros ({n} octets, maximum {BYTECODE_MAX} octets)"
            ),
            ErreurImport::CompilationTropLongue(ms) => write!(
                f,
                "compilation du shader trop longue ({ms} ms, maximum {COMPILATION_MAX_MS} ms) : \
                 elle a été abandonnée"
            ),
            ErreurImport::CompilateurOccupe => write!(
                f,
                "des compilations de shader abandonnées sont encore en cours : réessayez dans \
                 quelques instants (ou redémarrez RustPiz)"
            ),
            ErreurImport::Empreinte(m) => write!(f, "empreinte SHA-256 impossible : {m}"),
            ErreurImport::Limite => write!(
                f,
                "{EFFETS_MAX} effets perso sont déjà installés : supprimez-en un avant d'en \
                 importer un nouveau"
            ),
            ErreurImport::Ecriture(m) => write!(f, "installation impossible : {m}"),
            ErreurImport::Suppression(m) => write!(f, "suppression impossible : {m}"),
        }
    }
}

impl std::error::Error for ErreurImport {}

impl ErreurImport {
    /// Motif dans la langue de l'interface. Les détails destinés aux auteurs
    /// d'effets (manifeste, shader, système) restent en français.
    pub fn message_traduit(&self) -> String {
        let un = |cle: &str, v: &str| tv(cle, &[("detail", v)]);
        match self {
            ErreurImport::Fichier(m) => un("rpfx.fichier_refuse", m),
            ErreurImport::Effet(e) => un("rpfx.effet_refuse", &message_effet(e)),
            ErreurImport::CompilateurIndisponible(m) => un("rpfx.compilateur_absent", m),
            ErreurImport::Compilation(m) => un("rpfx.compilation", m),
            ErreurImport::Bytecode(n) => tv(
                "rpfx.bytecode",
                &[("detail", &n.to_string()), ("max", &BYTECODE_MAX.to_string())],
            ),
            ErreurImport::CompilationTropLongue(ms) => tv(
                "rpfx.compilation_longue",
                &[("detail", &ms.to_string()), ("max", &COMPILATION_MAX_MS.to_string())],
            ),
            ErreurImport::CompilateurOccupe => t("rpfx.compilateur_occupe"),
            ErreurImport::Empreinte(m) => un("rpfx.empreinte", m),
            ErreurImport::Limite => un("rpfx.limite", &EFFETS_MAX.to_string()),
            ErreurImport::Ecriture(m) => un("rpfx.installation", m),
            ErreurImport::Suppression(m) => un("rpfx.suppression", m),
        }
    }
}

/// Refus d'un paquet : les motifs d'archive sont traduits, ceux du manifeste
/// et du shader restent ceux du format.
fn message_effet(e: &ErreurEffet) -> String {
    let ErreurEffet::Paquet(p) = e else { return e.to_string() };
    use ErreurPaquet as P;
    let un = |cle: &str, v: &str| tv(cle, &[("detail", v)]);
    match p {
        P::TropGros { taille, max } => {
            tv("zip.trop_gros", &[("detail", &taille.to_string()), ("max", &max.to_string())])
        }
        P::PasUnZip => t("zip.pas_un_zip"),
        P::Zip64 => t("zip.zip64"),
        P::MultiDisque => t("zip.multi"),
        P::TropDEntrees(n) => un("zip.trop_d_entrees", &n.to_string()),
        P::NomInvalide(n) => un("zip.nom_invalide", n),
        P::EntreeInattendue(n) => un("zip.inattendu", n),
        P::Dossier(n) => un("zip.dossier", n),
        P::Doublon(n) => un("zip.doublon", n),
        P::LienSymbolique(n) => un("zip.lien", n),
        P::Chiffre(n) => un("zip.chiffre", n),
        P::Methode { nom, methode } => {
            tv("zip.methode", &[("detail", nom), ("methode", &methode.to_string())])
        }
        P::TailleEntree { nom, taille, max } => tv(
            "zip.taille",
            &[("detail", nom), ("taille", &taille.to_string()), ("max", &max.to_string())],
        ),
        P::Annexe(n) => un("zip.annexe", n),
        P::Ratio(n) => un("zip.ratio", n),
        P::Chevauchement => t("zip.chevauchement"),
        P::EnTeteLocal(n) => un("zip.en_tete", n),
        P::Tronque(n) => un("zip.tronque", n),
        P::Decompression(n) => un("zip.decompression", n),
        P::Crc(n) => un("zip.crc", n),
        P::TotalDecompresse => t("zip.total"),
        P::ApercuInvalide => t("zip.apercu"),
        P::SansManifeste => t("zip.sans_manifeste"),
        P::Utf8(n) => un("zip.utf8", n),
    }
}

impl From<ErreurEffet> for ErreurImport {
    fn from(e: ErreurEffet) -> Self {
        ErreurImport::Effet(e)
    }
}

impl From<io::Error> for ErreurImport {
    fn from(e: io::Error) -> Self {
        ErreurImport::Fichier(e.to_string())
    }
}

/// Effet vérifié, prêt à être installé.
pub struct ImportPrepare {
    octets: Vec<u8>,
    effet: EffetValide,
    empreinte: [u8; 32],
    /// Effet déjà installé sous le même identifiant : (sa version « X.Y.Z »,
    /// vrai si c'est EXACTEMENT le même fichier — même empreinte).
    pub existant: Option<(String, bool)>,
}

impl ImportPrepare {
    pub fn id(&self) -> &IdPerso {
        self.effet.manifeste.id()
    }

    pub fn nom(&self) -> &str {
        self.effet.manifeste.nom()
    }

    /// Version « X.Y.Z ».
    pub fn version(&self) -> String {
        self.effet.manifeste.version_texte()
    }

    pub fn auteur(&self) -> &str {
        self.effet.manifeste.auteur()
    }

    pub fn licence(&self) -> &str {
        self.effet.manifeste.licence()
    }

    /// Description (vide si absente).
    pub fn description(&self) -> &str {
        self.effet.manifeste.description()
    }

    pub fn avec_shader(&self) -> bool {
        self.effet.shader.is_some()
    }

    pub fn empreinte_hex(&self) -> String {
        hex(&self.empreinte)
    }
}

/// Nom du fichier (sans le chemin, qui peut contenir le nom de l'utilisateur).
fn nom_fichier(chemin: &Path) -> String {
    chemin
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "?".into())
}

/// Compile `source` dans un fil dédié et attend au plus
/// [`COMPILATION_MAX_MS`]. Dépassement : le fil est abandonné (il continue
/// jusqu'à la fin de `D3DCompile`, son résultat est ignoré) et l'import est
/// refusé. Aucune panique : erreurs de création du fil et fil terminé sans
/// résultat sont des refus.
fn compiler_dans_un_fil(source: String) -> Result<d3d_commun::Compilation, ErreurImport> {
    if FILS_COMPILATION.load(Ordering::SeqCst) >= FILS_ABANDONNES_MAX {
        return Err(ErreurImport::CompilateurOccupe);
    }
    FILS_COMPILATION.fetch_add(1, Ordering::SeqCst);
    let jeton = JetonFil;
    let (envoi, reception) = mpsc::channel();
    let debut = Instant::now();
    let lance = std::thread::Builder::new()
        .name("rustpiz-compil-perso".into())
        // Pile large : un shader hostile à très longues chaînes d'opérateurs
        // peut rendre l'analyse du compilateur très récursive.
        .stack_size(16 << 20)
        .spawn(move || {
            let _jeton = jeton;
            // SAFETY : `compiler` ne fait qu'appeler `D3DCompile` (résolue
            // dynamiquement depuis System32, sans état partagé) avec une
            // source et des noms possédés par ce fil, valides pendant tout
            // l'appel ; les blobs produits sont pris en charge par `ID3DBlob`
            // et copiés avant leur libération.
            let r = unsafe {
                d3d_commun::compiler(
                    &source,
                    "shader.hlsl",
                    "ps_effet",
                    "ps_4_0",
                    MAX_MESSAGE_COMPILATEUR,
                )
            };
            // Récepteur parti (délai dépassé) : résultat ignoré.
            let _ = envoi.send(r);
        });
    // Échec de création : la fermeture (et donc le jeton) est libérée.
    if let Err(e) = lance {
        return Err(ErreurImport::Compilation(format!(
            "fil de compilation impossible à créer ({e})"
        )));
    }
    match reception.recv_timeout(Duration::from_millis(COMPILATION_MAX_MS as u64)) {
        Ok(r) => r.map_err(ErreurImport::Compilation),
        Err(RecvTimeoutError::Timeout) => {
            let ms = debut.elapsed().as_millis();
            logging::avertir(&format!(
                "Import d'effet perso : compilation de contrôle non terminée en {ms} ms — fil \
                 abandonné (il se terminera seul), import refusé."
            ));
            Err(ErreurImport::CompilationTropLongue(ms))
        }
        Err(RecvTimeoutError::Disconnected) => Err(ErreurImport::Compilation(
            "le fil de compilation s'est arrêté sans résultat".into(),
        )),
    }
}

/// Compilation de contrôle du shader (même source, même point d'entrée et
/// même profil qu'au rendu), dans un fil dédié borné à 3 s.
fn compiler_controle(effet: &EffetValide) -> Result<(), ErreurImport> {
    let Some(shader) = &effet.shader else {
        return Ok(());
    };
    d3d_commun::charger_d3dcompile().map_err(ErreurImport::CompilateurIndisponible)?;
    let source = hlsl::composer(shader);
    let debut = Instant::now();
    let compile = compiler_dans_un_fil(source)?;
    let duree = debut.elapsed().as_millis();
    if compile.code.len() > BYTECODE_MAX {
        return Err(ErreurImport::Bytecode(compile.code.len()));
    }
    if duree > COMPILATION_MAX_MS {
        return Err(ErreurImport::CompilationTropLongue(duree));
    }
    logging::info(&format!(
        "Import d'effet perso : shader de « {} » compilé en {duree} ms ({} octets){}.",
        effet.manifeste.id().as_str(),
        compile.code.len(),
        if compile.avertissements.is_empty() {
            String::new()
        } else {
            format!(
                " — avertissements du compilateur : {}",
                texte_journal(&compile.avertissements)
            )
        }
    ));
    Ok(())
}

/// Vérifie entièrement le fichier `.rpfx` à importer (rien n'est écrit).
pub fn preparer_import(chemin: &Path) -> Result<ImportPrepare, ErreurImport> {
    let fichier = nom_fichier(chemin);
    let resultat = preparer(chemin);
    match &resultat {
        Ok(p) => logging::info(&format!(
            "Import d'effet perso : {fichier} vérifié — perso:{} « {} » v{}, SHA-256 {}{}.",
            p.id().as_str(),
            p.nom(),
            p.version(),
            p.empreinte_hex(),
            match &p.existant {
                Some((v, true)) => format!(" (déjà installé à l'identique, v{v})"),
                Some((v, false)) => format!(" (remplacerait la v{v} installée)"),
                None => String::new(),
            }
        )),
        Err(e) => logging::avertir(&format!(
            "Import d'effet perso refusé : {fichier} — {}",
            texte_journal(&e.to_string())
        )),
    }
    resultat
}

fn preparer(chemin: &Path) -> Result<ImportPrepare, ErreurImport> {
    if !registre::extension_rpfx(chemin) {
        return Err(ErreurImport::Fichier("l'extension doit être .rpfx".into()));
    }
    // Fichier choisi par l'utilisateur : les points d'analyse « non lien »
    // (fichiers OneDrive à la demande...) sont acceptés ; liens refusés.
    let octets = registre::lire_paquet(chemin, false).map_err(ErreurImport::Fichier)?;
    let effet = validation::analyser(&octets)?;
    compiler_controle(&effet)?;
    let empreinte = crate::maj::empreinte::sha256(&octets).map_err(ErreurImport::Empreinte)?;
    let existant = registre::trouver(effet.manifeste.id())
        .map(|e| (e.valide.manifeste.version_texte(), e.empreinte == empreinte));
    if existant.is_none() && registre::nombre() >= EFFETS_MAX {
        return Err(ErreurImport::Limite);
    }
    Ok(ImportPrepare {
        octets,
        effet,
        empreinte,
        existant,
    })
}

/// Installe l'effet préparé (remplace un effet de même identifiant), puis
/// recharge le registre et résout de nouveau l'effet choisi.
pub fn installer(prepare: ImportPrepare) -> Result<ResumePerso, ErreurImport> {
    let id = prepare.id().clone();
    let resultat = ecrire(&prepare);
    match &resultat {
        Ok(()) => {
            logging::info(&format!(
                "Effet perso installé : {} — perso:{} « {} » v{}, SHA-256 {}.",
                id.nom_fichier(),
                id.as_str(),
                prepare.nom(),
                prepare.version(),
                prepare.empreinte_hex()
            ));
        }
        Err(e) => {
            logging::avertir(&format!(
                "Installation de l'effet perso {} impossible — {e}",
                id.nom_fichier()
            ));
        }
    }
    resultat?;
    super::rafraichir();
    match registre::trouver(&id) {
        Some(e) if e.empreinte == prepare.empreinte => Ok(ResumePerso::depuis(&e)),
        _ => Err(ErreurImport::Ecriture(
            "effet écrit mais non rechargé (voir journal.log)".into(),
        )),
    }
}

/// Écriture atomique de `<id>.rpfx` dans le dossier des effets.
fn ecrire(prepare: &ImportPrepare) -> Result<(), ErreurImport> {
    let dossier = registre::dossier();
    let existe = registre::trouver(prepare.id()).is_some();
    if !existe && registre::nombre() >= EFFETS_MAX {
        return Err(ErreurImport::Limite);
    }
    fs::create_dir_all(&dossier)
        .map_err(|e| ErreurImport::Ecriture(format!("dossier des effets : {e}")))?;
    let nom = prepare.id().nom_fichier();
    let cible = dossier.join(&nom);
    let temporaire = dossier.join(format!("{nom}.tmp"));
    // La cible, si elle existe, doit être un fichier ordinaire (jamais un
    // lien ni un dossier).
    if let Ok(meta) = fs::symlink_metadata(&cible) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(ErreurImport::Ecriture(format!(
                "{nom} existe déjà et n'est pas un fichier ordinaire"
            )));
        }
    }
    let ecrit = (|| -> io::Result<()> {
        // Ancien temporaire (écriture interrompue, ou lien déposé là) :
        // supprimé, puis création EXCLUSIVE (jamais d'écriture à travers un
        // lien ou dans un fichier existant).
        match fs::remove_file(&temporaire) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporaire)?;
        f.write_all(&prepare.octets)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&temporaire, &cible)
    })();
    if let Err(e) = ecrit {
        let _ = fs::remove_file(&temporaire);
        return Err(ErreurImport::Ecriture(format!("{nom} : {e}")));
    }
    Ok(())
}

/// Supprime l'effet installé `id`, puis recharge le registre et résout de
/// nouveau l'effet choisi (un effet supprimé encore choisi passe au repli
/// « Fondu » ; `config.toml` n'est pas modifié).
pub fn supprimer(id: &IdPerso) -> Result<(), ErreurImport> {
    let nom = id.nom_fichier();
    let chemin = registre::dossier().join(&nom);
    let resultat = (|| -> Result<(), ErreurImport> {
        let meta = fs::symlink_metadata(&chemin)
            .map_err(|e| ErreurImport::Suppression(format!("{nom} : {e}")))?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(ErreurImport::Suppression(format!(
                "{nom} n'est pas un fichier ordinaire"
            )));
        }
        fs::remove_file(&chemin).map_err(|e| ErreurImport::Suppression(format!("{nom} : {e}")))
    })();
    match &resultat {
        Ok(()) => logging::info(&format!(
            "Effet perso supprimé : {nom} (perso:{}).",
            id.as_str()
        )),
        Err(e) => logging::avertir(&format!("Effet perso perso:{} : {e}", id.as_str())),
    }
    // Rechargé dans tous les cas (le fichier a pu disparaître entre-temps).
    super::rafraichir();
    resultat
}
