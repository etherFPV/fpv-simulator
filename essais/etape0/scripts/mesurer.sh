#!/usr/bin/env bash
# Mesures avec affichage : mesurer.sh image | shaders | profil. Ouvre une fenêtre, fermée à la fin.
set -euo pipefail
ICI="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
case "${1:-}" in
  image) COMMANDE=Etape0.Mesure FIN='ETAPE0_IMAGE fin' ;;
  shaders) COMMANDE=Etape0.Shaders FIN='ETAPE0_SHADERS' ;;
  profil) COMMANDE=Etape0.Profil FIN='ETAPE0_PROFIL fin' ;;
  *) echo "Usage : $0 image|shaders|profil" >&2; exit 2 ;;
esac
export ETAPE0_TRAVAIL="$ICI/travail/mesure-$1"
# Un journal par série : chaque chiffre publié doit pouvoir être relu.
J="$ICI/travail/mesure-$1-$(date +%Y%m%d-%H%M%S).log"
CACHE="$ICI/travail/ddc"
# Shaders : cache neuf, sinon la charge serait trop légère.
[ "$1" != shaders ] || CACHE="$(mktemp -d "$ICI/travail/ddc-neuf.XXXXXX")"
mkdir -p "$ETAPE0_TRAVAIL"
: >"$J"
"$ICI/rust/isoler.sh" "$ICI/scripts/run.sh" -game -windowed -ResX=1920 -ResY=1080 -nosound -unattended -nosplash \
  -stdout -FullStdOutLogOutput '-DDC=(EnginePak=InstalledEnginePak,Local)' "-LocalDataCachePath=$CACHE" \
  -ExecCmds="$COMMANDE" "${@:2}" >"$J" 2>&1 &
LANCEUR=$!
fermer() {
  local p
  for p in $(pgrep -f Etape0.uproject || true); do
    if tr '\0' '\n' <"/proc/$p/environ" 2>/dev/null | grep -qxF "ETAPE0_TRAVAIL=$ETAPE0_TRAVAIL" &&
      [ "$(basename "$(readlink "/proc/$p/exe")")" = UnrealEditor ]; then kill -TERM "$p" 2>/dev/null || true; fi
  done
}
nettoyer() {
  fermer
  wait "$LANCEUR" 2>/dev/null || true
  [ "$CACHE" = "$ICI/travail/ddc" ] || rm -rf "$CACHE"
}
trap nettoyer EXIT
LIMITE=$((SECONDS + 240))
until grep -aq "$FIN" "$J"; do
  if grep -aqE 'Fatal error|Refusing to run' "$J" || ! kill -0 "$LANCEUR" 2>/dev/null || [ "$SECONDS" -gt "$LIMITE" ]; then
    echo "ÉCHEC, voir $J"
    exit 1
  fi
  sleep 0.5
done
grep -aoE '(ETAPE0_(IMAGE cas|SHADERS)|LogRHI: .*(Device Name|Adapter)).*' "$J"
echo "$J"
[ "$1" = shaders ] || awk -f "$ICI/scripts/ratio.awk" "$J"
