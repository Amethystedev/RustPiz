# Effets d'exemple RustPiz (`.rpfx`)

- `rebond/` : effet de composition seule (sans shader).
- `vague/` : effet à shader (ondulation, pistes `p0` et `p1`).
- `dissolution/` : effet à shader (bruit fractal, liseré coloré).

Chaque dossier contient `effet.toml` (et `shader.hlsl` si besoin). Pour
reconstruire les paquets (ZIP reproductible, identique d'une exécution à
l'autre) :

```
python3 -I exemples-effets/construire.py
```

Les fichiers `<id>.rpfx` produits s'importent depuis Paramètres > Effets
(bouton « Importer un effet… » ou glisser-déposer). Format complet :
`docs/format-rpfx.md`.
