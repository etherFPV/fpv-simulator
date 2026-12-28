#!/usr/bin/env bash
# Lance le jeu. Sous NixOS, par steam-run ; ailleurs, directement : non essayé.
set -euo pipefail
ICI="$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" # le script peut être lancé par un lien
JEU="$ICI/DroneSimul/Binaries/Linux/DroneSimul-Linux-Shipping"
[ -x "$JEU" ] || JEU="$ICI/DroneSimul/Binaries/Linux/DroneSimul"
LANCEUR=()
[ ! -e /etc/NIXOS ] || LANCEUR=(steam-run)
exec "${LANCEUR[@]}" "$JEU" DroneSimul "$@"
