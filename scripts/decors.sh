#!/usr/bin/env bash
# Installe les images et modèles gratuits des cartes dans Content/Decor/. À lancer une fois, éditeur fermé.
# Sources : Poly Haven, licence CC0 (https://polyhaven.com/license) ; arbres d'ez-tree, licence MIT, voir arbres.sh.
# Rien n'est publié dans ce dépôt.
# Usage : scripts/decors.sh
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SOURCE="$RACINE/travail/decors"
prendre() { # fichier, adresse, empreinte
  [ -f "$1" ] && echo "$3  $1" | md5sum --status -c && return
  curl -sSf --proto '=https' --max-time 120 --max-filesize 20000000 -A 'decors-script/1.0' -o "$1.part" "$2"
  echo "$3  $1.part" | md5sum --status -c || { rm -f "$1.part"; echo "ÉCHEC : $2 a changé, à vérifier avant usage" >&2; exit 1; }
  mv "$1.part" "$1"
}
while read -r empreinte fichier adresse; do
  [ "$empreinte" != "#" ] || continue
  mkdir -p "$(dirname "$SOURCE/$fichier")"
  prendre "$SOURCE/$fichier" "https://dl.polyhaven.org/file/ph-assets/$adresse" "$empreinte"
done <"$RACINE/scripts/decors.liste"
"$RACINE/scripts/arbres.sh"
DRONE_DECORS="$SOURCE" exec "$RACINE/scripts/unreal.sh" script "$RACINE/scripts/decors.py"
