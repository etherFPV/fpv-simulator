#!/usr/bin/env bash
# Prépare le jeu qui se lance sans l'éditeur ni le dépôt. Rien n'est mis en ligne.
# Usage : scripts/empaqueter.sh [Shipping|Development]
# Sortie : travail/paquet/sortie/ : jeu/ (jouer.sh le lance) et l'archive des sources de Betaflight.
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$RACINE"
UE_ROOT="${UE_ROOT:-$HOME/UnrealEngine/5.9}"
VERSION="${1:-Shipping}"
case "$VERSION" in Shipping | Development) ;; *) sed -n 2,4p "$0" >&2; exit 2 ;; esac
P="$RACINE/travail/paquet"
PROJET="$P/projet"
DECORS="${DECORS:-$RACINE/Content/Decor}"
echec() { echo "ÉCHEC : $1" >&2; exit 1; }

if [ -z "${UNREAL_SEUL:-}" ]; then
  [ -z "$(git status --porcelain --untracked-files=no)" ] || echec "changements non enregistrés : le paquet doit venir d'un commit"
  [ -n "$(find "$DECORS/" -name '*.uasset' -print -quit 2>/dev/null)" ] || echec "décors absents : lancer scripts/decors.sh, ou donner DECORS="
  mkdir -p "$P"
  [ "$(df --output=avail -BG "$P" | tail -1 | tr -dc 0-9)" -ge 30 ] || echec "moins de 30 Go libres"
  # Sans Unreal, donc hors du verrou.
  scripts/composants.sh
  UNREAL_SEUL=1 exec flock -o -w 1200 -E 3 "$(git rev-parse --path-format=absolute --git-common-dir)/unreal.verrou" "$0" "$VERSION"
fi

# Le projet vient de git : ni Config/ de la machine, ni fichier non suivi. Ce qui est déjà compilé reste.
NEUF="$P/neuf"
rm -rf "$NEUF" "$P/partiel"
mkdir -p "$NEUF" "$PROJET"
git archive HEAD | tar -x -C "$NEUF"
cp -r empaquetage/Config "$NEUF/Config"
# Fiche propre au paquet : l'éditeur, lui, garde tous ses plugins.
cp empaquetage/DroneSimul.uproject "$NEUF/"
mkdir -p "$NEUF/Content"
cp -rL "$DECORS" "$NEUF/Content/Decor"
cp -r travail/composants/Simulateur travail/composants/Betaflight "$NEUF/"
rsync -rlpc --delete --exclude=Binaries/ --exclude=Intermediate/ --exclude=/Saved/ --exclude=/DerivedDataCache/ --exclude=/ddc/ "$NEUF/" "$PROJET/"
rm -rf "$NEUF" "$PROJET/Saved/StagedBuilds" "$PROJET/Saved/Cooked" "$PROJET/sortie"

# Chemins neutres, pour cette commande seule : le moteur, le projet et le dossier personnel sont vus
# sous /mnt. Sinon le nom du compte entre dans le programme. Réseau isolé, comme scripts/isoler.sh.
# Les outils d'Epic écrivent leurs journaux et réglages dans le dossier du moteur : une couche en
# mémoire, jetée à la fin, reçoit ces fichiers, et l'installation reste intacte.
neutre() {
  # shellcheck disable=SC2016
  unshare -rmn sh -c 'u=$1 g=$2 moteur=$3 projet=$4; shift 4
    ip link set lo up && mount -t tmpfs tmpfs /mnt &&
    mkdir -p /mnt/moteur /mnt/jeu /mnt/maison/.config /mnt/maison/.local/share /mnt/couche/ecrits /mnt/couche/travail &&
    mount -t overlay overlay -o "userxattr,lowerdir=$moteur,upperdir=/mnt/couche/ecrits,workdir=/mnt/couche/travail" /mnt/moteur && mount --bind "$projet" /mnt/jeu && cd /mnt/jeu &&
    HOME=/mnt/maison exec unshare --map-user="$u" --map-group="$g" "$@"' _ "$(id -u)" "$(id -g)" "$UE_ROOT" "$PROJET" "$@"
}
# NSS et NSPR : voir scripts/editor.sh.
mkdir -p .nix
for p in nss nspr; do [ -e ".nix/$p" ] || nix build "nixpkgs#$p.out" --out-link ".nix/$p"; done
UE_EXTRA_LIBS="$(realpath .nix/nss)/lib:$(realpath .nix/nspr)/lib"
# L'éditeur prépare le contenu et charge aussi le simulateur : celui du paquet.
export DRONE_SIM_LIB=/mnt/jeu/Simulateur/libdrone_cabi.so
export UE_EXTRA_LIBS uebp_LogFolder=/mnt/jeu/Saved/Journaux DOTNET_CLI_TELEMETRY_OPTOUT=1
unset XDG_CONFIG_HOME XDG_CACHE_HOME XDG_DATA_HOME
J="$P/journal.txt"
# -nodebuginfo : aucun symbole livré. -NoUBA : pas d'écoute réseau.
# shellcheck disable=SC2016
neutre timeout -k 20 5400 steam-run bash -c 'export LD_LIBRARY_PATH="$UE_EXTRA_LIBS:$LD_LIBRARY_PATH"; exec "$@"' _ \
  /mnt/moteur/Engine/Build/BatchFiles/RunUAT.sh BuildCookRun -project=/mnt/jeu/DroneSimul.uproject \
  -platform=Linux "-clientconfig=$VERSION" -build -cook -stage -pak -iostore -nodebuginfo -nop4 -unattended -utf8output \
  -ubtargs=-NoUBA -map=/Engine/Maps/Entry -stagingdirectory=/mnt/jeu/sortie \
  "-AdditionalCookerOptions=-DDC=(EnginePak=InstalledEnginePak,Local) -LocalDataCachePath=/mnt/jeu/ddc" >"$J" 2>&1 ||
  { grep -aE '(error|Error|ERROR|ÉCHEC)[: ]' "$J" | sort -u | head -20 | cut -c1-300 >&2; echec "empaquetage, voir $J"; }

# Assemblage à part ; la sortie précédente n'est remplacée que par un paquet accepté.
S="$P/partiel"
mkdir -p "$S"
mv "$PROJET/sortie/Linux" "$S/jeu"
rm -f "$S"/jeu/Manifest_*.txt "$S/jeu/DroneSimul.sh"
cp empaquetage/jouer.sh "$S/jeu/"
cp -r travail/composants/LICENCES "$S/jeu/"
# Tous les textes des bibliothèques du moteur, même non livrées : aucun ne manque. Sauf ceux des
# plugins vendus à part.
cp -r "$UE_ROOT/Engine/Source/ThirdParty/Licenses" "$S/jeu/LICENCES/UNREAL"
rm -rf "$S/jeu/LICENCES/UNREAL/MarketplacePlugins"
cp travail/composants/betaflight-*-sources.tar.gz "$S/"
if ! scripts/controler-paquet.sh "$S" "$PROJET/Saved/Cooked/Linux"; then
  rm -rf "$P"/REFUSE-*
  mv "$S" "$P/REFUSE-$VERSION"
  echec "paquet refusé, gardé dans $P/REFUSE-$VERSION"
fi
rm -rf "$P/sortie"
mv "$S" "$P/sortie"
echo "Paquet $VERSION prêt : $P/sortie"
du -sh "$P"/sortie/*
