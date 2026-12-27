# Lit les lignes « ETAPE0 state=2 … » d'un journal : ratio total et pire seconde.
/ETAPE0 state=2/ {
  for (i = 1; i <= NF; i++) { split($i, a, "="); v[a[1]] = a[2] }
  if (n++ && v["steps"] - s >= 500) {
    r = (v["replies"] - p) / (v["steps"] - s)
    if (min == "" || r < min) min = r
  }
  s = v["steps"]; p = v["replies"]
}
END {
  if (!s) { print "aucune mesure"; exit 1 }
  printf "ratio=%.4f pire_seconde=%.3f pas=%d retards=%d trou_ms=%s\n", p / s, min, s, v["late_steps"], v["max_gap_ms"]
  exit !(p / s >= 0.99)
}
