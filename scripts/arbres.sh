#!/usr/bin/env bash
# Fabrique les arbres du jeu dans travail/decors/arbres/ : six modèles, trois niveaux de détail, une forme d'ombre.
# ez-tree (MIT, https://github.com/dgreenheck/ez-tree) et three (MIT), versions figées et vérifiées. Aucun
# programme d'installation n'est lancé. Appelé par scripts/decors.sh ; exige node et imagemagick (nix-shell).
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SORTIE="$RACINE/travail/decors/arbres"
cd "$RACINE"
# Déjà fait : ni les fichiers produits, ni les scripts qui les font n'ont changé. Un fichier absent ou abîmé se refait.
[ -f "$SORTIE/empreintes" ] && sha256sum -c --quiet --strict "$SORTIE/empreintes" && exit 0
rm -rf "$SORTIE"
export ARBRES_SOURCES="$RACINE/travail/arbres"
mkdir -p "$ARBRES_SOURCES"/{ez-tree,three,modeles} "$SORTIE"
prendre() { # fichier, adresse, empreinte
  [ -f "$ARBRES_SOURCES/$1" ] && echo "$3  $ARBRES_SOURCES/$1" | sha256sum --status -c && return
  curl -sSfL --proto '=https' --max-time 120 --max-filesize 100000000 -A 'decors-script/1.0' -o "$ARBRES_SOURCES/$1.part" "$2"
  echo "$3  $ARBRES_SOURCES/$1.part" | sha256sum --status -c || { rm -f "$ARBRES_SOURCES/$1.part"; echo "ÉCHEC : $2 a changé, à vérifier avant usage" >&2; exit 1; }
  mv "$ARBRES_SOURCES/$1.part" "$ARBRES_SOURCES/$1"
}
VERSION=dcf309bd86bd521083d9c70f01f2de45fdc7c457
prendre ez-tree.tgz https://codeload.github.com/dgreenheck/ez-tree/tar.gz/$VERSION 4a516c975b199308fa396943a53fe35fd75f021a30222501b4418185bc29268b
prendre three.tgz https://registry.npmjs.org/three/-/three-0.167.1.tgz 446bb14d6b275d9792fe53be10a0e89de308054e0861160eb5a6b9a683c214c3
for d in ez-tree three; do tar -xzf "$ARBRES_SOURCES/$d.tgz" -C "$ARBRES_SOURCES/$d" --strip-components=1; done
node --no-deprecation "$RACINE/scripts/arbres.mjs" "$ARBRES_SOURCES/modeles" >"$ARBRES_SOURCES/journal.txt"
python3 -B "$RACINE/scripts/arbres.py" "$ARBRES_SOURCES/modeles" "$SORTIE" >>"$ARBRES_SOURCES/journal.txt"
# Les images des feuilles sont rangées à part (Git LFS) : l'archive ne contient que leur empreinte.
for e in ash oak aspen pine; do
  image="src/app/public/textures/leaves/$e.png"
  empreinte="$(sed -n 's/^oid sha256://p' "$ARBRES_SOURCES/ez-tree/$image")"
  prendre "$e" "https://media.githubusercontent.com/media/dgreenheck/ez-tree/$VERSION/$image" "$empreinte"
  magick "$ARBRES_SOURCES/$e" -strip "PNG32:$SORTIE/T_Feuilles_$e.png"
  magick "$ARBRES_SOURCES/$e" -depth 8 "rgba:$ARBRES_SOURCES/$e.rgba"
done
python3 -B "$RACINE/scripts/lisiere.py" "$SORTIE" "$ARBRES_SOURCES"
magick -size 4096x2048 -depth 8 "rgba:$ARBRES_SOURCES/lisiere.rgba" "PNG32:$SORTIE/T_Lisiere.png"
# Même version, même graine : mêmes modèles et mêmes images. Une image se compare point par point, relue du
# fichier produit : l'écriture du PNG dépend d'imagemagick.
(
  cd "$SORTIE"
  sha256sum ./*.obj
  for image in ./*.png; do echo "$(magick "$image" -depth 8 rgba:- | sha256sum | cut -d' ' -f1)  $image (points)"; done
) >"$ARBRES_SOURCES/empreintes"
cmp "$ARBRES_SOURCES/empreintes" "$RACINE/scripts/arbres.empreintes" || { echo "ÉCHEC : arbres différents de scripts/arbres.empreintes" >&2; exit 1; }
cmp "$SORTIE/tops.rs" rust/crates/map-core/src/tops.rs || { echo "ÉCHEC : troncs solides différents de rust/crates/map-core/src/tops.rs" >&2; exit 1; }
sha256sum rust/crates/map-core/src/tops.rs scripts/arbres.{sh,mjs,py,empreintes} scripts/arbres-crochets.mjs scripts/lisiere.py travail/decors/arbres/*.{obj,png} >"$ARBRES_SOURCES/fait"
mv "$ARBRES_SOURCES/fait" "$SORTIE/empreintes"
