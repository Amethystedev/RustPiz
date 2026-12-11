# Journal des modifications

Les nouveautés et les corrections de RustPiz, de la version la plus récente à la plus ancienne.

Les versions marquées « non publiée » n'ont pas fait l'objet d'un téléchargement séparé :
leurs changements sont inclus dans la version publiée suivante.

## 0.12.0 — 11 décembre 2026

### Nouveautés

* RustPiz parle français et anglais : il suit la langue de Windows, et le choix se fait dans la section « Options » des Paramètres.
* Les traductions se mettent à jour toutes seules au démarrage, depuis GitHub, sans attendre une nouvelle version. La désactivation de la recherche de mises à jour les désactive aussi.
* Chacun peut proposer une nouvelle langue : voir la rubrique « Langues » de la documentation.

## 0.11.0 — 10 décembre 2026

### Nouveautés

* Journal des modifications : le lien du même nom, dans la section « À propos » des Paramètres, ouvre ce document dans votre éditeur de texte.

## 0.10.0 — 10 décembre 2026

### Nouveautés

* Transparence pour les logiciels de votre choix : liste « Activer transparence dans » (section Transparence). Cliquez sur « Ajouter… », puis sur la barre de titre du logiciel.

### Changements

* L'Explorateur Windows figure dans la liste par défaut et peut en être retiré. L'ancien réglage est repris automatiquement.
* La fenêtre des Paramètres est un peu plus haute.

## 0.9.2 — 10 décembre 2026

### Corrections

* Les raccourcis clavier fonctionnent de nouveau sur une fenêtre passée par une animation d'ouverture ou par le Jelly.

### Changements

* Mise à jour d'une bibliothèque tierce (serde_json 1.0.157) à la suite d'avis de sécurité.

Après la mise à jour, si le thème de la barre des tâches n'est pas appliqué, redémarrez l'Explorateur en laissant RustPiz lancé.

## 0.9.1 — 3 décembre 2026

### Nouveautés

* RustPiz Studio 0.1.0, un éditeur d'effets fourni sous forme d'exécutable séparé : chronologie, aperçu, éditeur de shader et installation dans RustPiz.

## 0.9.0 — non publiée

### Nouveautés

* Effets d'ouverture et de fermeture personnalisés (fichiers `.rpfx`) : import depuis Paramètres > Effets, par bouton ou glisser-déposer, et suppression.

## 0.8.3 — 2 décembre 2026

### Nouveautés

* Couleur d'accentuation de la fenêtre Paramètres (section Options) : roue des couleurs, code hexadécimal, favoris et bouton « Réinitialiser ».

## 0.8.2 — 29 novembre 2026

### Corrections

* Les listes d'exclusions du fichier `config.toml` (`exclusions_classes`, `exclusions_processus`) étaient ignorées. Dans les fichiers existants, leurs entrées sont désormais lues et ajoutées aux exclusions en vigueur.

## 0.8.1 — 29 novembre 2026

### Changements

* Version identique à la 0.8.0, publiée pour essayer la mise à jour automatique.

## 0.8.0 — non publiée

### Nouveautés

* Mise à jour automatique : au démarrage, RustPiz propose les versions plus récentes publiées sur GitHub et les installe dans `C:\scripts\RustPiz.exe`.

## 0.7.2 — non publiée

### Nouveautés

* « Lancer au démarrage » est vérifié à chaque lancement et rétabli au besoin.

## 0.7.1 — non publiée

### Nouveautés

* « Lancer au démarrage » agit réellement : RustPiz s'installe dans `C:\scripts\RustPiz.exe` et démarre avec Windows.
* La section « À propos » affiche le chemin de l'exécutable, avec un lien pour le copier.

### Corrections

* L'icône de la zone de notification est recréée si la barre des tâches redémarre.

## 0.7.0 — non publiée

### Nouveautés

* Nouvelle fenêtre Paramètres à menu latéral, avec thèmes sombre, clair ou selon le système, et une section « À propos ».

### Changements

* La touche Entrée sur un menu, un interrupteur, un curseur ou une liste ne valide plus la fenêtre.

## 0.6.2 — 24 novembre 2026

### Nouveautés

* Le journal `journal.log` est archivé chaque jour ; les archives de plus de 30 jours sont supprimées.

## 0.6.1 — 24 novembre 2026

### Nouveautés

* Bouton « Tester » dans les Paramètres pour essayer les réglages sans les enregistrer ; « Fermer » revient aux réglages enregistrés.

### Corrections

* La transparence s'applique dès l'affichage des fenêtres (Explorateur compris).

## 0.6.0 — 23 novembre 2026

### Nouveautés

* Barre des tâches : 54 thèmes.
* Miniatures de la barre des tâches : taille réglable de 100 % à 300 %.
* Ces deux fonctions, désactivées par défaut, chargent une DLL dans l'Explorateur Windows. Les miniatures demandent Windows 11 build 26100 ou plus récent. Quittez Windhawk, TranslucentTB ou ExplorerBlurMica avant de les utiliser.

### Changements

* RustPiz passe sous licence GPL-3.0-only (les versions précédentes restent sous licence MIT).

## 0.5.0 — 22 novembre 2026

### Nouveautés

* Nouvelle fenêtre Paramètres à trois onglets : Transparence, Jelly et effets d'ouverture et de fermeture.

### Changements

* Le menu de l'icône est réduit à trois entrées : Paramètres, Recharger la configuration et Quitter.

## 0.4.7 — non publiée

### Nouveautés

* Dix-huit effets d'ouverture et de fermeture calculés par la carte graphique (pixellisation, glitch, feu, portail, verre brisé, etc.).

### Corrections

* Une fenêtre ne semble plus s'ouvrir deux fois pendant une animation d'ouverture.

## 0.4.2 à 0.4.6 — non publiées

### Corrections

* Animation d'ouverture : la fenêtre est masquée plus tôt, l'effet attend que son contenu soit affiché et la fin de l'animation ne laisse plus apparaître une fenêtre vide.

## 0.4.1 — non publiée

### Changements

* Le logiciel devient RustPiz. L'ancien dossier de réglages est repris automatiquement.
* Effet Jelly refait avec une déformation courbe calculée par la carte graphique.

### Corrections

* Les fenêtres ne se « déchirent » plus pendant l'effet Jelly.

## 0.4.0 — non publiée

### Nouveautés

* Effet Jelly : les fenêtres se déforment élastiquement quand on les déplace, avec une puissance réglable.

## 0.3.2 — non publiée

### Corrections

* L'animation de fermeture fonctionne aussi lorsque l'animation d'ouverture est désactivée.

## 0.3.1 — non publiée

### Corrections

* L'animation d'ouverture, qui ne fonctionnait pas, est désormais visible (la fermeture seule est corrigée en 0.3.2).

## 0.3.0 — non publiée

### Nouveautés

* Animations d'ouverture et de fermeture des fenêtres : fondu, zoom, glissement, rétrécissement, télévision et flou.

## 0.2.2 — non publiée

### Corrections

* Affichage de l'icône dans la zone de notification et sur l'exécutable.

## 0.2.1 — non publiée

### Nouveautés

* Transparence automatique de l'Explorateur Windows, au démarrage et pour les nouvelles fenêtres.

## 0.2.0 — non publiée

### Nouveautés

* Effets Mica, Mica Alt, Acrylique et Verre.
* Profils automatiques par logiciel dans `config.toml`.
* Fenêtre de paramètres.
* Identification de la fenêtre sous le curseur.

### Corrections

* L'icône de la zone de notification, invisible dans la version 0.1.0, s'affiche.

## 0.1.0 — non publiée

### Nouveautés

* Première version : transparence des fenêtres, raccourcis clavier globaux, icône dans la zone de notification, réglages dans un fichier `config.toml` et restauration des fenêtres à la fermeture.

