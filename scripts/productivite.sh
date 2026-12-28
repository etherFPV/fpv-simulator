#!/usr/bin/env bash
# Durée des contrôles, toutes copies de travail réunies : récent comparé à avant.
# Usage : scripts/productivite.sh
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
git worktree list --porcelain | sed -n 's/^worktree //p' | while read -r d; do
  [ ! -f "$d/travail/mesures.csv" ] || tail -n +2 "$d/travail/mesures.csv"
done | sort | awk -F, '
  function mediane(k, de, a,   n, i, j, x, t) {
    n = 0
    for (i = de; i <= a; i++) t[++n] = v[k, i]
    for (i = 2; i <= n; i++) { x = t[i]; for (j = i - 1; j > 0 && t[j] > x; j--) t[j + 1] = t[j]; t[j + 1] = x }
    return n ? t[int((n + 1) / 2)] : 0
  }
  # Sans sixième colonne : ancien contrôle réussi. Les autres ne comptent pas dans les durées.
  $6 != "" && $6 != "ok" { if ($3 == "total") rates[$2 " " $6]++; next }
  { k = $2 " " $3; if (!(k in n)) ordre[++m] = k; v[k, ++n[k]] = $4; budget[k] = $5 }
  END {
    printf "%-18s %6s %8s %8s\n", "étape", "fois", "avant", "récent"
    for (i = 1; i <= m; i++) {
      k = ordre[i]; r = n[k] > 10 ? n[k] - 9 : 1
      avant = mediane(k, 1, r - 1); recent = mediane(k, r, n[k]); note = ""
      if (r > 1 && recent > 1.5 * avant && recent - avant >= 5) note = "  RALENTIT"
      if (k ~ / total$/ && recent > budget[k]) note = note "  HORS BUDGET (" budget[k] " s)"
      printf "%-18s %6d %6d s %6d s%s\n", k, n[k], avant, recent, note
    }
    for (k in rates) printf "%-30s %d contrôles\n", k, rates[k]
  }'
git worktree list --porcelain | sed -n 's/^worktree //p' | while read -r d; do
  [ ! -f "$d/travail/echecs.csv" ] || tail -n +2 "$d/travail/echecs.csv"
done | sort | awk -F, '
  { n[$4]++; if (n[$4] == 1) debut[$4] = $1; fin[$4] = $1; charge[$4] = charge[$4] " " $3 }
  END { for (k in n) if (n[k] > 1) printf "REVIENT %d fois : %s (du %s au %s ; charge%s)\n", n[k], k, substr(debut[k], 1, 10), substr(fin[k], 1, 10), charge[k] }' | sort
echo "Médianes ; « récent » : dix derniers contrôles. Règles : docs/tests.md."
