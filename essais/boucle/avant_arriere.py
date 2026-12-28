"""Tâche 2 : écarts de commande avant/arrière et gauche/droite sous 2 Hz, au-dessus de 4 m/s.
Usage : avant_arriere.py <sorties « suivre »> [autre=dossier ...]    autre : sans-km, gains...
Erreur rapportée à la valeur efficace réelle : des commandes égales donnent 100 %.
"""
import glob, os, sys
import numpy as np
from scipy import signal as S

LENT = S.butter(2, 2, fs=100, output="sos")
# Ordre Betaflight : arrière droit, avant droit, arrière gauche, avant gauche.
ECART = {"avant-arrière": np.array([-1, 1, -1, 1]) / 2, "gauche-droite": np.array([-1, -1, 1, 1]) / 2}
# Rotation imposée (posé, capture perdue) : choc artificiel, étalé par le filtre. On s'en écarte de 0,5 s.
MARGE = 50
TRANCHES = {"4-8": (4, 8), "8-12": (8, 12), ">12": (12, 99)}

def montage(n):
    return (int(n[:2]) > 12) + 2 * (n[2] == "p")

def lire(d):
    r = {}
    for f in sorted(glob.glob(d + "/*.csv")):
        a = np.genfromtxt(f, delimiter=",", names=True)
        c = lambda p: np.column_stack([a[p + str(i)] for i in range(4)])
        lp = lambda x: S.sosfiltfilt(LENT, x, axis=0)
        us = a["used"] > 0
        loin = np.convolve(us, np.ones(2 * MARGE + 1), "same") > 2 * MARGE
        w = [np.sqrt(np.mean((lp(a["m" + x] - a[x])[a["used"] > 0]) ** 2)) for x in "pq"]
        r[os.path.basename(f)[:-4]] = dict(ok=loin & (a["speed"] > 4), v=a["speed"], u=lp(c("u")), m=lp(c("m")), w=w)
    return r

def montrer(d, base=None):
    F = lire(d)
    for g in sorted({montage(n) for n in F}):
        for axe, e in ECART.items():
            X = [(x["u"][x["ok"]] @ e, x["m"][x["ok"]] @ e, x["v"][x["ok"]]) for n, x in F.items() if montage(n) == g]
            R, M, V = (np.concatenate(x) for x in zip(*X))
            err = 100 * np.sqrt(((M - R) ** 2).mean() / (R ** 2).mean())
            var = 100 * np.sqrt(((M - R) ** 2).mean()) / R.std()
            bandes, sur, bon = [], True, True
            for t, (a, b) in TRANCHES.items():
                q = (V >= a) & (V < b); s = q.sum() / 100
                if s < 10:
                    bandes.append(f"{t} : {s:.0f} s"); sur = False; continue
                biais = (M - R)[q].mean(); bon &= abs(biais) <= 0.02
                bandes.append(f"{t} : réel {R[q].mean():+.3f}, biais {biais:+.3f} ({s:.0f} s)")
            verdict = "mauvais" if err > 100 else "non tranché" if not sur else "bon" if err <= 50 and bon else "non tranché"
            vols = " ".join(f"{100 * np.sqrt(((m - r) ** 2).mean() / (r ** 2).mean()):.0f}" for r, m, _ in X)
            print(f"montage {g} {axe} : {err:.0f} % (sur l'écart type {var:.0f}) | {' | '.join(bandes)} | par vol {vols} | {verdict}")
        print(f"  rotation non tenue sous 2 Hz, rad/s, roulis tangage : {np.median([x['w'] for n, x in F.items() if montage(n) == g], axis=0)}")
    if base:
        for n in F:
            for axe, e in ECART.items():
                x, y = base[n], F[n]; k = x["ok"]
                d_ = np.sqrt((((y["m"] - x["m"])[k] @ e) ** 2).mean() / ((x["m"][k] @ e) ** 2).mean())
                print(f"  {n} {axe} : bouge de {100 * d_:.1f} %")

if __name__ == "__main__":
    print("== modèle"); montrer(sys.argv[1]); base = lire(sys.argv[1])
    for a in sys.argv[2:]:
        nom, d = a.split("=", 1); print("==", nom); montrer(d, base)
