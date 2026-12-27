#!/usr/bin/env bash
# Contrôle avant commit, avec budget de temps (docs/tests.md).
# Usage : scripts/verifier.sh [complet]
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
NIVEAU="${1:-rapide}"
case "$NIVEAU" in
  rapide) BUDGET=60 ;;
  complet) BUDGET=300 ;;
  *) echo "Usage : $0 [complet]" >&2; exit 2 ;;
esac
# cargo-nextest vient de shell.nix.
if ! command -v cargo-nextest >/dev/null; then
  [ -z "${VERIFIER_NIX:-}" ] || { echo "cargo-nextest absent, même dans nix-shell" >&2; exit 1; }
  export VERIFIER_NIX=1
  exec nix-shell --run "scripts/verifier.sh $NIVEAU"
fi
mkdir -p travail
CSV=travail/mesures.csv
[ -f "$CSV" ] || echo "date,niveau,etape,secondes,budget" >"$CSV"
noter() { echo "$(date -Is),$NIVEAU,$1,$2,$BUDGET" >>"$CSV"; }
DEBUT=$SECONDS
etape() {
  local nom="$1" t=$SECONDS
  shift
  "$@" || return
  printf '%-10s %3d s\n' "$nom" "$((SECONDS - t))"
  noter "$nom" "$((SECONDS - t))"
}
# Mesure de temps, sans autre essai en même temps.
NON_MESURABLE=
mesure() {
  local code=0
  etape "$1" "$OLDPWD/scripts/mesurer.sh" "${@:2}" || code=$?
  case "$code" in
    0) ;;
    3) NON_MESURABLE+=" $1" ;;
    *) exit "$code" ;;
  esac
}
for m in rust; do
  pushd "$m" >/dev/null
  # Les mesures restent à la racine du dépôt.
  CSV="$OLDPWD/travail/mesures.csv"
  etape format cargo fmt --check
  etape clippy cargo clippy -q --all-targets -- -D warnings
  etape tests cargo nextest run --cargo-quiet --status-level slow
  etape api-c "$OLDPWD/scripts/essai-c.sh"
  if [ "$NIVEAU" = complet ]; then
    etape licences cargo deny --log-level error check licenses bans sources
    cargo build -q --release -p drone-headless
    cargo build -q --release -p drone-core --example cout
    BINAIRES="${CARGO_TARGET_DIR:-$PWD/target}/release"
    mesure cout chrt -f 10 "$BINAIRES/examples/cout" budget
    mesure cadence scripts/isoler.sh "$BINAIRES/drone-headless" mesure --dossier travail/cadence
    # Ensemble : ces essais attendent surtout Betaflight, qui tourne en temps réel.
    etape vols "$OLDPWD/scripts/vols.sh" "$BINAIRES/drone-headless" &
    VOLS=$!
    etape api-c-vol "$OLDPWD/scripts/essai-c.sh" vol &
    API=$!
    etape sitl env CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER="$OLDPWD/scripts/isoler.sh" \
      cargo nextest run --cargo-quiet --release --profile sitl --run-ignored only
    wait "$VOLS"
    wait "$API"
  fi
  popd >/dev/null
done
TOTAL=$((SECONDS - DEBUT))
noter total "$TOTAL"
echo "Total $NIVEAU : $TOTAL s (budget $BUDGET s)"
if [ "$TOTAL" -gt "$BUDGET" ]; then
  N="$(grep ",$NIVEAU,total," "$CSV" | tail -3 | awk -F, '$4 > $5' | wc -l)"
  echo "ATTENTION : budget dépassé ($N fois sur les 3 derniers contrôles). Voir docs/tests.md." >&2
fi
if [ -n "$NON_MESURABLE" ]; then
  echo "INCOMPLET : non mesurable :$NON_MESURABLE. À relancer sur une machine calme." >&2
  exit 3
fi
