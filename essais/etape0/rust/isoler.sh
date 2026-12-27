#!/bin/sh
# Lance une commande dans un réseau isolé : les ports de Betaflight sont fixes.
# Le second unshare rend l'identité normale : Unreal refuse de tourner en root.
exec unshare -rn sh -c 'u=$1 g=$2; shift 2; ip link set lo up && exec unshare --map-user="$u" --map-group="$g" "$@"' \
  _ "$(id -u)" "$(id -g)" "$@"
