#!/usr/bin/env bash
# Lance un programme d'Unreal sans rien laisser derrière lui : réseau isolé, dossier du moteur intact,
# et tous ses descendants arrêtés avec lui. Usage : [PROJET=dossier] scripts/moteur.sh SECONDES COMMANDE...
# Avec PROJET : chemins neutres. Le moteur est vu en /mnt/moteur, le projet en /mnt/jeu, le dossier
# personnel en /mnt/maison ; sinon le nom du compte entre dans le programme.
# Les outils d'Epic écrivent journaux et réglages dans le dossier du moteur : une couche en mémoire,
# jetée à la fin, les reçoit.
# Descripteur 9 : le verrou d'Unreal, s'il est tenu. Il reste tenu tant qu'un descendant vit, même si
# le script appelant est tué net.
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
UE_ROOT="${UE_ROOT:-$HOME/UnrealEngine/5.9}"
# NSS et NSPR : voir scripts/editor.sh.
mkdir -p "$RACINE/.nix"
for p in nss nspr; do [ -e "$RACINE/.nix/$p" ] || nix build "nixpkgs#$p.out" --out-link "$RACINE/.nix/$p"; done
UE_EXTRA_LIBS="$(realpath "$RACINE/.nix/nss")/lib:$(realpath "$RACINE/.nix/nspr")/lib"
export UE_EXTRA_LIBS
[ -z "${PROJET:-}" ] || unset XDG_CONFIG_HOME XDG_CACHE_HOME XDG_DATA_HOME
secondes="$1"
shift
pid=
# Le premier processus de l'espace isolé est tué : le noyau tue alors tous les autres, et `wait` ne
# rend la main qu'après leur fin.
arreter() {
  trap '' TERM INT HUP
  if [ -n "$pid" ]; then
    pkill -KILL -P "$pid" || kill -KILL "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
  fi
  exit 143
}
trap arreter TERM INT HUP
# shellcheck disable=SC2016
unshare -rmnp --fork --kill-child --mount-proc sh -c 'exec 9>&-
  u=$1 g=$2 moteur=$3 projet=$4; shift 4
  ip link set lo up && mount -t tmpfs tmpfs /mnt && mkdir -p /mnt/couche/ecrits /mnt/couche/travail || exit 1
  vu=$moteur
  if [ -n "$projet" ]; then
    vu=/mnt/moteur
    mkdir -p /mnt/moteur /mnt/jeu /mnt/maison/.config /mnt/maison/.local/share && mount --bind "$projet" /mnt/jeu && cd /mnt/jeu || exit 1
    export HOME=/mnt/maison
  fi
  mount -t overlay overlay -o "userxattr,lowerdir=$moteur,upperdir=/mnt/couche/ecrits,workdir=/mnt/couche/travail" "$vu" || exit 1
  exec unshare --map-user="$u" --map-group="$g" "$@"' _ "$(id -u)" "$(id -g)" "$UE_ROOT" "${PROJET:-}" \
  timeout -k 20 "$secondes" steam-run bash -c 'export LD_LIBRARY_PATH="$UE_EXTRA_LIBS:$LD_LIBRARY_PATH"; exec "$@"' _ "$@" &
pid=$!
code=0
wait "$pid" || code=$?
exit "$code"
