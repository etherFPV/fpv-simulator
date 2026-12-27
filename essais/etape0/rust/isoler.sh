#!/bin/sh
# Lance une commande dans un réseau isolé : les ports de Betaflight sont fixes.
exec unshare -rn sh -c 'ip link set lo up && exec "$@"' _ "$@"
