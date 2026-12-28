#!/usr/bin/env bash
# Compile le Betaflight livré avec le jeu, depuis l'archive de ses sources : ./build-betaflight.sh
# Avec Nix : mêmes outils, donc le même programme à l'octet près. Sans Nix : gcc, make, openssl, perl,
# python3 et la glibc statique du système ; le programme est équivalent, pas identique.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
if [ -z "${DANS_NIX:-}" ] && command -v nix-shell >/dev/null; then
  exec nix-shell --pure shell.nix --run "DANS_NIX=1 ./build-betaflight.sh"
fi
export SOURCE_DATE_EPOCH=315532800
# Hors de git, le Makefile ne sait pas lire sa version : elle est donnée.
make -j TARGET=SITL OPTIONS=SITL_STATIC REVISION=@REVISION@ FC_VERSION_PATCH_LEVEL=@CORRECTIF@
# Les chemins de Nix sont recouverts, à longueur égale.
perl -0777 -pi -e 's{/nix/store/[^\0]*}{"X" x length $&}ge' obj/main/betaflight_SITL.elf
