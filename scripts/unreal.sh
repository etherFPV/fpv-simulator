#!/usr/bin/env bash
# Compile et lance le jeu dans Unreal.
# Usage : scripts/unreal.sh compiler
#         scripts/unreal.sh voler [options Unreal]   menus, puis radio, manette ou clavier ; -DroneModele= ou -DroneCarte= vole tout de suite
#         scripts/unreal.sh essai [options Unreal]   vol automatique, isolé, avec image et mesures
#         scripts/unreal.sh carte PAQUET [options]   vole une carte de drone-map generate ou publish
#         scripts/unreal.sh essai-petit              le même vol avec le petit drone caréné
#         scripts/unreal.sh essai-reference          le même vol avec le 5 pouces de référence
#         scripts/unreal.sh essai-interieur          le petit drone passe une porte puis sous une table
#         scripts/unreal.sh essai-carte              crée, génère deux fois et vole la carte d'essai
#         scripts/unreal.sh essai-base               vole une carte du catalogue, et refuse des contenus inconnus
#         scripts/unreal.sh essai-bando              touche un câble puis un mur du bâtiment d'essai
#         scripts/unreal.sh essai-meteo              un tour de portiques dans les rafales, puis dans la brume
#         scripts/unreal.sh essai-chrono             deux tours classés : temps et écart affichés sont ceux du simulateur
#         scripts/unreal.sh essai-lecon a2           seulement les trois leçons de préparation A2, réussies, consigne lue en vol
#         scripts/unreal.sh essai-lecon              les cinq leçons et les trois de préparation A2 réussies ; la 2 recommencée gaz agités : bilan, conseil et trace, en français et en anglais
#         scripts/unreal.sh essai-trace              coût de la trace d'un essai, 4 000 points ; machine calme
#         scripts/unreal.sh essai-records            record et fantôme gardés d'un lancement du jeu à l'autre, et séparés par la météo
#         scripts/unreal.sh essai-recommencer        choc, interrupteur baissé : le drone reste sur place ; retour demandé, interrupteur relevé : armé au départ en moins de 5 s
#         scripts/unreal.sh essai-chute              le mur casse des hélices : le drone doit tomber ; courbe dans travail/unreal-chute/chute.csv
#         scripts/unreal.sh essai-reprise            même choc, puis désarmer, retourner, réparer, réarmer : le drone repart d'où il est tombé ; trois captures
#         scripts/unreal.sh essai-menus              vols choisis dans les menus, au clavier puis à la manette virtuelle (/dev/uinput), et captures
#         scripts/unreal.sh essai-atelier            drone composé dans les menus, volé, batterie changée, revolé ; dossier de joueur d'essai
#         scripts/unreal.sh essai-mondes             un vol sur Mars puis un sur Titan, choisis dans les menus, et captures
#         scripts/unreal.sh essai-course             trois adversaires choisis dans le menu, trois tours, classement, revanche ; environ 3 min
#         scripts/unreal.sh essai-duel               duel laser entier contre l'ordinateur, une image par état de l'écran ; environ 2 min
#         scripts/unreal.sh essai-arrivee            le drone d'essai finit une course contre l'ordinateur : place et temps affichés
#         scripts/unreal.sh rendu|rendu-interieur    mesure l'affichage de 2 000 objets, ou d'une pièce, en 1080p
#         scripts/unreal.sh essai-rendu              la même mesure sur le bando du jeu, écran virtuel ; pour mesurer-adversaires.py
#         scripts/unreal.sh essai-fantome            image et coût du fantôme, à 5, 20 et 60 m, aux couleurs des deux thèmes ; « sans adversaires » : coût des trois adversaires
#         scripts/unreal.sh latence                  délai pose-image selon les réglages d'affichage
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
UE_ROOT="${UE_ROOT:-$HOME/UnrealEngine/5.9}"
PROJET="$RACINE/DroneSimul.uproject"
source "$RACINE/scripts/jeu.sh"
CARTE="/Engine/Maps/Entry?game=/Script/DroneSim.DroneGameMode"
lancer() {
  # NSS et NSPR : voir scripts/editor.sh.
  mkdir -p "$RACINE/.nix"
  for p in nss nspr; do
    [ -e "$RACINE/.nix/$p" ] || nix build "nixpkgs#$p.out" --out-link "$RACINE/.nix/$p"
  done
  UE_EXTRA_LIBS="$RACINE/.nix/nss/lib:$RACINE/.nix/nspr/lib" "${LIMITE[@]}" "${ISOLER[@]}" steam-run bash -c \
    'export LD_LIBRARY_PATH="$UE_EXTRA_LIBS:$LD_LIBRARY_PATH"; exec "$@"' _ \
    "$UE_ROOT/Engine/Binaries/Linux/UnrealEditor" "$PROJET" "$@"
}
# Dossier d'essai vide. Réseau isolé : le cache d'Unreal doit être un dossier local.
preparer() {
  mkdir -p "$J"
  rm -f "$J"/*.png "$J/journal.txt"
  ISOLER=("$RACINE/scripts/isoler.sh")
  COMMUN=(-unattended -nosplash -stdout -FullStdOutLogOutput '-DDC=(EnginePak=InstalledEnginePak,Local)' "-LocalDataCachePath=$RACINE/travail/unreal/ddc")
}
# jouer JOURNAL [options] : lance le jeu et refuse un jeu figé, planté ou sorti en erreur. Au-delà de
# DELAI secondes il est figé, et arrêté ici pour rendre le verrou.
# Carte son factice : le son est calculé, mais personne ne l'entend.
jouer() {
  local journal="$1" code=0 LIMITE=(timeout -k 10 "${DELAI:-300}")
  shift
  SDL_AUDIODRIVER=dummy SDL_AUDIO_DRIVER=dummy lancer "$@" >"$journal" 2>&1 || code=$?
  controler_sortie "$code" "$journal" "${DELAI:-300}"
}
# Vol automatique. Chaque vol a son dossier de fichiers : plusieurs jeux volent ensemble. Le jeu
# s'arrête seul après 180 s.
vol_essai() {
  jouer "$J/journal.txt" "$CARTE" -game -windowed -ResX=1280 -ResY=720 -DroneDemo \
    "-DroneCapture=$J/vol.png" "-DroneDossier=$J/jeu" "${COMMUN[@]}" "$@" -abslog="$J/journal-ue.txt"
}
# Son produit, portique passé, mur touché en vol (pas le sol), et choc à moins de 1 cm de la
# surface visible.
controler_vol() {
  grep -aqE 'DRONESIM_SON secondes=[0-9]{2}.* crete=0\.[0-9]*[1-9]' "$J/journal.txt" &&
    [ -s "$J/vol.png" ] && grep -aq 'LogDroneSim.*Portique 1' "$J/journal.txt" &&
    grep -aq 'DRONESIM_MUR' "$J/journal.txt" &&
    grep -ao 'DRONESIM_CHOC.*' "$J/journal.txt" |
    awk '{ sub(/.*ecart_cm=/, ""); n++; if ($0 + 0 > 1) mauvais++ } END { exit !(n && !mauvais) }' ||
    { echo "ÉCHEC : voir $J" >&2; exit 1; }
  # Posé au départ, la hauteur affichée est nulle, même sur une carte dont le sol est à 10 m.
  grep -ao 'DRONESIM_DEMO t=.*hauteur=.*' "$J/journal.txt" | head -1 |
    awk '{ sub(/.*hauteur=/, ""); juste = $0 < 0.1 && $0 > -0.1 } END { exit !juste }' ||
    { echo "ÉCHEC : hauteur au départ, voir $J" >&2; exit 1; }
}
# Chaque essai écrit dans le C++ de DroneSim a réussi, aucun n'a raté, et la série est allée au bout.
controler_essais() {
  local noms t
  noms="$(grep -rhoE 'AUTOMATION_TEST\([A-Za-z]+, "DroneSim\.[A-Za-z.]+"' "$RACINE/Plugins/DroneSim/Source" | sed -E 's/.*"(.*)"/\1/')"
  [ -n "$noms" ] || { echo "ÉCHEC : aucun essai trouvé dans le C++" >&2; return 1; }
  for t in $noms; do
    grep -aqF "Path={$t}" <(grep -a 'Result={Success}' "$1") || { echo "ÉCHEC : essai $t, voir $1" >&2; return 1; }
  done
  ! grep -aq 'Result={Fail' "$1" && grep -aq 'TEST COMPLETE. EXIT CODE: 0' "$1" || { echo "ÉCHEC : essai raté ou série coupée, voir $1" >&2; return 1; }
}
# Dossier de cartes vide, effacé à la fin. Hors du dépôt, sinon drone-map refuse ; hors de /tmp,
# que steam-run ne partage pas.
preparer_cartes() {
  (cd "$RACINE/rust" && env -u CARGO_TARGET_DIR cargo build -q --release -p map-cli)
  mkdir -p "${XDG_CACHE_HOME:-$HOME/.cache}"
  CARTES="$(mktemp -d -p "${XDG_CACHE_HOME:-$HOME/.cache}" drone-simul.XXXXXX)"
  trap 'rm -rf "$CARTES"' EXIT
}
# generer NOM DOCUMENT : rend le dossier du paquet.
generer() {
  "$RACINE/rust/target/release/drone-map" create essai "$2" --workspace "$CARTES/$1" >/dev/null
  "$RACINE/rust/target/release/drone-map" generate essai --workspace "$CARTES/$1" | cut -f2
}
ISOLER=()
LIMITE=()
# Un seul essai ou une seule compilation à la fois, toutes copies réunies : `essai-menus` crée une
# manette virtuelle, qui prendrait les commandes d'un autre vol automatique.
case "${1:-}" in
  compiler | essai* | rendu* | latence | script)
    if [ -z "${UNREAL_SEUL:-}" ]; then
      # Essais dans un écran virtuel. `rendu` et `latence` mesurent le vrai affichage : écran branché exigé.
      ECRAN=()
      case "$1" in essai* | script) ECRAN=("$RACINE/scripts/ecran-virtuel.sh") ;; esac
      # -o : les programmes lancés n'héritent pas du verrou. Code 3 : rien n'a été lancé.
      UNREAL_SEUL=1 exec flock -o -w 1200 -E 3 \
        "$(git -C "$RACINE" rev-parse --path-format=absolute --git-common-dir)/unreal.verrou" "${ECRAN[@]}" "$RACINE/scripts/unreal.sh" "$@"
    fi
    ;;
esac
case "${1:-}" in
  compiler)
    (cd "$RACINE/rust" && env -u CARGO_TARGET_DIR cargo build --release -p drone-cabi -p drone-pilot -p drone-headless)
    # -NoHotReloadFromIDE : sinon échec si un éditeur est ouvert. -NoUBA : pas d'écoute réseau.
    exec steam-run "$UE_ROOT/Engine/Build/BatchFiles/Linux/Build.sh" DroneSimulEditor Linux Development \
      "-Project=$PROJET" -WaitMutex -NoHotReloadFromIDE -NoUBA
    ;;
  voler)
    lancer "$CARTE" -game -windowed -ResX=1920 -ResY=1080 "${@:2}"
    ;;
  carte)
    lancer "$CARTE" -game -windowed -ResX=1920 -ResY=1080 "-DroneCarte=$(realpath "$2")" "${@:3}"
    ;;
  essai)
    J="$RACINE/travail/unreal"
    preparer
    jouer "$J/tests.txt" "${COMMUN[@]}" -nosound -nullrhi -ExecCmds="Automation RunTests DroneSim;Quit" -abslog="$J/tests-ue.txt" &
    TESTS=$! RATE=0
    vol_essai "${@:2}" || RATE=1
    wait "$TESTS" || RATE=1
    grep -ahoE 'DRONESIM.*|Test Completed.*' "$J/journal.txt" "$J/tests.txt" || true
    [ "$RATE" = 0 ] || exit 1
    controler_essais "$J/tests.txt"
    controler_vol
    grep -aq 'DRONESIM_DEGAT' "$J/journal.txt" || { echo "ÉCHEC : le mur n'a rien abîmé, voir $J" >&2; exit 1; }
    ;;
  essai-chute)
    J="$RACINE/travail/unreal-chute"
    preparer
    # Manche de tangage à 0,8 : le vol d'essai ordinaire arrive à 4,8 m/s, n'ôte qu'une pale à deux
    # hélices, et le drone tient en l'air contre le mur [Mesuré].
    # Le pilote d'essai pousse toujours en avant : le drone cassé glisse le long du mur, à 0,3 m/s environ,
    # et met 4 à 5 s pour arriver au sol [Mesuré].
    vol_essai -DroneApresChoc=8 -DroneDemoTangage=0.8
    grep -ahoE 'DRONESIM_DEGAT.*|Hélice.*|Moteur .*|Bras .*' "$J/journal.txt" | sort | uniq -c || true
    # Temps, position, axe vertical du drone (1 : à plat), cap, vitesse verticale, régimes.
    { echo "t,x,y,z,haut_z,cap_deg,vz,rad_s_0,rad_s_1,rad_s_2,rad_s_3"
      grep -ao 'DRONESIM_CHUTE.*' "$J/journal.txt" | sed -E 's/DRONESIM_CHUTE //; s/[a-z_]+=//g; s#[ /]#,#g'; } >"$J/chute.csv"
    # Une pale perdue au moins, puis le drone finit au sol, sans y être reposé par le jeu.
    grep -aqE 'DRONESIM_DEGAT piece=[0-3] .*apres=1\.00' "$J/journal.txt" || { echo "ÉCHEC : aucune pale perdue, voir $J" >&2; exit 1; }
    awk -F, 'NR > 1 { n++; if ($4 > haut) haut = $4; z = $4; if ($5 < penche || n == 1) penche = $5 }
      END { printf "chute : %d mesures, de %.2f m à %.2f m, axe vertical au plus bas %.2f\n", n, haut, z, penche; exit !(n > 60 && z < 0.3 && haut > 1 && penche < 0.5) }' "$J/chute.csv" ||
      { echo "ÉCHEC : le drone n'est pas tombé, voir $J/chute.csv" >&2; exit 1; }
    ;;
  essai-reprise)
    J="$RACINE/travail/unreal-reprise"
    preparer
    # Même choc que l'essai de chute. Ensuite le pilote désarme, retourne son drone, répare sur place,
    # réarme et remonte : sans retour au départ, avec le même Betaflight.
    vol_essai -DroneReprise -DroneDemoTangage=0.8
    grep -ahoE 'DRONESIM_(MUR|REPRISE|REAPPARITION).*|Drone retourné.*' "$J/journal.txt" || true
    grep -aq 'DRONESIM_REPRISE etape=tombe .*arme=0 .*etat=.' "$J/journal.txt" ||
      { echo "ÉCHEC : drone tombé sans état affiché, voir $J" >&2; exit 1; }
    grep -a 'DRONESIM_REPRISE etape=reparti' "$J/journal.txt" | awk '
      { for (i = 1; i <= NF; i++) { split($i, c, "="); v[c[1]] = c[2] } n++ }
      END { exit !(n == 1 && v["arme"] == 1 && v["z"] > 0.8 && v["haut_z"] > 0.9 && v["reapparitions"] == 0) }' ||
      { echo "ÉCHEC : pas reparti de là où il est tombé, voir $J" >&2; exit 1; }
    for image in tombe repare reparti; do
      [ -s "$J/vol-$image.png" ] || { echo "ÉCHEC : capture $image absente, voir $J" >&2; exit 1; }
    done
    ;;
  essai-petit)
    J="$RACINE/travail/unreal-petit"
    preparer
    vol_essai -DroneModele=whoop-65-1s
    grep -ahoE 'DRONESIM.*' "$J/journal.txt" || true
    controler_vol
    grep -aq 'DRONESIM_CAMERA proche_cm=0.50 .* x_cm=1.8 z_cm=1.2' "$J/journal.txt" ||
      { echo "ÉCHEC : ce n'est pas la caméra du petit drone, voir $J" >&2; exit 1; }
    ;;
  essai-reference)
    J="$RACINE/travail/unreal-reference"
    preparer
    vol_essai -DroneModele=reference-5inch-6s
    grep -ahoE 'DRONESIM.*' "$J/journal.txt" || true
    controler_vol
    grep -aq 'DRONESIM_CAMERA .* x_cm=9.0 z_cm=5.5' "$J/journal.txt" ||
      { echo "ÉCHEC : ce n'est pas la caméra du drone de référence, voir $J" >&2; exit 1; }
    ;;
  essai-interieur)
    preparer_cartes
    # Même pièce avec, puis sans ses lampes.
    sed 's/"course": {/"overrides": [{ "id": "a", "op": "remove", "target": "maison\/e0\/p0\/plafonnier0" }, { "id": "b", "op": "remove", "target": "maison\/e0\/p1\/plafonnier0" }],\n  &/' \
      "$RACINE/maps/tests/piece.json" >"$CARTES/noir.json"
    cp "$RACINE/maps/tests/piece.json" "$CARTES/lampes.json"
    # Un mur en moins : la maison est ouverte, le soleil doit rester allumé.
    sed 's/"course": {/"overrides": [{ "id": "a", "op": "remove", "target": "maison\/e0\/mur_sud" }],\n  &/' \
      "$RACINE/maps/tests/piece.json" >"$CARTES/ouverte.json"
    vols=()
    for k in lampes noir ouverte; do
      (
        J="$RACINE/travail/unreal-interieur-$k"
        preparer
        carte="$(generer "$k" "$CARTES/$k.json")"
        [ -d "$carte" ] || { echo "ÉCHEC : carte $k non générée" >&2; exit 1; }
        vol_essai -DroneModele=whoop-65-1s "-DroneCarte=$carte" -DroneMeteo=venteux
        grep -ahoE 'DRONESIM_(CHOC|PARCOURS|SON|ECLAIRAGE|METEO).*|Carte générée.*|Carte refusée.*' "$J/journal.txt" | sed "s/^/$k : /" || true
        # Il vente dehors : dans la maison fermée, l'écran n'en dit rien.
        [ "$k" = ouverte ] && lumiere=soleil dit='ferme=0 texte=Vent' || lumiere=lampes dit='ferme=1 texte=$'
        grep -aqE "DRONESIM_METEO .* $dit" "$J/journal.txt" ||
          { echo "ÉCHEC : vent annoncé ($k), « $dit » attendu, voir $J" >&2; exit 1; }
        grep -aq "DRONESIM_ECLAIRAGE $lumiere" "$J/journal.txt" ||
          { echo "ÉCHEC : éclairage attendu : $lumiere ($k), voir $J" >&2; exit 1; }
        # Maison ouverte : vol d'extérieur, tout droit.
        [ "$k" != ouverte ] || exit 0
        grep -aq 'DRONESIM_PARCOURS portiques=2 traversees=4 chocs=0' "$J/journal.txt" ||
          { echo "ÉCHEC : porte, table ou retour manqué ($k), voir $J" >&2; exit 1; }
        # Clarté moyenne au milieu de l'image, sans les textes : 0 noir, 1 blanc.
        clarte="$(nix-shell "$RACINE/shell.nix" --run "magick '$J/vol-1.png' -alpha off -gravity center -crop 60%x25%+0+0 -colorspace gray -format '%[fx:mean]' info:")"
        echo "$k : clarte=$clarte"
        case "$k" in noir) regle='c < 0.01' ;; *) regle='c > 0.1 && c < 0.8' ;; esac
        awk -v c="$clarte" "BEGIN { exit !(c != \"\" && $regle) }" ||
          { echo "ÉCHEC : clarté anormale ($k), voir $J/vol-1.png" >&2; exit 1; }
      ) &
      vols+=($!)
    done
    # Les attendre tous, même si l'un échoue : aucun jeu ne reste ouvert.
    rate=0
    for vol in "${vols[@]}"; do wait "$vol" || rate=1; done
    exit "$rate"
    ;;
  essai-carte)
    J="$RACINE/travail/unreal-carte"
    preparer
    preparer_cartes
    for k in 1 2; do
      PAQUET="$(generer "$k" "$RACINE/maps/tests/anneau-10.json")"
    done
    diff -r "$CARTES/1/maps/.cache" "$CARTES/2/maps/.cache"
    vol_essai "-DroneCarte=$PAQUET"
    grep -ahoE 'DRONESIM.*|Carte générée.*' "$J/journal.txt" || true
    grep -aq 'DRONESIM_ECLAIRAGE soleil' "$J/journal.txt" || { echo "ÉCHEC : soleil éteint dehors, voir $J" >&2; exit 1; }
    grep -aq 'Carte générée local/essai' "$J/journal.txt" || { echo "ÉCHEC : carte non chargée, voir $J" >&2; exit 1; }
    controler_vol
    ;;
  essai-base)
    base=etherfpv.base
    vols=()
    for k in base drone-inconnu carte-inconnue; do
      (
        J="$RACINE/travail/unreal-$k"
        preparer
        case "$k" in
          base) vol_essai "-DroneModele=$base/5inch-6s" "-DroneCarte=$base/anneau-10" ;;
          drone-inconnu) vol_essai -DroneModele=absent ;;
          carte-inconnue) vol_essai -DroneCarte=absente ;;
        esac
        grep -ahoE 'DRONESIM.*|Carte générée.*|Carte refusée.*' "$J/journal.txt" | sed "s/^/$k : /" || true
        if [ "$k" = base ]; then
          grep -aq "Carte générée $base/anneau-10" "$J/journal.txt" || { echo "ÉCHEC : carte non chargée, voir $J" >&2; exit 1; }
          controler_vol
          exit
        fi
        # Refus expliqué, avec le nom complet, et aucun Betaflight.
        grep -aqE "DRONESIM_DEMO vol non lancé : .*$base/absente?" "$J/journal.txt" && ! grep -aq 'Betaflight démarre' "$J/journal.txt" ||
          { echo "ÉCHEC : refus attendu ($k), voir $J" >&2; exit 1; }
      ) &
      vols+=($!)
    done
    rate=0
    for vol in "${vols[@]}"; do wait "$vol" || rate=1; done
    exit "$rate"
    ;;
  essai-bando)
    preparer_cartes
    # Même carte avec puis sans le câble tendu devant le bâtiment : un choc sur chacun.
    grep -v '"id": "piege"' "$RACINE/maps/tests/bando.json" >"$CARTES/sans-piege.json"
    # Câble descendu de 15 cm, à la hauteur du vol d'essai : le drone passe sous celui de la carte.
    sed '/"id": "piege"/{s/, 2\.03\]/, 1.88]/;s/, 2\.05\]/, 1.9]/}' "$RACINE/maps/tests/bando.json" >"$CARTES/cable.json"
    vols=()
    for k in cable sans-piege; do
      (
        J="$RACINE/travail/unreal-bando-$k"
        preparer
        vol_essai "-DroneCarte=$(generer "$k" "$CARTES/$k.json")"
        echo "$k"
        grep -ahoE 'DRONESIM_CHOC.*|Carte générée.*|Carte refusée.*' "$J/journal.txt" || true
        # Aucun modèle si scripts/decors.sh n'a pas été lancé : la carte se vole aussi sans eux.
        { grep -ao 'DRONESIM_MODELE.*' "$J/journal.txt" || true; } | awk '{ sub(/.*ecart_cm=/, ""); if ($0 + 0 > 5) mauvais++ } END { exit mauvais > 0 }' ||
          { echo "ÉCHEC : modèle écarté de son obstacle, voir $J" >&2; exit 1; }
        premier="$(grep -ao 'DRONESIM_CHOC.*' "$J/journal.txt" | head -1)"
        case "$k:$premier" in
          cable:*cable=1*|sans-piege:*cable=0*) ;;
          *) echo "ÉCHEC : premier choc inattendu ($k), voir $J" >&2; exit 1 ;;
        esac
        controler_vol
      ) &
      vols+=($!)
    done
    rate=0
    for vol in "${vols[@]}"; do wait "$vol" || rate=1; done
    exit "$rate"
    ;;
  essai-meteo)
    vols=()
    for k in rafales brume; do
      (
        J="$RACINE/travail/unreal-meteo-$k"
        preparer
        vol_essai "-DroneMeteo=$k" -DroneCarte=anneau-10
        grep -ahoE 'DRONESIM.*' "$J/journal.txt" | sed "s/^/$k : /" || true
        grep -aq "DRONESIM_METEO choix=$k .* abri=0" "$J/journal.txt" && [ -s "$J/vol.png" ] &&
          grep -aqE 'DRONESIM_REPERES poses=[1-3]' "$J/journal.txt" &&
          grep -aqE 'DRONESIM_SON secondes=[0-9]{2}.* crete=0\.[0-9]*[1-9]' "$J/journal.txt" ||
          { echo "ÉCHEC : météo, image ou son absent ($k), voir $J" >&2; exit 1; }
        # Dix portiques contre le vent, sans rien toucher.
        grep -aq 'DRONESIM_PARCOURS portiques=10 traversees=10 chocs=0' "$J/journal.txt" ||
          { echo "ÉCHEC : tour manqué ($k), voir $J" >&2; exit 1; }
        # Le vent a vraiment soufflé sur le drone. Rafales : à 3 m du sol, le vent moyen de 7 m/s en fait 5,6,
        # et 9 avec trois écarts types de turbulence ; une rafale y monte à 10,3 [Calculé].
        grep -ao 'DRONESIM_DEMO.*' "$J/journal.txt" | awk -v min="$([ "$k" = rafales ] && echo 9 || echo 0.5)" \
          '{ sub(/.*vent=/, ""); if ($0 + 0 > max) max = $0 + 0 } END { exit !(max > min) }' ||
          { echo "ÉCHEC : aucun vent mesuré ($k), voir $J" >&2; exit 1; }
      ) &
      vols+=($!)
    done
    rate=0
    for vol in "${vols[@]}"; do wait "$vol" || rate=1; done
    exit "$rate"
    ;;
  essai-chrono)
    J="$RACINE/travail/unreal-chrono"
    preparer
    vol_essai -DroneMode=contre-la-montre -DroneMeteo=calme -DroneCarte=anneau-10 -DroneTours=2 -DroneEssaiClasse
    grep -ahoE 'DRONESIM_(TOUR|PARCOURS|MODE|ECHEC|CHOC).*' "$J/journal.txt" || true
    grep -aq 'DRONESIM_PARCOURS portiques=21 traversees=21 chocs=0' "$J/journal.txt" && [ -s "$J/vol-tour.png" ] ||
      { echo "ÉCHEC : tour manqué, voir $J" >&2; exit 1; }
    ! grep -aq 'DRONESIM_TOUR .*raisons=.*simulation' "$J/journal.txt" ||
      { echo "ÉCHEC : la machine a ralenti le vol, tour non classé ; relancer au calme" >&2; exit 1; }
    # Deux tours classés. Temps dessiné et temps de l'événement : égaux au millième. Écart dessiné :
    # aucun au premier tour, puis la différence des deux temps.
    grep -ao 'DRONESIM_TOUR .*' "$J/journal.txt" | awk '
      function secondes(t, p) { return split(t, p, ":") > 1 ? p[1] * 60 + p[2] : p[1] }
      { n++; for (i = 2; i <= NF; i++) { split($i, c, "="); v[c[1]] = c[2] }
        s = secondes(v["affiche"]); signe = v["ecart"] ~ /^-/ ? -1 : 1; e = v["ecart"]; sub(/^[-+]/, "", e)
        if (v["numero"] != n || v["affiche"] !~ /\.[0-9][0-9][0-9]$/ || s < 10 || int(v["ns"] / 1e6) != int(s * 1000 + 0.5) || !/raisons=$/) mauvais++
        if (n == 1 && v["ecart"] != "aucun") mauvais++
        if (n == 2) { d = signe * secondes(e) - (s - avant); if (v["ecart"] !~ /^[-+]/ || d * d > 0.0015 * 0.0015) mauvais++ }
        avant = s }
      END { exit !(n == 2 && !mauvais) }' || { echo "ÉCHEC : temps ou écart affiché différent de celui du simulateur, ou tour non classé, voir $J" >&2; exit 1; }
    ;;
  essai-lecon)
    LECON="$RACINE/extensions/etherfpv.base/data/lessons/lecon-2.toml"
    vols=()
    # Préparation A2 : volées jusqu'au bilan, réussies ; la consigne de l'étape jugée est lue en vol. L'arrêt en anglais.
    for n in un-pour-un arret basse-vitesse; do
      (
        J="$RACINE/travail/unreal-lecon-a2-$n"
        A2="$RACINE/extensions/etherfpv.base/data/lessons/a2-$n.toml"
        preparer
        rm -rf "$J/profil"
        OPTION=() BON="Essai réussi" langue=fr JUGEE=2
        [ "$n" = arret ] && OPTION=(-DroneAnglais) BON="Try passed" langue=en
        [ "$n" = un-pour-un ] && JUGEE=3
        vol_essai "-DroneMode=a2-$n" -DroneMeteo=calme -DroneCarte=terrain-ecole -DroneEssaiClasse "-DroneProfil=$J/profil" "${OPTION[@]}"
        grep -ahoE 'DRONESIM_(LECON|ECHEC|CHOC|DEMO vol).*' "$J/journal.txt" | sed "s/^/a2-$n : /" || true
        ETAPES="$(grep -c '^\[\[step\]\]' "$A2")"
        [ "$(grep -aoE 'DRONESIM_LECON etape=[0-9]+' "$J/journal.txt" | cut -d= -f2 | tr '\n' ' ')" = "$(seq -s ' ' 0 $((ETAPES - 1))) " ] ||
          { echo "ÉCHEC : étapes de la leçon a2-$n, voir $J" >&2; exit 1; }
        grep -aq 'DRONESIM_LECON fin=0 ' "$J/journal.txt" && grep -aq 'DRONESIM_LECON reussites=1/1 total=1 terminee=0' "$J/journal.txt" ||
          { echo "ÉCHEC : leçon a2-$n non réussie, voir $J" >&2; exit 1; }
        for photo in reussite trace; do
          [ -s "$J/vol-$photo.png" ] && grep -a "DRONESIM_LECON_ECRAN photo=$photo trace=[1-9]" "$J/journal.txt" | grep -qF "$BON" ||
            { echo "ÉCHEC : écran « $photo » de la leçon a2-$n, voir $J" >&2; exit 1; }
        done
        # Texte écrit dans la leçon : le jeu ne fait que l'afficher.
        CONSIGNE="$(grep '^\[\[step\]\]' -A1 "$A2" | sed -n "s/^text = .*$langue = \"\([^\"]*\)\".*/\1/p" | sed -n "${JUGEE}p")"
        [ -s "$J/vol-consigne.png" ] && [ -n "$CONSIGNE" ] && grep -a "DRONESIM_LECON_ECRAN photo=consigne " "$J/journal.txt" | grep -qF -- "$CONSIGNE" ||
          { echo "ÉCHEC : consigne de la leçon a2-$n, « $CONSIGNE » attendu, voir $J" >&2; exit 1; }
        # La silhouette : posée là où la leçon le dit, depuis le départ de la carte en (65, 15), haute de
        # 1,75 m ; aucune dans une leçon qui ne parle de personne. Elle se regarde sur `vol-0.png`.
        PERSONNE="$(sed -n 's/^person_m = \[\(.*\)\]/\1/p' "$A2" | awk -F', *' '{ printf "x=%.2f y=%.2f", 65 + $1, 15 + $2 }')"
        grep -ahoE 'DRONESIM_PERSONNE.*' "$J/journal.txt" | sed "s/^/a2-$n : /" || true
        if [ -n "$PERSONNE" ]; then
          grep -a 'DRONESIM_PERSONNE' "$J/journal.txt" | grep -F "$PERSONNE " | grep -q 'haut_cm=175 ' ||
            { echo "ÉCHEC : silhouette de la leçon a2-$n, « $PERSONNE » attendu, voir $J" >&2; exit 1; }
        else
          ! grep -aq 'DRONESIM_PERSONNE' "$J/journal.txt" || { echo "ÉCHEC : une silhouette dans la leçon a2-$n, voir $J" >&2; exit 1; }
        fi
      ) &
      vols+=($!)
    done
    (
      # Droit sur la personne : les 30 m arrêtent l'essai, puis le drone la heurte, la faute est dite et il
      # reste de son côté. Elle est en (27,5, 55), le départ en (65, 15).
      J="$RACINE/travail/unreal-lecon-a2-personne"
      preparer
      rm -rf "$J/profil"
      vol_essai -DroneMode=a2-un-pour-un -DroneMeteo=calme -DroneCarte=terrain-ecole -DroneEssaiClasse "-DroneProfil=$J/profil" -DroneVersPersonne
      grep -ahoE 'DRONESIM_(LECON|ECHEC|CHOC).*' "$J/journal.txt" | sed "s/^/a2-personne : /" || true
      grep -aq 'DRONESIM_LECON fin=3 ' "$J/journal.txt" && grep -aq 'DRONESIM_LECON personne touchee' "$J/journal.txt" &&
        [ -s "$J/vol-distance.png" ] && [ -s "$J/vol-personne.png" ] ||
        { echo "ÉCHEC : personne touchée non dite, voir $J" >&2; exit 1; }
      grep -aoE 'DRONESIM_A2 .*' "$J/journal.txt" | tr '=' ' ' |
        awk '{ d = ((27.5 - $5) * -37.5 + (55 - $7) * 40) / 54.8; if (NR == 1 || d < pres) pres = d } END { print "a2-personne : au plus près " pres " m avant elle"; exit !(pres > -0.5 && pres < 2) }' ||
        { echo "ÉCHEC : le drone a traversé la personne, ou ne l'a pas atteinte, voir $J" >&2; exit 1; }
    ) &
    vols+=($!)
    for v in "${vols[@]}"; do wait "$v" || exit 1; done
    [ "${2:-}" != a2 ] || exit 0
    vols=()
    for langue in fr en; do
      (
        J="$RACINE/travail/unreal-lecon-$langue"
        preparer
        rm -rf "$J/profil"
        OPTION=()
        [ "$langue" = fr ] || OPTION=(-DroneAnglais)
        vol_essai -DroneMode=lecon-2 -DroneMeteo=calme -DroneCarte=terrain-ecole -DroneEssaiClasse "-DroneProfil=$J/profil" "${OPTION[@]}"
        grep -ahoE 'DRONESIM_(LECON|ECHEC|CHOC|DEMO vol).*' "$J/journal.txt" | sed "s/^/$langue : /" || true
        # Texte écrit dans la leçon : le jeu ne fait que l'afficher.
        texte() { grep "^\[\[$1\]\]" -A3 "$LECON" | sed -n "s/^text = .*$langue = \"\([^\"]*\)\".*/\1/p" | sed -n "$2p"; }
        dit() { [ -s "$J/vol-$1.png" ] && [ -n "$2" ] && grep -a "DRONESIM_LECON_ECRAN photo=$1 trace=$3 " "$J/journal.txt" | grep -qF -- "$2" ||
          { echo "ÉCHEC : écran « $1 », « $2 » attendu, voir $J" >&2; exit 1; }; }
        PLEIN='[0-9][0-9][0-9]*'
        [ "$langue" = fr ] && BON="Essai réussi" || BON="Try passed"
        dit reussite "$BON" "$PLEIN"
        dit trace "$BON" "$PLEIN"
        dit consigne "$(texte step 2)" 0
        dit conseil "$(texte advice 1)" "$PLEIN"
        grep -aq 'DRONESIM_LECON reussites=1/1 total=1 terminee=0' "$J/journal.txt" && grep -aq 'DRONESIM_LECON reussites=1/2 total=2 terminee=0' "$J/journal.txt" ||
          { echo "ÉCHEC : essais mal comptés, voir $J" >&2; exit 1; }
      ) &
      vols+=($!)
    done
    rate=0
    for vol in "${vols[@]}"; do wait "$vol" || rate=1; done
    [ "$rate" = 0 ] || exit 1
    vols=()
    # Les autres : volées jusqu'au bilan, réussies. La 3 et la 5 en anglais.
    for n in 1 3 4 5; do
      (
        J="$RACINE/travail/unreal-lecon-$n"
        preparer
        rm -rf "$J/profil"
        OPTION=() BON="Essai réussi"
        case "$n" in 3 | 5) OPTION=(-DroneAnglais) BON="Try passed" ;; esac
        vol_essai "-DroneMode=lecon-$n" -DroneMeteo=calme -DroneCarte=terrain-ecole -DroneEssaiClasse "-DroneProfil=$J/profil" "${OPTION[@]}"
        grep -ahoE 'DRONESIM_(LECON|ECHEC|CHOC|DEMO vol).*' "$J/journal.txt" | sed "s/^/leçon $n : /" || true
        # Toutes les étapes, dans l'ordre, puis une réussite comptée.
        ETAPES="$(grep -c '^\[\[step\]\]' "$RACINE/extensions/etherfpv.base/data/lessons/lecon-$n.toml")"
        [ "$(grep -aoE 'DRONESIM_LECON etape=[0-9]+' "$J/journal.txt" | cut -d= -f2 | tr '\n' ' ')" = "$(seq -s ' ' 0 $((ETAPES - 1))) " ] ||
          { echo "ÉCHEC : étapes de la leçon $n, voir $J" >&2; exit 1; }
        grep -aq 'DRONESIM_LECON fin=0 ' "$J/journal.txt" && grep -aq 'DRONESIM_LECON reussites=1/1 total=1 terminee=0' "$J/journal.txt" ||
          { echo "ÉCHEC : leçon $n non réussie, voir $J" >&2; exit 1; }
        for photo in reussite trace; do
          [ -s "$J/vol-$photo.png" ] && grep -a "DRONESIM_LECON_ECRAN photo=$photo trace=[1-9]" "$J/journal.txt" | grep -qF "$BON" ||
            { echo "ÉCHEC : écran « $photo » de la leçon $n, voir $J" >&2; exit 1; }
        done
      ) &
      vols+=($!)
    done
    rate=0
    for vol in "${vols[@]}"; do wait "$vol" || rate=1; done
    [ "$rate" = 0 ] || exit 1
    ;;
  essai-trace)
    # Coût de la trace la plus longue, 4 000 points : tranches de 5 s avec et sans, dans le même vol. Machine calme. Mesure, sans seuil.
    J="$RACINE/travail/unreal-trace"
    preparer
    jouer "$J/journal.txt" "$CARTE" -game -RenderOffscreen -windowed -ResX=1920 -ResY=1080 -DroneDemo -DroneMode=lecon-2 -DroneMeteo=calme -DroneCarte=terrain-ecole -DroneEssaiClasse \
      -DroneTracePoints=4000 "-DroneDossier=$J/jeu" "-ini:Engine:[SystemSettings]:r.VSync=0" "${COMMUN[@]}" -abslog="$J/journal-ue.txt"
    grep -aoE 'DRONESIM_TRACE.*' "$J/journal.txt" || true
    [ "$(grep -acE 'DRONESIM_TRACE_COUT avec=[01] images=[1-9]' "$J/journal.txt")" = 2 ] && [ "$(grep -ac 'DRONESIM_TRACE_DESSIN points=4000' "$J/journal.txt")" -ge 6 ] ||
      { echo "ÉCHEC : mesure absente, voir $J" >&2; exit 1; }
    ;;
  essai-records)
    J="$RACINE/travail/unreal-records"
    preparer
    rm -rf "$J/profil" "$J/config"
    mkdir -p "$J/config/drone-simul" "$RACINE/travail/captures"
    # Sans fenêtre : weston plante quand plusieurs jeux s'y suivent.
    # tour NOM METEO VITESSE : un lancement du jeu, un tour chronométré, toujours le même profil.
    tour() {
      local d="$J/$1"
      (J="$d" && preparer &&
        vol_essai -RenderOffscreen -DroneMode=contre-la-montre "-DroneMeteo=$2" "-DroneVitesse=$3" -DroneCarte=anneau-10 -DroneTours=1 -DroneEssaiClasse "-DroneProfil=$J/../profil")
      grep -ahoE 'DRONESIM_(TOUR|RECORD|RECORDS|FANTOME|PARCOURS|ECHEC|CHOC).*' "$d/journal.txt" | sed "s/^/$1 : /" || true
      grep -aq 'DRONESIM_TOUR numero=1' "$d/journal.txt" || { echo "ÉCHEC : tour manqué ($1), voir $d" >&2; exit 1; }
      ! grep -aq 'DRONESIM_TOUR .*raisons=.*simulation' "$d/journal.txt" ||
        { echo "ÉCHEC : la machine a ralenti le vol ; relancer au calme" >&2; exit 1; }
    }
    # Ce qui est montré avant la fin du premier tour : ensuite, ce tour est lui-même un record.
    avant_tour() { sed '/DRONESIM_TOUR numero=1/,$d' "$J/$1/journal.txt" | grep -aoE "$2" || true; }
    # Record ou fantôme venu d'un autre vol. Le tour fini est lui-même un record, parfois écrit au journal juste avant lui, à la même image.
    venu_d_ailleurs() { avant_tour "$1" 'DRONESIM_(RECORD affiche|FANTOME).*' | grep -vFx "DRONESIM_RECORD affiche=$(temps_de "$1")" || true; }
    temps_de() { grep -aoE 'DRONESIM_TOUR .*' "$J/$1/journal.txt" | sed -E 's/.*affiche=([^ ]+).*/\1/'; }
    tour premier calme 3
    temps="$(temps_de premier)"
    [ -z "$(venu_d_ailleurs premier)" ] || { echo "ÉCHEC : un record avant le premier vol" >&2; exit 1; }
    # Les menus d'un autre lancement montrent ce temps avant le vol.
    printf 'map = "etherfpv.base/anneau-10"\ndrone = "etherfpv.base/5inch-6s"\nweather = "etherfpv.base/calme"\nmode = "time_trial"\n' >"$J/config/drone-simul/interface.toml"
    XDG_CONFIG_HOME="$J/config" jouer "$J/menus.txt" "$CARTE" -game -RenderOffscreen -windowed -ResX=1920 -ResY=1080 "${COMMUN[@]}" \
      "-DroneProfil=$J/profil" "-ExecCmds=Automation RunTests DroneUiJeu.Records;Quit" -abslog="$J/menus-ue.txt"
    grep -ahoE 'DRONEUI_RECORD.*|DRONESIM_RECORDS.*|Test Completed.*|LogAutomationController: Error.*' "$J/menus.txt" || true
    grep -aq 'Result={Success}.*{Records}' "$J/menus.txt" && grep -a 'DRONEUI_RECORD' "$J/menus.txt" | grep -qF "${temps/./,}" ||
      { echo "ÉCHEC : le menu ne montre pas le record de $temps, voir $J/menus.txt" >&2; exit 1; }
    # Plus lent que le record : le fantôme passe devant.
    tour second calme 2.5
    avant_tour second 'DRONESIM_RECORD affiche=.*' | grep -qFx "DRONESIM_RECORD affiche=$temps" || { echo "ÉCHEC : record absent du second vol, voir $J/second" >&2; exit 1; }
    # Au premier portique, la distance entre les deux drones suit l'écart de temps, à 3 m/s, et à la largeur d'un portique près.
    avant_tour second 'DRONESIM_FANTOME .*' | head -1 | awk '
      { sub(/.*ecart_cm=/, ""); d = $1; sub(/.*delta_ms=/, ""); a = $1 * 0.3 }
      END { exit !(NR == 1 && a > 0 && d < 1.5 * a + 150 && d > 0.5 * a - 150 && d > 10) }' ||
      { echo "ÉCHEC : fantôme absent ou loin de sa place, voir $J/second" >&2; exit 1; }
    # Il se voit : sa couleur, qu'aucun décor n'a, est dans l'image du second portique et pas dans celle de la ligne de départ.
    roses() { nix-shell "$RACINE/shell.nix" --run "magick '$J/second/vol-$1.png' -alpha off -fx '(r>0.7&&g<0.45&&b>g)?1:0' -colorspace gray -format '%[fx:round(w*h*mean)]' info:"; }
    [ "$(roses 1)" = 0 ] && [ "$(roses 2)" -gt 20 ] || { echo "ÉCHEC : fantôme invisible, voir $J/second/vol-2.png" >&2; exit 1; }
    tour troisieme rafales 3
    [ -z "$(venu_d_ailleurs troisieme)" ] || { echo "ÉCHEC : le record du temps calme sert dans les rafales" >&2; exit 1; }
    ;;
  essai-atelier)
    J="$RACINE/travail/unreal-atelier"
    preparer
    mkdir -p "$RACINE/travail/captures"
    rm -rf "$J/config"
    # Hors du dépôt, sinon l'atelier refuse ; la marque dit aux essais que ce n'est pas le joueur.
    mkdir -p "${XDG_CACHE_HOME:-$HOME/.cache}"
    HORS="$(mktemp -d -p "${XDG_CACHE_HOME:-$HOME/.cache}" drone-simul.XXXXXX)"
    trap 'rm -rf "$HORS"' EXIT
    mkdir "$HORS/donnees"
    touch "$HORS/donnees/.essai-drone-simul"
    # atelier ESSAI [options] : sans réglage ni drone du pilote, ni lus ni changés.
    atelier() {
      XDG_CONFIG_HOME="$J/config" XDG_DATA_HOME="$HORS/donnees" SDL_AUDIODRIVER=dummy SDL_AUDIO_DRIVER=dummy lancer "$CARTE" -game "${COMMUN[@]}" "${@:2}" \
        "-ExecCmds=Automation RunTests $1;Quit" -abslog="$J/$1-ue.txt" >"$J/$1.txt" 2>&1 || true
      grep -ahoE 'DRONESIM_(ATELIER|DRONE|MASSE|ECHEC|CATALOGUE).*|DRONEUI_ATELIER.*|Test Completed.*|LogAutomationController: Error.*' "$J/$1.txt" || true
      grep -aq "Result={Success}.*{${1#*.}}" "$J/$1.txt" || { echo "ÉCHEC : essai $1, voir $J/$1.txt" >&2; exit 1; }
    }
    atelier DroneAtelier.Montage -nosound -nullrhi "-DroneProfil=$HORS/profil"
    atelier DroneUiJeu.Atelier -RenderOffscreen -windowed -ResX=1920 -ResY=1080
    # Le même drone deux fois, jamais le premier montage au second vol.
    grep -ao 'DRONESIM_DRONE choix=[^ ]*' "$J/DroneUiJeu.Atelier.txt" | sort | uniq -c | awk '{ n = $1; id = $3 } END { exit !(NR == 1 && n == 2 && id ~ /=local\//) }' &&
      grep -aoE 'DRONESIM_MASSE g=[0-9]+' "$J/DroneUiJeu.Atelier.txt" | awk -F= '{ m[NR] = $2 } END { exit !(NR == 2 && m[1] != m[2]) }' ||
      { echo "ÉCHEC : le second vol n'a pas le second montage, voir $J/DroneUiJeu.Atelier.txt" >&2; exit 1; }
    ;;
  essai-recommencer)
    J="$RACINE/travail/unreal-recommencer"
    preparer
    vol_essai -DroneRecommencer
    grep -ahoE 'DRONESIM_(MUR|DEGAT|SUR_PLACE|REAPPARITION|RECOMMENCER|BOUTON|ECHEC).*' "$J/journal.txt" || true
    # Dégâts actifs : interrupteur baissé, le drone reste où il est tombé pendant 3 s. Le pilote demande
    # alors le retour, puis arme. Ensuite le bouton « Réapparaître », interrupteur resté levé : désarmé
    # tant qu'il n'est pas rebaissé, puis armé.
    grep -aq 'DRONESIM_SUR_PLACE .*reapparitions=0' "$J/journal.txt" &&
      grep -aq 'DRONESIM_BOUTON revenu=1 arme_seul=0' "$J/journal.txt" &&
      grep -aq 'DRONESIM_REAPPARITION' "$J/journal.txt" && [ -s "$J/vol-pret.png" ] &&
      grep -ao 'DRONESIM_RECOMMENCER .*' "$J/journal.txt" | awk '
        { sub(/.*secondes=/, ""); mauvais += $1 >= 5 } END { exit !(NR == 2 && !mauvais) }' ||
      { echo "ÉCHEC : pas reparti en moins de 5 s, ou réarmé seul, voir $J" >&2; exit 1; }
    ;;
  essai-menus | essai-mondes)
    J="$RACINE/travail/unreal-${1#essai-}"
    preparer
    mkdir -p "$RACINE/travail/captures"
    # Réglages et records d'essai : ceux du pilote ne sont ni lus ni changés.
    rm -rf "$J/config" "$J/donnees"
    REGLAGES="$J/config/drone-simul/interface.toml"
    menus() {
      XDG_CONFIG_HOME="$J/config" XDG_DATA_HOME="$J/donnees" jouer "$J/$1.txt" "$CARTE" -game "${@:2}" -windowed -ResX=1920 -ResY=1080 "${COMMUN[@]}" \
        "-DroneManette=$J/ordres" "-ExecCmds=Automation RunTests DroneUiJeu.$1;Quit" -abslog="$J/$1-ue.txt"
      grep -ahoE 'DRONEUI_.*|DRONESIM_(DRONE|MODE|METEO|CARTE|CHARGEMENT|ECHEC|DECOR).*|Carte générée.*|Test Completed.*|LogAutomationController: Error.*' "$J/$1.txt" || true
      grep -aq "Result={Success}.*{$1}" "$J/$1.txt" || { echo "ÉCHEC : essai $1, voir $J/$1.txt" >&2; exit 1; }
    }
    if [ "$1" = essai-mondes ]; then
      menus Mondes -RenderOffscreen
      # Chaque vol a eu son monde, son drone et son ciel.
      vols="$(grep -aoE 'DRONESIM_DRONE choix=[^ ]+ monde=[^ ]+|DRONESIM_CIEL .*' "$J/Mondes.txt" | sed -E 's/DRONESIM_[A-Z]+ //' | sort -u | paste -sd ' ')"
      [ "$vols" = "choix=etherfpv.base/5inch-6s monde=etherfpv.base/titan choix=etherfpv.base/mars-5kg monde=etherfpv.base/mars mars titan" ] ||
        { echo "ÉCHEC : vols inattendus : $vols" >&2; exit 1; }
      grep -aq 'DRONESIM_METEO choix=etherfpv.base/pluie' "$J/Mondes.txt" && ! grep -aq 'DRONESIM_PLUIE' "$J/Mondes.txt" ||
        { echo "ÉCHEC : sur Mars, pluie non choisie ou montrée, voir $J/Mondes.txt" >&2; exit 1; }
      grep -q 'world = "etherfpv.base/titan"' "$REGLAGES" || { echo "ÉCHEC : monde non gardé, voir $REGLAGES" >&2; exit 1; }
      exit 0
    fi
    # Manette virtuelle, lue par Unreal et par le simulateur. Sans fenêtre, Unreal ne lit aucune manette ; SDL ignore aussi les manettes d'une fenêtre à l'arrière-plan.
    if [ -w /dev/uinput ]; then
      (cd rust && cargo build -q --release -p drone-radio --example manette)
      : >"$J/ordres"
      "${CARGO_TARGET_DIR:-$RACINE/rust/target}/release/examples/manette" "$J/ordres" >"$J/manette.txt" &
      trap 'rm -f "$J/ordres"' EXIT
      sleep 1
      export SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS=1
      menus Manette
      # Même appareil, étalonné comme une radio dont l'interrupteur arme : L1, tant qu'il est tenu.
      rm -r "$J/config"
      mkdir -p "$J/config/drone-simul"
      sed -e 's/^name = .*/name = "DualSense virtuelle"/' -e '/^\[arm\]/,/^button/{s/"toggle"/"button"/;s/307/310/}' \
        rust/crates/drone-radio/tests/radio/ancien.toml >"$J/config/drone-simul/radio-054c-0ce6-dualsense-virtuelle.toml"
      # Pause sur R1, réapparition sur L3.
      printf '\n[%s]\nkind = "button"\nbutton = %s\n' pause 311 respawn 317 >>"$J/config/drone-simul/radio-054c-0ce6-dualsense-virtuelle.toml"
      menus Interrupteur
      # Tant que l'interrupteur est levé, le geste demandé est de le baisser, jamais un décompte qui ne finit pas.
      sed -n '/DRONEUI_JEU reprise, interrupteur resté levé/,/DRONEUI_JEU arrêté, interrupteur levé/p' "$J/Interrupteur.txt" >"$J/geste.txt"
      grep -aoE 'DRONESIM_GESTE .*' "$J/Interrupteur.txt" || true
      sed '/DRONEUI_JEU arrêté, interrupteur levé/,$d' "$J/Interrupteur.txt" | grep -a 'DRONESIM_GESTE' | tail -1 | grep -q "Baisse l'interrupteur" && ! grep -aq 'GESTE Reprise dans' "$J/geste.txt" ||
        { echo "ÉCHEC : l'écran ne demande pas de baisser l'interrupteur, voir $J/Interrupteur.txt" >&2; exit 1; }
      rm -r "$J/ordres" "$J/config"
    else
      SANS_MANETTE=1
    fi
    menus Vols -RenderOffscreen
    # Ce qui a volé est bien ce qui était choisi, dans l'ordre.
    vols="$(grep -aoE 'Carte générée [^ ]+|DRONESIM_DRONE choix=[^ ]+' "$J/Vols.txt" | awk '{ print $NF }' | paste -sd ' ')"
    [ "$vols" = "etherfpv.base/bando choix=etherfpv.base/reference-5inch-6s etherfpv.base/piece choix=etherfpv.base/whoop-65-1s" ] ||
      { echo "ÉCHEC : vols inattendus : $vols" >&2; exit 1; }
    # Même météo pour les deux vols : du vent dehors, aucun sur le drone dans la maison.
    meteos="$(grep -aoE 'DRONESIM_METEO .*' "$J/Vols.txt" | sed -E 's/.*choix=([^ ]+).*(murs=[0-9]).*/\1 \2/' | paste -sd ' ')"
    [ "$meteos" = "etherfpv.base/venteux murs=1 etherfpv.base/venteux murs=1" ] ||
      { echo "ÉCHEC : météos inattendues : $meteos" >&2; exit 1; }
    dits="$(grep -aoE 'DRONESIM_METEO .*' "$J/Vols.txt" | sed -E 's/.*(ferme=.*)/\1/' | paste -sd '|')"
    [[ "$dits" =~ ^ferme=0\ texte=Vent[^|]*\|ferme=1\ texte=$ ]] ||
      { echo "ÉCHEC : vent dit dehors, et rien dans la maison fermée : $dits" >&2; exit 1; }
    vents="$(grep -aoE 'DRONESIM_VENT drone=[0-9.]+' "$J/Vols.txt" | sed 's/.*=//' | paste -sd ' ')"
    [[ "$vents" =~ ^[0-9.]+\ 0\.0$ && "$vents" != 0.0* ]] || { echo "ÉCHEC : vent sur le drone, dehors puis dans la maison : $vents" >&2; exit 1; }
    modes="$(grep -aoE 'DRONESIM_MODE choix=[^ ]+' "$J/Vols.txt" | sed 's/.*=//' | paste -sd ' ')"
    [ "$modes" = "etherfpv.base/vol-libre etherfpv.base/contre-la-montre" ] || { echo "ÉCHEC : modes inattendus : $modes" >&2; exit 1; }
    grep -q 'mode = "time_trial"' "$REGLAGES" && grep -q 'weather = "etherfpv.base/venteux"' "$REGLAGES" && grep -q 'map = "etherfpv.base/piece"' "$REGLAGES" && grep -q 'theme = "night"' "$REGLAGES" || { echo "ÉCHEC : choix non gardés, voir $REGLAGES" >&2; exit 1; }
    ! pgrep -f "$RACINE/external/betaflight/obj" >/dev/null || { echo "ÉCHEC : Betaflight tourne encore" >&2; exit 1; }
    menus Panne -RenderOffscreen
    sed -i 's|base/piece|base/disparue|' "$REGLAGES"
    menus Manquant -RenderOffscreen
    grep -q 'base/disparue' "$REGLAGES" || { echo "ÉCHEC : choix disparu remplacé" >&2; exit 1; }
    [ -z "${SANS_MANETTE:-}" ] || { echo "INCOMPLET : essai Manette non fait, sans accès à /dev/uinput" >&2; exit 3; }
    ;;
  essai-course)
    # Course toujours la même : tirée au hasard, un adversaire tombe de temps en temps dans ce vent (159 sur 160 arrivent).
    J="$RACINE/travail/unreal-course"
    preparer
    mkdir -p "$RACINE/travail/captures" "$J/config/drone-simul"
    printf 'map = "etherfpv.base/anneau-10"\ndrone = "etherfpv.base/5inch-6s"\nweather = "etherfpv.base/venteux"\nmode = "time_trial"\n' >"$J/config/drone-simul/interface.toml"
    DELAI=420 XDG_CONFIG_HOME="$J/config" XDG_DATA_HOME="$J/donnees" jouer "$J/journal.txt" "$CARTE" -game -RenderOffscreen -windowed -ResX=1920 -ResY=1080 "${COMMUN[@]}" \
      "-ExecCmds=Automation RunTests DroneUiJeu.Course;Quit" -DroneGraine=1 -abslog="$J/journal-ue.txt"
    grep -ahoE 'DRONEUI_JEU.*|DRONESIM_(COURSE|MODE|METEO|ECHEC).*|Test Completed.*|LogAutomationController: Error.*' "$J/journal.txt" | grep -v 'relâche\|: 0.0 s' || true
    grep -aq 'Result={Success}.*{Course}' "$J/journal.txt" && grep -aq 'DRONESIM_COURSE adversaires=3 niveau=2' "$J/journal.txt" ||
      { echo "ÉCHEC : course non finie, voir $J" >&2; exit 1; }
    # Le joueur n'a pas fini ses tours : dernier, sans temps, et l'écran le dit.
    grep -aq 'DRONESIM_CLASSEMENT place=0 rang=4 etat=0 ns=0 ligne=4  Toi  pas arrivé' "$J/journal.txt" ||
      { echo "ÉCHEC : joueur non arrivé mal classé, voir $J" >&2; exit 1; }
    # Trois adversaires classés : chacun est arrivé avant la fin de la première course.
    [ "$(sed '/texte=Course finie/,$d' "$J/journal.txt" | grep -aoE 'texte=Adversaire [1-3] arrivé' | sort -u | wc -l)" = 3 ] ||
      { echo "ÉCHEC : un adversaire n'est pas arrivé, voir $J" >&2; exit 1; }
    ! pgrep -f "$RACINE/external/betaflight/obj" >/dev/null || { echo "ÉCHEC : Betaflight tourne encore" >&2; exit 1; }
    ! pgrep -f "$RACINE/rust/target/release/drone-pilot" >/dev/null || { echo "ÉCHEC : un adversaire tourne encore" >&2; exit 1; }
    ;;
  essai-duel)
    J="$RACINE/travail/unreal-duel"
    preparer
    # Le pilote d'essai chasse 50 s, puis se pose et ne bouge plus : le duel finit toujours, par les points d'inactivité au plus tard.
    vol_essai -RenderOffscreen -ResX=1920 -ResY=1080 -DroneMode=duel-ordinateur -DroneCarte=etherfpv.base/arene-duel -DroneAdversaires=1 -DroneNiveau=1 -DroneVisee=1 -DroneGraine=1 -DroneAideFin "${@:2}"
    grep -ahoE 'DRONESIM_(DUEL|COURSE|ECHEC|DEMO vol|MODE).*' "$J/journal.txt" || true
    for photo in protege pose fin; do
      [ -s "$J/vol-$photo.png" ] || { echo "ÉCHEC : image « $photo » absente, voir $J" >&2; exit 1; }
    done
    grep -aqE 'DRONESIM_DUEL_FIN resultat=[1-3] ' "$J/journal.txt" || { echo "ÉCHEC : duel non fini, voir $J" >&2; exit 1; }
    ! pgrep -f "$RACINE/rust/target/release/drone-pilot" >/dev/null || { echo "ÉCHEC : l'adversaire tourne encore" >&2; exit 1; }
    ;;
  essai-arrivee)
    J="$RACINE/travail/unreal-arrivee"
    preparer
    # Le pilote d'essai vole trois tours en 100 s environ : l'ordinateur « débutant » met 67 s, et laisse ensuite 60 s.
    vol_essai -DroneMode=course-ordinateur -DroneMeteo=calme -DroneCarte=anneau-10 -DroneAdversaires=2 -DroneNiveau=0 -DroneGraine=1 \
      -DroneTours=3 -DroneVitesse=4.5 -DroneEssaiClasse "${@:2}"
    grep -ahoE 'DRONESIM_(COURSE|CLASSEMENT|TOUR|PARCOURS|ECHEC|CHOC).*' "$J/journal.txt" || true
    grep -aq 'DRONESIM_COURSE .*texte=Arrivée !' "$J/journal.txt" && [ -s "$J/vol-tour.png" ] || { echo "ÉCHEC : le joueur n'est pas arrivé, voir $J" >&2; exit 1; }
    # Trois arrivés : rang selon le temps, temps écrit égal à celui du simulateur, et celui du joueur
    # égal à la durée de son vol, à 2 s près (armement et dernier passage).
    grep -aoE 'DRONESIM_(CLASSEMENT|PARCOURS) .*' "$J/journal.txt" | awk '
      { for (i = 2; i <= NF; i++) { split($i, c, "="); v[c[1]] = c[2] } }
      /PARCOURS/ { vol = v["secondes"] }
      /CLASSEMENT/ { n++; split($NF, p, ":"); s = p[1] * 60 + p[2]
        if (v["etat"] != 1 || v["rang"] != n || v["ns"] + 0 <= avant || int(v["ns"] / 1e6) != int(s * 1000 + 0.5)) mauvais++
        avant = v["ns"] + 0; if (v["place"] == 0) moi = v["ns"] / 1e9 }
      END { exit !(n == 3 && !mauvais && moi > 30 && (moi - vol) ^ 2 < 4) }' ||
      { echo "ÉCHEC : place ou temps faux au classement, voir $J" >&2; exit 1; }
    ;;
  rendu | rendu-interieur | essai-rendu)
    J="$RACINE/travail/unreal-$1"
    preparer
    case "$1" in
      essai-rendu) PAQUET=etherfpv.base/bando ;;
      *)
        SUJET=grand-bando
        [ "$1" = rendu ] || SUJET=piece
        preparer_cartes
        PAQUET="$(generer rendu "$RACINE/maps/tests/$SUJET.json")"
        ;;
    esac
    jouer "$J/journal.txt" "$CARTE" -game -windowed -ResX=1920 -ResY=1080 -DroneRendu "-DroneCarte=$PAQUET" \
      "-DroneCapture=$J/rendu.png" "-ini:Engine:[SystemSettings]:r.VSync=0" "${COMMUN[@]}" "${@:2}" \
      -abslog="$J/journal-ue.txt"
    grep -aoE 'DRONESIM_RENDU.*|Carte générée.*' "$J/journal.txt" || true
    grep -aq 'DRONESIM_RENDU images=' "$J/journal.txt" || { echo "ÉCHEC : voir $J" >&2; exit 1; }
    ;;
  essai-fantome)
    # Aspect et coût du fantôme : trois devant la caméra, à 5, 20 et 60 m, sans fenêtre : weston plante quand plusieurs jeux s'y suivent. Aucun, puis aux couleurs des deux thèmes. Machine calme.
    # Mesure du coût, cas alternés sur le même trajet : `essai-fantome sans nuit sans nuit sans nuit`.
    [ $# -gt 1 ] || set -- "$1" sans nuit jour
    for k in "${@:2}"; do
      case "$k" in sans | nuit | jour | adversaires) ;; *) echo "essai-fantome : sans, nuit, jour ou adversaires attendu, pas « $k »" >&2; exit 2 ;; esac
      J="$RACINE/travail/unreal-fantome/$k"
      preparer
      jouer "$J/journal.txt" "$CARTE" -game -RenderOffscreen -windowed -ResX=1920 -ResY=1080 -DroneRendu -DroneCarte=etherfpv.base/anneau-10 $([ "$k" = sans ] || echo "-DroneFantomes=$k") \
        "-DroneCapture=$J/rendu.png" "-ini:Engine:[SystemSettings]:r.VSync=0" "${COMMUN[@]}" -abslog="$J/journal-ue.txt"
      grep -aoE 'DRONESIM_RENDU.*' "$J/journal.txt" | sed "s/^/$k : /" || true
      grep -aq 'DRONESIM_RENDU images=' "$J/journal.txt" && [ -s "$J/rendu-dehors.png" ] || { echo "ÉCHEC : voir $J" >&2; exit 1; }
      [ "$k" = sans ] || grep -aq 'DRONESIM_RENDU_FANTOMES' "$J/journal.txt" || { echo "ÉCHEC : aucun fantôme, voir $J" >&2; exit 1; }
    done
    ;;
  script)
    # Script Python dans l'éditeur, sans fenêtre. Un matériau ne se compile qu'avec la carte graphique. Usage interne : scripts/decors.sh.
    J="$RACINE/travail/unreal-script"
    preparer
    DELAI=1200 jouer "$J/journal.txt" -run=pythonscript "-script=$2" -AllowCommandletRendering -nosound "${COMMUN[@]}" -abslog="$J/journal-ue.txt"
    grep -aoE 'DRONESIM_.*|LogPython: Error.*' "$J/journal.txt" || true
    # Dernière ligne du script : sans elle, il s'est arrêté en route.
    grep -aq 'LogPython.*DRONESIM_DECORS' "$J/journal.txt" || { echo "ÉCHEC : voir $J" >&2; exit 1; }
    ;;
  latence)
    J="$RACINE/travail/unreal"
    mkdir -p "$J"
    ISOLER=("$RACINE/scripts/isoler.sh")
    # L'un après l'autre : deux rendus à la fois fausseraient la mesure. VSync n'est lu qu'au lancement.
    for v in 0 1; do
      jouer "$J/latence-$v.txt" "$CARTE" -game -fullscreen -ResX=1920 -ResY=1080 -DroneDemo -DroneLatence \
        "-ini:Engine:[SystemSettings]:r.VSync=$v" -unattended -nosplash -stdout -FullStdOutLogOutput \
        '-DDC=(EnginePak=InstalledEnginePak,Local)' "-LocalDataCachePath=$J/ddc" -abslog="$J/latence-ue.txt"
      grep -aoE 'DRONESIM_LATENCE.*' "$J/latence-$v.txt" || { echo "ÉCHEC : voir $J/latence-$v.txt" >&2; exit 1; }
    done
    ;;
  *) sed -n 2,27p "$0" >&2; exit 2 ;;
esac
