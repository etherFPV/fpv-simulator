"""Photographie chaque arbre, tronc compris, de face et de côté : la lisière autour des forêts est faite de ces images.
Usage : lisiere.py ARBRES SORTIE   (ARBRES : dossier d'arbres.py et images <essence>.rgba de 1024 x 1024)
Écrit SORTIE/lisiere.rgba, 4096 x 2048, et ARBRES/Lisiere_<nom>.obj : deux plans croisés, 4 triangles."""
import pathlib, sys
from arbres import JOINT, NOMS

LARGE, HAUT = 4096, 2048
COLONNES = 8  # une par modèle, deux libres : une taille en puissance de deux garde ses niveaux de détail
CASE = LARGE // COLONNES
TRONC, ENFOUI = 700.0, 100.0  # cm : tronc de la carte sous l'arbre, puis part sous le sol
ESSENCE = {"Frene1": "ash", "Frene2": "ash", "Chene1": "oak", "Chene2": "oak", "Tremble": "aspen", "Pin": "pine"}
# Couleur de l'écorce, moyenne mesurée (93, 71, 51) éclaircie à l'œil : ces troncs n'ont pas de relief. Et teinte moyenne des feuilles, comme dans decors.py.
ECORCE = (118, 92, 70)
TEINTES = {"ash": (0.89, 0.91, 0.64), "oak": (0.89, 0.89, 0.63), "aspen": (0.74, 0.89, 0.67), "pine": (0.85, 0.90, 0.69)}
OMBRE = 0.55  # clarté du feuillage le plus loin de l'œil : il est dans l'ombre des autres [supposé]


def lire(fichier):
    points, images, faces, matiere = [], [], [], None
    for ligne in open(fichier):
        mots = ligne.split()
        if mots[0] == "v":
            points.append(tuple(map(float, mots[1:])))
        elif mots[0] == "vt":
            images.append(tuple(map(float, mots[1:])))
        elif mots[0] == "usemtl":
            matiere = mots[1]
        elif mots[0] == "f":
            faces.append((matiere == "Feuilles", [int(m.split("/")[0]) - 1 for m in mots[1:]]))
    return points, images, faces


def photo(toile, gauche, bas, pas, points, images, faces, vue, feuille, teinte):
    """Une case de la toile : `vue` 0 regarde le long de y, 1 le long de x. `pas` : cm par point."""
    lignes = HAUT // 2
    loin = [1e9] * (CASE * lignes)
    if vue:
        vus = [(y / pas + CASE / 2, (z + TRONC + ENFOUI) / pas, x) for x, y, z in points]
    else:
        vus = [(x / pas + CASE / 2, (z + TRONC + ENFOUI) / pas, -y) for x, y, z in points]
    fond = min(p[2] for p in vus), max(p[2] for p in vus)

    def poser(x, y, d, couleur):
        if 0 <= x < CASE and 0 <= y < lignes and d < loin[y * CASE + x]:
            loin[y * CASE + x] = d
            k = 4 * ((bas + lignes - 1 - y) * LARGE + gauche + x)
            clair = 1 - (1 - OMBRE) * (d - fond[0]) / (fond[1] - fond[0])
            toile[k:k + 4] = bytes([*(int(c * clair) for c in couleur), 255])

    demi = JOINT / pas
    for y in range(int((TRONC + ENFOUI) / pas) + 1):
        for x in range(round(CASE / 2 - demi), round(CASE / 2 + demi)):
            poser(x, y, 0, ECORCE)
    for feuillage, coins in faces:
        (ax, ay, ad), (bx, by, bd), (cx, cy, cd) = (vus[i] for i in coins)
        aire = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay)
        if abs(aire) < 1e-6:
            continue
        (au, av), (bu, bv), (cu, cv) = (images[i] for i in coins)
        for y in range(int(min(ay, by, cy)), int(max(ay, by, cy)) + 1):
            for x in range(int(min(ax, bx, cx)), int(max(ax, bx, cx)) + 1):
                px, py = x + 0.5, y + 0.5
                b = ((px - ax) * (cy - ay) - (cx - ax) * (py - ay)) / aire
                c = ((bx - ax) * (py - ay) - (px - ax) * (by - ay)) / aire
                if b < 0 or c < 0 or b + c > 1:
                    continue
                a, couleur = 1 - b - c, ECORCE
                if feuillage:
                    u, v = a * au + b * bu + c * cu, 1 - (a * av + b * bv + c * cv)
                    k = 4 * (min(int(v % 1 * 1024), 1023) * 1024 + min(int(u % 1 * 1024), 1023))
                    if feuille[k + 3] < 102:
                        continue
                    couleur = [feuille[k + i] * teinte[i] for i in range(3)]
                poser(x, y, a * ad + b * bd + c * cd, couleur)


def main(arbres, sortie):
    # Le vide garde une couleur de feuille : sinon un liseré noir borde les arbres de loin.
    toile = bytearray(bytes([70, 95, 40, 0]) * (LARGE * HAUT))
    for rang, nom in enumerate(NOMS):
        points, images, faces = lire(arbres / f"Arbre_{nom}_1.obj")
        utiles = {i for _, f in faces for i in f}
        portee = max(max(abs(points[i][0]), abs(points[i][1])) for i in utiles)
        cime = max(points[i][2] for i in utiles)
        pas = max((cime + TRONC + ENFOUI) / (HAUT // 2), 2 * portee / CASE) * 1.01
        essence = ESSENCE[nom]
        feuille = (sortie / f"{essence}.rgba").read_bytes()
        for vue in (0, 1):
            photo(toile, rang * CASE, vue * HAUT // 2, pas, points, images, faces, vue, feuille, TEINTES[essence])
        demi, haut = CASE * pas / 2, HAUT // 2 * pas - ENFOUI
        with open(arbres / f"Lisiere_{nom}.obj", "w") as o:
            for vue in (0, 1):
                for cote, z in ((-1, -ENFOUI), (1, -ENFOUI), (1, haut), (-1, haut)):
                    x, y = (0, cote * demi) if vue else (cote * demi, 0)
                    o.write(f"v {x:.1f} {y:.1f} {z:.1f}\nvt {(rang + (cote > 0)) / COLONNES} {(1 - vue + (z > 0)) / 2}\nvn 0 0 1\n")
            for k in (1, 5):
                for f in ((k, k + 1, k + 2), (k, k + 2, k + 3)):
                    o.write("f " + " ".join("/".join([str(i)] * 3) for i in f) + "\n")
    (sortie / "lisiere.rgba").write_bytes(toile)


if __name__ == "__main__":
    main(pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]))
