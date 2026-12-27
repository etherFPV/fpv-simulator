"""Part de chaque cause dans le moment de tangage, d'après la soufflerie publiée NASA/TM-2018-219758.

soufflerie.py --essai            cas fabriqué, parts connues
soufflerie.py <texte du rapport> texte tiré par `pdftotext -raw`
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
                speed, q, rho, pitch, w, *fm = r["a"][:10]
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


def check():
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


if __name__ == "__main__":
    if sys.argv[1:] == ["--essai"]:
        check()
    else:
        report(open(sys.argv[1], encoding="utf-8").read())
