#!/usr/bin/env bash
# Extensions, de bout en bout et avec le vrai programme : signature par une clé jetable, puis
# installations tuées au hasard. Usage : nix-shell --run "scripts/essai-extensions.sh [GRAINE]"
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export DRONE_HEADLESS="${DRONE_HEADLESS:-$RACINE/rust/target/release/drone-headless}"
BASE="$RACINE/extensions/etherfpv.base"
E="$(mktemp -d)" # hors du dépôt : la clé jetable s'y trouve
trap 'rm -rf "$E"' EXIT
rate() { echo "ÉCHEC : $1" >&2; exit 1; }
ext() { "$DRONE_HEADLESS" extension "$@"; }
# refuse MOTIF COMMANDE… : elle doit échouer, pour cette raison.
refuse() {
  local motif="$1" sortie
  shift
  ! sortie="$("$@" 2>&1)" || rate "accepté : $*"
  grep -q "$motif" <<<"$sortie" || rate "« $motif » attendu, reçu : $sortie"
}
# faire VERSION GRAINE_METEO : une extension à nos couleurs, assez lourde pour être coupée en route.
faire() {
  local d="$E/v$1"
  mkdir -p "$d/data/maps"
  cp -r "$BASE/data/maps/bando" "$d/data/maps/"
  sed "s/^seed = .*/seed = $2/" "$BASE/data/weather/calme.toml" >"$d/data/calme.toml"
  for i in $(seq 40); do head -c 200000 /dev/urandom >"$d/data/poids-$i.txt"; done
  cat >"$d/extension.toml" <<FIN
format = "drone-extension"
schema = 1
id = "etherfpv.essai"
version = "$1"
title = { fr = "Essai", en = "Test" }
author = "etherFPV"
license = "CC-BY-4.0"

[[content]]
kind = "weather"
id = "calme"
title = { fr = "Calme", en = "Calm" }
path = "data/calme.toml"
FIN
  "$DRONE_HEADLESS" contenu "$d" --sceller --origine essai >/dev/null
}

(umask 077 && openssl genpkey -algorithm ed25519 -out "$E/essai.pem" && openssl genpkey -algorithm ed25519 -out "$E/autre.pem") 2>/dev/null
signer() { "$RACINE/scripts/signer-extension.sh" "$@"; }
signer --publique "$E/essai.pem" essai-jetable >"$E/cles.toml"
faire 1.0.0 1
faire 1.1.0 2

ext faire "$E/v1.0.0" "$E/nue.dext"
refuse "réservé aux extensions signées" ext installer "$E/nue.dext" "$E/racine" --cles "$E/cles.toml"
signer "$E/v1.0.0" "$E/autre.pem" >/dev/null
ext faire "$E/v1.0.0" "$E/autre.dext"
refuse "signature refusée" ext installer "$E/autre.dext" "$E/racine" --cles "$E/cles.toml"
for v in 1.0.0 1.1.0; do
  signer "$E/v$v" "$E/essai.pem" >/dev/null
  ext faire "$E/v$v" "$E/$v.dext"
done
: >"$E/aucune.toml"
refuse "signature refusée" ext installer "$E/1.0.0.dext" "$E/racine" --cles "$E/aucune.toml"
[ ! -e "$E/racine" ] || rate "un refus a écrit"
chmod 644 "$E/autre.pem"
refuse "lisible par d'autres" signer "$E/v1.0.0" "$E/autre.pem"
git init -q "$E/depot" && install -m 600 "$E/autre.pem" "$E/depot/cle.pem"
refuse "dépôt git" signer "$E/v1.0.0" "$E/depot/cle.pem"
# « Plein air » entière : copiée, signée par la clé jetable, installée, relue comme au lancement.
cp -r "$RACINE/extensions/etherfpv.plein-air" "$E/plein-air"
signer "$E/plein-air" "$E/essai.pem" >/dev/null
ext faire "$E/plein-air" "$E/plein-air.dext"
ext installer "$E/plein-air.dext" "$E/dehors" --cles "$E/cles.toml" >/dev/null
[ "$(ext lister "$BASE" "$E/dehors" --cles "$E/cles.toml")" = $'etherfpv.plein-air\t1.0.0\tofficielle' ] || rate "« Plein air » mal installée"
diff -r "$E/plein-air" "$E/dehors/etherfpv.plein-air/1.0.0" || rate "« Plein air » changée"
echo "Plein air : $(stat -c %s "$E/plein-air.dext") octets, signée, installée et relue"
echo "Signature : clé jetable acceptée, absente, autre et inconnue refusées"

GRAINE="${1:-$RANDOM}"
RANDOM=$GRAINE
R="$E/racine"
etat() { ext lister "$BASE" "$R" --cles "$E/cles.toml"; }
OFFICIELLE=$'etherfpv.essai\t%s\tofficielle'
ext installer "$E/1.0.0.dext" "$R" --cles "$E/cles.toml" >/dev/null
debut=$(date +%s%N)
ext installer "$E/1.1.0.dext" "$R" --cles "$E/cles.toml" >/dev/null
duree=$((($(date +%s%N) - debut) / 1000))
tuees=0 ecriture=0 nouvelles=0
for i in $(seq 30); do
  rm -rf "$R"
  ext installer "$E/1.0.0.dext" "$R" --cles "$E/cles.toml" >/dev/null
  # Lancé sans fonction : le KILL doit viser le programme, pas un shell.
  "$DRONE_HEADLESS" extension installer "$E/1.1.0.dext" "$R" --cles "$E/cles.toml" >/dev/null 2>&1 &
  pid=$!
  attente=$((RANDOM * duree * 5 / 4 / 32768))
  sleep "$(printf '%d.%06d' $((attente / 1000000)) $((attente % 1000000)))"
  kill -KILL "$pid" 2>/dev/null || true
  code=0
  wait "$pid" 2>/dev/null || code=$?
  [ "$code" != 137 ] || tuees=$((tuees + 1))
  # Coupée pendant la copie : le cas qui compte le plus.
  [ ! -e "$R/.en-cours-0" ] || ecriture=$((ecriture + 1))
  vu="$(etat)"
  # shellcheck disable=SC2059
  case "$vu" in
    "$(printf "$OFFICIELLE" 1.0.0)" | "$(printf "$OFFICIELLE" 1.1.0)") ;;
    *) rate "coupure $i, graine $GRAINE : $vu" ;;
  esac
  v="$(cut -f2 <<<"$vu")"
  [ "$v" = 1.0.0 ] || nouvelles=$((nouvelles + 1))
  diff -r "$E/v$v" "$R/etherfpv.essai/$v" >/dev/null || rate "coupure $i, graine $GRAINE : $v mélangée"
  [ -z "$(find "$R" -maxdepth 1 -name ".en-cours*" -o -maxdepth 1 -name ".retire*")" ] || rate "coupure $i, graine $GRAINE : reste non effacé"
done
[ "$tuees" -ge 10 ] && [ "$ecriture" -ge 5 ] && [ "$nouvelles" -ge 1 ] ||
  rate "$tuees tuées, $ecriture pendant la copie, $nouvelles finies sur 30, graine $GRAINE : essai sans valeur"
echo "Coupures : $tuees installations tuées sur 30, dont $ecriture pendant la copie ; $nouvelles nouvelles versions actives ; graine $GRAINE ; jamais de mélange"

# Disque plein : petit disque en mémoire, dans un espace à part. Une page libre de plus à chaque
# essai ; l'installation échoue donc à chaque étape, puis finit par réussir.
petite() {
  mkdir -p "$E/p$1/data"
  cp "$E/v$1/data/calme.toml" "$E/p$1/data/"
  sed '/^\[\[file\]\]/,$d' "$E/v$1/extension.toml" >"$E/p$1/extension.toml"
  "$DRONE_HEADLESS" contenu "$E/p$1" --sceller --origine essai >/dev/null
  signer "$E/p$1" "$E/essai.pem" >/dev/null
  ext faire "$E/p$1" "$E/p$1.dext"
}
petite 1.0.0
petite 1.1.0
mkdir "$E/disque"
export E BASE
unshare -rm bash -euo pipefail -c '
  D="$E/disque"
  ext() { "$DRONE_HEADLESS" extension "$@" --cles "$E/cles.toml"; }
  rate() { echo "ÉCHEC, disque plein, $1" >&2; exit 1; }
  pleins=0 finies=0
  for pages in $(seq 0 20); do
    mount -t tmpfs -o size=1m essai "$D"
    ext installer "$E/p1.0.0.dext" "$D/r" >/dev/null
    dd if=/dev/zero of="$D/plein" bs=4k 2>/dev/null || true
    truncate -s "-$((pages * 4096))" "$D/plein"
    voulue=1.1.0
    if ! dit="$(ext installer "$E/p1.1.0.dext" "$D/r" 2>&1)"; then
      grep -q "plus de place sur le disque (erreur système 28)" <<<"$dit" || rate "$pages pages : $dit"
      pleins=$((pleins + 1)) voulue=1.0.0
    else
      finies=$((finies + 1))
    fi
    vu="$(ext lister "$BASE" "$D/r")" || rate "$pages pages : le jeu ne s ouvre plus"
    [ "$vu" = "$(printf "etherfpv.essai\t%s\tofficielle" "$voulue")" ] || rate "$pages pages : $vu"
    diff -r "$E/p$voulue" "$D/r/etherfpv.essai/$voulue" >/dev/null || rate "$pages pages : $voulue mélangée"
    rm "$D/plein"
    ext installer "$E/p1.1.0.dext" "$D/r" >/dev/null || rate "$pages pages : bloqué une fois la place rendue"
    umount "$D"
  done
  # Quatre fichiers écrits, une page chacun : météo, manifeste, signature, état. Un refus pour chacun.
  [ "$pleins" -eq 4 ] && [ "$finies" -ge 1 ] || rate "$pleins refus, $finies réussites : essai sans valeur"
  echo "Disque plein : $pleins installations refusées, $finies finies, l ancienne version toujours intacte"
'

# Un dossier du joueur monté chez nous n'est jamais vidé, même s'il est sur le même disque.
unshare -rm bash -euo pipefail -c '
  R="$E/montee" J="$E/joueur"
  ext() { "$DRONE_HEADLESS" extension "$@" --cles "$E/cles.toml"; }
  rate() { echo "ÉCHEC, montage, $1" >&2; exit 1; }
  for place in .vue-etherfpv.essai .en-cours-0 .retire-0 etherfpv.essai etherfpv.essai/0.9.0 etherfpv.essai/1.0.0/data; do
    rm -rf "$R" "$J"
    mkdir -p "$J/etherfpv.essai" "$J/1.0.0"
    touch "$J/precieux.txt" "$J/etherfpv.essai/a" "$J/1.0.0/a"
    ext installer "$E/1.0.0.dext" "$R" >/dev/null
    rm -f "$R/.vue-etherfpv.essai"
    mkdir -p "$R/$place"
    mount --bind "$J" "$R/$place"
    for geste in "installer $E/1.1.0.dext $R" "retirer etherfpv.essai $R" "revenir etherfpv.essai $R" "lister $BASE $R"; do
      # shellcheck disable=SC2086
      ! dit="$(ext $geste 2>&1)" || rate "$place : ${geste%% *} accepté"
      grep -q "est monté dans" <<<"$dit" || rate "$place : $dit"
    done
    [ "$(find "$J" -type f | wc -l)" = 3 ] || rate "$place : fichiers du joueur perdus"
    umount "$R/$place"
  done
  echo "Montage : six places refusées, aucun fichier du joueur effacé"
'
