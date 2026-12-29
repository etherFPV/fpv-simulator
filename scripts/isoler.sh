#!/bin/sh
# Lance une commande dans un réseau isolé : les ports de Betaflight sont fixes.
# 192.0.2.1 (adresse réservée aux exemples) y tient lieu d'adresse sur le réseau local.
# ISOLEMENT=1 : la commande ne peut plus isoler un programme à son tour, comme sur Ubuntu 24.04.
# ISOLEMENT=2 : de même sous steam-run, qui a besoin d'un espace pour lui ; ainsi, l'avertissement en
# vol se voit dans travail/unreal/vol.png : ISOLEMENT=2 scripts/unreal.sh essai
# Le second unshare rend l'identité normale : Unreal refuse de tourner en root.
exec unshare -rn sh -c 'u=$1 g=$2; shift 2; ip link set lo up && ip addr add 192.0.2.1/32 dev lo &&
  { [ -z "$ISOLEMENT" ] || echo "$ISOLEMENT" >/proc/sys/user/max_user_namespaces; } &&
  exec unshare --map-user="$u" --map-group="$g" "$@"' \
  _ "$(id -u)" "$(id -g)" "$@"
