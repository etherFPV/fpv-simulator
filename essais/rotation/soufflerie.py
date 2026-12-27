"""Part de chaque cause dans le moment de tangage, d'après la soufflerie publiée NASA/TM-2018-219758.

soufflerie.py --essai            cas fabriqué, parts connues
soufflerie.py <texte du rapport> texte tiré par `pdftotext -raw`
soufflerie.py <texte> helices    moment, roulis et traînée sans dimension, puis direction du vent
"""
import re
import sys

import numpy as np

LB, INLB, FT, SLUG = 4.4482216, 0.11298483, 0.3048, 515.3788
RPM = np.pi / 30
# Nom, hélices, diamètre (m), début du titre des tableaux.
DRONES = [
    ("3DR SOLO", 4, 10.0 * 0.0254, "3dr solo"),
    ("SUI Endurance", 4, 15.0 * 0.0254, "sui endurance"),
    ("DAx8", 8, 11.0 * 0.0254, "drone america x8"),
]


def tables(text):
    """{numéro: (titre, {(série, point): lignes de nombres des sous-tableaux a, b, c})}"""
    out, sub = {}, None
    lines = text.splitlines()
    for i, line in enumerate(lines):
        m = re.match(r"^\d*Table C(\d+)([abc])\. (.*)", line)
        if m:
            title = (m[3] + " " + lines[i + 1]).lower()
            sub = out.setdefault(int(m[1]), (title, {}))[1], m[2]
            continue
        cells = line.split()
        if sub and len(cells) >= 8 and all(re.fullmatch(r"-?\d+(\.\d+)?", c) for c in cells):
            sub[0].setdefault((cells[0], cells[1]), {})[sub[1]] = [float(c) for c in cells[2:]]
    return out


def points(text):
    """Points en unités SI. `kind` : full, bare ou rotor ; F et M dans le repère du rapport."""
    out = []
    for title, rows in tables(text).values():
        drone = next((d for d in DRONES if d[3] in title), None)
        if drone is None or "tall landing" in title:
            continue
        kind = {"f": "full", "b": "bare", "i": "rotor"}[title[0]]
        for r in rows.values():
            if kind == "full":
                if len(r) < 3:
                    continue
                n = drone[1]
                if "hover" in title:
                    continue
                speed, q, rho, yaw, pitch = r["a"][:5]
                rpm, fm, u = r["a"][5 : 5 + n], r["b"][:6], r["c"][:6]
            elif "a" not in r or "b" not in r or "hover" in title:
                continue
            elif kind == "bare":
                speed, q, rho, yaw, pitch, *fm = r["a"][:11]
                rpm, u = [0.0], r["b"][:6]
            else:
                speed, q, rho, pitch, w, *fm = r["a"][:11]
                yaw, rpm, u = 0.0, [w], r["b"][:6]
            unit = np.array([LB] * 3 + [INLB] * 3)
            out.append(
                dict(
                    drone=drone[0], kind=kind, nominal=round(speed / 20) * 20, v=speed * FT, rho=rho * SLUG,
                    yaw=yaw, pitch=pitch, w=np.array(rpm) * RPM, fm=np.array(fm) * unit, u=np.array(u) * unit,
                )
            )  # fmt: skip
    return out


def rotor_alone(all_points, p, w, column):
    """Effort d'une hélice seule et son incertitude, au vent et au régime de `p`, ou None."""
    near = [
        x
        for x in all_points
        if (x["drone"], x["kind"], x["nominal"]) == (p["drone"], "rotor", p["nominal"])
        and abs(x["pitch"] - p["pitch"]) < 0.5
    ]
    near.sort(key=lambda x: x["w"][0])
    ws = [x["w"][0] for x in near]
    if len(near) < 2 or not ws[0] - 1 <= w <= ws[-1] + 1:
        return None
    # Force dans le plan et moment suivent ρ·Ω·V.
    scaled = [x["fm"][column] * p["rho"] * p["v"] / (x["rho"] * x["v"]) for x in near]
    return np.interp(w, ws, scaled), np.interp(w, ws, [x["u"][column] for x in near])


def body_alone(all_points, p, column):
    near = [
        x
        for x in all_points
        if (x["drone"], x["kind"], x["nominal"], x["yaw"]) == (p["drone"], "bare", p["nominal"], p["yaw"])
    ]
    near.sort(key=lambda x: x["pitch"])
    a = [x["pitch"] for x in near]
    if not near or not a[0] - 0.5 <= p["pitch"] <= a[-1] + 0.5:
        return None
    k = [x["fm"][column] / (x["rho"] * x["v"] ** 2) for x in near]
    return np.interp(p["pitch"], a, k) * p["rho"] * p["v"] ** 2, np.interp(p["pitch"], a, [x["u"][column] for x in near])


def split(all_points, sign=1.0):
    """Moments complet, hélices, châssis et reste, avec incertitudes, vent de face."""
    out = []
    for p in all_points:
        if p["kind"] != "full" or p["yaw"] != 0 or np.ptp(p["w"]) > 1:
            continue
        r, b = rotor_alone(all_points, p, p["w"][0], 4), body_alone(all_points, p, 4)
        if r is None or b is None or abs(p["fm"][4]) < 2 * p["u"][4]:
            continue
        n = len(p["w"])
        full, uf = p["fm"][4], p["u"][4]
        rotors, ur, body, ub = n * r[0], n * r[1], sign * b[0], b[1]
        rest, ue = full - rotors - body, np.sqrt(uf**2 + ur**2 + ub**2)
        part = np.array([rotors, body, rest]) / full
        # Le complet est au dénominateur : son erreur touche chaque part.
        error = np.hypot([ur, ub, np.hypot(ur, ub)], uf * np.abs([rotors, body, rotors + body]) / full) / abs(full)
        out.append(dict(p=p, full=full, rotors=rotors, body=body, rest=rest, ue=ue, part=part, error=error))
    return out


def medians(rows, drone):
    r = [x for x in rows if x["p"]["drone"] == drone]
    if not r:
        return None
    return len(r), np.median([x["part"] for x in r], 0), np.median([x["error"] for x in r], 0)


def made_up(rotor, body, rest):
    """Mesures d'un drone inventé dont chaque cause a la part demandée."""
    out, unit = [], np.array([LB] * 3 + [INLB] * 3)
    for pitch in (-20.0, -10.0, 0.0):
        base = dict(drone="3DR SOLO", nominal=20, rho=1.2, yaw=0.0, pitch=pitch, u=0.001 * unit)
        moment = lambda x: np.array([0, 0, 0, 0, x, 0.0])  # noqa: E731
        for i, w in enumerate((500.0, 600.0, 700.0)):
            total = 1e-3 * w * (1 + 0.01 * pitch)
            # Vitesses différentes : la remise à l'échelle doit les compenser.
            v = 6.0 + 0.1 * i
            out.append(dict(base, kind="rotor", v=v, w=np.array([w]), fm=moment(rotor * total / 4 * v / 6.0)))
            # Seul le régime du milieu porte une part de châssis exacte : on s'y tient.
            if i == 1:
                out.append(dict(base, kind="full", v=6.0, w=np.full(4, w), fm=moment(total)))
                out.append(dict(base, kind="bare", v=6.6, w=np.zeros(1), fm=moment(body * total * 1.21)))
    assert abs(rotor + body + rest - 1) < 1e-12
    return out


# Mise en page du rapport, valeurs inventées.
SAMPLE = """9Table C99a. Isolated Rotor: 3DR SOLO, nominal speed 20 ft/s, pitch = 0 deg, RPM = 5,000 -
Conditions and Measurements
1 2 20.00 0.48 0.00238 -5.00 5000 1 2 3 4 5 6 16.8 1.6
9Table C99b. Isolated Rotor: 3DR SOLO, nominal speed 20 ft/s, pitch = 0 deg, RPM = 5,000 -
Uncertainty
1 2 0.1 0.1 0.1 0.1 0.5 0.1 0.001 0.03
"""


def check():
    (p,) = points(SAMPLE)
    assert p["kind"] == "rotor" and p["pitch"] == -5 and abs(p["fm"][4] - 5 * INLB) < 1e-9, p
    assert abs(p["u"][4] - 0.5 * INLB) < 1e-9 and abs(p["w"][0] - 5000 * RPM) < 1e-9
    want = np.array([0.45, -0.15, 0.7])
    points_ = made_up(*want)
    good = medians(split(points_), "3DR SOLO")[1]
    assert np.all(np.abs(good - want) < 0.01), good
    wrong = medians(split(points_, sign=-1.0), "3DR SOLO")[1]
    assert np.any(np.abs(wrong - want) > 0.01), "un signe inversé doit se voir"
    print("essai réussi : parts", good.round(3), "; signe du châssis inversé :", wrong.round(3))


def report(text):
    P = points(text)
    for d in DRONES:
        print(d[0], {k: sum(p["drone"] == d[0] and p["kind"] == k for p in P) for k in ("full", "bare", "rotor")})
    rows = split(P)
    print("\nVent de face. Moments en mN·m, nez vers le haut. J : avance de l'hélice, mu : vitesse de côté / bout de pale")
    print("drone vitesse tangage tr/min    J    mu | complet hélices châssis  reste ± | parts en %")
    D = {d[0]: d[2] for d in DRONES}
    for x in rows:
        p = x["p"]
        a, w, dia = np.radians(p["pitch"]), p["w"][0], D[p["drone"]]
        j, mu = -2 * np.pi * p["v"] * np.sin(a) / (w * dia), 2 * p["v"] * np.cos(a) / (w * dia)
        print(
            f"{p['drone']:14}{p['nominal']:3} {p['pitch']:6.1f} {w / RPM:6.0f} {j:6.2f} {mu:5.2f} |"
            f" {1e3 * x['full']:6.0f} {1e3 * x['rotors']:6.0f} {1e3 * x['body']:6.0f} {1e3 * x['rest']:6.0f} ±{1e3 * x['ue']:4.0f} |",
            (100 * x["part"]).round().astype(int),
        )
    print("\nPart médiane en % [hélices, châssis, gêne] ± incertitude à 95 %")
    for d in DRONES:
        for name, keep in (
            ("tous", lambda p: True),
            ("20 pi/s", lambda p: p["nominal"] == 20),
            ("40 pi/s", lambda p: p["nominal"] == 40),
            ("nez bas, 5° et plus", lambda p: p["pitch"] < -4),
        ):
            m = medians([x for x in rows if keep(x["p"])], d[0])
            if m:
                print(f"{d[0]:14} {name:20} {m[0]:3} points", (100 * m[1]).round(), "±", (100 * m[2]).round())


DIAMETER = {d[0]: d[2] for d in DRONES}


def coefficients(p, fm, n=1):
    """J, mu, puis tangage kM/kf, roulis kR/kf et traînée λ·D/kf d'un effort de `n` hélices."""
    a, w, d = np.radians(p["pitch"]), p["w"][0], DIAMETER[p["drone"]]
    side = p["v"] * np.cos(a)
    k = w * d / side / fm[2]
    return -2 * np.pi * p["v"] * np.sin(a) / (w * d), 2 * side / (w * d), fm[4] / d * k, -fm[3] / d * k, fm[0] * k


def line(j, y):
    """y = a·(1 − j/j0) : rend a, j0."""
    b, a = np.polyfit(j, y, 1)
    return a, -a / b


def propellers(text):
    P = points(text)
    print("Par hélice, sans dimension. kM : tangage ; kR : roulis ; λD : traînée λ·D/kf ; ± : incertitude à 95 %")
    for d in DRONES:
        rows = [p for p in P if p["kind"] == "rotor" and p["drone"] == d[0]]
        for speed in sorted({p["nominal"] for p in rows}):
            x = np.array([coefficients(p, p["fm"]) for p in rows if p["nominal"] == speed])
            u = np.array([coefficients(p, np.r_[p["u"][:2], p["fm"][2], p["u"][3:]]) for p in rows if p["nominal"] == speed])
            w = np.array([p["w"][0] / RPM for p in rows if p["nominal"] == speed])
            flat = abs(x[:, 0]) < 0.02
            a, j0 = line(x[:, 0], x[:, 2])
            print(f"\n{d[0]}, {speed} pi/s : droite kM = {a:.2f}·(1 − J/{j0:.2f}), J de {x[:, 0].min():.2f} à {x[:, 0].max():.2f}")
            if flat.any():
                m, e = np.median(x[flat], 0), np.median(np.abs(u[flat]), 0)
                print(f"  J proche de 0 : kM {m[2]:.2f} ±{e[2]:.2f}, kR {m[3]:.2f} ±{e[3]:.2f}, λD {m[4]:.2f} ±{e[4]:.2f}")
                for v in sorted(set(w[flat].round())):
                    print(f"    {v:.0f} tr/min : kM, kR, λD", np.median(x[flat & (w.round() == v)], 0)[2:].round(2))
            for lo, hi in ((-0.2, -0.05), (0.05, 0.12), (0.12, 0.2), (0.2, 0.35), (0.35, 0.8)):
                k = (x[:, 0] >= lo) & (x[:, 0] < hi)
                if k.any():
                    m, e = np.median(x[k], 0), np.median(np.abs(u[k]), 0)
                    print(f"  J {lo:5.2f} à {hi:4.2f}, {k.sum():2} points : kM {m[2]:5.2f} ±{e[2]:.2f}, kR {m[3]:5.2f}, λD {m[4]:5.2f} ±{e[4]:.2f}")
    print("\nDrone complet, vent de face : kM total, puis traînée hors châssis")
    for d in DRONES:
        rows = [r["p"] for r in split(P) if r["p"]["drone"] == d[0]]
        got = []
        for p in rows:
            fx = body_alone(P, p, 0)
            fm = p["fm"].copy()
            fm[0] -= fx[0]
            got.append(coefficients(p, fm))
        x = np.array(got)
        near = abs(x[:, 0]) < 0.06
        a, j0 = line(x[:, 0], x[:, 2])
        print(f"{d[0]:14} kM = {a:.2f}·(1 − J/{j0:.2f}) ; |J| < 0,06 : λD {np.median(x[near, 4]):.2f}")
    lost_thrust(P)
    direction(P)


def lost_thrust(P):
    """Poussée du drone complet, châssis retiré, face à celle des hélices seules."""
    print("\nPoussée perdue en % de celle des hélices seules, et moment de gêne / poussée perdue, vent de face")
    for d in DRONES:
        for speed in (20, 40):
            loss, err, arm = [], [], []
            for r in split(P):
                p = r["p"]
                if (p["drone"], p["nominal"]) != (d[0], speed) or abs(p["pitch"]) > 10.5:
                    continue
                n = len(p["w"])
                alone, body = rotor_alone(P, p, p["w"][0], 2), body_alone(P, p, 2)
                gap = n * alone[0] + body[0] - p["fm"][2]
                loss.append(100 * gap / (n * alone[0]))
                err.append(100 * np.sqrt((n * alone[1]) ** 2 + body[1] ** 2 + p["u"][2] ** 2) / (n * alone[0]))
                arm.append(r["rest"] / gap)
            if loss:
                print(f"{d[0]:14}{speed:3} pi/s, {len(loss):2} points : {np.median(loss):5.1f} ±{np.median(err):.1f} %, bras équivalent {1e3 * np.median(arm):4.0f} mm")


def direction(P):
    """Moment dans le sens du vent et en travers, selon la direction, à même angle et même régime."""
    print("\nDirection : moment du drone complet qui lève le côté au vent, rapporté au vent de face ; puis moment en travers")
    for d in DRONES:
        full = [p for p in P if p["kind"] == "full" and p["drone"] == d[0] and np.ptp(p["w"]) < 1]
        for speed in (20, 40):
            for yaw in (-30, -45, -60, -90):
                ratio, across, err, drag = [], [], [], []
                for p in full:
                    if (p["nominal"], p["yaw"]) != (speed, yaw) or abs(p["pitch"]) > 10.5:
                        continue
                    q = [
                        x for x in full
                        if (x["nominal"], x["yaw"]) == (speed, 0)
                        and abs(x["pitch"] - p["pitch"]) < 0.5
                        and abs(x["w"][0] - p["w"][0]) < 1
                    ]  # fmt: skip
                    if not q or q[0]["fm"][4] < 2 * q[0]["u"][4]:
                        continue
                    a, k = np.radians(yaw), p["rho"] * p["v"] / (q[0]["rho"] * q[0]["v"])
                    # Nez à gauche : le vent arrive par la droite, qui se lève (Mx négatif).
                    along = p["fm"][4] * np.cos(a) + p["fm"][3] * np.sin(a)
                    side = p["fm"][4] * np.sin(a) - p["fm"][3] * np.cos(a)
                    face = q[0]["fm"][4] * k
                    ratio.append(along / face), across.append(side / face)
                    err.append(np.hypot(p["u"][4], q[0]["u"][4]) / face)
                    drag.append(-p["fm"][1] * np.sin(-a) + p["fm"][0] * np.cos(a))
                if ratio:
                    print(
                        f"{d[0]:14}{speed:3} pi/s lacet {yaw:4} : {np.median(ratio):5.2f} ±{np.median(err):.2f} "
                        f"(de {min(ratio):.2f} à {max(ratio):.2f}), en travers {np.median(across):5.2f}, "
                        f"traînée positive {sum(x > 0 for x in drag)}/{len(drag)}"
                    )


if __name__ == "__main__":
    if sys.argv[1:] == ["--essai"]:
        check()
    elif sys.argv[2:] == ["helices"]:
        propellers(open(sys.argv[1], encoding="utf-8").read())
    else:
        report(open(sys.argv[1], encoding="utf-8").read())
