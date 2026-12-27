#!/usr/bin/env bash
# Télécharge et compile Betaflight SITL (GPL-3.0), programme séparé, à une version figée.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
ETIQUETTE=2026.12.2
COMMIT=f2dcc029b93038e3bb7db1f6add578cea8463cbb
D=external/betaflight
ELF="$D/obj/main/betaflight_SITL.elf"
if [ ! -d "$D/.git" ]; then
  git clone -q --depth 1 --branch "$ETIQUETTE" https://github.com/betaflight/betaflight.git "$D"
fi
if [ "$(git -C "$D" rev-parse HEAD)" != "$COMMIT" ]; then
  echo "Betaflight : commit inattendu, attendu $COMMIT" >&2
  exit 1
fi
if [ -n "$(git -C "$D" status --porcelain --untracked-files=no)" ]; then
  echo "Betaflight : sources modifiées dans $D" >&2
  exit 1
fi
if [ ! -x "$ELF" ]; then
  nix-shell --run "make -C '$D' -j TARGET=SITL"
fi
echo "Betaflight prêt : $ELF"
