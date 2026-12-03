# RustPiz Studio : guide

RustPiz Studio est l'éditeur des effets personnalisés d'ouverture et de
fermeture de fenêtres de RustPiz (paquets `.rpfx`, voir
[format-rpfx.md](format-rpfx.md)). C'est une application Windows native
séparée (`rustpiz-studio.exe`), sous la même licence que RustPiz
(GPL-3.0-only). Version 0.1.0.

> État : essayée sous Windows 11 et validée par l'utilisateur.

## Installation et lancement

- Aucune installation : copier `rustpiz-studio-v0.1.0-windows-x64.exe` où
  l'on veut et le lancer. Windows 11 x64, aucune dépendance (.NET inutile).
- Ouvrir un fichier : menu **Fichier > Ouvrir** (Ctrl+O), glisser-déposer
  d'UN fichier `.rpfx` sur la fenêtre, ou passer le chemin en argument
  (« Ouvrir avec… » dans l'Explorateur).
- Plusieurs fenêtres de Studio peuvent être ouvertes en même temps (une
  par effet). Si deux fenêtres enregistrent le même fichier, la dernière
  l'emporte (l'écriture est atomique : le fichier n'est jamais à moitié
  écrit).
- RustPiz n'a pas besoin de tourner pendant l'édition.

## La fenêtre

- **Aperçu** (en haut à gauche) : une fenêtre factice animée par l'effet.
- **Transport** (sous l'aperçu) : Lecture / Pause, Boucle, Sens
  (fermeture ou ouverture), Vitesse, champs **Temps** et **Valeur** de
  l'image clé choisie (Entrée ou « Appliquer » pour valider, Échap pour
  rétablir).
- **Timeline** (en bas) : une piste par propriété animée (décalage X/Y,
  échelle, rotation, opacité, flou, paramètres p0 à p7 du shader).
- **Panneau de droite**, deux onglets : **Métadonnées** (identifiant, nom,
  auteur, version, description, durée, unité, courbe, centre, marge…) et
  **Shader**.
- **Barre d'état** : dernier message et nombre de problèmes du document.

Le thème clair ou sombre de Windows est suivi (à chaud), ainsi que la
couleur d'accentuation choisie dans les Paramètres de RustPiz
(`couleur_accent`, lue au démarrage seulement ; Studio n'écrit jamais
dans `config.toml`). La fenêtre est redimensionnable et s'adapte au DPI
de chaque écran.

## Premier effet, pas à pas

1. **Fichier > Nouveau > Effet vide (fondu)** (Ctrl+N). Les autres modèles :
   « Exemple : Rebond » (sans shader), « Exemple : Vague (shader) »,
   « Exemple : Dissolution (shader) », « Shader vierge (gabarit HLSL) ».
2. Onglet **Métadonnées** : donner un **identifiant** (minuscules, chiffres,
   `_` et `-`, 32 caractères au plus ; c'est le nom du fichier installé),
   un **nom** (affiché dans RustPiz), l'auteur, la durée. Chaque champ est
   vérifié pendant la frappe : un cadre rouge et un message sous le champ
   indiquent le problème ; la liste des problèmes est en haut du panneau.
3. **Ajouter une piste** : Édition > Ajouter une piste (ou clic droit dans
   la timeline), par exemple « Échelle ».
4. **Ajouter des images clés** : double-clic sur la piste, ou placer la
   tête de lecture et Entrée (timeline active) / Édition > Ajouter une
   image clé à la tête de lecture.
5. **Régler** : glisser une image clé (temps et valeur ; Maj = un seul axe,
   Échap = annuler le glisser), ou saisir Temps / Valeur sous l'aperçu.
   Interpolation de l'image clé : Édition > Interpolation, ou clic droit.
6. **Lire** : Espace (aperçu ou timeline actifs) ou le bouton Lecture.
   La timeline décrit toujours la **fermeture** ; « Sens : Ouverture » la
   joue à l'envers, comme RustPiz.
7. **Enregistrer** (Ctrl+S, Ctrl+Maj+S pour « Enregistrer sous ») : un
   `.rpfx` n'est écrit que si le document est valide. Le titre de la
   fenêtre porte `*` tant que des modifications ne sont pas enregistrées ;
   fermer, ouvrir un autre fichier, créer un document ou fermer la session
   Windows demande confirmation.
8. **Fichier > Installer dans RustPiz…** (voir plus bas).

## Shader (facultatif)

Onglet **Shader** : « Ajouter un shader » insère un gabarit HLSL commenté
(« Retirer le shader » le supprime ; Annuler le rétablit). Dans l'éditeur,
Tab insère une tabulation ; pour quitter l'éditeur au clavier, Ctrl+Tab
(comportement standard des zones de texte multilignes de Windows) ou un clic. Taille
limitée à 32 Ko comme dans RustPiz.

**Vérifier** applique exactement les contrôles de RustPiz :

1. le vérificateur lexical (pas de `#`, boucles `[unroll(N)]` seulement,
   pas de ressources, 16 fonctions au plus…), qui donne le PREMIER problème
   trouvé avec sa ligne ;
2. puis la compilation de contrôle par `d3dcompiler_47.dll` (chargée depuis
   `System32`), dans un fil séparé limité à 3 secondes. L'interface reste
   utilisable pendant ce temps.

Les erreurs et avertissements s'affichent dans la liste « Diagnostics » ;
double-clic (ou Entrée) sur une ligne place le curseur à l'endroit
indiqué. Une modification du shader marque la liste comme périmée.
Le shader lit les paramètres `p0` à `p7` animés par les pistes du même nom
(voir [format-rpfx.md](format-rpfx.md)).

## Installer dans RustPiz

**Fichier > Installer dans RustPiz…** :

- vérifie le document, et, s'il a un shader, refait la vérification et la
  compilation de contrôle ;
- écrit `%APPDATA%\RustPiz\effets\<identifiant>.rpfx` (dossiers créés si
  besoin ; un lien ou une jonction à la place du dossier est refusé) ;
- demande confirmation si un effet de même identifiant existe déjà (sa
  version est affichée) ; refuse si le dossier contient déjà 64 effets
  (limite de RustPiz) ;
- écrit de façon atomique (fichier temporaire, synchronisation sur disque,
  remplacement).

RustPiz ne relit le dossier des effets **qu'à son démarrage et par
« Recharger la configuration »** (menu de l'icône) : après une
installation, utiliser l'une des deux, puis choisir l'effet dans
Paramètres > Effets Ouverture/Fermeture, où il apparaît comme
« <nom> (perso) ». L'import depuis RustPiz (bouton « Importer un
effet… ») reste possible avec un fichier enregistré.

## Raccourcis

| Touche | Action |
| --- | --- |
| Ctrl+N | Nouveau (effet vide) |
| Ctrl+O | Ouvrir |
| Ctrl+S / Ctrl+Maj+S | Enregistrer / Enregistrer sous |
| Ctrl+Z | Annuler (le menu nomme l'action) |
| Ctrl+Y ou Ctrl+Maj+Z | Rétablir |
| F1 | À propos |
| Espace | Lecture / Pause (aperçu ou timeline actifs) |
| Suppr | Supprimer l'image clé choisie (timeline active) |
| Tab / Maj+Tab | Contrôle suivant / précédent (Ctrl+Tab dans l'éditeur de shader) |

Dans la timeline : flèches = image clé voisine (Haut/Bas : piste voisine),
Début/Fin ; Ctrl+Gauche/Droite = temps ±1 ms (Maj : ±10 ms) ;
Ctrl+Haut/Bas = valeur ± un pas (Maj : ×10) ; Entrée = ajouter une image
clé à la tête de lecture ; + / - / 0 = zoom avant, arrière, toute la
durée ; Maj+F10 ou touche Menu = menu contextuel. Souris : molette =
pistes, Ctrl+molette = zoom, Maj+molette = temps, bouton du milieu =
défiler.

Dans l'aperçu : Gauche/Droite = ±10 ms (Maj : ±50 ms), Début/Fin.

Espace et Suppr ne sont pas des raccourcis globaux : dans un champ de
texte, ils gardent leur rôle habituel.

## Limites (honnêtes)

- **L'aperçu est approximatif** (un bandeau le rappelle) : la fenêtre est
  factice (800 × 520 px mis à l'échelle) ; le **shader n'est jamais
  exécuté** dans Studio (un effet à shader ne montre que ses pistes
  standard : décalage, échelle, rotation, opacité, flou) ; le flou est
  approché ; ni ombre, ni contenu réel, ni composition DWM. Le rendu réel
  (DirectComposition sans shader, Direct3D avec shader) se voit dans
  RustPiz après installation.
- Le vérificateur lexical signale un seul problème à la fois, avec sa
  ligne mais sans colonne ; les messages du compilateur ont ligne et
  colonne.
- Dans l'éditeur de shader, Ctrl+Z annule la dernière série de frappes
  enregistrée dans l'historique de Studio (pas caractère par caractère).
- La barre de menus reste claire en thème sombre (menus natifs Windows).
- Pas de particules (réservées par le format, refusées par RustPiz).
- Glisser-déposer : un seul fichier `.rpfx` à la fois ; depuis un
  Explorateur non élevé vers un Studio lancé en administrateur, Windows
  peut bloquer le dépôt.

## Choix de conception

- **Instances multiples** autorisées (pas de mutex), voir plus haut.
- **Aucun fichier journal** : Studio n'écrit que les fichiers demandés
  (enregistrement, installation). Les erreurs sont affichées dans la barre
  d'état ou une boîte de message. En cas d'erreur interne, une boîte
  indique seulement le fichier source et la ligne du programme (jamais de
  chemin ni de contenu de l'utilisateur), puis Studio se ferme ; les
  fichiers déjà enregistrés ne sont pas touchés.
- Fichiers lus bornés : un `.rpfx` plus gros que la limite du format est
  refusé avant lecture.
