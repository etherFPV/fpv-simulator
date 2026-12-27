#!/usr/bin/env bash
# Installe les images gratuites des cartes dans Content/Decor/. À lancer une fois, éditeur fermé.
# Source : Poly Haven, licence CC0 (https://polyhaven.com/license). Rien n'est publié dans ce dépôt.
# Usage : scripts/decors.sh
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SOURCE="$RACINE/travail/decors"
mkdir -p "$SOURCE"
# Nom dans le jeu, image, taille en pixels, puis empreintes : couleur, relief, matière.
LISTE="
Beton concrete_layers_02 2k f98d5155e8d298931320879be082d136 46d8d3313acf2ce77ad08cb891076186 6c4b6def4da22681bac6888c9820d503
Enduit damaged_plaster 2k 3f3ff6dab4400dd6fca7b3512741bd4e 0cabc1deae268c3b756eb7da5ac68193 b907a75e601a04a15eb47c47119b7434
Sol rubble 1k 122abdafa123de51425f4041e7a5da9a 727e02a30f696c750e9fff68ae7efc6d 1bca81c87f8d072b2860452175de6acd
"
prendre() { # fichier, adresse, empreinte
  [ -f "$1" ] && echo "$3  $1" | md5sum --status -c && return
  curl -sSf --proto '=https' --max-time 120 --max-filesize 20000000 -A 'decors-script/1.0' -o "$1.part" "$2"
  echo "$3  $1.part" | md5sum --status -c || { rm -f "$1.part"; echo "ÉCHEC : $2 a changé, à vérifier avant usage" >&2; exit 1; }
  mv "$1.part" "$1"
}
while read -r nom image taille couleur relief matiere; do
  [ -n "$nom" ] || continue
  base="https://dl.polyhaven.org/file/ph-assets/Textures/jpg/$taille/$image/$image"
  prendre "$SOURCE/T_${nom}_Couleur.jpg" "${base}_diff_$taille.jpg" "$couleur"
  prendre "$SOURCE/T_${nom}_Relief.jpg" "${base}_nor_dx_$taille.jpg" "$relief"
  prendre "$SOURCE/T_${nom}_Matiere.jpg" "${base}_arm_$taille.jpg" "$matiere"
done <<<"$LISTE"
DRONE_DECORS="$SOURCE" exec "$RACINE/scripts/unreal.sh" script "$RACINE/scripts/decors.py"
