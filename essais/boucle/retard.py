"""Tâche 4 : retard ou moteur plus lent au montage 2, un vol laissé dehors à chaque tour.
Usage : retard.py <drone-compare> <fiche> <dossier des CSV> <ajustements>
<ajustements>/<vol>.txt : centrage et masse trouvés sur les autres vols, « nom=valeur » séparés par des espaces.
"""
import glob, os, re, subprocess, sys, tempfile
import numpy as np
from scipy import signal as S

outil, fiche, donnees, ajustes = sys.argv[1:5]
VITE = S.butter(2, [3, 15], "band", fs=100, output="sos")
J = float(re.search(r"^j_rotor_kg_m2 = ([\d.e+-]+)", open(fiche).read(), re.M)[1])
ESSAIS = {"retard, ms": [(x, f"delay2={x}e-3") for x in range(21)],
          "moteur lent, inertie du rotor ×": [(x, f"j={x * J:.5e}") for x in np.arange(1, 5.01, 0.5)]}

def mesurer(f):
    a = np.genfromtxt(f, delimiter=",", names=True); k = a["used"] > 0
    out = {}
    for nom, i in (("roulis", "3"), ("tangage", "4")):
        t, m = (S.sosfiltfilt(VITE, a[c + i]) for c in "tm")
        # Phase moyenne de la mesure vue du modèle, pondérée par l'énergie : négative si elle est en retard.
        d = S.hilbert(t)[k] @ S.hilbert(m)[k].conj()
        out[nom] = (((m - t)[k] ** 2).sum(), (t[k] ** 2).sum(), np.degrees(np.angle(d)))
    for nom, i in (("tangage entier", "4"), ("axe", "2")):
        out[nom] = (((a["m" + i] - a["t" + i])[k] ** 2).sum(), (a["t" + i][k] ** 2).sum())
    return out

pct = lambda L, c: 100 * np.sqrt(sum(x[c][0] for x in L) / sum(x[c][1] for x in L))
vols = sorted(n for n in (os.path.basename(f)[13:-4] for f in glob.glob(donnees + "/mocap_flight-*.csv"))
              if n[2] == "p" and int(n[:2]) <= 12)
for essai, valeurs in ESSAIS.items():
    choix, gagne = [], 0
    print(f"\n== {essai}\n| Vol dehors | choix | roulis % | phase ° | tangage % | tangage entier % | axe % | réussi |\n" + "|---" * 8 + "|")
    for v in vols:
        regles = [r for r in open(f"{ajustes}/{v}.txt").read().split() if not r.startswith("delay")]
        T = {}
        for x, r in valeurs:
            with tempfile.TemporaryDirectory(dir=".") as d:
                sets = [w for s in ["duty=0.029", *regles, r] for w in ("--set", s)]
                subprocess.run([outil, donnees, fiche, "--rigs", "2", *sets, "--dump", d], check=True, stdout=subprocess.DEVNULL)
                T[x] = {n: mesurer(f"{d}/{n}.csv") for n in vols}
        nul = valeurs[0][0]
        best = min(T, key=lambda x: pct([T[x][n] for n in vols if n != v], "roulis"))
        a, b = T[nul][v], T[best][v]
        e = lambda x, c: pct([x], c)
        ok = (e(b, "roulis") <= 0.95 * e(a, "roulis") and abs(b["roulis"][2]) <= 10
              and e(b, "tangage entier") <= e(a, "tangage entier") + 2 and e(b, "axe") <= e(a, "axe") + 2)
        gagne += ok; choix.append(best)
        c = lambda n, p=0: f"{e(a, n):.{p}f} → {e(b, n):.{p}f}"
        print(f"| {v} | {best:g} | {c('roulis')} | {a['roulis'][2]:+.0f} → {b['roulis'][2]:+.0f} | {c('tangage')} | {c('tangage entier')} | {c('axe', 1)} | {'oui' if ok else 'non'} |", flush=True)
    print(f"{gagne} vols sur {len(vols)} ; choix de {min(choix):g} à {max(choix):g}", flush=True)
