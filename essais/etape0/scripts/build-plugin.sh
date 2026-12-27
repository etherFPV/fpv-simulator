#!/usr/bin/env bash
# Compile le projet d'essai dans l'environnement steam-run (NixOS).
set -euo pipefail
UE_ROOT="${UE_ROOT:-$HOME/UnrealEngine/5.9}"
ICI="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# -NoHotReloadFromIDE : sinon échec dès qu'un éditeur est ouvert (chemin de processus illisible).
# -NoUBA : l'accélérateur d'Epic écoute sur toutes les interfaces réseau.
exec steam-run "$UE_ROOT/Engine/Build/BatchFiles/Linux/Build.sh" \
  Etape0Editor Linux Development "-Project=$ICI/unreal/Etape0.uproject" -WaitMutex -NoHotReloadFromIDE -NoUBA "$@"
