#!/usr/bin/env bash
# Tous les essais Unreal des menus, du plus court au plus long, en 30 minutes au plus. Un échec n'arrête pas les suivants, sauf la compilation.
# Usage : scripts/essais-menus.sh [ÉTAPE…]    sans étape : toutes ; sinon, relance seulement celles-là
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$RACINE"
if [ -z "${UNREAL_SEUL:-}" ]; then
  # Un seul verrou pour toute la suite : aucun autre essai ne s'y glisse. Code 3 : rien n'a été lancé.
  UNREAL_SEUL=1 exec flock -o -w 1200 -E 3 \
    "$(git rev-parse --path-format=absolute --git-common-dir)/unreal.verrou" "$0" "$@"
fi
J="$RACINE/travail/essais-menus"
mkdir -p "$J"
rm -f "$J"/*.txt
[ $# -gt 0 ] || set -- compiler ui recommencer fenetre essai betaflight captures menus records
BILAN=()
RATE=0
for etape in "$@"; do
  # Un écran virtuel par essai : weston plante quand plusieurs jeux s'y suivent.
  case "$etape" in
    compiler) commande=(scripts/unreal.sh compiler) ;;
    ui) commande=(scripts/ui.sh essai) ;;
    fenetre | betaflight | captures) commande=(scripts/ui.sh "$etape") ;;
    essai) commande=(scripts/ecran-virtuel.sh scripts/unreal.sh essai) ;;
    recommencer | menus | records) commande=(scripts/ecran-virtuel.sh scripts/unreal.sh "essai-$etape") ;;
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
  timeout -k 10 "$reste" "${commande[@]}" >"$J/$etape.txt" 2>&1 || code=$?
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
