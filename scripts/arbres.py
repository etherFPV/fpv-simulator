"""Prépare les arbres du jeu à partir des modèles fabriqués avec ez-tree (code et feuilles MIT).
Usage : arbres.py MODELES SORTIE   (MODELES : <nom>_<0|1|2>.obj, en cm, z en haut)

Un arbre se pose au sommet d'un tronc de la carte, qui reste seul solide. On coupe donc son bois là où il fait
encore JOINT cm de rayon, ce point devient l'origine, et le jeu met le tout à l'échelle du tronc.
Ombre : une forme simple et opaque, SM_Ombre. Celle des vraies feuilles coûte 10,9 ms par image [Mesuré]."""
import collections, math, pathlib, sys

JOINT = 33.0
# Le tremble est plus fin partout : on l'élargit, sinon il ferait 34 m de haut à l'échelle du tronc.
LARGEUR = {"Tremble": 1.84}
RECOUVRE = 15.0  # cm de bois laissés sous le joint, cachés dans le tronc
CASE = 170.0  # cm ; une case de feuillage assez remplie porte une ombre, les autres laissent passer le soleil
FIN = 2.5  # cm de rayon : au-delà, la cime est trop fine pour arrêter un drone [supposé]
ECART = 5.0  # cm au plus entre l'image et la forme solide
FACES = 8
NOMS = ("Frene1", "Frene2", "Chene1", "Chene2", "Tremble", "Pin")


def lire(fichier, large):
    points, images, normales, faces, matiere = [], [], [], [], None
    for ligne in open(fichier):
        mots = ligne.split()
        if mots[0] == "v":
            x, y, z = map(float, mots[1:])
            points.append((x * large, y * large, z))
        elif mots[0] == "vt":
            images.append(ligne)
        elif mots[0] == "vn":
            normales.append(ligne)
        elif mots[0] == "usemtl":
            matiere = mots[1]
        elif mots[0] == "f":
            faces.append((matiere, [int(m.split("/")[0]) - 1 for m in mots[1:]]))
    return points, images, normales, faces


def joint(points, faces):
    """Hauteur la plus grande où le tronc, sous les branches, fait encore JOINT cm de rayon."""
    bois = {i for m, f in faces if m == "Bois" for i in f}
    anneaux = collections.defaultdict(list)
    for i in bois:
        x, y, z = points[i]
        if math.hypot(x, y) < 1.3 * 35 and z < 700:
            anneaux[round(z / 25)].append((math.hypot(x, y), z))
    bons = [max(z for _, z in a) for a in anneaux.values() if sorted(r for r, _ in a)[len(a) // 2] >= JOINT]
    return max(bons)


def ecrire(sortie, points, images, normales, faces, bas):
    gardes = [(m, f) for m, f in faces if m == "Feuilles" or max(points[i][2] for i in f) > bas - RECOUVRE]
    with open(sortie, "w") as o:
        for (x, y, z), t, n in zip(points, images, normales):
            o.write(f"v {x:.3f} {y:.3f} {max(z - bas, -RECOUVRE):.3f}\n{t}{n}")
        for matiere in ("Bois", "Feuilles"):
            o.write(f"usemtl {matiere}\n")
            for m, f in gardes:
                if m == matiere:
                    o.write("f " + " ".join(f"{i + 1}/{i + 1}/{i + 1}" for i in f) + "\n")
    return len(gardes)


def ombre(sortie, points, faces, bas):
    """Un octaèdre par case de feuillage : 8 triangles, un peu moins grand que la case, pour des taches de soleil."""
    cases = collections.defaultdict(float)
    for m, f in faces:
        if m == "Feuilles":
            a, b, c = (points[i] for i in f)
            u, v = [b[k] - a[k] for k in range(3)], [c[k] - a[k] for k in range(3)]
            n = (u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0])
            cases[tuple(math.floor(sum(p[k] for p in (a, b, c)) / 3 / CASE) for k in range(3))] += math.hypot(*n) / 2
    # Feuilles plus grandes que la moitié d'une face de la case, vues de côté comme de dessus.
    pleines = sorted(c for c, aire in cases.items() if aire > CASE * CASE / 2)
    r, triangles = CASE * 0.5, 0
    with open(sortie, "w") as o:
        for k, c in enumerate(pleines):
            x, y, z = ((v + 0.5) * CASE for v in c)
            for d in ((r, 0, 0), (0, r, 0), (-r, 0, 0), (0, -r, 0), (0, 0, r), (0, 0, -r)):
                n = [v / r for v in d]
                o.write(f"v {x + d[0]:.2f} {y + d[1]:.2f} {z + d[2] - bas:.2f}\nvt 0 0\nvn {n[0]:.0f} {n[1]:.0f} {n[2]:.0f}\n")
            for i in range(4):
                for f in ((i, (i + 1) % 4, 4), ((i + 1) % 4, i, 5)):
                    o.write("f " + " ".join("/".join([str(6 * k + j + 1)] * 3) for j in f) + "\n")
                    triangles += 1
    return triangles


def vers_axe(p, axe):
    """Distance à l'axe, et rayon de la forme à cet endroit."""
    trouve = []
    for a, b in zip(axe, axe[1:]):
        d = [b[k] - a[k] for k in range(3)]
        t = min(1.0, max(0.0, sum((p[k] - a[k]) * d[k] for k in range(3)) / sum(v * v for v in d)))
        trouve.append((math.dist(p, [a[k] + t * d[k] for k in range(3)]), a[3] + t * (b[3] - a[3])))
    return min(trouve)


def allege(axe):
    """Moins de points, à 2 cm près en place et en rayon."""
    a, b = axe[0], axe[-1]
    pire, k = 0.0, 0
    for i, p in enumerate(axe[1:-1], 1):
        t = (p[2] - a[2]) / (b[2] - a[2])
        ecart = math.dist(p, [u + t * (v - u) for u, v in zip(a, b)])
        pire, k = max((pire, k), (ecart, i))
    return allege(axe[: k + 1])[:-1] + allege(axe[k:]) if pire > 2.0 else [a, b]


def tronc(fichier, points, large, bas):
    """La suite solide du tronc : points de l'axe et rayon, en cm, depuis RECOUVRE sous le joint."""
    lignes = open(fichier).read().split("\n")
    axe = [[float(v) for v in l.split()] for l in lignes[1:] if l]
    axe = [(x * large, y * large, z - bas, r * large) for x, y, z, r in axe]

    def coupe(axe, quoi, limite):
        for i, (a, b) in enumerate(zip(axe, axe[1:])):
            if (a[quoi] - limite) * (b[quoi] - limite) <= 0 and a[quoi] != b[quoi]:
                t = (limite - a[quoi]) / (b[quoi] - a[quoi])
                return i, tuple(u + t * (v - u) for u, v in zip(a, b))
        return None

    # Presque tous les modèles commencent au joint : la forme descend un peu plus, cachée dans le tronc.
    axe.insert(0, (*axe[0][:2], -RECOUVRE - 1, axe[0][3]) if axe[0][2] > -RECOUVRE else axe[0])
    i, debut = coupe(axe, 2, -RECOUVRE)
    axe = [debut] + axe[i + 1 :]
    if trouve := coupe(axe, 3, FIN):
        axe = axe[: trouve[0] + 1] + [trouve[1]]
    axe = allege(axe)
    # L'écorce du modèle, contre la forme : ses facettes s'écartent encore de 4 % du rayon.
    ecorce = [(x, y, z - bas) for x, y, z in points[: int(lignes[0])] if 0 < z - bas < axe[-1][2]]
    ecarts = [abs(d - r) + 0.04 * r for d, r in (vers_axe(p, axe) for p in ecorce)]
    if len(ecarts) < 30 or max(ecarts) > ECART:
        raise SystemExit(f"ÉCHEC : {fichier}, forme à {max(ecarts, default=0):.1f} cm de l'image, {len(ecarts)} points")
    return axe, max(ecarts)


def main(modeles, sorties):
    sorties.mkdir(parents=True, exist_ok=True)
    troncs = []
    for nom in NOMS:
        large = LARGEUR.get(nom, 1.0)
        lus = [lire(modeles / f"{nom}_{k}.obj", large) for k in range(3)]
        bas = joint(lus[0][0], lus[0][3])
        restes = [ecrire(sorties / f"Arbre_{nom}_{k}.obj", *lu, bas) for k, lu in enumerate(lus)]
        axe, ecart = tronc(modeles / f"{nom}_axe.txt", lus[0][0], large, bas)
        troncs.append((nom, axe))
        print(nom, f"cime solide {axe[-1][2] / 100:.1f} m, {len(axe)} points, à {ecart:.1f} cm de l'image")
        print(nom, f"joint {bas:.0f} cm", "triangles", *restes, "ombre", ombre(sorties / f"Ombre_{nom}.obj", lus[0][0], lus[0][3], bas))

    with open(sorties / "tops.rs", "w") as o:
        o.write("""//! Suite du tronc au-dessus des troncs de la carte. Fait par `scripts/arbres.sh` : ne pas modifier.
//! Tiré des modèles d'ez-tree, licence MIT : `Plugins/DroneSim/EMPAQUETAGE`.

/// Est, nord, hauteur et rayon, en mètres, le long de l'axe. L'origine est le sommet d'un tronc de
/// [`JOINT_M`] de rayon. Même ordre que les matières d'arbre.
""".replace("Plugins/DroneSim/EMPAQUETAGE", "empaquetage/EZ-TREE.txt"))
        o.write(f"pub const JOINT_M: f64 = {JOINT / 100:.2f};\npub const TOPS: [&[[f64; 4]]; {len(troncs)}] = [\n")
        for nom, axe in troncs:
            o.write(f"    // {nom}\n    &[\n")
            for p in axe:
                o.write("        [" + ", ".join(f"{v / 100 + 0.0:.3f}" for v in p) + "],\n")
            o.write("    ],\n")
        o.write("];\n")


if __name__ == "__main__":
    main(pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]))
