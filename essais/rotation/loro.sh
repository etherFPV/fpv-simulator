#!/usr/bin/env bash
# loro.sh inertie(libre|hf) forme... : un montage dehors ; puis ajustement sur tous
: "${DC:?exécutable drone-compare}" "${FICHE:?config/calage/tii-racing.toml}" "${TII:?dossier des CSV}" ; T=$FICHE; TI=$TII; mkdir -p loro   # à lancer dans $TRAVAIL
W="--set duty=0.029 --weights 1,1,3,.4,.4,.2"; inn=$1; shift
own(){ for r in $1; do for a in cgx cgy cgz delay load; do printf ",$a$r"; done; done; }
for h in "$@"; do
 case $h in const|ct) P=km;; j) P=km,j0;; table) P=g00; for i in $(seq -w 1 19); do P=$P,g$i; done;; esac
 S=; if [ $inn = hf ]; then S="--set ix=3.1e-3 --set iy=3.6e-3"; else P=$P,ix,iy,iz; fi
 for out in 0 1 2 3 9; do
  in=$(echo 0 1 2 3 | tr ' ' '\n' | grep -v $out | tr '\n' ' '); n=loro/$inn-$h-$out
  $DC $TI $T $W $S --hub $h --rigs $(echo $in | tr ' ' ',') --fit $P$(own "$in") > $n.fit
  K=$(grep ' = ' $n.fit | sed 's/ = /=/;s/^/--set /' | tr '\n' ' ')
  mkdir -p $n
  if [ $out = 9 ]; then $DC $TI $T $W $S $K --hub $h --dump $n > $n.txt; else L=$(own $out); $DC $TI $T $W $S $K --hub $h --rigs $out --fit ${L#,} --dump $n > $n.txt; fi
  echo "$inn $h sans:$out $(grep -E '^(km|j0|ix|iy|iz) = ' $n.fit | sed 's/ = /=/' | tr '\n' ' ') | $(grep '^| tout' $n.txt | head -1)"
 done
done
