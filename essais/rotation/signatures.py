"""Signatures des causes sur les vols de calage, prédictions écrites d'avance (lot 3).

SCRIPTS et TRAVAIL comme les autres scripts ; lit dump500.
signatures.py          mesures sur les vols
signatures.py injecte  une gêne connue, puis le calage : les signatures la verraient-elles ? Lit aussi dump500d,
                       le même rejeu avec 0,005 de plus en décalage de commande.
Protocole : docs/etudes/2026-12-27-separation-des-causes.md
"""
import os
import sys

import numpy as np

exec(open(os.path.join(os.environ["SCRIPTS"], "separer.py")).read().split('if __name__ == "__main__":')[0])

J0, MASS = 0.65, 0.87
PARTS = np.array([2.15e-3, 2.6e-3])
# Colonnes de même taille : centrage en mètres, coefficients en 1e-6. La dernière colonne reste en N·m.
SCALE = np.array([1, 1, 1e-6, 1e-6, 1e-6, 1])


def prepare(flights):
    """Grandeurs lentes de chaque vol, moments en N·m."""
    out = []
    for n, d in flights.items():
        g = rig(n)
        rev, u = g == 3, d["used"]
        r, (m, T), s, v = rotors(d, rev), known(d, rev), signatures(d, rev), d["v"]
        hub = np.stack([r["Mx"].sum(1), r["My"].sum(1)], 1)
        need = d["t"][:, 3:5] * INERTIA - euler(d["w"], INERTIA) - (m - hub)
        pull = RHO * (r["W"][..., None] * np.stack([r["by"], -r["bx"]], -1) * (1 - r["J"] / J0)[..., None]).sum(1)
        side = np.hypot(v[:, 0], v[:, 1])
        angle = np.degrees(np.arctan2(abs(v[:, 1]), abs(v[:, 0])))
        slow = lambda x: lp(x, 2)[u]  # noqa: B023,E731
        out.append(
            dict(
                rig=g, y=slow(need), hub=slow(hub), pull=slow(pull), sens=slow(s["sens"]), T=slow(T),
                fast=slow(side) > 4, sector=np.digitize(slow(angle), [22.5, 67.5]), dir=nose_up(v)[u] / np.maximum(side[u], 0.1)[:, None],
                axial=slow(MASS * (d["t"][:, 2] - d["m"][:, 2])),
            )
        )  # fmt: skip
    return out


def gram(m):
    return m.T @ m


def least(grams):
    """Moindres carrés d'après les produits [A y]ᵀ[A y] de chaque vol."""
    m = sum(grams)
    return np.linalg.solve(m[:-1, :-1] + 1e-12 * np.trace(m) * np.eye(len(m) - 1), m[:-1, -1])


def centre(f, k):
    """Colonnes du centrage : poussée totale sur chaque axe."""
    t, z = f["T"][k], np.zeros(k.sum())
    return np.column_stack([np.r_[t, z], np.r_[z, t]])


def flat(x):
    return x.T.ravel()


# Chaque mesure : un résumé par vol, puis un calcul sur les résumés, rapide à refaire mille fois.
def sector_part(f):
    k = f["fast"]
    cols = [flat(f["pull"][k] * (f["sector"][k] == i)[:, None]) for i in range(3)]
    return gram(np.column_stack([centre(f, k), *cols, flat(f["y"][k])]) * SCALE)


def sector_end(parts):
    """Diagonale/face, côté/face, puis kM de face."""
    b = least(parts)[2:]
    return np.array([b[1] / b[0], b[2] / b[0], b[0]])


def slope_part(f):
    """Moment manquant face au modèle, centrage, puis écart axial."""
    k = f["fast"]
    miss, t = (f["y"] - f["hub"])[k], f["T"][k][:, None] * f["dir"][k]
    along = (miss * f["dir"][k]).sum(1)
    return gram(np.column_stack([centre(f, k), flat(miss)])), gram(np.column_stack([along, -t, f["axial"][k], np.ones(k.sum())]))


def slope_end(parts):
    """Pente de l'écart axial selon le moment manquant, centrage retiré, et corrélation."""
    c, m = least([p[0] for p in parts]), sum(p[1] for p in parts)
    x, y, one = np.r_[1, c, 0, 0], np.eye(5)[3], np.eye(5)[4]
    cov = lambda a, b: a @ m @ b - (a @ m @ one) * (b @ m @ one) / (one @ m @ one)  # noqa: E731
    return np.array([cov(x, y) / cov(x, x), cov(x, y) / np.sqrt(cov(x, x) * cov(y, y))])


def spin_part(f, free=True):
    """`free` : kM·(1 − J/J0) est ajusté en même temps, sinon kM reste celui de la fiche."""
    k = f["fast"]
    y = f["y"][k] - (0 if free else f["hub"][k])
    m = np.column_stack([centre(f, k), flat(f["sens"][k]), *([flat(f["pull"][k])] if free else []), flat(y)])
    return gram(m * np.r_[SCALE[: m.shape[1] - 1], 1])


def spin_end(parts):
    return least(parts)[2:3]


def crossed(flights, fitted, held):
    """Erreur lente en N·m sur `held`, centrage refait : kM seul, puis kM et kR, ajustés sur `fitted`."""
    a, b = (sum(spin_part(f) for f in flights if f["rig"] == g) for g in (fitted, held))
    out = []
    for keep in ([0, 1, 3, 4], [0, 1, 2, 3, 4]):
        c = least([a[np.ix_(keep, keep)]])[2:]
        m = b[np.ix_(keep, keep)]
        x = np.r_[np.zeros(2), -c, 1]
        x[:2] = np.linalg.solve(m[:2, :2], -m[:2] @ x)
        out.append(np.sqrt(x @ m @ x / sum(2 * f["fast"].sum() for f in flights if f["rig"] == held)))
    return out


def spread(flights, part, end, draws=1000):
    """Valeur, puis intervalle à 95 % en tirant les vols au sort."""
    parts, rng = [part(f) for f in flights], np.random.default_rng(1)
    x = np.array([end([parts[i] for i in rng.integers(0, len(parts), len(parts))]) for _ in range(draws)])
    return end(parts), *np.percentile(x, [2.5, 97.5], 0)


def main():
    raw = load("dump500")
    data = prepare(raw)
    for g in range(4):
        rows = [f for f in data if f["rig"] == g]
        time = [sum(((f["sector"] == i) & f["fast"]).sum() for f in rows) * DT for i in range(3)]
        print(f"\nmontage {g}, {len(rows)} vols, secondes face / diagonale / côté : {time[0]:.0f} / {time[1]:.0f} / {time[2]:.0f}")
        for name, part, end in (
            ("diagonale/face, côté/face, kM face (1e-6)", sector_part, sector_end),
            ("force axiale : pente (N par N·m), corrélation", slope_part, slope_end),
            ("kR (1e-6), kM ajusté", spin_part, spin_end),
            ("kR (1e-6), kM de la fiche", lambda f: spin_part(f, False), spin_end),
        ):
            v, low, high = spread(rows, part, end)
            print("  ", name, ":", " ; ".join(f"{a:.2f} [{b:.2f} à {c:.2f}]" for a, b, c in zip(v, low, high)))
    print("\nsens, essai croisé : erreur lente en mN·m, kM seul puis kM et kR")
    for a, b in ((2, 3), (3, 2)):
        x, y = crossed(data, a, b)
        print(f"  ajusté sur {a}, testé sur {b} : {1e3 * x:.1f} -> {1e3 * y:.1f}")
    # Inertie, montage 1, commandes à 100 Hz comme dans l'essai de la méthode, puis à 500 Hz.
    print("\ninertie 3 à 15 Hz, montage 1, 1e-3 kg·m² (roulis, tangage) ; pièces :", PARTS * 1e3)
    for name in ("dump", "dump500"):
        rows = []
        for n, d in load(name).items():
            if rig(n) == 1:
                rows.append(dict(rig=1, used=d["used"], m=known(d, False)[0], y=d["t"][:, 3:5]))
        a, b = fast_inertia(rows)
        mid = np.sqrt(a * b)
        print(f"  {name:8} bornes {a * 1e3} {b * 1e3}, moyenne {mid * 1e3}, écart {100 * (mid / PARTS - 1)} %")


def axial_columns(d, moved, rev):
    """Effet sur la force axiale (N) de chaque réglage du calage : colonnes de base, puis kf et ct(J)."""
    r, v = rotors(d, rev), d["v"]
    lift = (r["lift"] / KH).sum(1)
    drag = -0.5 * 1.19 * np.linalg.norm(v, axis=1) * v[:, 2]
    duty = known(moved, rev)[1] - r["T"].sum(1)
    static = RHO * KF * r["W"] ** 2
    more = [static.sum(1), (static * np.maximum(r["J"], 0)).sum(1), (static * np.minimum(r["J"], 0)).sum(1)]
    return np.stack([lift, drag, duty], 1), np.stack(more, 1)


def absorb(target, columns):
    """Retire de chaque vol ce que le calage absorbe ; coefficients communs, chaque vol compte autant."""
    m = sum(gram(np.column_stack([c, t]) / np.sqrt(len(t))) for t, c in zip(target, columns))
    d = np.sqrt(np.diag(m)) + 1e-30
    c = least([m / d / d[:, None]]) * d[-1] / d[:-1]
    return [t - x @ c for t, x in zip(target, columns)]


def injected():
    """Gêne g = 0,2 dans les vols, avec sa perte de poussée ; puis le calage la masque en partie."""
    raw, moved = load("dump500"), load("dump500d")
    names = list(raw)
    data = prepare(raw)
    rigs = [f["rig"] for f in data]
    lost, turn, base, more = [], [], [], []
    for n, g in zip(names, rigs):
        d, rev = raw[n], g == 3
        u, r = d["used"], rotors(d, rev)
        lost.append(lp(-0.2 * (wake_loss(d, r) * r["T"]).sum(1), 2)[u])
        turn.append(lp(0.2 * signatures(d, rev)["gene"], 2)[u])
        a, b = (lp(x, 2)[u] for x in axial_columns(d, moved[n], rev))
        mass = lp(r["T"].sum(1), 2)[u]
        a = np.column_stack([a, *[mass * (g == h) for h in range(4)]])
        base.append(a), more.append(np.column_stack([a, b]))
    out = {}
    for name, columns in (("sans calage", None), ("kh, traînée, commande, masse", base), ("et kf, ct(J)", more)):
        axial = absorb(lost, columns) if columns else lost
        rows = [dict(f, y=t + f["hub"], axial=x) for f, t, x in zip(data, turn, axial)]
        slopes = [slope_end([slope_part(f) for f in rows if f["rig"] == g])[0] for g in range(4)]
        out[name] = slopes
        print(f"pente axiale, {name:30}: montages 0 à 3", np.round(slopes, 1))
    # Gêne dosée pour porter un tiers du moment de face, l'hélice seule deux tiers.
    for g in range(4):
        rows = [dict(f, y=t) for f, t in zip(data, turn) if f["rig"] == g]
        wake = least([sector_part(f) for f in rows])[2:]
        # L'hélice seule vaut 1 dans toutes les directions.
        mix = (2 + wake / wake[0]) / 3
        side = f"{mix[2]:.2f}" if any((f["sector"][f["fast"]] == 2).any() for f in rows) else "sans donnée"
        print(f"montage {g}, un tiers de gêne : diagonale/face {mix[1]:.2f}, côté/face {side}")
    # Sans calage, la règle doit reconnaître une perte à l'arrière.
    assert all(-26 < x < -6.6 for x in out["sans calage"][2:]), "la pente ne voit pas une gêne injectée"


if __name__ == "__main__":
    np.set_printoptions(precision=2, suppress=True, linewidth=200)
    injected() if sys.argv[1:] == ["injecte"] else main()
