#!/usr/bin/env bash
# Lance l'éditeur Unreal 5.9 sur ce projet, dans l'environnement FHS de steam-run (NixOS).
# Emplacement du moteur modifiable : UE_ROOT=/chemin scripts/editor.sh
set -euo pipefail
UE_ROOT="${UE_ROOT:-$HOME/UnrealEngine/5.9}"
PROJECT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/DroneSimul.uproject"
EDITOR="$UE_ROOT/Engine/Binaries/Linux/UnrealEditor"
if [ ! -x "$EDITOR" ]; then
  echo "Moteur introuvable : $EDITOR (définir UE_ROOT)" >&2
  exit 1
fi
# NixOS : l'éditeur a besoin de NSS et NSPR, absents de steam-run.
# Les liens .nix/ évitent leur suppression par le ramasse-miettes de Nix.
NIX_LIBS="$(dirname "$PROJECT")/.nix"
mkdir -p "$NIX_LIBS"
for p in nss nspr; do
  [ -e "$NIX_LIBS/$p" ] || nix build "nixpkgs#$p.out" --out-link "$NIX_LIBS/$p"
done
export UE_EXTRA_LIBS="$NIX_LIBS/nss/lib:$NIX_LIBS/nspr/lib"

exec steam-run bash -c 'export LD_LIBRARY_PATH="$UE_EXTRA_LIBS:$LD_LIBRARY_PATH"; exec "$@"' _ \
  "$EDITOR" "$PROJECT" -ModelContextProtocolStartServer "$@"
