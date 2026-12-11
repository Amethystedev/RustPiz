# RustPiz

> **🤖 Projet entièrement généré par Claude (Anthropic).**
> Aucune ligne de code de ce dépôt n'a été écrite par un humain : le code Rust,
> les shaders HLSL, la documentation et ce README ont été produits par Claude.
> Le rôle de l'humain s'est limité à décrire les besoins, tester l'application
> sous Windows et valider (ou non) chaque version.

> ✅ **État : tout fonctionne.** La v0.12.0 (RustPiz en
> [français et en anglais](#langues)) et **RustPiz Studio** ont été essayés sous
> Windows 11 et validés. La mise à jour automatique est elle aussi validée. La
> v0.12.0 est publiée dans les
> [releases](https://github.com/Amethystedev/RustPiz/releases/latest).

**RustPiz** (contraction de *Rust* et *Compiz*) est une application Windows native
en **Rust** qui habille les fenêtres de Windows 11 d'effets modernes, le tout
rendu par le GPU. Elle repose sur six grandes fonctionnalités :

* 🪟 **Transparence** des fenêtres et effets DWM (Mica, Acrylique, Verre) ;
* 🍮 **Jelly** : les fenêtres se déforment élastiquement quand on les déplace ;
* ✨ **Effets d'ouverture et de fermeture** des fenêtres (fondu, zoom, feu,
portail, pixellisation, etc.), y compris **vos propres effets** créés avec
l'éditeur **RustPiz Studio** ;
* 🧱 **Barre des tâches** : 54 thèmes (Surface, Liquid Glass, Windows 7, XP, etc.) ;
* 🖼️ **Miniatures personnalisées** : taille des aperçus de la barre des tâches
(100 % à 300 %).

Tout se pilote depuis l'**icône de la zone de notification**, une **fenêtre de
paramètres native** et des **raccourcis clavier globaux**.

* Aucune dépendance à .NET, exécutable autonome (~4 Mo, la DLL de la barre
des tâches y est embarquée).
* Conçu pour Windows 11 (build ≥ 22000, vérifié avec 26H2), x64.
* Transparence, Jelly et effets d'ouverture/fermeture : aucune injection dans
les autres processus. Seules les fonctions **Barre des tâches** et
**Miniatures** (désactivées par défaut) chargent une DLL dans `explorer.exe`
(voir [Barre des tâches et miniatures](#barre-des-tâches-et-miniatures)).

<p align="center">
  <a href="https://github.com/Amethystedev/RustPiz/releases/download/v0.5.0/demo_RustPiz.mp4">
    <img src="docs/captures/demo-apercu.jpg" alt="Vidéo de démonstration de RustPiz" width="720">
  </a>
  <br>
  <em>▶ Cliquez pour voir la vidéo de démonstration (Transparence, Jelly, effets d'ouverture et de fermeture)</em>
</p>

## Sommaire

1. [Installation](#installation)
2. [Mises à jour](#mises-à-jour)
3. [Utilisation](#utilisation)
4. [Transparence](#transparence)
5. [Jelly](#jelly)
6. [Effets d'ouverture et de fermeture](#effets-douverture-et-de-fermeture)
7. [Effets personnalisés et RustPiz Studio](#effets-personnalisés-et-rustpiz-studio)
8. [Barre des tâches et miniatures](#barre-des-tâches-et-miniatures)
9. [Options et À propos](#options-et-à-propos)
10. [Langues](#langues)
11. [Configuration](#configuration-appdatarustpizconfigtoml)
12. [Journalisation et limitations](#journalisation)
13. [Compilation](#compilation-pour-les-développeurs)
14. [Publier une version](#publier-une-version)
15. [Licence](#licence)

## Installation

1. Téléchargez `rustpiz-vX.Y.Z-windows-x64.exe` depuis la page
[Releases](https://github.com/Amethystedev/RustPiz/releases) et placez-le où
vous voulez (ex. `C:\Outils\`).
2. Double-cliquez : une **notification** confirme le démarrage et une icône
apparaît dans la zone de notification (éventuellement sous le chevron « ^ »).
3. Au premier lancement, la configuration est créée dans
`%APPDATA%\RustPiz\config.toml`.

Pour lancer RustPiz au démarrage de Windows, cochez **Lancer au démarrage** dans
la section **Options** des paramètres, puis cliquez sur **Valider**. Tant que
cette option est enregistrée, elle est aussi **vérifiée à chaque lancement** de
RustPiz. Attention : un RustPiz lancé ailleurs que depuis
`C:\scripts\RustPiz.exe` y est alors installé et l'exécutable lancé est supprimé
(lisez [Lancer au démarrage](#lancer-au-démarrage) avant). Si vous aviez créé
auparavant un raccourci vers RustPiz dans `shell:startup` (`Win+R` →
`shell:startup`), supprimez-le.

Depuis la v0.8.0, RustPiz propose lui-même les nouvelles versions (voir
[Mises à jour](#mises-à-jour)). Pour mettre à jour **à la main** un RustPiz
installé de cette façon : **quittez** RustPiz, puis lancez le nouvel exécutable.
S'il tourne encore, le second lancement ne fait rien.

> ⚠️ Au premier lancement, **SmartScreen** peut afficher un avertissement
> « éditeur inconnu » (binaire non signé) : « Informations complémentaires » →
> « Exécuter quand même ».

## Mises à jour

À partir de la v0.8.0, RustPiz consulte au démarrage la dernière release publiée
sur [GitHub](https://github.com/Amethystedev/RustPiz/releases) et propose de
l'installer si elle est **strictement plus récente**. Il ne revient jamais à une
version antérieure. Cette fonction a été essayée et validée sous Windows 11
(v0.8.1).

> ⚠️ **Accepter une mise à jour installe toujours RustPiz dans
> `C:\scripts\RustPiz.exe`**, même si [Lancer au démarrage](#lancer-au-démarrage)
> est désactivé et quel que soit l'emplacement d'où vous l'avez lancé. Lisez
> l'[avertissement sur `C:\scripts`](#avertissement-sur-le-dossier-cscripts)
> avant d'accepter.

### Fonctionnement

* La vérification se fait en arrière-plan : un premier essai immédiat puis, sur
erreur passagère seulement (réseau, serveur en erreur 5xx), de nouveaux essais
après 5, 30, 120 et 300 s. Ses échecs ne produisent aucun message à l'écran (ils
sont notés dans `journal.log`).
* Elle n'a pas lieu si elle est désactivée, juste après une relance
d'installation de « Lancer au démarrage », au lancement qui suit une mise à jour
(réussie ou non), ni si l'unicité de l'instance n'a pas pu être vérifiée.
* Si une nouvelle version existe, une boîte demande **Oui** ou **Non** (« Non »
est le bouton par défaut). Elle est différée tant que la fenêtre de paramètres
est ouverte ou qu'une autre opération est en cours (abandon après 30 minutes).
* **Non** : RustPiz continue normalement. La mise à jour sera reproposée au
prochain démarrage.
* **Oui** : le fichier est téléchargé et contrôlé en mémoire (5 minutes au plus).
Pendant ce temps, les paramètres ne s'ouvrent pas (une notification
l'explique) ; **Quitter** reste possible et abandonne la mise à jour. En cas
d'échec, un message l'explique et RustPiz continue de fonctionner.

### Installation

1. La nouvelle version est écrite dans `C:\scripts` sous un nom temporaire, la
version en place (s'il y en a une) est renommée `RustPiz.exe.precedent`, puis la
nouvelle prend le nom `RustPiz.exe` et est lancée. Le dossier est créé au
besoin. Si `C:\scripts\RustPiz.exe` contient une version RustPiz **plus récente** que celle proposée, rien n'est installé (un
fichier sans information de version, par exemple une release 0.7.2 ou
antérieure, est considéré comme plus ancien).
2. L'ancienne instance ne se ferme qu'après une première réponse de la nouvelle,
puis surveille son démarrage complet (120 s au plus).
3. Une fois la nouvelle version démarrée, l'ancienne instance terminée, et si
l'icône a été créée au premier essai, `RustPiz.exe.precedent` est supprimé. **Si
vous aviez lancé RustPiz depuis un autre emplacement, cet exécutable est alors
supprimé définitivement** (sans corbeille). Dans le doute, ou si la suppression
échoue, les fichiers sont conservés.

La mise à jour ne modifie ni `lancer_au_demarrage` ni l'état activé / désactivé
du démarrage dans Windows (`StartupApproved`). L'entrée de démarrage `Run` n'est
créée ou corrigée, par la nouvelle version, **que si l'option est activée**. Si
elle est désactivée, une entrée ou un raccourci que vous avez créé vous-même
n'est pas redirigé vers `C:\scripts`.

### Retour arrière et récupération manuelle

* Si la nouvelle version s'arrête avant sa première réponse, ou ne répond pas
dans les 30 s, l'ancienne est remise en place et continue de fonctionner.
* Si elle s'arrête ensuite, avant la fin de son démarrage (dans les 120 s),
l'ancienne instance la retire, restaure l'ancienne version et la relance, sauf si
une autre instance de RustPiz tourne ou si la session Windows se ferme. Si elle
est encore en cours au bout de 120 s, rien n'est touché.
* Une version qui plante **après** avoir terminé son démarrage reste installée :
il n'y a alors pas de retour arrière automatique.
* Pendant la fermeture de la session Windows, RustPiz évite d'entreprendre un
retour arrière ; la nouvelle version peut donc rester en place.

Fichiers pouvant se trouver dans `C:\scripts` :

|Fichier|Signification|
|-|-|
|`RustPiz.exe.maj.tmp`|Nouvelle version en cours d'écriture|
|`RustPiz.exe.precedent`|Ancienne version, gardée jusqu'au bon démarrage de la nouvelle (ou plus longtemps en cas de doute)|
|`RustPiz.exe.echec`|Nouvelle version écartée après un échec|
|`*.conserve` (ex. `RustPiz.exe.precedent.<chiffres hexadécimaux>.conserve`)|Fichier trouvé sous un des trois noms ci-dessus au début d'une mise à jour, que les règles interdisent de supprimer ou dont la suppression échoue : il est renommé ainsi, **jamais supprimé par RustPiz**|

Les trois premiers sont nettoyés, quand les règles de sûreté le permettent, à un
prochain démarrage normal de `C:\scripts\RustPiz.exe`. Les `*.conserve` restent
là : vous pouvez les supprimer vous-même s'ils sont inutiles.

**Récupération manuelle**, si `C:\scripts\RustPiz.exe` est absent ou ne démarre
plus (par exemple après une coupure de courant pendant l'installation) :

1. quittez RustPiz (au besoin avec le Gestionnaire des tâches) ;
2. dans `C:\scripts`, si un `RustPiz.exe` défaillant existe, renommez-le (par
exemple `RustPiz.exe.defaillant`) ;
3. renommez `RustPiz.exe.precedent` en `RustPiz.exe`, puis lancez-le. À défaut de
ce fichier, téléchargez une version depuis la page
[Releases](https://github.com/Amethystedev/RustPiz/releases).

La dernière version publiée sera de nouveau proposée au démarrage : répondez
**Non** ou désactivez la vérification.

### Vie privée

* À chaque démarrage où la vérification a lieu, RustPiz se connecte à
`api.github.com`.
* Depuis la v0.12.0, il y demande aussi la liste des [fichiers de langue](#langues)
et télécharge ceux qui ont changé depuis `raw.githubusercontent.com`.
* Il ne contacte `github.com`, puis le serveur de fichiers de GitHub
(`release-assets.githubusercontent.com` ; `objects.githubusercontent.com` est
aussi accepté), que **si vous répondez Oui**. Toute autre redirection est
refusée.
* Les requêtes portent l'agent `RustPiz/X.Y.Z` et des en-têtes techniques.
RustPiz n'y ajoute **aucun identifiant, jeton ni cookie**. Comme tout serveur,
GitHub voit votre adresse IP (ou celle de votre proxy).
* La configuration de proxy de Windows est utilisée.

Les autres accès à Internet de RustPiz concernent la
[barre des tâches et les miniatures](#barre-des-tâches-et-miniatures).

Pour **désactiver** la vérification, ajoutez ou décommentez dans `config.toml`,
avant la ligne `[raccourcis]`, la ligne ci-dessous (il n'y a pas de case dans
l'interface), puis redémarrez RustPiz. La valeur par défaut est `true`.

```toml
verifier_mises_a_jour = false
```

### Sécurité des mises à jour

* Les échanges se font en HTTPS, avec la vérification des certificats faite par
Windows. RustPiz ne demande pas explicitement le contrôle de **révocation** des
certificats.
* Avant toute écriture sur le disque, le fichier doit avoir la **taille** et le
**SHA-256** annoncés par GitHub, être un exécutable Windows x64 graphique, et
porter une ressource de version « RustPiz » égale à l'étiquette de la release.
* **Limite importante** : le SHA-256 vient de la même API que le fichier. Il
protège l'intégrité du téléchargement, **PAS contre un compte ou un jeton GitHub
compromis** : les binaires ne sont **pas signés**. Il ne protège pas non plus
contre une **inspection TLS** (antivirus, proxy d'entreprise) dont le certificat
racine est approuvé par Windows.
* Le fichier écrit par RustPiz ne reçoit pas la marque « téléchargé
d'Internet » (`Zone.Identifier`) : il ne devrait donc pas déclencher
l'avertissement SmartScreen lié à cette marque (comportement non vérifié).
L'antivirus (Microsoft Defender, s'il est actif) analyse toujours les fichiers,
et **Smart App Control** peut bloquer un binaire non signé.
* N'oubliez pas l'[avertissement sur `C:\scripts`](#avertissement-sur-le-dossier-cscripts) :
toute mise à jour acceptée installe désormais RustPiz dans ce dossier.

## Utilisation

### L'icône de la zone de notification

Un **clic droit** sur l'icône ouvre un menu à trois entrées :

|Entrée|Action|
|-|-|
|**Paramètres**|Ouvre la fenêtre de paramètres (tous les réglages)|
|**Recharger la configuration**|Applique les modifications faites à la main dans `config.toml`|
|**Quitter**|Restaure toutes les fenêtres puis ferme l'application|

Un **double-clic** sur l'icône active / désactive la transparence (interrupteur
général ; la désactivation restaure toutes les fenêtres).

Si la zone de notification n'est pas encore prête, RustPiz réessaie d'ajouter
son icône toutes les 2 secondes (60 essais au plus). Il la rajoute aussi quand la
barre des tâches est recréée (redémarrage de l'Explorateur).

### La fenêtre de paramètres

Un **menu latéral à gauche** donne accès aux sections **Transparence**,
**Jelly**, **Effets Ouverture/Fermeture**, **Barre des tâches** et
**Miniatures**, puis, en bas de la colonne, à **Options** et **À propos**. À son
ouverture, la fenêtre relit `config.toml` pour pré-remplir tous les réglages.

Les boutons restent en bas du panneau de droite, quelle que soit la section
affichée :

* **Tester** applique les réglages immédiatement mais temporairement, sans rien
écrire dans `config.toml` ; la fenêtre reste ouverte (l'effet DWM éventuel
déjà appliqué à une fenêtre n'est pas annulé ensuite) ;
* **Valider** enregistre `config.toml`, applique les réglages et ferme la
fenêtre. C'est le seul bouton de la fenêtre qui applique
[Lancer au démarrage](#lancer-au-démarrage) à Windows (l'option enregistrée est
aussi vérifiée à chaque lancement) ; si l'installation ou la modification de
l'entrée de démarrage échoue, la fenêtre reste ouverte ;
* **Fermer** (ou `Echap`, ou la croix) ferme la fenêtre **sans rien
enregistrer** ; après un test, les réglages de `config.toml` sont rétablis.

Navigation au clavier : `Tab` / `Maj+Tab` passent du menu au contenu puis aux
boutons, les flèches parcourent le menu et `Echap` ferme. Sur un petit écran, la
disposition se resserre et, si nécessaire, la page de la section peut défiler
(les boutons restent visibles).

### Raccourcis clavier

Les raccourcis agissent sur la **fenêtre située sous le curseur de la souris**.
Ils sont modifiables dans la section *Transparence*.

|Raccourci par défaut|Action|
|-|-|
|`Ctrl+Alt+T`|Activer / désactiver la transparence de la fenêtre|
|`Ctrl+Alt+Haut`|Augmenter l'opacité (+10 %)|
|`Ctrl+Alt+Bas`|Diminuer l'opacité (−10 %)|

Pour changer un raccourci : cliquez dans le champ correspondant puis appuyez sur
la combinaison voulue (`Echap` annule la capture). Une combinaison doit contenir
`Ctrl`, `Alt` ou `Win` (sauf les touches `F1` à `F24`), et deux raccourcis ne
peuvent pas être identiques.

## Transparence

Rend les fenêtres plus ou moins transparentes (`WS_EX_LAYERED` +
`SetLayeredWindowAttributes`) et leur applique des effets DWM modernes. L'état
d'origine de chaque fenêtre est restauré exactement à la désactivation et à la
fermeture de l'application.

<p align="center">
  <img src="docs/captures/parametres-transparence.png" alt="Paramètres de la transparence" width="720">
</p>

### Section « Transparence »

|Réglage|Description|
|-|-|
|**Activer Transparence**|Interrupteur général (équivalent du double-clic sur l'icône)|
|**Activer la transparence au démarrage**|Active la transparence dès le lancement de RustPiz|
|**Opacité par défaut**|Curseur de 10 % (très transparent) à 100 % (opaque)|
|**Activer transparence dans**|Liste des logiciels rendus transparents (Explorateur Windows par défaut), avec **Ajouter…** et **Retirer** (voir [Logiciels transparents](#logiciels-transparents))|
|**Effet DWM (fenêtre sous le curseur)**|Aucun, Mica, Mica Alt, Acrylique ou Verre ; appliqué **3 secondes après Tester ou Valider** à la fenêtre sous le curseur (le choix « (ne rien changer) » n'y touche pas)|
|**Raccourci bascule / Opacité − / Opacité +**|Champs de capture des trois raccourcis globaux|

### Logiciels transparents

Les logiciels de la liste reçoivent tous la même **opacité par défaut**, pour
leurs fenêtres déjà ouvertes et les suivantes. La liste contient au départ
l'**Explorateur Windows** (ses fenêtres de fichiers), que vous pouvez retirer.
Si vous utilisez [Arke](https://github.com/Koimsurai/Arke), un explorateur de
fichiers tiers, ajoutez-le comme les autres (ses menus et popups ne sont pas
concernés, ses fenêtres de Propriétés le sont).

Pour en ajouter un :

1. cliquez sur **Ajouter…** : les paramètres se réduisent et une carte rappelle
   la consigne en bas de l'écran ;
2. cliquez sur la barre de titre du logiciel (ouvrez-le d'abord s'il ne l'est
   pas). **Annuler**, **Échap** ou une minute sans clic abandonnent ;
3. confirmez avec **Activer**.

**Retirer** rend aux fenêtres du logiciel leur aspect d'origine. L'ajout et le
retrait sont enregistrés **immédiatement** (sans **Valider**), dans la clé
`logiciels_transparents` de `config.toml`, qui ne contient que des noms
d'exécutables.

Un logiciel lancé en administrateur ne peut pas être modifié par un RustPiz qui
ne l'est pas. Les menus, infobulles et boîtes de dialogue ne sont pas
concernés, ni les fenêtres qui gèrent elles-mêmes leur transparence.

### Effets DWM (Windows 11 22H2 et +)

|Effet|Description|
|-|-|
|**Mica**|Matière opaque teintée du fond d'écran|
|**Mica Alt**|Variante Mica plus prononcée (fenêtres à onglets)|
|**Acrylique**|Flou translucide|
|**Verre**|Feuille de verre complète (`DwmExtendFrameIntoClientArea`)|

Les effets sont restaurés à leur état d'origine en désactivant la transparence
et à la fermeture de l'application.

### Délai d'application

La transparence des logiciels de la liste et les profils automatiques s'appliquent **dès
l'affichage** d'une fenêtre. Une vérification de secours a lieu toutes les 500 ms
pour les fenêtres non traitées à ce moment-là. Quand **Animer l'ouverture des
fenêtres** est activé, l'application immédiate est suspendue : seule la
vérification reste, toutes les 2 s.

### Protections intégrées

Par défaut, RustPiz **ignore** : la barre des tâches, le menu Démarrer, le
centre de notifications, les menus contextuels du shell, le bureau, l'écran de
verrouillage et **toute fenêtre plein écran** (cas de la plupart des jeux).

### Profils automatiques

Dans `config.toml`, des `[[profils]]` appliquent une opacité et/ou un effet DWM
aux nouvelles fenêtres selon leur processus, leur classe ou leur titre
(voir [Configuration](#configuration-appdatarustpizconfigtoml)).

## Jelly

Quand on **déplace une fenêtre** en glissant sa barre de titre, elle se déforme
élastiquement (traînée proportionnelle à la vitesse) puis revient à sa forme avec
un rebond amorti, façon [Jello](https://github.com/iamDecode/Jello) sur macOS.

<p align="center">
  <img src="docs/captures/parametres-jelly.png" alt="Paramètres du Jelly" width="720">
</p>

### Section « Jelly »

|Réglage|Description|
|-|-|
|**Activer Jelly**|Active l'effet (désactivé par défaut)|
|**Puissance de Jelly**|Curseur de 0 % à 100 %, toutes les valeurs (0 % = aucun mouvement)|

Désactivé ou à 0 %, l'effet ne consomme rien.

### Principe (100 % GPU)

La fenêtre est capturée (Windows.Graphics.Capture), sa texture reste sur le GPU
et est dessinée par Direct3D 11 sur un **vrai maillage courbe** simulé par un
système masses-ressorts, puis présentée via une swapchain de composition
DirectComposition, synchronisée sur le rafraîchissement de l'écran.

### Limites

* le contenu de la fenêtre est figé pendant le glissement, sans ombre DWM ;
* un Snap, un redimensionnement ou un changement de DPI terminent l'effet sans
rebond ;
* si le GPU matériel est indisponible ou si le pipeline échoue, le Jelly est
désactivé pour la session (notification + `journal.log`) ;
* si le processus est tué pendant l'effet, la fenêtre peut rester quasi
invisible : la fermer puis la rouvrir.

## Effets d'ouverture et de fermeture

Les fenêtres des autres applications peuvent être animées à l'ouverture et à la
fermeture, avec le même effet dans les deux sens (l'ouverture est la fermeture
jouée à l'envers).

<p align="center">
  <img src="docs/captures/parametres-effets.png" alt="Paramètres des effets d'ouverture et de fermeture avec la liste des effets" width="720">
</p>

### Section « Effets Ouverture/Fermeture »

|Réglage|Description|
|-|-|
|**Animer l'ouverture des fenêtres**|Interrupteur (désactivé par défaut)|
|**Animer la fermeture des fenêtres**|Interrupteur (désactivé par défaut)|
|**Effet d'animation des fenêtres**|Liste de tous les effets disponibles (intégrés et personnalisés, suffixe « (perso) »)|
|**Importer un effet…**|Installe un effet personnalisé `.rpfx` (aussi par glisser-déposer sur la fenêtre)|
|**Supprimer l'effet sélectionné**|Supprime l'effet personnalisé choisi dans la liste (avec confirmation)|

### Effets disponibles

* **Effets classiques** : Aucun, Fondu, Zoom, Glissement, Rétrécissement,
Télévision (extinction), Flou.
* **Effets à shaders (HLSL, rendus par le GPU)** : Pixellisation, Balayage de
pixels, Glitch, Roue de pixels, Fonte, Hexagones, Télévision parasitée, Plané,
Apparition, Énergie A, Énergie B, Feu, Incinération, Portail.
* **Approximations** (suffixe « (approx.) » dans la liste) : Verre brisé,
Désintégration, Matrix, Feux follets.

Ces effets s'inspirent de l'extension GNOME Shell
[Burn-My-Windows](https://github.com/Schneegans/Burn-My-Windows) ; les shaders
sont toutefois **écrits indépendamment** (Burn-My-Windows est sous GPL-3 ; ce
projet l'est aussi depuis la v0.6.0). Si la compilation d'un shader échoue, l'effet est signalé
« (indisponible : voir journal) » et RustPiz se replie sur le fondu.

### Principe (GPU)

Le contenu de la fenêtre est capturé par Windows.Graphics.Capture (textures
Direct3D 11 laissées sur le GPU), puis rejoué dans une fenêtre de surimpression
DirectComposition : soit animée par le compositeur Windows (effets classiques),
soit rendue par un pixel shader (effets à shaders).

### Limites

* la fermeture animée fonctionne surtout pour la fenêtre au premier plan (seule
celle-ci est suivie en continu) ;
* l'ouverture masque temporairement la fenêtre et attend qu'elle soit réellement
peinte avant de jouer l'effet : elle apparaît donc avec un léger retard
(environ 0,1 à 0,4 s, 0,75 s au plus) ; si aucune image exploitable n'arrive à
temps, elle s'affiche sans animation ; si Windows refuse le masquage,
l'animation d'ouverture est désactivée automatiquement pour la session ;
* si le processus est tué pendant une animation d'ouverture, la fenêtre
concernée pourrait rester masquée : la fermer puis la rouvrir ;

## Effets personnalisés et RustPiz Studio

Vous pouvez créer vos propres effets d'ouverture et de fermeture et les ajouter
à RustPiz. Un effet est un petit fichier **`.rpfx`** (la fermeture est décrite
par une timeline à images clés, l'ouverture la rejoue à l'envers), avec en
option un shader HLSL pour les rendus plus poussés.

* **Importer** : section *Effets Ouverture/Fermeture* → **Importer un effet…**,
ou glissez un `.rpfx` sur la fenêtre des paramètres. Il est copié dans
`%APPDATA%\RustPiz\effets\<id>.rpfx` puis choisi dans la liste comme « nom
(perso) ». Un effet dont l'identifiant a disparu est remplacé par le fondu
(`effet_fenetre = "perso:<id>"` dans `config.toml`).
* **Créer** : **RustPiz Studio** (`rustpiz-studio-vX.Y.Z-windows-x64.exe`) est un
éditeur séparé, qui n'alourdit pas RustPiz et se lance sans lui : timeline
avec images clés, aperçu des transformations, éditeur de shader avec
vérification, enregistrement `.rpfx` et installation directe dans RustPiz.
Guide : [docs/studio.md](docs/studio.md).
* **Format et exemples** : [docs/format-rpfx.md](docs/format-rpfx.md) décrit le
format ; trois exemples prêts à importer sont dans
[exemples-effets/](exemples-effets/) (Rebond, Vague, Dissolution).

Un `.rpfx` ne contient aucun code exécutable, seulement des données et un pixel
shader exécuté par le GPU ; il est entièrement revalidé à chaque chargement.
N'installez que des effets dont vous acceptez l'auteur. Limites : l'aperçu de
Studio est approximatif et ne rend pas les shaders ; les particules ne sont pas
encore prises en charge.

## Barre des tâches et miniatures

Ces deux fonctions sont **désactivées par défaut**
et se règlent dans les sections *Barre des tâches* et *Miniatures*.

|Réglage|Action|
|-|-|
|**Activer la barre des tâches**|Applique un thème à la barre des tâches de Windows 11|
|**Thème de la barre des tâches**|Liste de 54 thèmes (Surface par défaut)|
|**Activer les miniatures personnalisées**|Agrandit les aperçus de la barre des tâches|
|**Taille des miniatures**|Curseur de 100 % à 300 %|

Fonctionnement : au premier usage, une DLL embarquée dans l'exécutable est
extraite dans `%LOCALAPPDATA%\RustPiz\runtime\` puis chargée dans
`explorer.exe` ; les thèmes passent par l'interface XAML de la barre et la taille
des miniatures par des correctifs en mémoire (rien n'est écrit dans les fichiers
de Windows). Tant que les deux interrupteurs sont éteints, rien n'est injecté.
La taille des miniatures nécessite Windows 11 build 26100 ou plus ; le fichier
de symboles de Microsoft est alors téléchargé une fois. La désactivation, la
fermeture de RustPiz ou de la session retirent thèmes et correctifs ; la DLL
reste chargée mais inerte dans `explorer.exe` jusqu'à son redémarrage.

> 💡 **Après une mise à jour de RustPiz**, si le thème n'est pas appliqué (erreur
> `AdviseVisualTreeChange` / `E_UNEXPECTED` dans le journal), **redémarrez
> l'Explorateur** (Gestionnaire des tâches → *Explorateur Windows* →
> *Redémarrer*) en laissant RustPiz lancé : la DLL de l'ancienne version, restée
> dans `explorer.exe`, est alors déchargée et le thème est réappliqué.

Limites : un seul outil à la fois peut modifier l'interface de la barre (quittez
Windhawk, TranslucentTB, ExplorerBlurMica…) ; Smart App Control ou
WDAC peuvent bloquer la DLL non signée ; certains thèmes « verre » sont des
approximations et six familles chargent des images depuis Internet.

## Options et À propos

### Section « Options »

|Réglage|Description|
|-|-|
|**Mode de couleur**|**Mode sombre**, **Mode clair** ou **Mode du système** (par défaut : suit le mode des applications de Windows, même pendant que la fenêtre est ouverte). Le choix est appliqué avec **Tester** ou **Valider** ; le thème ne concerne que la fenêtre de paramètres|
|**Couleur d'accentuation**|Couleur des boutons, interrupteurs, curseurs, case à cocher, éléments actifs du menu et liens de la fenêtre de paramètres. Sélecteur intégré : **roue des couleurs** (teinte / saturation) avec barre de luminosité, champ pour **taper le code hexadécimal** (`#RRGGBB`, `RGB`, `#` facultatif), **favoris** (12 au plus : « Ajouter aux favoris », « Retirer des favoris », ou `Suppr` sur un favori) et bouton **Réinitialiser** (couleur du thème : #4CC2FF en sombre, #0078D4 en clair). Appliquée avec **Tester** (temporairement) ou **Valider** (enregistrée) ; **Fermer** après un test revient à la couleur enregistrée. Le texte posé sur l'accent est noir ou blanc selon le contraste, et la fenêtre peut afficher une variante légèrement ajustée de la couleur choisie pour rester lisible|
|**Langue**|**Automatique (Windows)** (par défaut) ou l'une des [langues disponibles](#langues). Appliquée par **Valider**|
|**Lancer au démarrage**|Case à cocher qui inscrit RustPiz au démarrage de Windows pour le compte courant, ou retire cette inscription. Appliquée par **Valider**, puis vérifiée à chaque lancement tant qu'elle est enregistrée (voir ci-dessous). À ne pas confondre avec **Activer la transparence au démarrage** (section Transparence)|

### Lancer au démarrage

Ce réglage agit à deux moments : quand vous cliquez sur **Valider**, et **à
chaque lancement** de RustPiz. **Tester** et **Fermer** n'ont aucun effet sur
lui. À l'ouverture de la fenêtre, la case reflète l'état **réel** de Windows
(registre) : elle est cochée seulement si l'entrée de démarrage pointe vers
`C:\scripts\RustPiz.exe` et n'est pas désactivée. Si le registre est illisible,
la case reprend la valeur de `config.toml`.

> ⚠️ **ATTENTION : tant que l'option est enregistrée
> (`lancer_au_demarrage = true`), le simple fait de lancer un RustPiz situé
> ailleurs** que `C:\scripts\RustPiz.exe`, **MÊME PLUS ANCIEN**, **remplace le
> RustPiz installé puis supprime l'exécutable lancé**. Aucune version n'est
> comparée et aucune confirmation n'est demandée avant la copie. Il en va de même
> pour un **Valider**, case cochée, depuis cet exécutable, même pour changer un
> tout autre réglage. Cela vaut aussi pour une option `true` héritée de la
> v0.7.0, où elle était seulement mémorisée.

#### Vérification à chaque lancement

Les tests sont faits dans cet ordre :

1. `config.toml` contient-il `lancer_au_demarrage = true` ? Sinon (ou si le
   fichier est absent ou invalide), **rien n'est fait** ;
2. l'exécutable lancé est-il `C:\scripts\RustPiz.exe` ? Sinon, **installation** :
   copie dans `C:\scripts` (le fichier de ce nom est remplacé), entrée de
   démarrage `Run`, message, relance depuis `C:\scripts`, puis suppression de
   l'exécutable lancé (les étapes et les précautions sont celles décrites
   ci-dessous pour **Valider**, sauf la réactivation du démarrage). Par
   précaution contre les boucles, une instance issue de cette relance
   n'installe jamais ;
3. si l'exécutable est bien celui de `C:\scripts` : l'entrée `Run` est
   **ajoutée** si elle est absente, **corrigée** si elle est fausse ; si elle est
   correcte, rien n'est écrit.

Pour **mettre à jour à la main** : **quittez** RustPiz, puis lancez le nouvel
exécutable. Si RustPiz tourne déjà, le second lancement ne fait rien. La
[mise à jour proposée au démarrage](#mises-à-jour) suit ses propres règles
(elle refuse notamment de remplacer une version plus récente).

**Démarrage désactivé dans le Gestionnaire des tâches** (ou les Paramètres de
Windows) : au lancement, ce choix est **respecté** (RustPiz ne modifie pas cet
état, même quand il installe ou écrit l'entrée `Run`). Dans les paramètres, la
case apparaît alors **décochée** : cocher puis **Valider** réactive le
démarrage ; **Valider sans la recocher** retire l'entrée de démarrage (et le
choix de désactivation) et enregistre `lancer_au_demarrage = false` (seule
exception, si l'entrée `Run` est absente : voir plus bas).

**En cas d'échec au lancement**, un message l'explique (détails dans
`journal.log`), RustPiz continue de fonctionner, `config.toml` n'est pas modifié :
l'option reste enregistrée et un **nouvel essai** a lieu au prochain lancement
avec l'option enregistrée. Un nouvel essai d'installation suppose de relancer un
exécutable situé hors de `C:\scripts` : si Windows démarre l'ancien exécutable de
`C:\scripts`, la copie du nouveau n'est pas retentée.

#### À la validation

**Case cochée, RustPiz lancé depuis un autre emplacement.** À la validation :

1. le dossier `C:\scripts` est créé si nécessaire, puis l'exécutable en cours y
est copié sous le nom `RustPiz.exe` (copie vérifiée ; un fichier existant de ce
nom est **remplacé**) ;
2. une entrée `RustPiz` est écrite pour le compte courant dans
`HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (et réactivée si elle
avait été désactivée) ;
3. un message annonce la relance ; après **OK**, RustPiz est lancé depuis
`C:\scripts` et l'instance en cours se ferme ;
4. la nouvelle instance **supprime définitivement l'exécutable d'origine** (sans
passer par la corbeille). Il est conservé si la suppression n'est pas sûre ou
échoue (par exemple : contenu modifié entre-temps, lien, ancienne instance pas
terminée, icône non créée au premier essai) ; une notification indique le
résultat.

**Case cochée, RustPiz déjà lancé depuis `C:\scripts\RustPiz.exe`.** Seule
l'entrée de démarrage est créée, corrigée ou réactivée : rien n'est copié,
relancé ni supprimé.

**Case décochée puis Valider.** Seule l'entrée de démarrage est retirée (avec son
état activé / désactivé), même si vous n'avez pas touché à la case, et
`lancer_au_demarrage = false` est enregistré. L'exécutable, y compris celui de
`C:\scripts`, n'est pas supprimé. **Seule exception**, qui préserve un nouvel
essai en attente : si vous **n'avez pas touché** à la case, qu'elle est
décochée, que `config.toml` contient `lancer_au_demarrage = true` et que l'entrée
`Run` est **absente** (par exemple après un échec au lancement), **Valider** ne
touche pas au registre et garde l'option enregistrée. Pour annuler ce nouvel
essai : cochez puis décochez la case, puis cliquez sur **Valider**.

**En cas d'échec à la validation**, un message l'explique (détails dans
`journal.log`), RustPiz continue de fonctionner et l'exécutable en cours est
conservé. Les autres
réglages restent enregistrés et appliqués, sauf l'effet DWM différé, qui n'est
pas programmé. Si l'installation ou le registre échoue, la fenêtre reste ouverte
et la case reprend l'état réel de Windows ; selon l'étape en échec, la copie peut
déjà se trouver dans `C:\scripts`. Si seul le lancement depuis `C:\scripts`
échoue (la fenêtre est alors déjà fermée), la copie et l'entrée de démarrage
restent en place : si le blocage persiste, il se reproduira à la prochaine
session. Exemples de refus :

* `C:\scripts` est un lien ou une jonction, ou n'est pas un dossier ;
* `C:\scripts\RustPiz.exe` est un dossier ou un lien ;
* ce fichier est en cours d'utilisation (par exemple par RustPiz dans une autre
session Windows) ou protégé en écriture ;
* il est en lecture seule et possède d'autres noms (liens durs). Dans le cas
ordinaire, RustPiz retire lui-même l'attribut « Lecture seule ».

#### Avertissement sur le dossier `C:\scripts`

> ⚠️ **Sécurité.** Un dossier créé directement sous `C:\`, comme `C:\scripts`,
> hérite de droits qui peuvent permettre aux **autres comptes locaux** de
> modifier son contenu. Ils pourraient alors **remplacer l'exécutable** que vous
> lancez (notamment à l'ouverture de **votre** session). Ils pourraient peut-être
> aussi y **déposer une DLL** que Windows chargerait avec lui (hypothèse non
> vérifiée). RustPiz ne modifie pas les droits de ce dossier.
>
> **Le risque ne concerne plus seulement l'option « Lancer au démarrage » : toute
> mise à jour acceptée installe RustPiz dans ce dossier.** Sur un PC à plusieurs
> comptes, vérifiez et restreignez les droits de `C:\scripts` (Propriétés →
> Sécurité) avant d'utiliser l'option ou d'accepter une mise à jour, ou
> désactivez la vérification des mises à jour.
>
> La copie faite par « Lancer au démarrage » conserve la marque « téléchargé
> d'Internet » (`Zone.Identifier`) de l'exécutable d'origine quand il en a une,
> et RustPiz ne la retire pas. Windows (SmartScreen, Smart App Control) pourrait
> donc afficher un avertissement ou bloquer le lancement (comportement non
> vérifié). Le cas des fichiers installés par la mise à jour est différent (voir
> [Sécurité des mises à jour](#sécurité-des-mises-à-jour)).

### Section « À propos »

Elle affiche le logo, la version, la licence et le copyright, un lien
**Journal des modifications** (ouvre [CHANGELOG.md](CHANGELOG.md) dans votre
éditeur de texte), puis
l'**emplacement de l'exécutable** en cours (chemin complet, sur plusieurs lignes
si nécessaire) avec le lien **Copier le chemin**, qui le place dans le
presse-papiers. Des liens vers le dépôt GitHub et le texte de la GPL-3 s'ouvrent
dans le navigateur par défaut.

## Langues

À partir de la v0.12.0, RustPiz est disponible en **français** et en
**anglais**. Par défaut il suit la langue de Windows, et utilise l'anglais si
elle n'est pas disponible. Le choix se fait dans **Paramètres > Options**, ou
avec la clé `langue` de `config.toml` (`"auto"`, `"fr"`, `"en"`…, avant la ligne
`[raccourcis]`). `journal.log` et le journal des modifications restent en
français, comme certains détails techniques et RustPiz Studio.

### Mises à jour des traductions

Au démarrage, RustPiz compare ses fichiers de langue à ceux du dossier
[`langues/`](langues) de ce dépôt et télécharge ceux qui ont changé dans
`%APPDATA%\RustPiz\langues\` : une traduction corrigée ou ajoutée arrive sans
nouvelle version. Elle est prise en compte au démarrage suivant (ou avec
**Recharger la configuration**). Le réglage `verifier_mises_a_jour = false`
désactive aussi ce téléchargement.

Un fichier de ce dossier portant le nom d'une langue publiée est remplacé par
celui du dépôt.

### Ajouter une langue

L'anglais est la référence.

1. Copiez [`langues/en.json`](langues/en.json) sous le code de la langue :
   `de.json`, `es.json`, `pt-BR.json`…
2. Traduisez les **valeurs** seulement. Gardez les clés et les variables entre
   accolades (`{version}`, `{detail}`…) telles quelles.
3. Écrivez dans `langue.nom` le nom de la langue dans cette langue
   (`Deutsch`, `Español`…).
4. Pour l'essayer, placez le fichier dans `%APPDATA%\RustPiz\langues\`, puis
   redémarrez RustPiz et choisissez la langue dans les Options.
5. Vérifiez-le, puis ouvrez une demande de fusion (*pull request*) :

```bash
python3 -I outils/verifier_langues.py
```

Ce contrôle vérifie que le JSON est valide, qu'aucune clé ne manque et que les
variables sont les mêmes qu'en anglais. Il est relancé
automatiquement sur chaque demande de fusion. La traduction est ensuite relue
avant d'être acceptée. Un petit drapeau accompagne le français,
l'anglais, l'allemand, l'espagnol, l'italien, le néerlandais, le polonais et le
portugais ; les autres langues s'affichent sans drapeau.

## Configuration (`%APPDATA%\RustPiz\config.toml`)

Tous les réglages de la fenêtre de paramètres sont enregistrés dans ce fichier.
Vous pouvez aussi l'éditer à la main (puis **Recharger la configuration** dans
le menu de l'icône, ou redémarrer).

```toml
opacite_defaut = 80            # opacité en % (10 = très transparent, 100 = opaque)
activer_au_demarrage = true
logiciels_transparents = ["explorer.exe"] # logiciels rendus transparents
effet_fenetre = "zoom"         # animation d'ouverture/fermeture ("perso:<id>" = effet personnalisé installé)
effet_ouverture = false
effet_fermeture = false
jelly_actif = false            # effet Jelly au déplacement des fenêtres
jelly_puissance = 50           # 0 à 100
barre_active = false          # thème de la barre des tâches
barre_theme = "surface"       # identifiant du thème (section « Barre des tâches »)
miniatures_actives = false     # miniatures personnalisées
miniatures_taille = 150        # 100 à 300 (%)
mode_couleur = "systeme"       # fenêtre de paramètres : sombre | clair | systeme
couleur_accent = ""            # accent de la fenêtre de paramètres : "#RRGGBB" ; vide = couleur du thème
couleurs_favorites = []        # favoris du sélecteur, ex. ["#FF2AA0", "#1AFFA6"] (12 au plus)
lancer_au_demarrage = false    # true : vérifié à chaque lancement, peut installer dans C:\scripts (voir « Lancer au démarrage ») ;
                               # repasser à false à la main ne retire pas une entrée de démarrage existante
# verifier_mises_a_jour = false  # retirer le « # » : plus de vérification des mises à jour (défaut : true)

# Exclusions : à placer AVANT [raccourcis]. Une liste écrite ici REMPLACE la
# liste par défaut.
# exclusions_classes = [ ... ]   # classes de fenêtres jamais modifiées
# exclusions_processus = [ ... ] # processus jamais modifiés (ex. "monjeu.exe")

[raccourcis]
bascule = "Ctrl+Alt+T"         # format : Ctrl/Alt/Shift/Win + touche
augmenter = "Ctrl+Alt+Haut"
diminuer = "Ctrl+Alt+Bas"

# Profils automatiques (appliqués aux nouvelles fenêtres dès leur affichage) :
[[profils]]
nom = "Explorateur Mica"
processus = "explorer.exe"     # critères : processus, classe, titre_contient
classe = "CabinetWClass"
effet_dwm = "mica"             # aucun | mica | micaalt | acrylique | verre

[[profils]]
nom = "Bloc-notes translucide"
processus = "notepad.exe"
opacite = 85
```

> **Fichiers créés par la v0.8.1 ou antérieure :** les listes d'exclusions y
> sont placées sous `[raccourcis]`, et ces versions les ignorent. Depuis la
> v0.8.2, leurs entrées sont lues et **ajoutées** aux listes en vigueur (sans
> modifier le fichier). Retirer une entrée d'une liste placée à cet endroit ne
> retire pas une exclusion par défaut : pour cela, déplacez la liste avant
> `[raccourcis]`.

> Le dossier de configuration est `%APPDATA%\RustPiz`. 

## Journalisation

Les événements et erreurs sont consignés dans `%APPDATA%\RustPiz\journal.log`
(y compris la version de Windows détectée). En cas de comportement inattendu,
c'est le premier fichier à consulter. Il contient le processus, la classe et le
début du titre des fenêtres concernées par les animations, ainsi que le chemin de
l'exécutable (qui peut contenir le nom de votre compte Windows) : relisez-le avant
de le partager.

## Limitations connues

* Certaines applications modernes (WinUI 3, Electron avec accélération GPU)
peuvent afficher des artefacts avec `WS_EX_LAYERED` ou ignorer les effets DWM.
* L'effet « Verre » sur une fenêtre qui gère déjà ses marges DWM peut produire
des rendus inattendus ; « Aucun » restaure l'état d'origine.
* Si le processus est tué brutalement (gestionnaire des tâches), les fenêtres
modifiées ne peuvent pas être restaurées automatiquement ; fermer puis rouvrir
la fenêtre concernée suffit. La fermeture de session Windows, elle, est gérée.

## Compilation (pour les développeurs)

Le développement se fait sous Linux avec cross-compilation MinGW ; la cible par
défaut est `x86_64-pc-windows-gnu` (voir `.cargo/config.toml`).

```bash
cargo check
cargo build --release
```

L'exécutable est généré dans
`target/x86_64-pc-windows-gnu/release/rustpiz.exe`. L'éditeur d'effets est un
exécutable séparé (hors du build par défaut) :

```bash
cargo build --release -p rustpiz-studio
```

Le format `.rpfx` est géré par la bibliothèque pure `crates/rustpiz-rpfx`,
testable sous Linux : `cargo test -p rustpiz-rpfx --target x86_64-unknown-linux-gnu`.

## Publier une version

Poussez le dossier `langues/` sur `main` avant la release, ou en même temps :
RustPiz remplace ses textes embarqués par ceux de ce dossier. Pour retirer une
mauvaise traduction, corrigez le fichier au lieu de le supprimer, un fichier
déjà téléchargé restant chez les utilisateurs.

La mise à jour automatique n'accepte qu'une release qui respecte toutes ces
règles.

1. Mettre la **même version** `X.Y.Z` dans `Cargo.toml` et dans
`assets/app.manifest` (`X.Y.Z.0`) : sinon le build échoue. La ressource de
version de l'exécutable est générée à partir de `Cargo.toml`. Ajouter dans
`CHANGELOG.md` la section de cette version et remplacer « non publiée » par la
date **avant** de construire (le journal est embarqué dans l'exécutable).
2. `cargo build --release`, puis copier l'exécutable sous le nom
**obligatoire** `rustpiz-vX.Y.Z-windows-x64.exe`.
3. Créer la release avec l'étiquette `vX.Y.Z`, ni brouillon ni préversion, avec
un seul fichier de ce nom (d'autres fichiers peuvent l'accompagner, comme
`rustpiz-studio-vX.Y.Z-windows-x64.exe` : la mise à jour retient celui qui porte
le nom exact), et la marquer **Latest**.
4. Vérifier que le `digest` affiché par
`gh release view vX.Y.Z --json assets` vaut `sha256:` suivi du résultat de
`sha256sum rustpiz-vX.Y.Z-windows-x64.exe`. Sans `digest`, la release est
refusée.

À respecter ensuite :

* **ne jamais remplacer** le fichier d'une release publiée (publier une nouvelle
version) ;
* **ne jamais marquer Latest** une version inférieure à la précédente ;
* il est recommandé d'activer les **releases immuables** du dépôt ;
* les releases **0.7.2 et antérieures** ne sont pas installables par la mise à
jour (elles n'ont pas de ressource de version) ;
* **ne jamais publier un build de test** (exécutable construit avec un numéro de
version factice pour essayer la mise à jour).

## Licence

**GPL-3.0-only** depuis la v0.6.0 (les versions précédentes restent sous MIT).
Les fonctions Barre des tâches et Miniatures et les thèmes dérivent du
Windhawk Styler, publié sous GPL-3.0 : voir `LICENSE` et
`crates/LICENSE-GPL3-NOTICE.md`.

