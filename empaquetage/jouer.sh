#!/usr/bin/env bash
# Lance le jeu. Sous NixOS, par steam-run ; ailleurs, directement : non essayé.
set -euo pipefail
ICI="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
JEU="$ICI/DroneSimul/Binaries/Linux/DroneSimul-Linux-Shipping"
[ -x "$JEU" ] || JEU="$ICI/DroneSimul/Binaries/Linux/DroneSimul"
LANCEUR=()
[ ! -e /etc/NIXOS ] || LANCEUR=(steam-run)
exec "${LANCEUR[@]}" "$JEU" DroneSimul "$@"
