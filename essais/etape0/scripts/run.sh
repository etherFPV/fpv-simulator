#!/usr/bin/env bash
# Lance Unreal sur le projet d'essai, avec les arguments reçus.
set -euo pipefail
UE_ROOT="${UE_ROOT:-$HOME/UnrealEngine/5.9}"
ICI="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RACINE="$(cd "$ICI/../.." && pwd)"
export ETAPE0_LIB="${ETAPE0_LIB:-$ICI/rust/target/release/libetape0.so}"
export ETAPE0_ELF="${ETAPE0_ELF:-$RACINE/external/betaflight/obj/main/betaflight_SITL.elf}"
export ETAPE0_CONFIG="${ETAPE0_CONFIG:-$ICI/config/etape0.txt}"
export ETAPE0_TRAVAIL="${ETAPE0_TRAVAIL:-$ICI/travail/unreal}"
mkdir -p "$ETAPE0_TRAVAIL"
# NSS et NSPR : absents de steam-run, voir scripts/editor.sh.
mkdir -p "$RACINE/.nix"
for p in nss nspr; do
  [ -e "$RACINE/.nix/$p" ] || nix build "nixpkgs#$p.out" --out-link "$RACINE/.nix/$p"
done
export UE_EXTRA_LIBS="$RACINE/.nix/nss/lib:$RACINE/.nix/nspr/lib"
exec steam-run bash -c 'export LD_LIBRARY_PATH="$UE_EXTRA_LIBS:$LD_LIBRARY_PATH"; exec "$@"' _ \
  "$UE_ROOT/Engine/Binaries/Linux/UnrealEditor" "$ICI/unreal/Etape0.uproject" "$@"
