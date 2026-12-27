#!/usr/bin/env bash
# Contrôles de l'essai dans Unreal, sans affichage : scripts/essais-unreal.sh [scenario...]
# Scénarios : marche, unreal-tue, betaflight-tue, cycles. En parallèle, chacun dans son réseau isolé.
set -euo pipefail
ICI="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
[ $# -gt 0 ] || set -- marche unreal-tue betaflight-tue cycles

# Processus du scénario : exécutable $1, reconnu par sa variable ETAPE0_TRAVAIL.
processus() {
  local p
  for p in $(pgrep -f "$1" || true); do
    if [ "$(basename "$(readlink "/proc/$p/exe" 2>/dev/null)")" = "$1" ] &&
      tr '\0' '\n' <"/proc/$p/environ" 2>/dev/null | grep -qxF "ETAPE0_TRAVAIL=$ETAPE0_TRAVAIL"; then
      echo "$p"
    fi
  done
}
attendre() { # secondes, motif
  local fin=$((SECONDS + $1))
  until grep -aqE "$2" "$JOURNAL"; do
    if grep -qaE 'Fatal error|Critical error|Refusing to run' "$JOURNAL"; then
      echo "$NOM : ÉCHEC, Unreal a planté, voir $JOURNAL"
      return 1
    fi
    [ "$SECONDS" -lt "$fin" ] || { echo "$NOM : ÉCHEC, attendu « $2 »"; return 1; }
    sleep 0.3
  done
}
aucun_betaflight() {
  sleep 3
  [ -z "$(processus betaflight_SITL.elf)" ] || { echo "$NOM : ÉCHEC, Betaflight encore présent"; return 1; }
}
scenario() {
  NOM="$1"
  export ETAPE0_TRAVAIL="$ICI/travail/unreal-$NOM"
  JOURNAL="$ICI/travail/unreal-$NOM.log"
  # Zen, le cache habituel, passe par le réseau local : cache par fichiers à la place.
  mkdir -p "$ETAPE0_TRAVAIL"
  : >"$JOURNAL"
  trap 'kill -9 $(processus UnrealEditor) $(processus betaflight_SITL.elf) 2>/dev/null || true' EXIT
  "$ICI/rust/isoler.sh" "$ICI/scripts/run.sh" -game -nullrhi -nosound '-DDC=(EnginePak=InstalledEnginePak,Local)' "-LocalDataCachePath=$ICI/travail/ddc" -unattended -nosplash \
    -stdout -FullStdOutLogOutput "${@:2}" >"$JOURNAL" 2>&1 &
  attendre 90 'ETAPE0 state=2'
  local bf ue
  bf="$(processus betaflight_SITL.elf)"
  ue="$(processus UnrealEditor)"
  [ -n "$ue" ] || { echo "$NOM : ÉCHEC, Unreal introuvable"; return 1; }
  case "$NOM" in
    marche)
      attendre 60 'ETAPE0 state=2 .*steps=3[0-9]{4} '
      kill -TERM "$ue"
      aucun_betaflight
      grep -aoE 'ETAPE0 state=2.*' "$JOURNAL" | tail -1 | tee "$ETAPE0_TRAVAIL/mesure.txt" |
        awk '{for(i=2;i<=NF;i++){split($i,a,"=");v[a[1]]=a[2]}
          r=v["steps"] ? v["replies"]/v["steps"] : 0; printf "marche : ratio=%.4f %s\n", r, $0; ok=(r>=0.99)} END{exit !ok}'
      ;;
    unreal-tue)
      [ -n "$bf" ] || { echo "$NOM : ÉCHEC, Betaflight introuvable"; return 1; }
      kill -9 "$ue"
      aucun_betaflight
      ;;
    betaflight-tue)
      kill -9 "$bf"
      attendre 5 'ETAPE0 state=3'
      local n
      n="$(grep -ac 'ETAPE0 state=3' "$JOURNAL")"
      sleep 3
      [ "$(grep -ac 'ETAPE0 state=3' "$JOURNAL")" -gt "$n" ] || { echo "$NOM : ÉCHEC, Unreal bloqué"; return 1; }
      ;;
    cycles)
      attendre 90 'ETAPE0_CYCLES'
      grep -aq 'cycles=20 echecs=0 restants=0' "$JOURNAL" || { grep -a ETAPE0_CYCLES "$JOURNAL"; return 1; }
      ;;
  esac
  echo "$NOM : réussi"
}

pids=()
for s in "$@"; do
  # `set -e` est ignoré dans un `if` : chaque scénario a son propre processus.
  if [ "$s" = cycles ]; then
    (set -e; scenario "$s" -ExecCmds="Etape0.Cycles 20") &
  else
    (set -e; scenario "$s") &
  fi
  pids+=($!)
done
echec=0
for p in "${pids[@]}"; do wait "$p" || echec=1; done
exit "$echec"
