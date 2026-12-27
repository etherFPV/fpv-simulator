"""La méthode retrouve-t-elle une cause connue ? Trajectoires réelles, moments fabriqués.

separer.py fabriques   SCRIPTS et TRAVAIL comme les autres scripts ; lit dump (100 Hz) et dump500.
Protocole : docs/etudes/2026-12-27-separation-des-causes.md
"""
import os
import sys

import numpy as np

exec(open(os.path.join(os.environ["SCRIPTS"], "feat.py")).read())

INERTIA = np.array([3.1e-3, 3.6e-3])  # mesurée entre 3 et 15 Hz par l'étude précédente
INERTIA_Z = 2.7e-3
NOISE, DT = 0.1, 0.01
CAUSES = ["gene", "helice", "pression", "munk", "sens"]
PX, PY = X * L, Y * L


def nose_up(v):
    """Direction du moment qui lève le côté vers lequel le drone avance : (roulis, tangage)."""
    return np.stack([v[:, 1], -v[:, 0]], 1)


def wake_loss(d, r):
    """Perte de poussée relative de chaque hélice pour g = 1, selon les hélices en amont."""
    v = d["v"]
    side = np.maximum(np.hypot(v[:, 0], v[:, 1]), 0.1)
    ex, ey = v[:, 0] / side, v[:, 1] / side
    sink = np.sqrt(np.maximum(r["T"], 0.01) / (2 * 1.19 * np.pi * (DI / 2) ** 2)) + v[:, 2:3]
    out = np.zeros_like(r["T"])
    for i in range(4):
        for j in range(4):
            dx, dy = PX[j] - PX[i], PY[j] - PY[i]
            ahead, off = dx * ex + dy * ey, dx * ey - dy * ex
            z = ahead * sink[:, j] / side
            out[:, i] += (ahead > 0) * np.exp(-((off / (DI / 2)) ** 2)) / (1 + (z / DI) ** 2)
    return out


def signatures(d, rev):
    """Moment (roulis, tangage) de chaque cause pour un coefficient 1."""
    r, v = rotors(d, rev), d["v"]
    lost = wake_loss(d, r) * r["T"]
    pull = (r["W"][..., None] * np.stack([r["by"], -r["bx"]], -1) * np.clip(r["J"], 0, 1)[..., None]).sum(1)
    spin = (r["W"] * r["s"])[..., None] * np.stack([r["bx"], r["by"]], -1)
    return dict(
        gene=np.stack([-(lost * PY).sum(1), (lost * PX).sum(1)], 1),
        helice=-RHO * pull,
        pression=nose_up(v) * np.linalg.norm(v, axis=1)[:, None],
        munk=nose_up(v) * v[:, 2:3],
        sens=-RHO * spin.sum(1),
    )


def known(d, rev):
    """Moment du modèle actuel, et poussée totale."""
    r, w = rotors(d, rev), d["w"]
    h = 5e-6 * (r["W"] * r["s"]).sum(1)
    m = np.stack(
        [
            (r["T"] * PY).sum(1) + r["Mx"].sum(1) - w[:, 1] * h,
            -(r["T"] * PX).sum(1) + r["My"].sum(1) + w[:, 0] * h,
        ],
        1,
    )
    return m, r["T"].sum(1)


def euler(w, i):
    return np.stack([(i[1] - INERTIA_Z) * w[:, 1] * w[:, 2], (INERTIA_Z - i[0]) * w[:, 0] * w[:, 2]], 1)


def later(x, seconds):
    t = np.arange(len(x)) * DT
    return np.stack([np.interp(t - seconds, t, c) for c in x.T], 1)


def fast_inertia(flights):
    """Moyenne géométrique des deux bornes, 3 à 15 Hz."""
    a, b = [], []
    for f in flights:
        u = f["used"]
        a.append(bp(lp(f["m"], 20), 3, 15)[u])
        b.append(bp(f["y"], 3, 15)[u])
    a, b = np.vstack(a), np.vstack(b)
    ab = (a * b).sum(0)
    return (a**2).sum(0) / ab, ab / (b**2).sum(0)  # deux estimations de l'inertie


def slow_search(flights, inertia, names=CAUSES):
    """Erreur lente (rad/s²) sans cause, puis avec chacune, un montage dehors ; coefficients sur tous."""
    rows = []
    for f in flights:
        u = f["used"]
        lost = lp(f["y"] - (f["m"] + euler(f["w"], inertia)) / inertia, 2)[u]
        rows.append((f["rig"], lost, {k: (lp(s, 2) / inertia)[u] for k, s in f["s"].items()}, lp(f["T"], 2)[u]))

    def free(g, y, t, x=None):
        """Retire le meilleur centrage du montage, sur chaque axe."""
        return y - t[:, None] * ((t[:, None] * y).sum(0) / (t @ t))

    rigs = sorted({r[0] for r in rows})
    data = {}
    for g in rigs:
        t = np.concatenate([r[3] for r in rows if r[0] == g])
        y = np.concatenate([r[1] for r in rows if r[0] == g])
        data[g] = free(g, y, t), {k: free(g, np.concatenate([r[2][k] for r in rows if r[0] == g]), t) for k in names}
    n = sum(d[0].size for d in data.values())
    dot = {k: {g: (d[1][k] * d[0]).sum() for g, d in data.items()} for k in names}
    own = {k: {g: (d[1][k] ** 2).sum() for g, d in data.items()} for k in names}
    base = (sum((d[0] ** 2).sum() for d in data.values()) / n) ** 0.5
    error, value = {}, {}
    for k in names:
        e = 0.0
        for g in rigs:
            c = sum(dot[k][h] for h in rigs if h != g) / sum(own[k][h] for h in rigs if h != g)
            e += ((data[g][0] - c * data[g][1][k]) ** 2).sum()
        error[k], value[k] = (e / n) ** 0.5, sum(dot[k].values()) / sum(own[k].values())
    return base, error, value


def made_up(cause, seed, fine, coarse):
    """Douze vols d'un essai : vérité à 500 Hz, analyse à 100 Hz, défauts par montage."""
    rng = np.random.default_rng(seed)
    out = []
    true = INERTIA * (0.6 if cause == "inertie" else 1.0)
    for g, count in enumerate((4, 2, 4, 2)):
        names = [n for n in fine if rig(n) == g]
        push, wait = 1 + rng.uniform(-0.03, 0.03), rng.uniform(-5e-3, 5e-3)
        shift = rng.uniform(-5e-3, 5e-3, 2)
        for n in rng.choice(names, count, replace=False):
            d, c, rev = fine[n], coarse[n], g == 3
            m, T = known(d, rev)
            s = signatures(d, rev)
            r = rotors(d, rev)
            helix = s["helice"] * KM / 0.65
            level = lambda x: np.sqrt((lp(x, 2)[d["used"]] ** 2).mean())  # noqa: B023,E731
            add = {
                "gene": 0.2 * s["gene"],
                "helice": helix,
                "pression": -s["pression"] * SIZE["pression"],
                "munk": -s["munk"] * SIZE["munk"],
                "sens": KM * s["sens"],
            }.get(cause, 0 * m)
            thrust = np.stack([(r["T"] * PY).sum(1), -(r["T"] * PX).sum(1)], 1)
            torque = later(m + (push - 1) * thrust + add + T[:, None] * shift, wait)
            y = lp((torque + euler(d["w"], true)) / true + rng.normal(0, NOISE, m.shape), 20)
            ma, Ta = known(c, rev)
            out.append(dict(rig=g, used=d["used"], w=d["w"], y=y, m=ma, T=Ta, s=signatures(c, rev)))
    return out


def judge(flights):
    a, b = fast_inertia([f for f in flights if f["rig"] == 1])
    inertia = np.sqrt(a * b)
    found = np.any(abs(inertia / INERTIA - 1) > 0.2)
    base, error, _ = slow_search(flights, inertia if found else INERTIA)
    gain = {k: 1 - e / base for k, e in error.items()}
    order = sorted(gain, key=gain.get, reverse=True)
    names = ["inertie"] if found else []
    if gain[order[0]] >= 0.05:
        names += [k for k in order if gain[k] >= 0.9 * gain[order[0]]]
    return names, inertia, base, gain


SIZE = {}


def main():
    fine, coarse = load("dump500"), load("dump")
    # Même valeur efficace que l'hélice, sur l'ensemble des vols.
    total = dict.fromkeys(["helice", "pression", "munk"], 0.0)
    for n, d in fine.items():
        s = signatures(d, rig(n) == 3)
        for k in total:
            total[k] += (lp(s[k], 2)[d["used"]] ** 2).sum()
    for k in ("pression", "munk"):
        SIZE[k] = KM / 0.65 * np.sqrt(total["helice"] / total[k])
    print("cause injectée -> trouvée(s), par essai ; baisse de l'erreur lente en % :", CAUSES)
    inertias = []
    for cause in ["aucune", *CAUSES, "inertie"]:
        good, gains, seen = 0, [], []
        for seed in range(1, 7):
            names, inertia, base, gain = judge(made_up(cause, seed, fine, coarse))
            good += names == ([] if cause == "aucune" else [cause])
            seen.append("+".join(names) or "rien")
            gains.append([100 * gain[k] for k in CAUSES])
            true = INERTIA * (0.6 if cause == "inertie" else 1.0)
            inertias.append((cause, inertia / true))
        print(f"{cause:9} réussite {good}/6 | {' ; '.join(seen)}\n{'':10}baisse médiane", np.median(gains, 0).round(), f"erreur de départ {base:.1f} rad/s²")
    print("\ninertie retrouvée / vraie (roulis, tangage) ; essais à 10 % près sur les deux axes")
    for cause in dict.fromkeys(c for c, _ in inertias):
        x = np.array([i for c, i in inertias if c == cause])
        print(f"{cause:9} {np.median(x, 0).round(2)} de {x.min(0).round(2)} à {x.max(0).round(2)} : {np.all(abs(x - 1) < 0.1, 1).sum()}/6")


if __name__ == "__main__":
    if sys.argv[1:] != ["fabriques"]:
        sys.exit(__doc__)
    main()
