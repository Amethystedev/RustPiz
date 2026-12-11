#!/usr/bin/env python3
"""Contrôle des fichiers de langue (mêmes règles que `src/traduction.rs`).

L'anglais (`langues/en.json`) est la référence. Usage :
    python3 -I outils/verifier_langues.py [dossier]
"""

import json
import re
import sys
import unicodedata
from pathlib import Path

TAILLE_MAX = 256 * 1024
CODE = re.compile(r"[a-z]{2,3}(-[A-Za-z0-9]{2,4})?")
# Noms de périphériques Windows, inutilisables comme noms de fichiers.
RESERVES = {"con", "prn", "aux", "nul"}
# Liants sans chasse, nécessaires à certaines écritures.
INVISIBLES_PERMIS = {"\u200c", "\u200d"}
VARIABLE = re.compile(r"\{([a-z_]+)\}")


def lire(chemin, erreurs):
    """Contenu d'un fichier de langue, ou None s'il est inutilisable."""
    if chemin.is_symlink() or not chemin.is_file():
        erreurs.append("ce n'est pas un fichier ordinaire")
        return None
    if chemin.stat().st_size > TAILLE_MAX:
        erreurs.append(f"fichier de plus de {TAILLE_MAX} octets")
        return None

    def sans_doublon(paires):
        vues = {}
        for cle, valeur in paires:
            if cle in vues:
                erreurs.append(f"clé en double : {cle!r}")
            vues[cle] = valeur
        return vues

    try:
        objet = json.loads(chemin.read_bytes().decode("utf-8"), object_pairs_hook=sans_doublon)
    except (UnicodeDecodeError, ValueError, RecursionError) as e:
        erreurs.append(f"JSON invalide : {e}")
        return None
    if not isinstance(objet, dict):
        erreurs.append("le fichier doit contenir un objet JSON")
        return None
    return objet


def controler(textes, reference, erreurs):
    for cle in sorted(set(reference) - set(textes)):
        erreurs.append(f"clé manquante : {cle!r}")
    for cle in sorted(set(textes) - set(reference)):
        erreurs.append(f"clé inconnue : {cle!r}")
    for cle, valeur in textes.items():
        if not isinstance(valeur, str) or not valeur:
            erreurs.append(f"{cle!r} : un texte non vide est attendu")
            continue
        # Contrôle, demi-substitut (rejette tout le fichier côté RustPiz),
        # caractère invisible ou d'inversion du sens d'écriture, usage privé.
        if any(
            unicodedata.category(c) in {"Cc", "Cs", "Cf", "Co"} and c != "\n" and c not in INVISIBLES_PERMIS
            for c in valeur
        ):
            erreurs.append(f"{cle!r} : caractère de contrôle ou invisible interdit")
        attendu = reference.get(cle)
        if isinstance(attendu, str):
            # Un texte démesuré pousserait les boutons des boîtes hors de l'écran.
            maximum = max(3 * len(attendu), len(attendu) + 60)
            if len(valeur) > maximum:
                erreurs.append(f"{cle!r} : texte trop long ({len(valeur)} caractères, {maximum} au plus)")
            voulues, trouvees = sorted(VARIABLE.findall(attendu)), sorted(VARIABLE.findall(valeur))
            if voulues != trouvees:
                erreurs.append(f"{cle!r} : variables {trouvees} au lieu de {voulues}")


def main():
    dossier = Path(sys.argv[1] if len(sys.argv) > 1 else "langues")
    erreurs_reference = []
    reference = lire(dossier / "en.json", erreurs_reference)
    if reference is None:
        print(f"{dossier / 'en.json'} : {erreurs_reference}")
        return 1
    total = 0
    fichiers = sorted(dossier.iterdir())
    for chemin in fichiers:
        erreurs = []
        code = chemin.name.removesuffix(".json")
        if chemin.suffix != ".json" or not CODE.fullmatch(code) or code.lower() in RESERVES:
            erreurs.append("nom attendu : <code de langue>.json (de.json, pt-BR.json…)")
        else:
            textes = lire(chemin, erreurs)
            if textes is not None:
                controler(textes, reference, erreurs)
        for erreur in erreurs:
            # `ascii()` : le contenu d'une contribution reste du texte ASCII inerte.
            print(f"{ascii(chemin.name)} : {ascii(erreur)}")
        total += len(erreurs)
    print(f"{len(fichiers)} fichier(s), {total} erreur(s)")
    return 1 if total else 0


if __name__ == "__main__":
    sys.exit(main())
