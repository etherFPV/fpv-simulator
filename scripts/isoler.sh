#!/bin/sh
# Lance une commande dans un réseau isolé : les ports de Betaflight sont fixes.
# 192.0.2.1 (adresse réservée aux exemples) y tient lieu d'adresse sur le réseau local.
# ISOLEMENT=refuse : la commande ne peut plus isoler un programme à son tour, comme sur Ubuntu 24.04.
# Le second unshare rend l'identité normale : Unreal refuse de tourner en root.
exec unshare -rn sh -c 'u=$1 g=$2; shift 2; ip link set lo up && ip addr add 192.0.2.1/32 dev lo &&
  { [ "$ISOLEMENT" != refuse ] || echo 1 >/proc/sys/user/max_user_namespaces; } &&
  exec unshare --map-user="$u" --map-group="$g" "$@"' \
  _ "$(id -u)" "$(id -g)" "$@"
