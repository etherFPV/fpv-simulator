"""Tâche 4 : retard ou moteur plus lent, montage 2, un vol laissé dehors à chaque tour.
Usage : retard.py <dossier>   avec <dossier>/<vol laissé dehors>/<retard|moteur>=<valeur>/<vol>.csv
Fichiers écrits par drone-compare --dump.
"""
import glob, os, sys
import numpy as np
from scipy import signal as S

VITE = S.butter(2, [3, 15], "band", fs=100, output="sos")

def mesurer(f):
    a = np.genfromtxt(f, delimiter=",", names=True); k = a["used"] > 0
    out = {}
    for nom, i in (("roulis", 3), ("tangage", 4)):
        t, m = (S.sosfiltfilt(VITE, a[c + str(i)]) for c in "tm")
        d = S.hilbert(t)[k] @ S.hilbert(m)[k].conj()     # phase moyenne, pondérée par l'énergie
        out[nom] = (((m - t)[k] ** 2).sum(), (t[k] ** 2).sum(), np.degrees(np.angle(d)))
    g = [((a["m" + i] - a["t" + i])[k] ** 2).sum() for i in ("2", "4")] + [(a["t" + i][k] ** 2).sum() for i in ("2", "4")]
    out["axe"], out["tangage entier"] = (g[0], g[2]), (g[1], g[3])
    return out

pct = lambda L, c: 100 * np.sqrt(sum(x[c][0] for x in L) / sum(x[c][1] for x in L))
D = sys.argv[1]
vols = sorted(os.listdir(D))
for essai in ("retard", "moteur"):
    choix, gagne = [], 0
    print(f"\n== {essai}\n| Vol dehors | choix | roulis % : 0 puis choix | phase ° : 0 puis choix | tangage % | tangage entier % | axe % |\n" + "|---" * 7 + "|")
    for v in vols:
        T = {}
        for d in glob.glob(f"{D}/{v}/{essai}=*"):
            T[float(d.split("=")[1])] = {n: mesurer(f"{d}/{n}.csv") for n in vols}
        nul = min(T)      # retard 0, ou moteur de la fiche
        best = min(T, key=lambda x: pct([T[x][n] for n in vols if n != v], "roulis"))
        a, b = T[nul][v], T[best][v]
        e = lambda x, c: pct([x], c)
        ok = (e(b, "roulis") <= 0.95 * e(a, "roulis") and abs(b["roulis"][2]) <= 10
              and e(b, "tangage entier") <= e(a, "tangage entier") + 2 and e(b, "axe") <= e(a, "axe") + 2)
        gagne += ok; choix.append(best)
        print(f"| {v} | {best:g} | {e(a, 'roulis'):.0f} → {e(b, 'roulis'):.0f} | {a['roulis'][2]:+.0f} → {b['roulis'][2]:+.0f} |",
              f"{e(a, 'tangage'):.0f} → {e(b, 'tangage'):.0f} | {e(a, 'tangage entier'):.0f} → {e(b, 'tangage entier'):.0f} | {e(a, 'axe'):.1f} → {e(b, 'axe'):.1f} | {'oui' if ok else 'non'}")
    print(f"{gagne} vols sur {len(vols)} ; choix de {min(choix):g} à {max(choix):g}")
