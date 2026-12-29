#!/usr/bin/env bash
# Vols scriptés avec le vrai Betaflight, tous en même temps, chacun dans son réseau isolé.
# Usage : scripts/vols.sh [programme drone-headless]
# Code 3 : seuls des silences de Betaflight ont échoué ; à refaire au calme, ce n'est pas une réussite.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
PROGRAMME="${1:-rust/target/release/drone-headless}"
# Lancé seul : compiler d'abord, sinon il ferait voler un ancien programme.
[ -n "${1:-}" ] || (cd rust && env -u CARGO_TARGET_DIR cargo build -q --release -p drone-headless)
DOSSIER="$PWD/travail/vols"
DRONES=extensions/etherfpv.base/data/drones
rm -rf "$DOSSIER"
mkdir -p "$DOSSIER"
lancer() {
  local nom="$1"
  shift
  timeout 100 scripts/isoler.sh "$PROGRAMME" "$@" --dossier "$DOSSIER/$nom" \
    --journal "$DOSSIER/$nom.dsvol" >"$DOSSIER/$nom.txt" 2>&1 &&
    "$PROGRAMME" rejeu "$DOSSIER/$nom.dsvol" >>"$DOSSIER/$nom.txt" 2>&1
}
# Parcours contrôlés, à toute la vitesse estimée : ce que le contrôle accepte doit se voler.
# Sans rejeu : `rejeu` ne connaît que le sol plat.
parcours() {
  local nom="$1"
  shift
  timeout 100 scripts/isoler.sh "$PROGRAMME" parcours "$@" --allure 1 \
    --dossier "$DOSSIER/$nom" >"$DOSSIER/$nom.txt" 2>&1
}
# Leçon volée bien, puis mal, et jugée au rejeu. Troisième argument : ce vol seulement.
lecon() {
  local nom="$1${3:+-$3}"
  timeout "${2:-100}" scripts/isoler.sh "$PROGRAMME" lecon "extensions/etherfpv.base/data/lessons/$1.toml" \
    maps/ecole/terrain-ecole.json ${3:+--partie "$3"} --dossier "$DOSSIER/$nom" --journal "$DOSSIER/$nom.dsvol" \
    >"$DOSSIER/$nom.txt" 2>&1
}
# Contre-la-montre : le rejeu redonne chaque événement du jeu, à la nanoseconde. Le fantôme du
# premier tour, relu pendant le second, est à 1 cm du vol.
chrono() {
  local carte="$1" t="$DOSSIER/chrono" passages tours
  parcours chrono "$carte" --mode contre-la-montre --tours 2 --journal "$t.dsvol" \
    --profil "$t-profil" || return
  "$PROGRAMME" rejeu "$t.dsvol" --carte "$carte" >"$t-rejeu.txt" 2>&1 || { cat "$t-rejeu.txt" >>"$t.txt"; return 1; }
  # Le vol s'arrête de lire avant la fin du journal : le rejeu peut en dire plus, jamais autre chose.
  grep '^  jeu ' "$t.txt" >"$t.a"
  grep '^  jeu ' "$t-rejeu.txt" | head -n "$(wc -l <"$t.a")" >"$t.b"
  diff "$t.a" "$t.b" >>"$t.txt" || return 1
  passages="$(grep -c ' Gate {' "$t.a")"
  tours="$(grep -c ' Lap {' "$t.a")"
  echo "$passages passages, $tours tours, rejeu identique" >>"$t.txt"
  [ "$passages" = 21 ] && [ "$tours" = 2 ]
}
# Drone composé par l'atelier : deux vols en même temps. Son dossier de travail est
# refusé dans un dépôt.
atelier() {
  local dossier code=0
  dossier="$(mktemp -d)"
  local hangar=("$(dirname "$PROGRAMME")/drone-hangar" --workspace "$dossier")
  { "${hangar[@]}" create essai --from generic-5in &&
    timeout 120 "${hangar[@]}" validate essai --headless "$PROGRAMME"; } \
    >"$DOSSIER/atelier.txt" 2>&1 || code=$?
  rm -rf "$dossier"
  return "$code"
}
declare -A PID
atelier & PID[atelier]=$!
chrono maps/tests/anneau-10.json & PID[chrono]=$!
# La plongée seule : la suite passe un trou de dalle, limite connue (maps/freestyle/README.md).
parcours tour maps/freestyle/bando-freestyle-course.json --jusqu-a p04-pied-de-tour & PID[tour]=$!
parcours maison maps/tests/maison-controle.json --drone "$DRONES"/whoop-65-1s/physics.toml \
  --reglages "$DRONES"/whoop-65-1s/betaflight.txt & PID[maison]=$!
# Tombé sur le dos dans la maison, remis à l'endroit par le jeu, puis redécollé.
retourne() {
  local t="$DOSSIER/retourne" carte=maps/interieur/maison.json
  timeout 100 scripts/isoler.sh "$PROGRAMME" retourne "$carte" --drone "$DRONES"/whoop-65-1s/physics.toml \
    --reglages "$DRONES"/whoop-65-1s/betaflight.txt --dossier "$t" --journal "$t.dsvol" >"$t.txt" 2>&1 &&
    "$PROGRAMME" rejeu "$t.dsvol" --carte "$carte" >>"$t.txt" 2>&1
}
retourne & PID[retourne]=$!
lancer vol vol & PID[vol]=$!
lancer petit-drone vol --drone "$DRONES"/whoop-65-1s/physics.toml \
  --reglages "$DRONES"/whoop-65-1s/betaflight.txt & PID[petit-drone]=$!
lancer reference vol --drone "$DRONES"/reference-5inch-6s/physics.toml \
  --reglages "$DRONES"/reference-5inch-6s/betaflight.txt & PID[reference]=$!
lancer venteux meteo --meteo extensions/etherfpv.base/data/weather/venteux.toml & PID[venteux]=$!
lancer pannes pannes & PID[pannes]=$!
for i in 1 2 3 4 5; do
  lecon "lecon-$i" & PID[lecon-$i]=$!
done
# Préparation A2 : « un pour un » monte deux fois à 60 m. À la suite, 134 s [Mesuré] : ensemble. Les
# autres leçons gardent leurs deux vols dans la même session.
lecon a2-un-pour-un 150 1 & PID[a2-un-pour-un-1]=$!
lecon a2-un-pour-un 150 2 & PID[a2-un-pour-un-2]=$!
lecon a2-arret & PID[a2-arret]=$!
lecon a2-basse-vitesse 150 & PID[a2-basse-vitesse]=$!
for i in 0 1 2 3 4; do
  lancer "reapparitions-$i" reapparitions --serie "$i" & PID[reapparitions-$i]=$!
done
# Vrai si le vol n'a raté que la règle des silences, sensible à la charge de la machine.
silence_seul() {
  local rates
  rates="$(grep -aE '^ *✘' "$1" || true)"
  [ -n "$rates" ] && ! grep -qv '✘ Silences' <<<"$rates"
}
ECHEC=0
for nom in "${!PID[@]}"; do
  CODE=0
  wait "${PID[$nom]}" || CODE=$?
  if [ "$CODE" = 0 ]; then
    echo "✔ $nom : $(tail -1 "$DOSSIER/$nom.txt")"
  else
    # Code 1 : le vol est allé au bout. Un plantage ou un délai dépassé reste un échec.
    if [ "$CODE" = 1 ] && [ "$ECHEC" != 1 ] && silence_seul "$DOSSIER/$nom.txt"; then ECHEC=3; else ECHEC=1; fi
    echo "✘ $nom" && cat "$DOSSIER/$nom.txt"
  fi
done
exit "$ECHEC"
