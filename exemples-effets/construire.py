#!/usr/bin/env python3
"""Construit les paquets .rpfx d'exemple (ZIP reproductible, stdlib seule).

Usage : python3 -I exemples-effets/construire.py
"""

import hashlib
import sys
import zipfile
from pathlib import Path

ICI = Path(__file__).resolve().parent
ORDRE = ("effet.toml", "shader.hlsl")


def construire(dossier: Path) -> Path:
    sortie = ICI / (dossier.name + ".rpfx")
    with zipfile.ZipFile(sortie, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for nom in ORDRE:
            fichier = dossier / nom
            if not fichier.is_file():
                continue
            info = zipfile.ZipInfo(nom, date_time=(1980, 1, 1, 0, 0, 0))
            info.create_system = 0
            info.external_attr = 0
            info.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(info, fichier.read_bytes(), zipfile.ZIP_DEFLATED, 9)
    return sortie


def main() -> int:
    dossiers = sorted(d for d in ICI.iterdir() if (d / "effet.toml").is_file())
    if not dossiers:
        print("aucun effet trouve", file=sys.stderr)
        return 1
    for d in dossiers:
        p = construire(d)
        print(hashlib.sha256(p.read_bytes()).hexdigest(), p.name)
    return 0


if __name__ == "__main__":
    sys.exit(main())
