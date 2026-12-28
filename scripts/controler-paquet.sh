#!/usr/bin/env bash
# Rien de privé, rien de superflu et aucune licence absente dans le jeu empaqueté.
# Usage : scripts/controler-paquet.sh SORTIE PREPARE   SORTIE : jeu/ et l'archive de Betaflight ;
#                                                      PREPARE : contenu avant compression (Saved/Cooked/Linux)
#         scripts/controler-paquet.sh essai            faux paquet accepté, puis refusé une fois par règle
# Le message donne le fichier et la règle, jamais la valeur trouvée.
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# UnrealPak est un programme d'Unreal : même verrou que scripts/unreal.sh.
if [ -z "${UNREAL_SEUL:-}" ]; then
  exec 9>>"${VERROU:-$(git -C "$RACINE" rev-parse --path-format=absolute --git-common-dir)/unreal.verrou}"
  flock -w 1200 9 || exit 3
  export UNREAL_SEUL=1
fi
export UE_ROOT="${UE_ROOT:-$HOME/UnrealEngine/5.9}"
LOCAL="${CONFIG_LOCALE:-$RACINE/Config}"
EXCEPTIONS="${EXCEPTIONS:-$RACINE/empaquetage/exceptions.txt}"
unrealpak() { "$RACINE/scripts/moteur.sh" 300 "$UE_ROOT/Engine/Binaries/Linux/UnrealPak" "$@"; }
arret() { echo "CONTRÔLE IMPOSSIBLE : $1" >&2; exit 2; }
litteral() { sed 's/[][\.*^$+?(){}|]/\\&/g' <<<"$1"; }

# Dans un sous-programme : son dossier de travail est effacé quelle que soit la sortie.
controler() (
  local sortie prepare travail rate=0 n n_options p f nom texte regle motif
  sortie="$(realpath "$1")"
  prepare="$(realpath "$2")"

  # Textes interdits : « règle<TAB>motif ». Gardés en mémoire, jamais affichés ni écrits.
  local regles=() valeurs=0 courtes=0 adresse secrets
  regles+=("dossier personnel	/(home|Users)/" "chemin de Nix	/nix/store/")
  # Les deux règles ci-dessus ne valent pas pour les sources de Betaflight et de la glibc : textes publics d'autres auteurs.
  local propres=2
  regles+=("dossier du dépôt	$(litteral "$(cd "$(git -C "$RACINE" rev-parse --path-format=absolute --git-common-dir)/.." && pwd)")")
  regles+=("nom du compte	$(litteral "$(id -un)")" "nom de la machine	$(litteral "$(uname -n)")")
  # Le nom de git est celui, public, de l'organisation. Son adresse, non.
  adresse="$(git -C "$RACINE" config user.email || true)"
  [ -z "$adresse" ] || regles+=("adresse de git	$(litteral "$adresse")")
  regles+=("jeton d'Unreal	SecurityToken=[^[:space:]]" "jeton d'accès	Bearer [A-Za-z0-9._~+/-]{16,}")
  regles+=("jeton GitHub	(gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,})")
  regles+=("jeton connu	(sk-ant-[A-Za-z0-9_-]{20,}|AKIA[0-9A-Z]{16}|xox[abprs]-[A-Za-z0-9-]{20,}|glpat-[A-Za-z0-9_-]{20,}|eyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.)")
  regles+=("secret en JSON	\"[A-Za-z0-9_-]*([Tt][Oo][Kk][Ee][Nn]|[Ss][Ee][Cc][Rr][Ee][Tt]|[Pp][Aa][Ss][Ss][Ww][Oo][Rr][Dd]|[Aa][Pp][Ii]_?[Kk][Ee][Yy])\" *: *\"[^\" ]{8,}\"")
  regles+=("clé privée	-----BEGIN [A-Z ]*PRIVATE KEY-----" "clé de signature	(PrivateExponent|EncryptionKey)\"?[=:] *\"?[A-Za-z0-9+/]{16,}")
  # Sans les réglages locaux, aucun secret n'est comparé : c'est un échec, pas un silence.
  secrets="$(find -L "$LOCAL" -name '*.ini' -exec cat {} + 2>/dev/null | tr -d '\r' |
    grep -oiE '[A-Za-z0-9_.]*(Token|Password|Secret)[A-Za-z0-9_.]*="?[^",)]+' | sed 's/^[^=]*="*//; s/[[:space:]]*$//' | grep -viE '^(true|false|[0-9]?)$' | sort -u || true)"
  while IFS= read -r texte; do
    if [ "${#texte}" -ge 6 ]; then
      regles+=("valeur secrète de Config/	$(litteral "$texte")")
      valeurs=$((valeurs + 1))
    elif [ -n "$texte" ]; then courtes=$((courtes + 1)); fi
  done <<<"$secrets"
  [ "$valeurs" -gt 0 ] || arret "aucune valeur secrète lue dans Config/, donc rien à comparer"
  [ "$courtes" = 0 ] || arret "$courtes valeurs secrètes de Config/ trop courtes pour être cherchées"

  motifs() { printf '%s\n' "${regles[@]:$1}" | cut -f2-; }
  # Un nom de fichier peut contenir ce qui est cherché.
  masquer() { sed -E -f <(printf 's#/(home|Users)/[^/[:space:]]*#/***#g\n'; motifs "$propres" | sed $'s/.*/s\x01&\x01***\x01g/'); }
  refus() { echo "REFUSÉ : $1 : $2" | masquer >&2; rate=1; }

  [ -d "$sortie/jeu" ] && [ -n "$(find "$prepare" -type f -print -quit)" ] || arret "dossier absent ou vide"
  travail="$(mktemp -d -p "$(dirname "$sortie")" controle.XXXXXX)"
  # shellcheck disable=SC2064
  trap "rm -rf '$travail'" EXIT
  mkdir -p "$travail/lu/sources"

  # Un lien qui sort du paquet, ou cassé, porte un chemin de cette machine et ne marche pas ailleurs.
  while IFS= read -r -d '' f; do
    nom="$(readlink "$f")"
    texte="$(realpath -e "$f" 2>/dev/null || true)"
    case "$nom:$texte" in /*) refus "${f#"$sortie"/}" "lien absolu" ;; *":$sortie/jeu/"*) ;; *) refus "${f#"$sortie"/}" "lien cassé ou qui sort du paquet" ;; esac
  done < <(find "$sortie" -type l -print0)

  # Présence : liste exacte du premier niveau, puis fichiers exigés.
  while read -r nom; do
    case "$nom" in jeu | betaflight-*-sources.tar.gz | jeu/DroneSimul | jeu/Engine | jeu/LICENCES | jeu/NOTICES.txt | jeu/jouer.sh) ;; *) refus "$nom" "inattendu au premier niveau" ;; esac
  done < <(cd "$sortie" && find . -mindepth 1 -maxdepth 1 -printf '%P\n' && find jeu -mindepth 1 -maxdepth 1)
  # Les autres extensions sont livrées à part, signées.
  while read -r nom; do
    refus "$nom" "extension livrée avec le jeu"
  done < <(cd "$sortie" && find jeu/DroneSimul/extensions -mindepth 1 -maxdepth 1 ! -name etherfpv.base 2>/dev/null)
  # Une clé d'essai est jetable : n'importe qui peut l'avoir gardée.
  if [ -z "${CLE_ESSAI_PERMISE:-}" ] && grep -aqE 'name *= *["'"'"']essai' "$sortie/jeu/DroneSimul/Simulateur/libdrone_cabi.so" 2>/dev/null; then
    refus DroneSimul/Simulateur/libdrone_cabi.so "clé publique d'essai"
  fi
  for f in jouer.sh NOTICES.txt DroneSimul/Betaflight/{betaflight_SITL.elf,LICENSE,LISEZMOI.txt} DroneSimul/Simulateur/{libdrone_cabi.so,drone-pilot,drone-headless} \
    DroneSimul/extensions/etherfpv.base/extension.toml \
    LICENCES/{LICENSE,NOTICE,TIERS.txt,OFL-B612.txt,EZ-TREE.txt,RUST.txt,RUST-STD.html,LIBUNWIND.txt,GLIBC-COPYING.LESSERv2,GLIBC-LICENSES}; do
    [ -s "$sortie/jeu/$f" ] || refus "$f" "absent ou vide"
  done
  [ -n "$(find "$sortie/jeu/LICENCES/UNREAL" -type f -size +0 -print -quit 2>/dev/null)" ] || refus "LICENCES/UNREAL" "absent ou vide"
  for f in jouer.sh DroneSimul/Betaflight/betaflight_SITL.elf; do [ -x "$sortie/jeu/$f" ] || refus "$f" "non exécutable"; done
  p="$(find "$sortie" -maxdepth 1 -type f -name 'betaflight-*-sources.tar.gz' -size +0 -print -quit)"
  if [ -z "$p" ]; then refus "archive des sources de Betaflight" "absente"; else
    tar -tzf "$p" >/dev/null 2>&1 || arret "archive des sources illisible"
    cp --reflink=auto "$p" "$travail/lu/sources/"
  fi

  # Un .pak compressé cache son texte. `-Extract` cherche « Paks\nom.pak » sous Linux : un lien porte ce nom.
  n=0
  while IFS= read -r -d '' p; do
    n=$((n + 1))
    mkdir -p "$travail/pak$n/Paks"
    for f in "${p%.pak}".*; do
      ln -s "$f" "$travail/pak$n/Paks/$(basename "$f")"
      ln -s "$f" "$travail/pak$n/Paks\\$(basename "$f")"
    done
    unrealpak -Extract "$travail/pak$n/Paks/$(basename "$p")" "$travail/lu/pak$n" >"$travail/extrait.txt" 2>&1 || arret "$(basename "$p") : extraction"
    unrealpak "$p" -List >"$travail/liste.txt" 2>&1 || arret "$(basename "$p") : liste"
    [ "$(grep -c ' offset: ' "$travail/liste.txt")" = "$(find "$travail/lu/pak$n" -type f 2>/dev/null | wc -l)" ] || arret "$(basename "$p") : extraction incomplète"
  done < <(find "$sortie/jeu" -type f -name '*.pak' -print0)
  [ "$n" -gt 0 ] || arret "aucun .pak"
  ln -s "$sortie/jeu" "$travail/lu/jeu"
  ln -s "$prepare" "$travail/lu/prepare"
  cd "$travail/lu"
  python3 "$RACINE/scripts/deplier.py" "$travail/deplie" ./* >"$travail/deplier.txt" 2>&1 || arret "lecture des contenus compressés"
  mkdir -p "$travail/deplie/sources"
  [ -n "$(find "$travail/deplie/sources" -type f -print -quit)" ] || [ "$rate" = 1 ] || arret "sources de Betaflight non lues"
  ln -s ../deplie deplie

  # Options d'essai : le programme vendu n'en contient même pas le nom. `DroneCarte=`, option du joueur,
  # prouve que ses textes sont lisibles.
  p="jeu/DroneSimul/Binaries/Linux/DroneSimul-Linux-Shipping"
  if [ -e "$p" ]; then
    strings -a -e l "$p" >"$travail/mots.txt" && grep -qF 'DroneCarte=' "$travail/mots.txt" || arret "textes du programme illisibles"
    n_options=0
    while IFS= read -r f; do
      n_options=$((n_options + 1))
      ! grep -qF "$f" "$travail/mots.txt" || refus "$p" "option d'essai $f"
    done < <(grep -rhoE 'DRONE_TEST_(FLAG|VALUE)\("[^"]+"' "$RACINE/Plugins" | cut -d'"' -f2 | sort -u)
    [ "$n_options" -gt 0 ] || arret "aucune option d'essai trouvée dans le code"
  fi

  # Fichiers interdits, où qu'ils soient. `Metadata` du contenu préparé : notes de travail d'Unreal, jamais livrées.
  while IFS= read -r f; do
    refus "$f" "fichier interdit"
  done < <(find -H jeu prepare pak* -not -path "prepare/*/Metadata/*" | grep -iE '/((Default)?Crypto\.(json|ini)|[^/]*\.(debug|sym|pdb)|Saved|Developers|Collections|theory-local|catalog-local|ModelContextProtocol[^/]*|[^/]*Toolset[^/]*)$' || true)
  # Une règle illisible ferait tout accepter.
  { grep -aE -f <(motifs 0) </dev/null || [ $? = 1 ]; } 2>/dev/null || arret "règle illisible"
  # Noms de fichiers et de dossiers.
  while IFS= read -r f; do
    refus "$f" "texte interdit dans le nom"
  done < <(find -H jeu prepare pak* | grep -aE -f <(motifs 0) || true)

  # chercher PREMIERE_REGLE DOSSIER... : « fichier<TAB>règle » pour chaque texte interdit.
  chercher() {
    local premiere="$1" codage
    shift
    for codage in s l; do
      # L'état de `strings` est lu à part : son échec ne doit pas passer pour une absence.
      rm -f "$travail/fini"
      { find -H "$@" -type f -print0 | xargs -0 -r strings -a -f -e "$codage" && : >"$travail/fini"; } |
        { grep -aE -f <(motifs "$premiere") || [ $? = 1 ]; } >"$travail/trouve" || arret "lecture des textes"
      [ -e "$travail/fini" ] || arret "lecture des textes"
      while IFS= read -r texte; do
        f="${texte%%: *}"
        texte="${texte#*: }"
        for motif in $(grep -oE '/(home|Users)/[A-Za-z0-9._-]+' <<<"$texte" | sort -u); do
          # La barre finale reste : ce qui suit est encore examiné comme un chemin.
          ! grep -qF "${f#*/}|$(printf %s "$motif" | sha256sum | cut -d' ' -f1)|" "$EXCEPTIONS" || texte="${texte//"$motif/"//}"
        done
        for regle in "${regles[@]:$premiere}"; do
          ! grep -qE -f <(printf '%s\n' "${regle#*	}") <<<"$texte" || echo "$f	${regle%%	*}"
        done
      done <"$travail/trouve"
      rm "$travail/trouve"
    done
  }
  local propre=(jeu prepare pak*)
  for f in deplie/*; do [ "$f" = deplie/sources ] || propre+=("$f"); done
  { chercher 0 "${propre[@]}" && chercher "$propres" sources deplie/sources; } >"$travail/refus" || exit 2
  while IFS='	' read -r f regle; do refus "$f" "$regle"; done < <(sort -u "$travail/refus")
  [ "$rate" = 0 ] || exit 1
  echo "Paquet : rien de privé trouvé, licences présentes ($n .pak et sources ouverts, $valeurs valeurs secrètes locales comparées)"
)

essai() {
  local E base cas=0 H=/home U=/Users # à part : le contrôle GitHub refuse ces chemins écrits en entier
  mkdir -p "$RACINE/travail"
  E="$(mktemp -d -p "$RACINE/travail" faux-paquet.XXXXXX)"
  # shellcheck disable=SC2064
  trap "rm -rf '$E'" EXIT
  mkdir -p "$E/local"
  printf '[A]\nApiSecret=%s\n' valeur-secrete-locale >"$E/local/DefaultEngine.ini"
  echo "DroneSimul/tiers.so|$(printf %s $H/fabricant | sha256sum | cut -d' ' -f1)|fichier d'un fabricant" >"$E/exceptions"
  LOCAL="$E/local"
  EXCEPTIONS="$E/exceptions"
  # Un même .pak n'est lu qu'une fois par UnrealPak : le lancer pour chaque cas prenait presque tout le temps.
  eval "$(declare -f unrealpak | sed '1s/unrealpak/unrealpak_vrai/')"
  unrealpak() {
    local vu
    case "$*" in
      *-Create=*) unrealpak_vrai "$@" ;;
      -Extract*)
        vu="$E/lus/$(sha256sum <"$2" | cut -d' ' -f1)"
        [ -d "$vu" ] || { mkdir -p "$E/lus" && unrealpak_vrai -Extract "$2" "$vu.essai" && mv "$vu.essai" "$vu"; } || return 1
        cp -r "$vu" "$3" ;;
      *)
        vu="$E/lus/$(sha256sum <"$1" | cut -d' ' -f1).liste"
        [ -e "$vu" ] || { unrealpak_vrai "$@" >"$vu.essai" && mv "$vu.essai" "$vu"; } || return 1
        cat "$vu" ;;
    esac
  }
  # Le contenu du .pak, préparé dans $E/contenu.
  empaqueter() {
    (cd "$E/contenu" && find . -type f -printf '"%p" "../../../%P"\n' | sed "s|^\"\.|\"$E/contenu|") >"$E/liste.txt"
    rm -f "$E/base/jeu/DroneSimul/Content/Paks/DroneSimul-Linux.pak"
    unrealpak "$E/base/jeu/DroneSimul/Content/Paks/DroneSimul-Linux.pak" "-Create=$E/liste.txt" -compress >"$E/creation.txt" 2>&1 || arret "création du faux .pak"
  }
  base="$E/base"
  mkdir -p "$E/contenu/DroneSimul/Config" "$E/prepare/DroneSimul/Content" "$base/jeu/Engine" "$base/jeu/LICENCES/UNREAL" "$base/jeu/DroneSimul/"{Content/Paks,Betaflight,Simulateur,extensions/etherfpv.base}
  # Assez long pour être vraiment compressé dans le .pak.
  { echo '[A]'; for _ in $(seq 200); do echo 'Reglage=ordinaire'; done; } >"$E/contenu/DroneSimul/Config/DefaultGame.ini"
  echo contenu >"$E/prepare/DroneSimul/Content/a.uasset"
  (cd "$base/jeu" && for f in jouer.sh NOTICES.txt DroneSimul/Betaflight/{betaflight_SITL.elf,LICENSE,LISEZMOI.txt} DroneSimul/Simulateur/{libdrone_cabi.so,drone-pilot,drone-headless} \
    DroneSimul/extensions/etherfpv.base/extension.toml LICENCES/UNREAL/a.txt \
    LICENCES/{LICENSE,NOTICE,TIERS.txt,OFL-B612.txt,EZ-TREE.txt,RUST.txt,RUST-STD.html,LIBUNWIND.txt,GLIBC-COPYING.LESSERv2,GLIBC-LICENSES}; do echo "texte ordinaire" >"$f"; done
    echo "$H/fabricant/projet/a.c" >DroneSimul/tiers.so
    chmod +x jouer.sh DroneSimul/Betaflight/betaflight_SITL.elf)
  # Un /home/ d'un autre auteur est admis dans les sources, pas dans le jeu.
  mkdir "$E/bf"
  echo "$H/auteur/projet" >"$E/bf/lisez.txt"
  tar --owner=0 --group=0 -czf "$base/betaflight-1-sources.tar.gz" -C "$E" bf
  empaqueter
  controler "$base" "$E/prepare" || { echo "ÉCHEC : le faux paquet propre est refusé" >&2; exit 1; }
  # refuse NOM ATTENDU COMMANDE : la commande abîme une copie, dans son dossier jeu/.
  refuse() {
    local d="$E/cas" sortie code=0
    rm -rf "$d"
    mkdir "$d"
    cp -r "$base" "$d/base"
    cp -r "$E/prepare" "$d/prepare"
    (cd "$d/base/jeu" && eval "$3")
    sortie="$(controler "$d/base" "$d/prepare" 2>&1)" || code=$?
    cas=$((cas + 1))
    [ "$code" = 1 ] && grep -qF -- "$2" <<<"$sortie" || { echo "ÉCHEC : $1, attendu « $2 », code $code" >&2; echo "$sortie" >&2; exit 1; }
    # Le message ne répète pas ce qui a été trouvé.
    ! grep -qF -e valeur-secrete-locale -e abcdefghijklmnop0123 -e "$(id -un)" -e "$(uname -n)" <<<"$sortie" || { echo "ÉCHEC : $1, le message montre la valeur" >&2; exit 1; }
  }
  local T=DroneSimul/a.txt
  refuse "dossier personnel" "a.txt : dossier personnel" "echo $H/x/y >$T"
  refuse "dossier personnel, autre système" "a.txt : dossier personnel" "echo $U/x/y >$T"
  refuse "chemin en UTF-16" "a.txt : dossier personnel" "printf $H/x/y | iconv -t UTF-16LE >$T"
  refuse "exception, autre fichier" "a.txt : dossier personnel" "echo $H/fabricant/projet >$T"
  refuse "exception, autre texte" "tiers.so : dossier personnel" "echo '$H/fabricant/projet $H/x' >DroneSimul/tiers.so"
  refuse "exception, chemin collé" "tiers.so : dossier personnel" "echo '$H/fabricant$H/x/y' >DroneSimul/tiers.so"
  refuse "exception, chemin emboîté" "tiers.so : dossier personnel" "echo '$H/fabricant/projet$H/autre/z' >DroneSimul/tiers.so"
  refuse "compte dans un nom de fichier" "texte interdit dans le nom" "echo a >DroneSimul/\$(id -un).txt"
  refuse "secret dans un nom de dossier" "texte interdit dans le nom" "mkdir DroneSimul/x-valeur-secrete-locale-x"
  refuse "lien cassé" "a.txt : lien absolu" "ln -s $H/x/absent $T"
  refuse "lien relatif cassé" "a.txt : lien cassé ou qui sort" "ln -s absent $T"
  refuse "lien qui sort" "a.txt : lien cassé ou qui sort" "ln -s ../../../prepare $T"
  refuse "gzip" "nom du compte" "id -un | gzip >$T"
  refuse "gzip au milieu d'un fichier" "nom du compte" "{ head -c 5000 /dev/zero; id -un | gzip; echo fin; } >$T"
  refuse "zlib" "valeur secrète de Config/" "python3 -c 'import sys,zlib; sys.stdout.buffer.write(zlib.compress(b\"valeur-secrete-locale\"))' >$T"
  refuse "gzip dans xz" "nom du compte" "id -un | gzip | xz >$T"
  refuse "zip" "nom du compte" "python3 -c 'import sys,zipfile; zipfile.ZipFile(sys.argv[1], \"w\", zipfile.ZIP_DEFLATED).writestr(\"a\", sys.argv[2]*50)' $T \$(id -un)"
  refuse "compte dans les sources" "nom du compte" "id -un >'$E/bf/x.txt'; tar --owner=0 --group=0 -czf ../betaflight-1-sources.tar.gz -C '$E' bf; rm '$E/bf/x.txt'"
  refuse "compte comme propriétaire dans l'archive" "nom du compte" "tar --owner=\$(id -un):1000 -czf ../betaflight-1-sources.tar.gz -C '$E' bf"
  refuse "jeton JSON" "a.txt : secret en JSON" "echo '{\"access_token\": \"abcdefghijklmnop0123\"}' >$T"
  refuse "jeton GitHub" "a.txt : jeton GitHub" "echo gh''p_abcdefghijklmnop0123abcdefghijklmnop0123 >$T"
  refuse "jeton d'un service" "a.txt : jeton connu" "echo sk-''ant-abcdefghijklmnop0123 >$T"
  P=DroneSimul/Binaries/Linux/DroneSimul-Linux-Shipping
  mkdir -p "$base/jeu/$(dirname $P)"
  programme() { printf '%s\n' "$@" | iconv -t UTF-16LE; }
  programme 'DroneCarte=' 'DroneMode=' >"$base/jeu/$P"
  controler "$base" "$E/prepare" >/dev/null || { echo "ÉCHEC : le faux programme propre est refusé" >&2; exit 1; }
  for f in DroneEssaiClasse DroneDemo DroneDossier= DroneUiDemo; do
    refuse "option $f" "option d'essai $f" "programme DroneCarte= $f >$P"
  done
  refuse "chemin de Nix" "a.txt : chemin de Nix" "echo /nix/store/abcdefg >$T"
  refuse "dépôt" "a.txt : dossier du dépôt" "(cd \"\$(git -C '$RACINE' rev-parse --path-format=absolute --git-common-dir)/..\" && pwd) >$T"
  refuse "compte" "a.txt : nom du compte" "id -un >$T"
  refuse "machine" "a.txt : nom de la machine" "uname -n >$T"
  [ -z "$(git -C "$RACINE" config user.email || true)" ] || refuse "adresse" "a.txt : adresse de git" "git -C '$RACINE' config user.email >$T"
  refuse "jeton d'Unreal" "a.txt : jeton d'Unreal" "echo SecurityToken=abcdefghijklmnop0123 >$T"
  refuse "jeton d'accès" "a.txt : jeton d'accès" "echo 'Authorization: Bearer abcdefghijklmnop0123' >$T"
  refuse "clé privée" "a.txt : clé privée" "echo '-----BEGIN RSA PRIVATE KEY-----' >$T"
  refuse "clé de signature" "a.txt : clé de signature" "echo SigningPrivateExponent=abcdefghijklmnop0123 >$T"
  refuse "valeur locale" "a.txt : valeur secrète de Config/" "echo x valeur-secrete-locale x >$T"
  refuse "contenu avant compression" "prepare/DroneSimul/Content/a.uasset : nom du compte" "id -un >>../../prepare/DroneSimul/Content/a.uasset"
  for f in Crypto.json DefaultCrypto.ini a.debug a.sym a.pdb Saved Developers Collections theory-local catalog-local ModelContextProtocol.uplugin AllToolsets; do
    refuse "fichier $f" "$f : fichier interdit" "echo a >DroneSimul/$f"
  done
  refuse "premier niveau du jeu" "jeu/notes.txt : inattendu" "echo a >notes.txt"
  refuse "premier niveau de la sortie" "essai.txt : inattendu" "echo a >../essai.txt"
  refuse "autre extension" "etherfpv.plein-air : extension livrée avec le jeu" "mkdir DroneSimul/extensions/etherfpv.plein-air"
  refuse "clé d'essai" "libdrone_cabi.so : clé publique d'essai" "printf '[[key]]\nname = \"essai-1\"\n' >>DroneSimul/Simulateur/libdrone_cabi.so"
  refuse "licence absente" "LICENCES/RUST.txt : absent" "rm LICENCES/RUST.txt"
  refuse "licence vide" "LICENCES/GLIBC-LICENSES : absent" ": >LICENCES/GLIBC-LICENSES"
  refuse "licences d'Unreal" "LICENCES/UNREAL : absent" "rm LICENCES/UNREAL/*"
  refuse "sources de Betaflight" "archive des sources de Betaflight : absente" "rm ../betaflight-*"
  refuse "droit d'exécution" "betaflight_SITL.elf : non exécutable" "chmod -x DroneSimul/Betaflight/betaflight_SITL.elf"
  # Jeton dans un .ini compressé, à l'intérieur du .pak : invisible sans extraction.
  echo SecurityToken=abcdefghijklmnop0123 >>"$E/contenu/DroneSimul/Config/DefaultGame.ini"
  empaqueter
  ! grep -aqF abcdefghijklmnop0123 "$base/jeu/DroneSimul/Content/Paks/DroneSimul-Linux.pak" || { echo "ÉCHEC : le faux .pak n'est pas compressé" >&2; exit 1; }
  refuse "jeton dans le .pak" "DefaultGame.ini : jeton d'Unreal" true
  # Ce qui empêche de contrôler arrête, au lieu de passer.
  impossible() {
    local code=0
    controler "$base" "$E/prepare" >"$E/dit.txt" 2>&1 || code=$?
    cas=$((cas + 1))
    [ "$code" = 2 ] || { echo "ÉCHEC : $1, code $code" >&2; exit 1; }
  }
  mv "$base/jeu/$P" "$E/programme"
  echo illisible >"$base/jeu/$P"
  impossible "programme illisible"
  mv "$E/programme" "$base/jeu/$P"
  for LOCAL in "$E/absent" "$E/vide" "$E/court"; do
    mkdir -p "$E/vide" "$E/court"
    printf '[A]\nUnToken=abc\nAutreSecret=assez-long-pour-etre-lu\n' >"$E/court/a.ini"
    impossible "Config/ sans valeur comparable ($(basename "$LOCAL"))"
  done
  LOCAL="$E/local"
  eval "$(declare -f litteral | sed '1s/litteral/litteral_garde/')"
  litteral() { echo '('; }
  impossible "règle illisible"
  eval "$(declare -f litteral_garde | sed '1s/litteral_garde/litteral/')"
  cp "$base/betaflight-1-sources.tar.gz" "$E/garde"
  echo abime >"$base/betaflight-1-sources.tar.gz"
  impossible "archive illisible"
  mv "$E/garde" "$base/betaflight-1-sources.tar.gz"
  echo abime >"$base/jeu/DroneSimul/Content/Paks/DroneSimul-Linux.pak"
  impossible ".pak illisible"
  echo "Contrôle du paquet : faux paquet propre accepté, $cas cas refusés"
}

case "${1:-}" in
  essai) essai ;;
  '') sed -n 2,7p "$0" >&2; exit 2 ;;
  *) controler "$1" "${2:?dossier préparé}" ;;
esac
