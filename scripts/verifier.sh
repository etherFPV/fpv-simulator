#!/usr/bin/env bash
# Contrôle avant commit, avec budget de temps (docs/tests.md).
# Usage : scripts/verifier.sh [complet|mesures]
# « mesures » : seulement le coût et la cadence, pour finir un « complet » INCOMPLET (code 3).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
NIVEAU="${1:-rapide}"
case "$NIVEAU" in
  rapide) BUDGET=60 ;;
  complet) BUDGET=300 ;;
  mesures) BUDGET=120 ;;
  *) echo "Usage : $0 [complet|mesures]" >&2; exit 2 ;;
esac
# Sans lui, chaque vol échoue après 20 s d'attente.
SITL=external/betaflight/obj/main/betaflight_SITL.elf
[ "$NIVEAU" = rapide ] || [ -x "$SITL" ] || { echo "Betaflight absent de cette copie : $SITL" >&2; exit 1; }
# cargo-nextest vient de shell.nix.
if ! command -v cargo-nextest >/dev/null; then
  [ -z "${VERIFIER_NIX:-}" ] || { echo "cargo-nextest absent, même dans nix-shell" >&2; exit 1; }
  export VERIFIER_NIX=1
  exec nix-shell --run "scripts/verifier.sh $NIVEAU"
fi
source scripts/charge.sh
mkdir -p travail
CSV=travail/mesures.csv
CSV="$PWD/$CSV"
[ -f "$CSV" ] || echo "date,niveau,etape,secondes,budget,resultat" >"$CSV"
noter() { echo "$(date -Is),$NIVEAU,$1,$2,$BUDGET,$3" >>"$CSV"; }
DEBUT=$SECONDS
ATTENTE=0
# Commit contrôlé, relevé avant de commencer ; vide si un fichier est modifié, ou nouveau et non ignoré.
propre() { [ -n "$(git status --porcelain --untracked-files=normal)" ] || git rev-parse HEAD; }
CONTROLE="$(propre)"
# Un contrôle raté ou coupé laisse aussi sa trace.
rate() {
  noter total "$((SECONDS - DEBUT - ATTENTE))" echec
  # drone-compare note son commit à la compilation : un commit fait ensuite fait échouer son essai.
  [ -z "$CONTROLE" ] || [ "$(git rev-parse HEAD)" = "$CONTROLE" ] ||
    echo "Le commit a changé pendant ce contrôle : résultat sans valeur, à refaire" >&2
}
trap rate EXIT
etape() {
  local nom="$1" t=$SECONDS code=0
  shift
  "$@" 8>&- 9>&- || code=$?
  # 3 veut dire « non mesurable » : réservé aux mesures.
  case "$code:$nom" in 3:cout | 3:cout-meteo | 3:cout-cartes | 3:cadence | 3:cadence-isolee | 3:vols) ;; 3:*) code=1 ;; esac
  printf '%-10s %3d s\n' "$nom" "$((SECONDS - t))"
  case "$code" in
    0) noter "$nom" "$((SECONDS - t))" ok ;;
    3) noter "$nom" "$((SECONDS - t))" non-mesurable ;;
    *) noter "$nom" "$((SECONDS - t))" echec ;;
  esac
  return "$code"
}
# Garde le nom des essais ratés : un essai qui échoue de temps en temps se voit dans la durée.
ECHECS="$PWD/travail/echecs.csv"
essais() {
  local code=0 sortie noms quand
  sortie="$(mktemp)"
  "$@" 2>&1 | tee "$sortie" || code=$?
  if [ "$code" != 0 ]; then
    noms="$(sed -nE 's/^ *(FAIL|TIMEOUT|ABORT|SIG[A-Z]+) \[[^]]*\] (\([^)]*\) *)?//p' "$sortie" | sort -u)"
    quand="$(date -Is),$(git describe --always --dirty --abbrev=9),$(cut -d' ' -f1 /proc/loadavg)"
    [ -f "$ECHECS" ] || echo "date,commit,charge,essai" >"$ECHECS"
    while read -r nom; do echo "$quand,$nom"; done <<<"${noms:-aucun nom : compilation ou arrêt}" >>"$ECHECS"
  fi
  rm -f "$sortie"
  return "$code"
}
# Verrou commun à toutes les copies : partagé (-s) pour compiler et essayer, seul (-x) pour
# mesurer un temps. L'attente ne compte pas dans le budget.
exec 9>"$(git rev-parse --git-common-dir)/mesure.verrou"
verrou() {
  local t=$SECONDS code=0
  flock -w 300 "$1" 9 || code=$?
  ATTENTE=$((ATTENTE + SECONDS - t))
  return "$code"
}
# Un seul contrôle long à la fois, toutes copies réunies : deux ensemble faussent les vols en temps réel.
if [ "$NIVEAU" != rapide ]; then
  exec 8>"$(git rev-parse --git-common-dir)/complet.verrou"
  T=$SECONDS
  flock -n 8 || { echo "Un autre contrôle long tourne : attente, 20 min au plus"; flock -w 1200 8; } ||
    { echo "Un autre contrôle long tourne depuis 20 min : rien n'a été essayé" >&2; exit 1; }
  ATTENTE=$((ATTENTE + SECONDS - T))
fi
# Mesure de temps, sans autre essai en même temps.
NON_MESURABLE=
mesure() {
  local code=0
  etape "$1" env VERROU_TENU=1 "$OLDPWD/scripts/mesurer.sh" "${@:2}" || code=$?
  case "$code" in
    0) ;;
    3) NON_MESURABLE+=" $1" ;;
    *) exit "$code" ;;
  esac
}
# Shipping ne compile pas les journaux : un appel dans la condition de UE_CLOG n'y est jamais fait.
journaux() {
  local code=0
  git grep -nE 'UE_CLOG\([^,]*[A-Za-z0-9_]\(' "$@" -- ':/Plugins' ':/Source' || code=$?
  [ "$code" = 1 ] || { echo "ÉCHEC : appel dans la condition d'un journal, absent de la version Shipping" >&2; return 1; }
}
# Tout ce que lisent les essais Rust, fichiers nouveaux compris : le dépôt, sauf le C++ du jeu et les textes
# qu'aucun programme ne lit. Le reste de `docs` compte : un essai lit les fiches de `docs/formation-a2`.
lu_par_rust() {
  { git ls-files -z --cached --others --exclude-standard -- . ':!Source' ':!Plugins/*/Source/*' \
      ':!docs/superpowers' ':!docs/etudes' ':!docs/decisions.md' ':!docs/tests.md' | xargs -0 sha256sum
    command -v cargo-nextest gcc; } 2>&1 | sha256sum
}
DEJA_VU="$PWD/travail/rust-reussi.txt"
EMPREINTE="$(lu_par_rust)"
for m in rust; do
  pushd "$m" >/dev/null
  verrou -s || { echo "Une mesure bloque les contrôles depuis 5 min" >&2; exit 1; }
  [ "$NIVEAU" = mesures ] || etape journaux journaux
  [ "$NIVEAU" = mesures ] || etape textes-vol python3 "$OLDPWD/scripts/textes-vol.py"
  if [ "$NIVEAU" = rapide ] && [ "$(cat "$DEJA_VU" 2>/dev/null)" = "$EMPREINTE" ]; then
    echo "Rust déjà contrôlé : seuls le C++ du jeu ou des documents ont changé depuis"
  elif [ "$NIVEAU" != mesures ]; then
    etape format cargo fmt --check
    etape clippy cargo clippy -q --all-targets -- -D warnings
    etape tests essais cargo nextest run --cargo-quiet --status-level slow
    etape api-c "$OLDPWD/scripts/essai-c.sh"
    etape decors python3 "$OLDPWD/scripts/essai-decors.py"
    [ "$(cd "$OLDPWD" && lu_par_rust)" != "$EMPREINTE" ] || echo "$EMPREINTE" >"$DEJA_VU"
  fi
  if [ "$NIVEAU" = complet ]; then
    etape licences cargo deny --log-level error check licenses bans sources
  fi
  if [ "$NIVEAU" != rapide ]; then
    cargo build -q --release -p drone-headless -p hangar-cli
    cargo build -q --release -p drone-core --example cout
    cargo build -q --release -p drone-runtime --example cout_meteo
    COUT_CARTES=(cargo nextest run --cargo-quiet --release --profile sitl --run-ignored only -p dscol --test cost)
    "${COUT_CARTES[@]}" --no-run
    # Compilés avant les mesures : compiler pendant les vols les fausserait.
    [ "$NIVEAU" != complet ] || cargo nextest run --cargo-quiet --release --profile sitl --run-ignored only --no-run
    [ "$NIVEAU" != complet ] || cargo build -q -p drone-cabi -p map-cli -p drone-headless -p drone-pilot
    BINAIRES="${CARGO_TARGET_DIR:-$PWD/target}/release"
    if verrou -x; then
      mesure cout chrt -f 10 "$BINAIRES/examples/cout" budget
      mesure cout-meteo chrt -f 10 "$BINAIRES/examples/cout_meteo" budget
      mesure cout-cartes env -C rust "${COUT_CARTES[@]}" -j 1
      mesure cadence scripts/isoler.sh "$BINAIRES/drone-headless" mesure --dossier travail/cadence
      # Comme en partie à plusieurs : Betaflight derrière des prises transmises.
      mesure cadence-isolee scripts/isoler.sh "$BINAIRES/drone-headless" mesure --secondes 20 --reseau isole \
        --dossier travail/cadence-isolee
    else
      NON_MESURABLE=" cout cout-meteo cout-cartes cadence cadence-isolee"
    fi
  fi
  if [ "$NIVEAU" = complet ]; then
    verrou -s || { echo "Une mesure bloque les contrôles depuis 5 min" >&2; exit 1; }
    AVANT="$(compter)"
    # Ensemble : ces essais attendent surtout Betaflight, qui tourne en temps réel.
    etape vols "$OLDPWD/scripts/vols.sh" "$BINAIRES/drone-headless" &
    VOLS=$!
    etape api-c-vol "$OLDPWD/scripts/essai-c.sh" vol &
    API=$!
    SITL_CODE=0 API_CODE=0 CODE=0
    # `shapes_fly` (formes de l'atelier) se demande à part : plus d'une minute par forme, chemins en variables.
    etape sitl env CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER="$OLDPWD/scripts/isoler.sh" \
      cargo nextest run --cargo-quiet --release --profile sitl --run-ignored only \
      -E 'not binary_id(dscol::cost) and not test(/shapes_fly/)' || SITL_CODE=$?
    # Tous finis avant de juger : sinon des vols continuent après l'échec, sans verrou, et leur résultat est perdu.
    wait "$API" || API_CODE=$?
    wait "$VOLS" || CODE=$?
    AUTRES="$(autres "$AVANT" "$(compter)")"
    # Un silence de Betaflight sur une machine chargée ne prouve rien : seuls, les vols décident.
    if [ "$CODE" = 3 ] && trop "$AUTRES" && verrou -x; then
      echo "Silence de Betaflight, $AUTRES cœurs pris par d'autres programmes : vols refaits seuls"
      rm -rf "$OLDPWD/travail/vols-charge" && mv "$OLDPWD/travail/vols" "$OLDPWD/travail/vols-charge"
      CODE=0
      etape vols-seuls env VERROU_TENU=1 "$OLDPWD/scripts/mesurer.sh" "$OLDPWD/scripts/vols.sh" "$BINAIRES/drone-headless" || CODE=$?
    fi
    [ "$CODE$SITL_CODE$API_CODE" = 000 ] || exit 1
  fi
  popd >/dev/null
done
TOTAL=$((SECONDS - DEBUT - ATTENTE))
trap - EXIT
RESULTAT="$([ -n "$NON_MESURABLE" ] && echo non-mesurable || echo ok)"
noter total "$TOTAL" "$RESULTAT"
# Preuve lue avant une fusion, commune à toutes les copies : rien n'y est écrit après un échec.
if [ -n "$CONTROLE" ] && [ "$CONTROLE" = "$(propre)" ]; then
  echo "$CONTROLE $NIVEAU $RESULTAT" >>"$(git rev-parse --path-format=absolute --git-common-dir)/controles.txt"
elif [ "$NIVEAU" != rapide ]; then
  echo "Aucune preuve notée pour ce commit : fichiers modifiés, ou nouveaux et non ignorés" >&2
fi
[ "$ATTENTE" = 0 ] || echo "Attente d'autres contrôles : $ATTENTE s, hors budget"
[ "$NIVEAU" != mesures ] || echo "Commit mesuré : $(git describe --always --dirty --abbrev=9)"
echo "Total $NIVEAU : $TOTAL s (budget $BUDGET s)"
if [ "$TOTAL" -gt "$BUDGET" ]; then
  N="$(grep ",$NIVEAU,total," "$CSV" | grep -v ',echec$' | tail -3 | awk -F, '$4 > $5' | wc -l)"
  echo "ATTENTION : budget dépassé ($N fois sur les 3 derniers contrôles). Voir docs/tests.md." >&2
fi
if [ -n "$NON_MESURABLE" ]; then
  echo "INCOMPLET : non mesurable :$NON_MESURABLE. À relancer seul : scripts/verifier.sh mesures" >&2
  exit 3
fi
