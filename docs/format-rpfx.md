# Format `.rpfx` : effets d'ouverture/fermeture personnalisés (format 1)

Un fichier `.rpfx` décrit un effet d'animation de fenêtre pour RustPiz (v0.9.0 et suivantes). C'est une archive ZIP standard contenant un manifeste TOML (`effet.toml`), éventuellement un shader HLSL (`shader.hlsl`) et des fichiers annexes. Il existe deux types d'effets :

- **sans shader** (« composition ») : RustPiz anime l'image de la fenêtre (décalage, échelle, rotation, opacité, flou) à partir de pistes d'images clés, entièrement sur le compositeur du système ;
- **avec shader** : un pixel shader HLSL écrit par l'auteur calcule chaque pixel ; les mêmes pistes (sauf le flou) animent des transformations et jusqu'à 8 paramètres `p0` à `p7` transmis au shader.

Exemples complets : dossier `exemples-effets/` (`rebond`, `vague`, `dissolution`).

## 1. Le fichier

| Élément | Règle |
| --- | --- |
| Taille du fichier | 1 048 576 octets (1 Mio) au plus |
| Archive | ZIP classique : un seul disque, pas de ZIP64, pas de chiffrement |
| Méthodes de compression | 0 (stocké) ou 8 (deflate) uniquement |
| Nombre d'entrées | 8 au plus |
| Total décompressé | 655 360 octets (640 Kio) au plus |
| Ratio de compression | 200 au plus pour une entrée de plus de 4096 octets |

Entrées autorisées (à la racine, aucun dossier ni sous-dossier ; toute autre entrée refuse le paquet) :

| Nom | Taille décompressée maximale | Rôle |
| --- | --- | --- |
| `effet.toml` | 65 536 octets | Manifeste (obligatoire, UTF-8) |
| `shader.hlsl` | 32 768 octets | Shader (optionnel, ASCII) |
| `apercu.png` | 524 288 octets | Aperçu (optionnel, doit commencer par la signature PNG ; jamais décodé par RustPiz) |
| `LISEZMOI.txt` | 16 384 octets | Texte libre (optionnel, ignoré) |

Autres refus : noms de plus de 64 caractères ou contenant `/`, `\`, `:`, `..` ; doublons ; liens symboliques ; champ « extra » de plus de 1024 octets ou contenant ZIP64 ; commentaire de plus de 1024 octets ; en-tête local incohérent avec le répertoire central ; données qui se chevauchent ; taille déclarée mensongère ; CRC32 faux.

**Compresser les fichiers, pas le dossier.** Une archive qui contient `monefet/effet.toml` est refusée : sélectionnez `effet.toml` et `shader.hlsl` eux-mêmes puis compressez-les. Sous Linux : `zip -9 -X mon-effet.rpfx effet.toml shader.hlsl`. Le script `exemples-effets/construire.py` produit un ZIP reproductible (dates fixées à 1980-01-01).

## 2. Le manifeste `effet.toml`

Toute clé inconnue est refusée (le manifeste est strict).

### Champs généraux

| Clé | Type | Obligatoire | Règle |
| --- | --- | --- | --- |
| `format` | entier | oui | `1`. Une valeur supérieure est refusée avec le message « format plus récent : mettez RustPiz à jour » |
| `id` | texte | oui | `^[a-z][a-z0-9_-]{0,31}$` ; un nom réservé de Windows (`con`, `prn`, `aux`, `nul`, `com1` à `com9`, `lpt1` à `lpt9`) est refusé. Le fichier installé s'appelle `<id>.rpfx` |
| `nom` | texte | oui | 1 à 40 caractères, sans caractère de contrôle ni caractère invisible (voir ci-dessous) |
| `auteur` | texte | oui | 1 à 60 caractères, mêmes interdits que `nom` |
| `version` | texte | oui | `X.Y.Z`, chaque nombre de 0 à 9999 |
| `licence` | texte | oui | 1 à 40 caractères parmi lettres ASCII, chiffres, espace et `. + ( ) -` |
| `description` | texte | non | 300 caractères et 8 lignes au plus ; seul caractère de contrôle permis : le saut de ligne ; pas de caractère invisible |
| `duree_ms` | entier | oui | 100 à 2000 (millisecondes) |
| `temps` | texte | non | `"normalise"` (défaut : `t` de 0 à 1) ou `"ms"` (`t` en millisecondes, de 0 à `duree_ms`) |
| `centre` | `[x, y]` | non | Centre de l'échelle et de la rotation, fractions de la largeur et de la hauteur de la fenêtre, de 0 à 1 (défaut `[0.5, 0.5]`) |
| `marge` | nombre | non, **shader seulement** | 0 à 0.25 : bande transparente ajoutée autour de la fenêtre, en fraction du plus petit côté, plafonnée à 240 px (défaut 0). Utile quand le shader déborde de la fenêtre. Sans shader, la marge est calculée par RustPiz (débordement des décalages, de l'agrandissement et de la rotation, plus 3 fois le flou maximal, plus 2 px), elle aussi plafonnée à 240 px : au-delà, l'image est coupée au bord de la zone de rendu |
| `courbe_progression` | texte | non, **shader seulement** | `lineaire` (défaut), `entree`, `sortie`, `entree_sortie` : courbe de la variable `progression` du shader |
| `[[particules]]` | | | Réservé : voir la section 9 |

Caractères invisibles refusés dans `nom`, `auteur`, `description` et `licence` : caractères de mise en forme Unicode (catégorie Cf : marques et isolats de direction du texte U+200E, U+200F, U+202A à U+202E, U+2066 à U+2069, caractères de largeur nulle U+200B à U+200D, U+2060, U+FEFF, trait d'union conditionnel U+00AD, étiquettes U+E0001 et U+E0020 à U+E007F, etc.) et séparateurs de ligne et de paragraphe U+2028 et U+2029. Les accents, emoji et l'espace insécable restent permis.

### Pistes d'animation

Une piste est une table `[pistes.<cible>]` avec une liste `images` d'images clés `{ t = .., v = .., interp = ".." }`.

| Cible | Unité | Plage de `v` | Remarques |
| --- | --- | --- | --- |
| `decalage_x` | fraction de la largeur de la fenêtre | -2 à 2 | |
| `decalage_y` | fraction de la hauteur de la fenêtre | -2 à 2 | |
| `echelle` | facteur | 0 à 4 | Uniforme ; exclusive avec `echelle_x`/`echelle_y` |
| `echelle_x`, `echelle_y` | facteur | 0 à 4 | |
| `rotation` | degrés | -720 à 720 | Positif = sens horaire |
| `opacite` | fraction | 0 à 1 | |
| `flou` | pixels | 0 à 50 | **Interdit avec un shader** |
| `p0` à `p7` | libre | -10000 à 10000 | **Shader obligatoire** ; lus par le shader |

Règles des images clés :

- 1 à 32 images par piste, 160 au total pour tout l'effet ; valeurs finies ;
- la première image est à `t = 0` et n'a pas d'`interp` ;
- les `t` sont strictement croissants, espacés d'au moins 2 ms ; le dernier `t` ne dépasse pas la fin (1 en mode normalisé, `duree_ms` en mode `ms`) ; la dernière valeur est tenue jusqu'à la fin ;
- `interp` (défaut `lineaire`) décrit le segment qui ARRIVE à cette image : `lineaire`, `palier` (la valeur précédente est tenue puis la nouvelle valeur apparaît d'un coup à cette image), `entree` (démarrage lent), `sortie` (arrivée lente), `entree_sortie` (les deux : 3u² - 2u³) ;
- **neutralité à t = 0** (tolérance 1e-3) : la fenêtre doit être intacte au début : décalages 0, échelles 1, rotation 0, opacité 1, flou 0. Les `p0` à `p7` n'ont pas de contrainte ;
- **sans shader** : au moins une piste standard, et état final invisible (opacité <= 0.01 ou une échelle <= 0.01). Avec shader, pas d'exigence de fin.

### Fermeture et ouverture

La chronologie décrit toujours la **fermeture** : à `t = 0` la fenêtre est intacte, à la fin elle a disparu. L'ouverture rejoue la même chronologie à l'envers. L'effet est le même dans les deux sens.

## 3. Le shader `shader.hlsl`

Le shader fournit **une seule fonction** :

```hlsl
float4 effet(float2 uv, float2 px)
```

- `uv` : coordonnées normalisées de la fenêtre (0 à 1) ; `px` : coordonnées en pixels de l'image de la fenêtre (marge exclue ; peut être négatif ou dépasser la taille dans la marge) ;
- le résultat est une couleur à alpha **prémultiplié** ;
- la fenêtre doit apparaître **intacte à `progression = 0`** et **transparente à `progression = 1`** (hors éventuel liseré décoratif) ; RustPiz multiplie le résultat par l'opacité de la piste `opacite`.

RustPiz fournit, devant votre code, le tampon de constantes, la texture de la fenêtre (`Texture2D image`) et son échantillonneur (`SamplerState ech`), ainsi que le point d'entrée. `image` et `ech` sont visibles depuis votre code (lecture seule, par exemple `image.Sample(ech, uv)`), mais préférez `lire` et `lire_transforme`, qui appliquent les coins arrondis et rendent transparent l'extérieur de la fenêtre. Le shader est compilé en `ps_4_0`.

### Variables disponibles (tampon de constantes, 112 octets)

| Variable | Type | Contenu |
| --- | --- | --- |
| `taille_cible` | `float2` | Taille de la zone de rendu (marge comprise), pixels |
| `taille_image` | `float2` | Taille de la fenêtre, pixels |
| `marge` | `float2` | Marge en pixels (X et Y) |
| `progression` | `float` | 0 = intacte, 1 = disparue (après `courbe_progression` ; temps inversé en ouverture) |
| `graine` | `float` | Nombre pseudo-aléatoire 0 <= graine < 1 |
| `rayon` | `float` | Rayon des coins arrondis (pixels) |
| `sens` | `float` | 0 = fermeture, 1 = ouverture (information) |
| `opacite` | `float` | Opacité globale (appliquée par RustPiz après votre fonction) |
| `tl_decalage` | `float2` | Décalage des pistes `decalage_x`/`decalage_y`, en pixels |
| `tl_echelle` | `float2` | Échelle des pistes (x, y) |
| `tl_centre` | `float2` | Centre de transformation, pixels de l'image |
| `tl_rotation` | `float` | Rotation en radians, positif = sens horaire |
| `tl_t` | `float` | Temps normalisé de FERMETURE (0 à 1 ; en ouverture : 1 - u) |
| `tl_p0` | `float4` | `p0` (x), `p1` (y), `p2` (z), `p3` (w) |
| `tl_p1` | `float4` | `p4` (x), `p5` (y), `p6` (z), `p7` (w) |

Les valeurs des pistes absentes sont neutres (décalage 0, échelle 1, rotation 0, `p` à 0).

### Fonctions fournies

| Fonction | Rôle |
| --- | --- |
| `float4 lire(float2 uv)` | Couleur prémultipliée de la fenêtre en `uv` (coins arrondis appliqués), transparente hors de [0, 1] |
| `float4 lire_transforme(float2 px)` | Comme `lire`, mais en `px` APRÈS application des pistes (décalage, rotation, échelle autour de `tl_centre`). Utilisez-la pour que les pistes standard agissent aussi dans un shader |
| `float masque_coins(float2 px)` | Masque des coins arrondis (0 à 1) |
| `float h21(float2 p)` | Hachage 2D, résultat dans [0, 1] |
| `float bruit(float2 p)` | Bruit de valeur lisse, [0, 1] |
| `float fbm(float2 p)` | Bruit fractal à 4 octaves, environ [0, 0.94] |
| `float remap(float x, float a, float b)` | Remise à l'échelle bornée de [a, b] vers [0, 1] |

### Interdits (vérifiés à l'import et à chaque chargement)

- tout caractère hors ASCII imprimable (accents compris, même dans les commentaires) ; tabulation et fins de ligne permises ;
- les caractères `#` (aucune directive de préprocesseur, aucun `#define`/`#include`), `"`, `'`, `\` et la séquence `??`, **même dans les commentaires** ;
- les mots `cbuffer`, `tbuffer`, `register`, `packoffset`, `groupshared`, `technique*`, `pass`, `interface`, `class`, `goto`, `while`, `do`, `ps_effet`, `vs_plein_ecran` ;
- toute déclaration de ressource : types commençant par `Texture`, `RWTexture`, `sampler`, `SamplerState`, `SamplerComparisonState`, types finissant par `Buffer` ;
- les attributs `[loop]`, `[fastopt]`, `[allow_uav_condition]` ;
- un retour chariot isolé (fins de ligne LF ou CRLF uniquement) ;
- un commentaire `/* */` collé au code : il ne doit toucher ni une lettre, un chiffre, `_` ou `.` (de chaque côté), ni du code des deux côtés à la fois. Écrivez `a /* x */ + b` et non `a/* x */+b` (selon le compilateur, un commentaire peut « recoller » deux jetons) ;
- parenthèses, crochets ou accolades non équilibrés, ou imbriqués sur plus de 32 niveaux ;
- plus d'une (ou aucune) définition de `float4 effet(`.

### Niveau global et fonctions

Au niveau global (hors de toute fonction), seuls sont permis :

- des définitions de fonctions (avec leur corps), **16 au plus en comptant `effet`** ;
- des structures `struct Nom { … };` sans fonction membre (et sans variable déclarée après l'accolade) ;
- des déclarations commençant par `static`, par exemple `static const float PI2 = 6.2831853;`.

Une variable globale sans `static` (même `const`) est refusée : HLSL la placerait dans un tampon de constantes implicite (`$Globals`) que RustPiz ne lie pas, et elle vaudrait 0. Les déclarations anticipées de fonctions (`float f(float x);`) sont refusées : une fonction ne peut appeler que des fonctions définies plus haut. Une fonction ne peut pas s'appeler elle-même ni appeler une fonction de même nom (surcharge) : pas de récursion.

Enfin, le code « déplié » (chaque boucle multipliée par son N, chaque appel d'une de vos fonctions remplacé par son corps) ne doit pas dépasser 65 536 jetons (mots, nombres, symboles) : cela interdit par exemple une chaîne de fonctions qui s'appellent chacune deux fois, dont le coût double à chaque niveau.

### Boucles et risque de blocage du GPU

Chaque `for` doit être immédiatement précédé de `[unroll(N)]` avec N entier de 1 à 64 ; au plus 16 boucles, somme des N <= 256. De plus :

- l'en-tête est exactement `for (int v = 0; v < L; v++)` : type `int` ou `uint`, départ à `0`, même variable dans les trois parties, comparaison `<` avec un entier littéral `L` au plus égal à N, incrément `v++`, `++v` ou `v += 1` ;
- le corps est un bloc entre accolades, sans `break` ni `continue`, et ne modifie pas la variable de boucle ;
- les boucles ne s'imbriquent pas, ni directement, ni par l'appel (dans une boucle) d'une fonction que vous avez écrite et qui contient une boucle. Attention : les fonctions du prélude RustPiz (`fbm`, `bruit`) contiennent elles-mêmes des boucles internes que le vérificateur ne compte pas ; évitez de les appeler à l'intérieur de vos propres boucles.

Exemple :

```hlsl
[unroll(4)] for (int k = 0; k < 4; k++)
{
    total += 0.25;
}
```

Attention : un shader trop coûteux peut bloquer le GPU (détection et réinitialisation du pilote, « TDR », écran noir bref, applications graphiques réinitialisées). Les bornes ci-dessus limitent le risque sans l'éliminer : le coût par pixel dépend de votre code (échantillonnages, bruits imbriqués). Testez sur un GPU modeste.

### Compilation

À l'import, le shader est composé avec l'environnement de RustPiz puis compilé (`ps_4_0`) dans un fil dédié. Refus si la compilation échoue (message du compilateur affiché), si le code compilé dépasse 65 536 octets, ou si la compilation n'est pas terminée après 3000 ms : l'import est alors refusé et la compilation abandonnée (elle continue en arrière-plan jusqu'à sa fin, son résultat est ignoré ; tant que deux compilations abandonnées tournent encore, les imports à shader sont refusés). Un effet à shader nécessite `d3dcompiler_47.dll` (présente sur Windows 11).

Dans `journal.log`, les messages du compilateur sont mis sur une seule ligne et tronqués à 300 caractères ; la boîte de refus de l'import affiche le message complet (2000 caractères au plus).

## 4. Sécurité

Un `.rpfx` ne contient aucun code exécutable : seulement des données et un shader pixel qui s'exécute dans le GPU, sans accès à autre chose que l'image de la fenêtre et aux constantes ci-dessus. Aucun fichier n'est jamais extrait sur le disque, aucun chemin de l'archive n'est utilisé ; le fichier est relu et revalidé en entier à chaque chargement. Un fichier refusé est ignoré avec une ligne dans `journal.log` (sans effet sur les autres). N'installez que des effets dont vous acceptez l'auteur : un shader peut ralentir le GPU, pas lire vos fichiers.

## 5. Installation et utilisation

- Fenêtre Paramètres > section Effets > « Importer un effet… », ou glisser un fichier `.rpfx` sur la fenêtre Paramètres ;
- le fichier est copié tel quel dans `%APPDATA%\RustPiz\effets\<id>.rpfx` (64 effets au plus). Importer un fichier de même `id` propose de le remplacer (version affichée) ;
- l'effet apparaît dans la liste des effets avec la mention « (perso) ». Il est enregistré dans `config.toml` sous la forme `effet_fenetre = "perso:<id>"` quand vous cliquez sur Valider (Tester l'applique sans l'écrire) ;
- « Supprimer l'effet sélectionné » efface le fichier ; si `config.toml` référence encore l'effet, RustPiz utilise le Fondu et le signale dans le journal ;
- le menu « Recharger la configuration » relit aussi le dossier des effets ;
- l'identité d'un effet (cache des shaders) est le SHA-256 du fichier `.rpfx`.

## 6. Créer son effet pas à pas

1. Choisissez un `id` (minuscules, chiffres, `_`, `-`) et créez un dossier de travail.
2. Écrivez `effet.toml` : métadonnées, `duree_ms`, puis les pistes. Pensez fermeture : `t = 0` intacte, fin = disparue (sans shader : opacité 0 ou échelle 0 à la fin).
3. Sans shader, c'est tout. Avec shader : écrivez `shader.hlsl` avec `float4 effet(float2 uv, float2 px)` ; partez de `lire_transforme(px)` ou `lire(uv)` ; déformez `px` ou `uv`, modulez par `progression` ; renvoyez de l'alpha prémultiplié. Vérifiez : intact à `progression = 0`, transparent à 1, ASCII, aucun `#`, `[unroll(N)]` et l'en-tête imposé pour chaque `for` (sans boucle imbriquée), `static` devant chaque constante globale.
4. Ajoutez au besoin `marge` (si le shader dessine hors de la fenêtre) et `courbe_progression`, et des pistes `p0` à `p7` pour piloter des réglages sans toucher au shader.
5. Compressez **les fichiers** (pas le dossier) : `zip -9 -X <id>.rpfx effet.toml shader.hlsl`, ou adaptez `exemples-effets/construire.py`.
6. Importez le fichier : le message d'erreur indique la clé (`pistes.echelle.images[2].t`) ou la ligne du shader en cause.
7. Cochez « Animer l'ouverture » et/ou la fermeture, puis Tester.

## 7. Limites

- 2 s au maximum, 100 ms au minimum ; 64 effets installés ;
- le même effet sert à l'ouverture et à la fermeture (temps inversé) ;
- pas de texture externe ni de ressource supplémentaire dans le shader ; pas de contenu vivant de la fenêtre (c'est une image figée) ;
- seule la compilation de contrôle de l'import est limitée dans le temps (3 s). Ensuite, le shader d'un effet installé est recompilé au choix de l'effet ou à sa première utilisation, sur le fil de l'interface et **sans délai maximal** (une compilation ne peut pas être interrompue) : les règles du shader (section 3) bornent la taille du code, et un effet importé a déjà passé la compilation de contrôle. Un fichier copié à la main dans le dossier des effets, sans passer par l'import, n'a pas passé ce contrôle ;
- dossier des effets : un fichier qui est un lien, une jonction ou tout autre point d'analyse Windows est ignoré ;
- GPU matériel obligatoire (comme les effets intégrés) ; effet indisponible = repli sur le Fondu et mention dans le journal.

## 8. Compatibilité future

Une version de RustPiz accepte tous les formats de 1 jusqu'à celui qu'elle connaît. Toute nouvelle clé du manifeste s'accompagne d'une hausse de `format`. Un paquet de format plus récent est refusé avec le message demandant de mettre RustPiz à jour.

## 9. Réservé : particules

`[[particules]]` est **réservé** et refusé en format 1 (« réservé à un format futur »). Forme envisagée : liste de tables avec `forme`, `nombre` (1 à 256), `source`, `duree_vie`, `vitesse`, `gravite`, `couleur`, `taille`, `debut` et `fin`. Elle ne doit pas figurer dans un paquet de format 1.

## 10. Champs prévus pour un catalogue et un éditeur

Les champs `id`, `nom`, `auteur`, `version`, `licence`, `description` et le fichier `apercu.png` sont destinés à un futur catalogue d'effets (étape 2) et à un éditeur intégré (étape 3). L'aperçu doit être un PNG ; RustPiz ne le décode pas aujourd'hui.

Depuis RustPiz 0.9.1, la lecture, la validation, l'édition et l'écriture des paquets sont regroupées dans la bibliothèque pure `crates/rustpiz-rpfx` (sans code Windows), utilisée par RustPiz et destinée à l'éditeur. Son écrivain produit le même sous-ensemble de ZIP que celui décrit en section 1 (date fixe, entrées dans l'ordre `effet.toml`, `shader.hlsl`, `apercu.png`, `LISEZMOI.txt`, Deflate ou stockage selon la taille et le rapport de compression) et refuse tout paquet que RustPiz refuserait.
