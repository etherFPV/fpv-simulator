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


def main(modeles, sorties):
    sorties.mkdir(parents=True, exist_ok=True)
    for nom in NOMS:
        large = LARGEUR.get(nom, 1.0)
        lus = [lire(modeles / f"{nom}_{k}.obj", large) for k in range(3)]
        bas = joint(lus[0][0], lus[0][3])
        restes = [ecrire(sorties / f"Arbre_{nom}_{k}.obj", *lu, bas) for k, lu in enumerate(lus)]
        print(nom, f"joint {bas:.0f} cm", "triangles", *restes, "ombre", ombre(sorties / f"Ombre_{nom}.obj", lus[0][0], lus[0][3], bas))


if __name__ == "__main__":
    main(pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]))
