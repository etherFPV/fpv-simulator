"""Ce que le gyro et les voies expliquent des commandes, de 3 à 15 Hz : commandes réelles, puis celles de SITL.
Usage : liaison.py <dossier des CSV> <sorties « ouverte »> [vol...]
Régression sur des retards de -10 à 60 ms, jugée sur l'autre moitié du vol. Diagnostic seulement.
"""
import glob, os, sys
import numpy as np
from scipy import signal as S
from porte import MIX, lire

FS = 500
BANDE = S.butter(2, [3, 15], "band", fs=FS, output="sos")
LAGS = np.arange(-10, 61, 5) * 1e-3
F = np.array([4.0, 6.0, 10.0])

def etudier(d, sorties, n):
    (ti, g), (tc, c), (tm, u), (ts, s) = (lire(f) for f in (f"{d}/imu_flight-{n}.csv", f"{d}/channels_flight-{n}.csv", f"{d}/motors_thrust_flight-{n}.csv", f"{sorties}/{n}.csv"))
    w = g[:, -3:]; c = np.column_stack([c[:, 0], c[:, 1], -c[:, 3]]) - 1500
    t = np.arange(tm[0] + 1, tm[-1] - 1, 1 / FS)
    ip = lambda a, x: np.column_stack([np.interp(t, a, y) for y in x.T])
    vol = np.flatnonzero(ip(tm, u).mean(1) > 0.12); k = np.arange(vol[0] + FS, vol[-1] - FS)
    bp = lambda x: S.sosfiltfilt(BANDE, x, axis=0)
    W, C = bp(ip(ti, w)), bp(ip(tc, c) / 500)
    r = []
    for Y in (bp(ip(tm, u) @ MIX.T), bp(ip(ts, s) @ MIX.T)):
        ligne = []
        for a in range(3):
            X = np.column_stack([np.roll(x[:, a], round(l * FS)) for x in (W, C) for l in LAGS])[k]
            y, m = Y[k, a], len(k) // 2
            res = 0
            for tr, te in ((slice(0, m), slice(m, None)), (slice(m, None), slice(0, m))):
                q = X[tr]; b = np.linalg.solve(q.T @ q + 1e-4 * np.trace(q.T @ q) / q.shape[1] * np.eye(q.shape[1]), q.T @ y[tr])
                res += ((y[te] - X[te] @ b) ** 2).sum()
            H = np.exp(-2j * np.pi * np.outer(F, LAGS)) @ b[:len(LAGS)]
            ligne.append((100 * np.sqrt(res / (y ** 2).sum()), H))
        r.append(ligne)
    return r

if __name__ == "__main__":
    d, o, vols = sys.argv[1], sys.argv[2], sys.argv[3:]
    vols = vols or sorted(os.path.basename(f)[:-4] for f in glob.glob(o + "/*.csv"))
    print("inexpliqué % ; réponse gyro → commande à 4, 6, 10 Hz : amplitude (par rad/s) et phase °")
    for n in vols:
        for nom, l in zip(("réel", "SITL"), etudier(d, o, n)):
            print(f"{n:15} {nom}", " | ".join(f"{a} {e:3.0f} % " + " ".join(f"{abs(h):.3f}@{np.degrees(np.angle(h)):+.0f}" for h in H) for a, (e, H) in zip("rtl", l)))
