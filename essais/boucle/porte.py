"""Porte de la tâche 1 : commandes de SITL contre commandes notées, de 3 à 15 Hz.
Usage : porte.py <dossier des CSV> <dossier des sorties « ouverte »> [vol...]

Erreur : écart efficace une fois le meilleur retard retiré, en % de la commande réelle ; prédire
zéro donne 100. Retard : décalage qui rend cette erreur la plus petite, positif quand la commande
réelle vient après celle de SITL. Seuils du plan : 30 %, 5 ms, trois vols sur quatre.
Des commandes notées à plus de 100 Hz sont d'abord coupées à 40 Hz, comme celles de SITL : pas de repliement.
"""
import glob, os, sys
import numpy as np
from scipy import signal as S

MIX = np.array([[-1, -1, 1, 1], [1, -1, 1, -1], [1, -1, -1, 1]]) / 4
RETARDS = np.arange(-60, 61) * 1e-3
BANDE = S.butter(2, [3, 15], "band", fs=100, output="sos")

def lire(f):
    a = np.genfromtxt(f, delimiter=",", names=True)
    u = [c for c in a.dtype.names if c != "timestamp"]
    return a["timestamp"] * 1e-6, np.column_stack([a[c] for c in u])

def montage(n):
    return (int(n[:2]) > 12) + 2 * (n[2] == "p")

def mesurer(reel, modele):
    (t, u), (tm, m) = lire(reel), lire(modele)
    grille = np.arange(t[0], t[-1], 0.01)
    en_vol = np.flatnonzero(np.interp(grille, t, u.mean(1)) > 0.12)
    k = np.arange(max(en_vol[0] + 100, 100), min(en_vol[-1] - 100, len(grille) - 100))
    if np.median(np.diff(t)) < 5e-3:
        coupe = lambda t0, x: S.sosfiltfilt(S.butter(4, 40, fs=1 / np.median(np.diff(t0)), output="sos"), x, axis=0)
        u, m = coupe(t, u), coupe(tm, m)
    axes = lambda t0, x, g: np.column_stack([np.interp(g, t0, c) for c in x.T]) @ MIX.T
    R = S.sosfiltfilt(BANDE, axes(t, u, grille), axis=0)[k]
    E = np.array([
        np.sqrt(((R - S.sosfiltfilt(BANDE, axes(tm, m, grille - d), axis=0)[k]) ** 2).mean(0))
        for d in RETARDS
    ]) / np.sqrt((R ** 2).mean(0))
    i = E.argmin(0)
    zero = len(RETARDS) // 2
    M = S.sosfiltfilt(BANDE, axes(tm, m, grille), axis=0)[k]
    gain = [np.sqrt((M[:, j] ** 2).mean() / (R[:, j] ** 2).mean()) for j in range(3)]
    return [(100 * E[i[j], j], 1e3 * RETARDS[i[j]], 100 * E[zero, j], gain[j]) for j in range(3)]

if __name__ == "__main__":
    donnees, sorties, vols = sys.argv[1], sys.argv[2], sys.argv[3:]
    vols = vols or sorted(os.path.basename(f)[:-4] for f in glob.glob(sorties + "/*.csv"))
    par = {}
    print("| Vol | montage | roulis % | ms | tangage % | ms | lacet % | ms | sans recalage r/t | amplitude SITL/réel r/t/l |\n|" + "---|" * 10)
    for n in vols:
        g = montage(n)
        r = mesurer(f"{donnees}/motors_thrust_flight-{n}.csv", f"{sorties}/{n}.csv")
        ok = all(r[j][0] <= 30 and abs(r[j][1]) <= 5 for j in (0, 1))
        par.setdefault(g, []).append((ok, r))
        print(f"| {n} | {g} |", " | ".join(f"{e:.0f} | {d:+.0f}" for e, d, *_ in r),
              f"| {r[0][2]:.0f} / {r[1][2]:.0f} |", " / ".join(f"{x[3]:.2f}" for x in r), "|")
    for g, x in sorted(par.items()):
        bons = sum(ok for ok, _ in x)
        med = [np.median([r[j][:2] for _, r in x], axis=0) for j in range(3)]
        print(f"Montage {g} : {bons} vols sur {len(x)}, porte",
              "OUVERTE" if bons >= 0.75 * len(x) else "FERMÉE",
              "; médianes", " ; ".join(f"{a} {m[0]:.0f} % {m[1]:+.0f} ms" for a, m in zip(("roulis", "tangage", "lacet"), med)))
