"""Tension prédite par le modèle de batterie, face à celle des vols de calage.

python3 -I tension.py <fiche.toml> <sorties de drone-compare --dump>
"""
import pathlib
import sys
import tomllib

import numpy as np

fiche = tomllib.loads(pathlib.Path(sys.argv[1]).read_text())
B, M, P = fiche["battery"], fiche["motor"]["a"], fiche["prop"]["a"]
KV, R, I0 = M["kv_rad_s_v"], M["r_eff_ohm"], M["i0_a"]
INERTIE, DT, TAU = fiche["rotor"][0]["j_rotor_kg_m2"], 0.01, 3 / (2 * np.pi)
FACTEURS = np.arange(0.25, 2.01, 0.05)


def montage(nom):
    return 2 * ("p-" in nom) + ("track" in nom)


def puissance(d):
    """Puissance demandée au pack, moteurs et électronique."""
    total = np.full(len(d), B["electronics_w"])
    for i in range(4):
        w = np.maximum(d[f"w{i}"], 1.0)
        avance = 2 * np.pi * d["vz"] / (w * P["diameter_m"])
        couple = 1.19 / 1.225 * P["kq_n_m_s2"] * w**2 * np.interp(avance, P["j"], P["cq"])
        courant = (couple + INERTIE * np.gradient(w, DT)) * KV + I0
        courant = np.clip(courant, -M["i_brake_max_a"], M["i_drive_max_a"])
        total += (w / KV + R * courant) * courant
    return total


def tension(p, depart, facteur):
    """Tension lissée comme Betaflight ; `depart` : tension lue avant le décollage."""
    r0, r1 = facteur * B["r0_ohm"], facteur * B["r1_ohm"]
    vide = lambda c: B["cells"] * np.interp(c, B["soc"], B["ocv_cell_v"])
    charges = np.linspace(0, 1, 2001)
    charge = np.interp(depart + r0 * p[0] / depart, vide(charges), charges)
    vp, lisse, v, sortie, courants = 0.0, depart, depart, [], []
    for x in p:
        source = vide(charge) - vp
        v = 0.5 * (source + np.sqrt(max(source**2 - 4 * r0 * x, 0)))
        i = x / v
        charge -= i * DT / B["capacity_c"]
        vp += DT * (r1 * i - vp) / B["tau1_s"]
        lisse += DT / (TAU + DT) * (v - lisse)
        sortie.append(lisse)
        courants.append(i)
    return np.array(sortie), np.array(courants)


lignes = []
print("| Vol | montage | erreur V, fiche | biais V | pire V | courant moyen A | facteur préféré | erreur V |")
print("|---|---|---|---|---|---|---|---|")
for f in sorted(pathlib.Path(sys.argv[2]).glob("*.csv")):
    d = np.genfromtxt(f, delimiter=",", names=True)
    p, vu = puissance(d), d["used"] > 0
    depart = np.median(d["vbat"][:20])
    erreurs = {}
    for k in FACTEURS:
        v, i = tension(p, depart, k)
        e = (v - d["vbat"])[vu]
        erreurs[round(k, 2)] = np.sqrt(np.mean(e**2))
        if abs(k - 1) < 1e-9:
            fixe = (e.mean(), np.abs(e).max(), i[vu].mean())
    mieux = min(erreurs, key=erreurs.get)
    lignes.append((f.stem, montage(f.stem), erreurs, mieux))
    print(f"| {f.stem} | {montage(f.stem)} | {erreurs[1.0]:.2f} | {fixe[0]:+.2f} | {fixe[1]:.2f} | {fixe[2]:.1f} | {mieux:.2f} | {erreurs[mieux]:.2f} |")


def moyenne(lot, k):
    return np.sqrt(np.mean([x[2][k] ** 2 for x in lot]))


cles = list(lignes[0][2])
print("\n| Montage | facteur préféré | erreur V | erreur V, fiche |\n|---|---|---|---|")
for m in range(4):
    lot = [x for x in lignes if x[1] == m]
    k = min(cles, key=lambda k: moyenne(lot, k))
    print(f"| {m} | {k:.2f} | {moyenne(lot, k):.2f} | {moyenne(lot, 1.0):.2f} |")
commun = min(cles, key=lambda k: moyenne(lignes, k))
mieux = sum(x[2][commun] < x[2][1.0] for x in lignes)
print(f"\nCommun : {commun:.2f}, erreur {moyenne(lignes, commun):.2f} V, {mieux} vols sur {len(lignes)} en progrès")
