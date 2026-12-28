#!/usr/bin/env bash
# Tous les essais Unreal des menus, du plus court au plus long, en 30 minutes au plus, attentes comprises. Un échec n'arrête pas les suivants, sauf la compilation.
# Usage : scripts/essais-menus.sh [ÉTAPE…]    sans étape : toutes ; sinon, relance seulement celles-là
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$RACINE"
VERROU="$(git rev-parse --path-format=absolute --git-common-dir)/unreal.verrou"
export UNREAL_SEUL=1
J="$RACINE/travail/essais-menus"
mkdir -p "$J"
[ $# -gt 0 ] || set -- compiler ui recommencer fenetre essai betaflight atelier captures menus mondes records
BILAN=()
RATE=0
for etape in "$@"; do
  # Le verrou est rendu entre deux étapes. Un écran virtuel par essai : weston plante quand plusieurs jeux s'y suivent.
  case "$etape" in
    compiler) commande=(scripts/unreal.sh compiler) ;;
    ui) commande=(scripts/ui.sh essai) ;;
    fenetre | betaflight | captures) commande=(scripts/ui.sh "$etape") ;;
    essai) commande=(scripts/ecran-virtuel.sh scripts/unreal.sh essai) ;;
    atelier | recommencer | menus | mondes | records) commande=(scripts/ecran-virtuel.sh scripts/unreal.sh "essai-$etape") ;;
    *) sed -n 3p "$0" >&2; exit 2 ;;
  esac
  reste=$((1800 - SECONDS))
  if [ "$reste" -le 0 ]; then
    BILAN+=("NON FAIT  $etape : 30 minutes dépassées")
    RATE=1
    continue
  fi
  debut=$SECONDS code=0
  echo "== $etape"
  flock -o "$VERROU" timeout -k 10 "$reste" "${commande[@]}" >"$J/$etape.txt" 2>&1 || code=$?
  # INCOMPLET (3) n'est pas une réussite.
  if [ "$code" = 0 ]; then mot=RÉUSSI; else mot="ÉCHEC $code" RATE=1; fi
  BILAN+=("$mot  $etape : $((SECONDS - debut)) s, voir travail/essais-menus/$etape.txt")
  if [ "$code" != 0 ]; then
    grep -aE 'ÉCHEC|INCOMPLET|error:|Error' "$J/$etape.txt" | head -20 || true
    [ "$etape" != compiler ] || break
  fi
done
printf '%s\n' "${BILAN[@]}" "Durée : $SECONDS s"
exit "$RATE"
