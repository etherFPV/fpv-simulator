"""Crée les matériaux des cartes dans /Game/Decor. Lancé dans Unreal par scripts/decors.sh."""
import ast
import glob
import hashlib
import json
import os

import unreal

DOSSIER = "/Game/Decor"
SOURCE = os.environ["DRONE_DECORS"]
# Ce qui est déjà importé, et avec quoi : voir `une_fois`. Hors du dépôt, à côté des décors.
JOURNAL = os.path.join(SOURCE, "../../Content/Decor/imports.json")
# Images prises chez Poly Haven, voir decors.liste.
IMAGES = ("Beton", "Mur", "Enduit", "Crepi", "Brique", "Sol", "Pre", "Ecorce", "Feuilles", "Mousse")
# Deux images mêlées par taches : la seconde, sa part, la taille de chaque motif en mètres, la teinte.
# « salete » : coulures sous le haut de la pièce et terre à son pied. « nuance » : écart de clarté d'une
# pièce à l'autre. « monde » : le sol est fait de tuiles jointives, tout décalage montrerait les joints.
# Réglé à l'œil sur des images du jeu.
SURFACES = {
    "Beton": dict(images=("Mur", "Beton"), part=0.35, tailles=(2.7, 2.0), teinte=(0.72, 0.73, 0.75), salete=0.5, nuance=1),
    "Enduit": dict(images=("Enduit", "Crepi"), part=0.85, tailles=(1.85, 3.2), teinte=(0.80, 0.79, 0.75), salete=1, nuance=1),
    "Brique": dict(images=("Brique", "Enduit"), part=0.6, tailles=(2.0, 1.85), teinte=(0.8, 0.76, 0.7), salete=1, nuance=1),
    "Sol": dict(images=("Pre", "Sol"), part=0.6, tailles=(2.0, 3.1), teinte=(0.95, 1.05, 0.8), monde=True),
    # Sous les arbres : feuilles tombées, herbe et brindilles par taches. Tailles des motifs : celles de la source.
    "SousBois": dict(images=("Feuilles", "Mousse"), part=0.5, tailles=(2.3, 2.0), teinte=(0.95, 0.85, 0.7), monde=True),
    "Bois": dict(images=("Ecorce", "Ecorce"), part=0, tailles=(2.0, 2.0), teinte=(0.9, 0.85, 0.8), nuance=1),
}
# Style manga, palette « été » : peinture claire et peinture dessous, là où elle s'écaille.
MANGA = {
    "Sol": ("86c06a", "a5d37c"), "SousBois": ("6fa257", "a98a5c"), "Beton": ("c9ccd6", "b7bccb"), "Enduit": ("f6e3bd", "efc99a"),
    "Brique": ("e98a6d", "f2a98a"), "Bois": ("9a6b4f", "87593f"), "FutRouge": ("e23b3b", "e23b3b"),
    "FutBleu": ("2f7fd6", "2f7fd6"), "Pneu": ("33343f", "33343f"), "Tuyau": ("d9572f", "b9441f"),
}
ENCRE = "20243a"
# Moyenne du canal vert de l'image de matière du béton [Mesuré].
MILIEU = 0.824
outils = unreal.AssetToolsHelpers.get_asset_tools()
graphe = unreal.MaterialEditingLibrary
actifs = unreal.EditorAssetLibrary


with open(os.path.join(SOURCE, "../../scripts/decors.py"), encoding="utf-8") as script:
    TEXTE = script.read()
CODE = {d.name: ast.get_source_segment(TEXTE, d) for d in ast.parse(TEXTE).body if isinstance(d, (ast.FunctionDef, ast.ClassDef))}


def empreinte(sources, faire, *reglages):
    """Sources, réglages et code de l'import. Le code : la fonction `faire` et toutes celles qu'elle nomme."""
    noms, reste = set(), [faire.__name__]
    while reste:
        nom = reste.pop()
        if nom in CODE and nom not in noms:
            noms.add(nom)
            reste += [n.id for n in ast.walk(ast.parse(CODE[nom])) if isinstance(n, ast.Name)]
    somme = hashlib.sha256(repr((reglages, [CODE[n] for n in sorted(noms)])).encode())
    fichiers = [f for motif in sources for f in sorted(glob.glob(f"{SOURCE}/{motif}", recursive=True)) if os.path.isfile(f)]
    if not fichiers:
        raise RuntimeError(f"aucune source : {sources}")
    for fichier in fichiers:
        with open(fichier, "rb") as f:
            somme.update(os.path.relpath(fichier, SOURCE).encode() + hashlib.sha256(f.read()).digest())
    return somme.hexdigest()


def une_fois(produits, sources, faire, *reglages):
    """Appelle `faire(*reglages)`, sauf si ces produits existent et que rien n'a changé depuis."""
    journal = {}
    if os.path.exists(JOURNAL):
        with open(JOURNAL, encoding="utf-8") as f:
            journal = json.load(f)
    cle, voulue = produits[0], empreinte(sources, faire, *reglages)
    if journal.get(cle) == voulue and all(actifs.does_asset_exist(f"{DOSSIER}/{p}") for p in produits):
        return
    unreal.log(f"DRONESIM_IMPORT {cle}")

    def noter():
        with open(JOURNAL + ".part", "w", encoding="utf-8") as f:
            json.dump(journal, f, indent=1, sort_keys=True)
        os.replace(JOURNAL + ".part", JOURNAL)

    def dates():
        fichiers = [os.path.join(os.path.dirname(JOURNAL), p + ".uasset") for p in produits]
        return {f: os.stat(f).st_mtime_ns if os.path.exists(f) else None for f in fichiers}

    # Oublié avant, noté après : un import arrêté en route ou raté sera refait.
    journal.pop(cle, None)
    noter()
    avant = dates()
    faire(*reglages)
    rates = [f for f, date in dates().items() if date in (None, avant[f])]
    if rates:
        raise RuntimeError(f"{cle} : rien de neuf dans {rates}")
    journal[cle] = voulue
    noter()


def image_importee(nom, sorte):
    importer(f"{SOURCE}/T_{nom}_{sorte}.jpg", DOSSIER)
    regler(unreal.load_asset(f"{DOSSIER}/T_{nom}_{sorte}"), sorte)


def images(nom):
    """Les trois images d'une surface, importées et réglées."""
    resultat = {}
    for sorte in ("Couleur", "Relief", "Matiere"):
        une_fois([f"T_{nom}_{sorte}"], [f"T_{nom}_{sorte}.jpg"], image_importee, nom, sorte)
        resultat[sorte] = unreal.load_asset(f"{DOSSIER}/T_{nom}_{sorte}")
    return resultat


# Modèle : fichier, maillage, images, puis boîte attendue en cm (x, y, z). L'axe y du fichier devient
# l'axe z d'Unreal. Une boîte fausse mettrait le visuel à côté de l'obstacle : arrêt.
OBJETS = {
    "FutRouge": ("Barrel_01", "Barrel_01", "Barrel_01_explosive", (56.4, 56.4, 88.0), (0, 0, 43.3)),
    "FutBleu": ("barrel_03", "barrel_03", "barrel_03", (63.4, 63.8, 93.0), (0, 0, 46.5)),
    "Pneu": ("old_tyre", "old_tyre", "old_tyre", (60.0, 16.5, 60.0), (0, 0, 0)),
    "Tuyau": ("modular_industrial_pipes_01", "modular_industrial_pipes_01_pipe02",
              "modular_industrial_pipes_01_group01", (20.8, 20.6, 195.4), (-60, -2.5, -2.5)),
}


def importer(fichier, dossier, nom=None):
    tache = unreal.AssetImportTask()
    tache.filename = fichier
    tache.destination_path = dossier
    if nom:
        tache.destination_name = nom
    tache.automated = tache.replace_existing = tache.save = True
    outils.import_asset_tasks([tache])
    # Unreal ne lève pas d'erreur, et un ancien décor de même nom ferait croire à une réussite.
    if not tache.get_editor_property("imported_object_paths"):
        raise RuntimeError(f"import raté : {fichier}")


def regler(image, sorte, vert_inverse=False):
    reglage = unreal.TextureCompressionSettings
    image.set_editor_property("srgb", sorte == "Couleur")
    image.set_editor_property("compression_settings", {
        "Couleur": reglage.TC_DEFAULT, "Relief": reglage.TC_NORMALMAP, "Matiere": reglage.TC_MASKS}[sorte])
    image.set_editor_property("flip_green_channel", vert_inverse)
    actifs.save_loaded_asset(image)


def objet(nom, modele, maillage, prefixe, taille, centre):
    base = unreal.load_asset(f"{DOSSIER}/M_Surface")
    source, dossier = f"{SOURCE}/modeles/{modele}", f"{DOSSIER}/Import/{modele}"
    importer(f"{source}/{modele}_1k.gltf", dossier)
    formes = [a for a in actifs.list_assets(dossier) if isinstance(unreal.load_asset(a), unreal.StaticMesh)]
    # Un maillage seul prend le nom du fichier.
    trouves = formes if len(formes) == 1 else [a for a in formes if a.rsplit(".", 1)[-1] == maillage]
    if len(trouves) != 1:
        raise RuntimeError(f"{nom} : maillage {maillage} introuvable dans {formes}")
    chemin = f"{DOSSIER}/SM_{nom}"
    if actifs.does_asset_exist(chemin):
        actifs.delete_asset(chemin)
    forme = actifs.duplicate_asset(trouves[0], chemin)
    boite = forme.get_bounding_box()
    for axe, attendu, milieu in zip("xyz", taille, centre):
        bas, haut = getattr(boite.min, axe), getattr(boite.max, axe)
        if abs(haut - bas - attendu) > 1 or abs((haut + bas) / 2 - milieu) > 1:
            raise RuntimeError(f"{nom} : boîte inattendue, {boite}")
    mi = instance(nom, base)
    for sorte, suffixe in (("Couleur", "diff"), ("Relief", "nor_gl"), ("Matiere", "arm")):
        importer(f"{source}/textures/{prefixe}_{suffixe}_1k.jpg", DOSSIER, f"T_{nom}_{sorte}")
        image = unreal.load_asset(f"{DOSSIER}/T_{nom}_{sorte}")
        # Relief au format OpenGL : le vert est inversé pour Unreal.
        regler(image, sorte, vert_inverse=sorte == "Relief")
        graphe.set_material_instance_texture_parameter_value(mi, sorte, image)
    # Coordonnées propres au modèle : ni échelle, ni décalage.
    for cle, valeur in (("Taille", 1.0), ("Decalage", 0.0)):
        graphe.set_material_instance_scalar_parameter_value(mi, cle, valeur)
    graphe.set_material_instance_static_switch_parameter_value(mi, "Modele", True)
    graphe.update_material_instance(mi)
    actifs.save_loaded_asset(mi)
    forme.set_material(0, mi)
    # L'import active Nanite : son coût fixe est trop lourd pour une carte graphique intégrée.
    nanite = forme.get_editor_property("nanite_settings")
    unreal.log(f"DRONESIM_NANITE {nom} {nanite.get_editor_property('enabled')}")
    nanite.set_editor_property("enabled", False)
    forme.set_editor_property("nanite_settings", nanite)
    # De loin, un dixième des triangles suffit : des milliers d'objets sont posés.
    options = unreal.StaticMeshReductionOptions()
    options.auto_compute_lod_screen_size = False
    options.reduction_settings = [
        unreal.StaticMeshReductionSettings(percent_triangles=part, screen_size=taille)
        for part, taille in ((1.0, 1.0), (0.35, 0.2), (0.1, 0.07))]
    # Sans fenêtre, l'éditeur ne crée pas ce service : son objet par défaut suffit.
    outil = unreal.get_default_object(unreal.StaticMeshEditorSubsystem)
    if outil.set_lods(forme, options) != 3:
        raise RuntimeError(f"{nom} : versions allégées refusées")
    unreal.log(f"DRONESIM_LOD {nom} " + " ".join(str(forme.get_num_triangles(k)) for k in range(3)))
    actifs.save_loaded_asset(forme)


def instance(nom, base, dossier=DOSSIER):
    chemin = f"{dossier}/MI_{nom}"
    if actifs.does_asset_exist(chemin):
        actifs.delete_asset(chemin)
    mi = outils.create_asset(f"MI_{nom}", dossier, unreal.MaterialInstanceConstant, unreal.MaterialInstanceConstantFactoryNew())
    graphe.set_material_instance_parent(mi, base)
    return mi


class Matiere:
    """Matériau neuf, et de quoi poser et relier ses nœuds."""

    def __init__(self, nom, dossier=DOSSIER):
        chemin = f"{dossier}/{nom}"
        if actifs.does_asset_exist(chemin):
            actifs.delete_asset(chemin)
        self.actif = outils.create_asset(nom, dossier, unreal.Material, unreal.MaterialFactoryNew())

    def noeud(self, sorte, *entrees, **champs):
        """Entrées dans l'ordre du nœud : un nœud, ou (nœud, sortie)."""
        n = graphe.create_material_expression(self.actif, getattr(unreal, "MaterialExpression" + sorte), 0, 0)
        for cle, valeur in champs.items():
            n.set_editor_property(cle, valeur)
        for nom, entree in zip(graphe.get_material_expression_input_names(n), entrees):
            source, sortie = entree if isinstance(entree, tuple) else (entree, "")
            if not graphe.connect_material_expressions(source, sortie, n, "" if nom == "None" else str(nom)):
                raise RuntimeError(f"liaison refusée : {source.get_name()} vers {n.get_name()}.{nom}")
        return n

    def nombre(self, nom, defaut):
        return self.noeud("ScalarParameter", parameter_name=nom, default_value=defaut)

    def teinte(self, nom, couleur=(1, 1, 1)):
        return self.noeud("VectorParameter", parameter_name=nom, default_value=unreal.LinearColor(*couleur, 1))

    def image(self, nom, texture, sorte, place):
        lecture = getattr(unreal.MaterialSamplerType, {
            "Couleur": "SAMPLERTYPE_COLOR", "Relief": "SAMPLERTYPE_NORMAL", "Matiere": "SAMPLERTYPE_MASKS"}[sorte])
        return self.noeud("TextureSampleParameter2D", place, parameter_name=nom, texture=texture, sampler_type=lecture)

    def code(self, texte, taille, **entrees):
        """Nœud écrit en HLSL ; `taille` : nombres rendus."""
        liste = []
        for nom in entrees:
            entree = unreal.CustomInput()
            entree.set_editor_property("input_name", nom)
            liste.append(entree)
        n = self.noeud("Custom", code=texte, inputs=liste, output_type=getattr(unreal.CustomMaterialOutputType, f"CMOT_FLOAT{taille}"))
        for nom, entree in entrees.items():
            source, sortie = entree if isinstance(entree, tuple) else (entree, "")
            if not graphe.connect_material_expressions(source, sortie, n, nom):
                raise RuntimeError(f"liaison refusée : {nom}")
        return n

    def finir(self, **sorties):
        for propriete, entree in sorties.items():
            source, sortie = entree if isinstance(entree, tuple) else (entree, "")
            if not graphe.connect_material_property(source, sortie, getattr(unreal.MaterialProperty, "MP_" + propriete)):
                raise RuntimeError(f"sortie refusée : {propriete}")
        graphe.recompile_material(self.actif)
        actifs.save_loaded_asset(self.actif)
        return self.actif


def couleur(texte):
    """Couleur écrite « rrvvbb », telle qu'on la voit à l'écran, en valeurs de lumière."""
    return tuple((int(texte[i:i + 2], 16) / 255) ** 2.2 for i in (0, 2, 4))


# Distance en mètres au haut et au bas de la pièce posée, sur ses faces verticales seulement.
SALETE = """
float3 milieu = GetPrimitiveData(Parameters).InstanceLocalBoundsCenter, demi = GetPrimitiveData(Parameters).InstanceLocalBoundsExtent;
float haut = (milieu.z + demi.z - P.z) / 100, bas = (P.z - milieu.z + demi.z) / 100;
float trace = saturate((Milieu - C) * 9 + 0.6);
return saturate(exp(-haut / 0.7) * trace + 0.7 * exp(-bas / 0.3)) * saturate(1 - 2 * abs(N.z)) * Force;
"""

# Bruit lissé, de 0 à 1 : une valeur tirée par case, deux tailles de case, chacune sur une grille tournée.
TACHES_SOL = """
float s = 0; float2 p = P.xy / 100;
float3 taille = float3(43, 11, 2.7), poids = float3(.5, .3, .2);
for (int k = 0; k < 3; k++) {
  p = float2(.8 * p.x + .6 * p.y, .8 * p.y - .6 * p.x);
  float2 q = p / taille[k] + 17 * k, c = floor(q), f = q - c; f = f * f * (3 - 2 * f);
  float4 h = float4(dot(c, float2(127.1, 311.7)), dot(c + float2(1, 0), float2(127.1, 311.7)), dot(c + float2(0, 1), float2(127.1, 311.7)), dot(c + 1, float2(127.1, 311.7)));
  h = frac(sin(fmod(h, 6283.185)) * 43758.5453);
  s += poids[k] * lerp(lerp(h.x, h.y, f.x), lerp(h.z, h.w, f.x), f.y);
}
return saturate((s - .5) * 1.6 + .5);
"""


def sombre(m, mouille):
    """Sol mouillé : couleur réduite à 60 % [Supposé]."""
    return m.noeud("LinearInterpolate", m.noeud("Constant", r=1), m.noeud("Constant", r=0.6), mouille)


# Part à découvert, de 0 à 1 : le jeu donne le point le plus haut du décor tous les 50 cm, sa place et sa taille.
# Un toit est à plus d'un mètre au-dessus du sol [Supposé] : une pente ou un muret ne s'abrite pas lui-même.
DECOUVERT = """
float2 q = float2(P.x, -P.y) / 50 - Place.xy * 2, c = floor(q), f = q - c;
float s = 0;
for (int k = 0; k < 4; k++) {
  float2 o = float2(k & 1, k >> 1), n = c + o, w = lerp(1 - f, f, o);
  bool dedans = all(n >= 0) && all(n < Place.zw);
  s += w.x * w.y * (dedans && Toits.Load(int3(n, 0)).r * 100 > P.z + 100 ? 0 : 1);
}
return s * Mouille;
"""


def lisse(m, rugueux, mouille):
    """Sol mouillé : bien plus lisse, sans reflet calculé en plus [Supposé]."""
    return m.noeud("LinearInterpolate", rugueux, m.noeud("Multiply", rugueux, const_b=0.45), mouille)


def surface(images):
    m = Matiere("M_Surface")
    n, beton = m.noeud, images["Beton"]
    # Sol : lu dans le monde, donc sans couture entre le terrain et le sol qui le prolonge jusqu'à l'horizon.
    dessus = n("Multiply", n("ComponentMask", n("WorldPosition"), r=True, g=True, b=False, a=False), const_b=0.01)
    metres = n("StaticSwitchParameter", dessus, n("TextureCoordinate"), parameter_name="Monde", default_value=False)
    ecart = n("Multiply", n("PerInstanceRandom"), m.nombre("Decalage", 1))
    # Un modèle 3D a une seule image, sans tache ni saleté : une version à part, bien moins chère.
    def selon(simple, riche):
        return n("StaticSwitchParameter", simple, riche, parameter_name="Modele", default_value=False)

    place = n("Add", n("Divide", metres, m.nombre("Taille", 2)), ecart)
    place_autre = n("Add", n("Divide", metres, m.nombre("TailleAutre", 2)), ecart)
    seule = {s: m.image(s, beton[s], s, place) for s in ("Couleur", "Relief", "Matiere")}
    autre = {s: m.image(s + "Autre", beton[s], s, place_autre) for s in seule}
    # Sol : l'image, répétée tous les 2 à 3 m, devient floue avec la distance ; son quadrillage se verrait en vol.
    loin = m.code("return saturate((D / 100 - 8) / 50) * 6;", 1, D=n("PixelDepth"))
    flou = n("StaticSwitchParameter", loin, n("Constant", r=0), parameter_name="Monde", default_value=False)
    for lecture in (*seule.values(), *autre.values()):
        lecture.set_editor_property("mip_value_mode", unreal.TextureMipValueMode.TMVM_MIP_BIAS)
        if not graphe.connect_material_expressions(flou, "", lecture, "Bias"):
            raise RuntimeError("flou refusé")

    milieu = m.nombre("Milieu", MILIEU)

    def tache(lieu, largeur, contraste):
        """Taches de plusieurs mètres, de 0 à 1 : l'image de matière du béton, lue très agrandie."""
        t = m.image("Taches", beton["Matiere"], "Matiere", n("Divide", lieu, const_b=largeur))
        return n("Saturate", n("Add", n("Multiply", n("Subtract", (t, "G"), milieu), const_b=contraste), const_b=0.5))

    # Sol : taches calculées, de 43, 11 et 3 m, sans motif qui se répète vu d'en haut.
    sol = m.code(TACHES_SOL, 1, P=n("WorldPosition"))
    piece = tache(n("Add", metres, n("Multiply", ecart, const_b=13)), 13, 12)
    masque = n("StaticSwitchParameter", sol, piece, parameter_name="Monde", default_value=False)
    masque = n("Multiply", masque, m.nombre("Melange", 0))
    meles = {s: n("LinearInterpolate", (seule[s], "RGB"), (autre[s], "RGB"), masque) for s in seule}

    # Clarté propre à chaque pièce, puis coulures.
    clair = m.code("return lerp(1, lerp(float3(.74, .74, .76), float3(1.08, 1.05, 1), H), Force);", 3, H=n("PerInstanceRandom"), Force=m.nombre("Nuance", 0))
    traine = m.image("Taches", beton["Matiere"], "Matiere", n("Add", n("Divide", metres, n("Constant2Vector", r=2.3, g=40)), ecart))
    sale = m.code(SALETE, 1, P=n("LocalPosition"), N=n("VertexNormalWS"), C=(traine, "G"), Milieu=milieu, Force=m.nombre("Salete", 0))
    peint = n("Multiply", meles["Couleur"], clair)
    peint = n("LinearInterpolate", peint, n("Multiply", peint, n("Constant3Vector", constant=unreal.LinearColor(0.22, 0.2, 0.16, 1))), sale)
    matiere = selon((seule["Matiere"], "RGB"), meles["Matiere"])

    def canal(c):
        return n("ComponentMask", matiere, **{k: k == c for k in "rgba"})

    m.actif.set_editor_property("used_with_instanced_static_meshes", True)
    # Le jeu ne mouille que le sol, lu dans le monde ; ailleurs, ce calcul n'existe pas.
    toits = n("TextureObjectParameter", parameter_name="Toits", texture=beton["Matiere"], sampler_type=unreal.MaterialSamplerType.SAMPLERTYPE_MASKS)
    mouille = m.code(DECOUVERT, 1, P=n("WorldPosition"), Toits=toits, Place=(m.teinte("Place"), "RGBA"), Mouille=m.nombre("Mouille", 0))
    mouille = n("StaticSwitchParameter", mouille, n("Constant", r=0), parameter_name="Monde", default_value=False)
    return m.finir(
        BASE_COLOR=n("Multiply", n("Multiply", selon((seule["Couleur"], "RGB"), peint), m.teinte("Teinte")), sombre(m, mouille)),
        NORMAL=selon((seule["Relief"], "RGB"), meles["Relief"]),
        AMBIENT_OCCLUSION=canal("r"), ROUGHNESS=lisse(m, canal("g"), mouille), METALLIC=canal("b"))


def sol_loin(images, sol, nom):
    """Sol au-delà de 200 m : couleur moyenne des deux images du sol, mêmes taches, ni relief ni détail.

    Il se fond dans la couleur du bas du ciel, « Horizon », et « HorizonSoleil » du côté du soleil : une brume sur
    tout l'écran coûte 0,13 ms. Rien avant 500 m, donc pas de couture avec le sol proche. « Fondu » à 0 quand la
    météo a sa brume : les deux ne s'ajoutent pas."""
    m, s = Matiere(nom), SURFACES[sol]
    n, ici = m.noeud, m.noeud("Constant2Vector", r=0.5, g=0.5)

    def moyenne(image, sorte):
        # Le dernier niveau de détail d'une image tient en un point : sa moyenne.
        t = m.image(sorte + image, images[image][sorte], sorte, ici)
        t.set_editor_property("mip_value_mode", unreal.TextureMipValueMode.TMVM_MIP_LEVEL)
        t.set_editor_property("const_mip_value", 15)
        return t, "RGB"

    masque = n("Multiply", m.code(TACHES_SOL, 1, P=n("WorldPosition")), const_b=s["part"])
    teinte = n("Constant3Vector", constant=unreal.LinearColor(*s["teinte"], 1))
    melange = {k: n("LinearInterpolate", *(moyenne(i, k) for i in s["images"]), masque) for k in ("Couleur", "Matiere")}
    fondu = m.code("return (1 - exp(-max(D / 100 - 500, 0) / 1800)) * Part;", 1, D=n("PixelDepth"), Part=m.nombre("Fondu", 1))
    couleur_sol = n("Multiply", n("Multiply", melange["Couleur"], teinte), n("OneMinus", fondu))
    # Même calcul que le bas du ciel du soir.
    vers = m.code("""float v = saturate(dot(normalize(P.xy - Oeil.xy), normalize(float3(Soleil.xy, .001)).xy) * .5 + .5);
return lerp(Loin, Pres, v * v);""", 3, P=n("WorldPosition"), Oeil=n("CameraPositionWS"), Soleil=m.teinte("Soleil", (-0.761, -0.595, 0.259)),
                  Loin=m.teinte("Horizon", (0.74, 0.80, 0.83)), Pres=m.teinte("HorizonSoleil", (0.74, 0.80, 0.83)))
    horizon = n("Multiply", vers, fondu)
    mouille = m.nombre("Mouille", 0)
    return m.finir(BASE_COLOR=n("Multiply", couleur_sol, sombre(m, mouille)), EMISSIVE_COLOR=horizon, SPECULAR=n("Multiply", n("OneMinus", fondu), const_b=0.5), ROUGHNESS=lisse(m, n("ComponentMask", melange["Matiere"], r=False, g=True, b=False, a=False), mouille))


# Arbres posés au sommet des troncs, préparés par scripts/arbres.py : feuilles, puis deux teintes entre
# lesquelles chaque arbre tire la sienne.
ARBRES = {
    "Frene1": ("ash", (0.62, 0.74, 0.36), (0.95, 0.90, 0.42)), "Frene2": ("ash", (0.62, 0.74, 0.36), (0.95, 0.90, 0.42)),
    "Chene1": ("oak", (0.62, 0.70, 0.34), (0.90, 0.86, 0.42)), "Chene2": ("oak", (0.62, 0.70, 0.34), (0.90, 0.86, 0.42)),
    "Tremble": ("aspen", (0.42, 0.72, 0.40), (0.62, 0.85, 0.42)), "Pin": ("pine", (0.60, 0.72, 0.42), (0.80, 0.86, 0.48)),
}


def feuilles(essence, sombre, claire):
    importer(f"{SOURCE}/arbres/T_Feuilles_{essence}.png", DOSSIER)
    m = Matiere(f"M_Feuilles_{essence}")
    for cle, valeur in (("blend_mode", unreal.BlendMode.BLEND_MASKED), ("two_sided", True), ("opacity_mask_clip_value", 0.4),
                        ("shading_model", unreal.MaterialShadingModel.MSM_TWO_SIDED_FOLIAGE), ("used_with_instanced_static_meshes", True)):
        m.actif.set_editor_property(cle, valeur)
    n = m.noeud
    t = m.image("Feuilles", unreal.load_asset(f"{DOSSIER}/T_Feuilles_{essence}"), "Couleur", n("TextureCoordinate"))
    teinte = n("LinearInterpolate", *(n("Constant3Vector", constant=unreal.LinearColor(*v, 1)) for v in (sombre, claire)), n("PerInstanceRandom"))
    couleur = n("Multiply", (t, "RGB"), teinte)
    return m.finir(BASE_COLOR=couleur, OPACITY_MASK=(t, "A"), ROUGHNESS=n("Constant", r=0.7), SUBSURFACE_COLOR=n("Multiply", couleur, const_b=0.5))


def forme_simple(fichier, chemin):
    """Un OBJ importé sous le nom voulu, sans Nanite."""
    dossier, nom = chemin.rsplit("/", 1)
    importer(fichier, dossier, nom)
    forme = unreal.load_asset(chemin)
    if not isinstance(forme, unreal.StaticMesh):
        raise RuntimeError(f"maillage absent : {chemin}")
    nanite = forme.get_editor_property("nanite_settings")
    nanite.set_editor_property("enabled", False)
    unreal.get_default_object(unreal.StaticMeshEditorSubsystem).set_nanite_settings(forme, nanite)
    return forme


def arbre(nom, essence):
    outil = unreal.get_default_object(unreal.StaticMeshEditorSubsystem)
    niveaux = [forme_simple(f"{SOURCE}/arbres/Arbre_{nom}_{k}.obj", f"{DOSSIER}/Import/Arbre_{nom}_{k}" if k else f"{DOSSIER}/SM_Arbre_{nom}") for k in range(3)]
    forme = niveaux[0]
    # Avant de réunir les niveaux : Unreal y reconnaît les parties à leur matière, sinon les feuilles prennent l'écorce.
    for un in niveaux:
        matieres = [str(s.material_slot_name) for s in un.static_materials]
        if len(matieres) != 2:
            raise RuntimeError(f"{nom} : matières {matieres}")
        for i, une in enumerate(matieres):
            un.set_material(i, unreal.load_asset(f"{DOSSIER}/MI_Bois" if "Bois" in une else f"{DOSSIER}/M_Feuilles_{essence}"))
    for k in (1, 2):
        if outil.set_lod_from_static_mesh(forme, k, niveaux[k], 0, True) != k:
            raise RuntimeError(f"{nom} : niveau {k} refusé")
    if len(forme.static_materials) != 2 or any({outil.get_lod_material_slot(forme, k, s) for s in (0, 1)} != {0, 1} for k in range(3)):
        raise RuntimeError(f"{nom} : un niveau n'a pas ses deux matières")
    if not outil.set_lod_screen_sizes(forme, [1.0, 0.45, 0.2]):
        raise RuntimeError(f"{nom} : tailles refusées")
    simple = forme_simple(f"{SOURCE}/arbres/Ombre_{nom}.obj", f"{DOSSIER}/SM_Ombre_{nom}")
    for une in (forme, simple):
        actifs.save_loaded_asset(une)
    unreal.log(f"DRONESIM_ARBRE {nom} {[forme.get_num_triangles(k) for k in range(3)]} ombre {simple.get_num_triangles(0)}")


def lisiere(*noms):
    """Arbres du lointain, autour des forêts : images de scripts/lisiere.py sur deux plans croisés."""
    importer(f"{SOURCE}/arbres/T_Lisiere.png", DOSSIER)
    image = unreal.load_asset(f"{DOSSIER}/T_Lisiere")
    # Sans cela, un feuillage découpé maigrit à chaque niveau de détail de l'image.
    image.set_editor_property("alpha_coverage_thresholds", unreal.Vector4(0, 0, 0, 0.4))
    regler(image, "Couleur")
    m = Matiere("M_Lisiere")
    for cle, valeur in (("blend_mode", unreal.BlendMode.BLEND_MASKED), ("two_sided", True), ("opacity_mask_clip_value", 0.4),
                        ("shading_model", unreal.MaterialShadingModel.MSM_TWO_SIDED_FOLIAGE), ("tangent_space_normal", False), ("used_with_instanced_static_meshes", True)):
        m.actif.set_editor_property(cle, valeur)
    n = m.noeud
    t = m.image("Arbres", image, "Couleur", n("TextureCoordinate"))
    nuance = n("LinearInterpolate", n("Constant", r=0.7), n("Constant", r=1.1), n("PerInstanceRandom"))
    # Éclairé comme un sol, des deux côtés : deux plans croisés de clarté différente se verraient.
    haut = n("Multiply", n("Constant3Vector", constant=unreal.LinearColor(0, 0, 1, 1)), n("TwoSidedSign"))
    # Moins cru, pour rejoindre les arbres de la carte, réglé à l'œil.
    couleur = n("Multiply", n("Desaturation", (t, "RGB"), n("Constant", r=0.25)), nuance)
    matiere = m.finir(BASE_COLOR=couleur, SUBSURFACE_COLOR=couleur, OPACITY_MASK=(t, "A"), ROUGHNESS=n("Constant", r=1), SPECULAR=n("Constant", r=0), NORMAL=haut)
    for nom in noms:
        forme = forme_simple(f"{SOURCE}/arbres/Lisiere_{nom}.obj", f"{DOSSIER}/SM_Lisiere_{nom}")
        if forme.get_num_triangles(0) != 4:
            raise RuntimeError(f"lisière {nom} : {forme.get_num_triangles(0)} triangles")
        forme.set_material(0, matiere)
        actifs.save_loaded_asset(forme)


# Filet tendu : mailles de 5 cm en fil de 3 mm, cordes de 2 cm tous les 5 m [supposé]. Part de fil dans
# chaque point de l'image, calculée exactement : ni scintillement ni moiré, de près comme de loin.
MAILLES = """
float libre = 1;
float2 pas_fil[2] = { float2(.05, .003), float2(5, .02) };
for (int k = 0; k < 2; k++) {
  float2 p = UV / pas_fil[k].x, w = max(fwidth(p), 1e-4), a = p + w / 2, b = p - w / 2;
  float n = pas_fil[k].x / pas_fil[k].y;
  float2 part = (floor(a) + min(frac(a) * n, 1) - floor(b) - min(frac(b) * n, 1)) / (n * w);
  libre *= (1 - part.x) * (1 - part.y);
}
return saturate(1 - libre);
"""


def filet():
    m = Matiere("M_Filet")
    for cle, valeur in (("blend_mode", unreal.BlendMode.BLEND_TRANSLUCENT), ("shading_model", unreal.MaterialShadingModel.MSM_UNLIT),
                        ("used_with_instanced_static_meshes", True)):
        m.actif.set_editor_property(cle, valeur)
    mailles = m.code(MAILLES, 1, UV=m.noeud("TextureCoordinate"))
    matiere = m.finir(EMISSIVE_COLOR=m.noeud("Constant", r=0.01), OPACITY=mailles)
    mi = instance("Filet", matiere)
    graphe.update_material_instance(mi)
    actifs.save_loaded_asset(mi)


# Ciels peints sur un grand dôme, sans soleil ni nuages calculés : `d` est la direction du regard, `h` sa
# hauteur, `a` et `b` deux tailles de nuages. Le jeu coupe les nuages volumétriques.
CIELS = {
    "Couvert": (1.6, """
float n = saturate((a - .80) * 4 + (b - .82) * 2 + .5);
float3 c = lerp(float3(.50, .53, .57), float3(.86, .88, .90), n);
return lerp(float3(.80, .82, .84), c, smoothstep(0, .35, h)) * Force;"""),
    # Dégradé plus chaud vers le soleil, bancs de nuages éclairés par-dessous. Soleil : paramètre « Soleil ».
    "Soir": (0.8, """
float v = saturate(dot(normalize(float3(d.xy, .001)), normalize(float3(Soleil.xy, .001))) * .5 + .5); v *= v;
float3 bas = lerp(float3(.42, .40, .46), float3(1.05, .62, .32), v), haut = lerp(float3(.16, .24, .42), float3(.30, .33, .44), v);
float3 ciel = lerp(bas, haut, smoothstep(0, .55, h)) + float3(.6, .375, .19) * pow(saturate(dot(d, normalize(Soleil))), 24);
float n = smoothstep(.40, .75, saturate((a - .80) * 5 + (b - .82) * 3 + .42)) * smoothstep(.02, .18, h);
return lerp(ciel, lerp(float3(.38, .35, .42), float3(1, .66, .46), v), n * .75) * Force;"""),
    # Nuit : étoiles, quelques nuages et la lune, là d'où vient la lumière du jeu : hauteur 40 degrés, cap 30.
    "Nuit": (0.05, """
float3 lune = float3(-.663, -.383, .643);
float2 q = u * 45, k = floor(q);
float hasard = frac(sin(fmod(dot(k, float2(127.1, 311.7)), 6283.185)) * 43758.5453);
float etoile = step(.985, hasard) * saturate(1 - 7 * length(frac(q) - .5)) * smoothstep(.05, .4, h);
float n = smoothstep(.45, .8, saturate((a - .80) * 5 + (b - .82) * 3 + .4));
float3 c = lerp(float3(.24, .30, .48), float3(.07, .10, .22), smoothstep(0, .6, h)) + 4 * etoile * (1 - n);
c = lerp(c, float3(.16, .19, .30), n * .6) + float3(.25, .30, .42) * pow(saturate(dot(d, lune)), 60);
return lerp(c, float3(9, 9, 8.4), smoothstep(.99985, .9999, dot(d, lune))) * Force;"""),
}


def ciel(nom, images):
    force, peinture = CIELS[nom]
    m = Matiere(f"M_Ciel{nom}")
    m.actif.set_editor_property("shading_model", unreal.MaterialShadingModel.MSM_UNLIT)
    m.actif.set_editor_property("two_sided", True)
    m.actif.set_editor_property("is_sky", True)
    nuages = m.noeud("TextureObject", texture=images["Beton"]["Matiere"], sampler_type=unreal.MaterialSamplerType.SAMPLERTYPE_MASKS)
    # Vers le soleil : hauteur 15 degrés, cap 38 [Supposé]. Le jeu y écrira celui de l'ambiance.
    m.finir(EMISSIVE_COLOR=m.code("""float3 d = normalize(P - Oeil); float h = saturate(d.z); float2 u = d.xy / (h + .22);
float a = Texture2DSampleLevel(Nuages, NuagesSampler, u * .09 + .13, 4).g, b = Texture2DSampleLevel(Nuages, NuagesSampler, u.yx * .23 + .41, 3).g;"""
        + peinture, 3, P=m.noeud("WorldPosition"), Oeil=m.noeud("CameraPositionWS"), Nuages=nuages,
        Force=m.nombre("Force", force), Soleil=m.teinte("Soleil", (-0.761, -0.595, 0.259))))


def pluie():
    """Trait de pluie ou flocon : une tache douce, étirée par le jeu dans le sens de la chute."""
    m = Matiere("M_Pluie")
    m.actif.set_editor_property("shading_model", unreal.MaterialShadingModel.MSM_UNLIT)
    m.actif.set_editor_property("blend_mode", unreal.BlendMode.BLEND_TRANSLUCENT)
    m.actif.set_editor_property("two_sided", True)
    m.actif.set_editor_property("used_with_instanced_static_meshes", True)
    m.finir(EMISSIVE_COLOR=m.noeud("Multiply", m.teinte("Teinte", (0.92, 0.96, 1)), m.nombre("Clarte", 0.9)),
            OPACITY=m.code("return saturate(1.3 - 1.3 * length(2 * UV - 1)) * Force;", 1, UV=m.noeud("TextureCoordinate"), Force=m.nombre("Force", 0.35)))


# Vingt cases, une goutte au plus dans chacune. Une goutte naît, glisse un peu, s'efface, puis une autre vient
# ailleurs dans la case. Rend la place à lire dans l'image, et la clarté. Tailles et durées supposées.
GOUTTES = """
float2 cases = float2(5, 4), q = UV * cases, k = floor(q);
float decale = frac(sin(dot(k, float2(127.1, 311.7))) * 43758.5453), t = Temps / 7 + decale, age = frac(t);
float3 h = frac(sin(float3(dot(k, float2(269.5, 183.3)), dot(k, float2(113.5, 271.9)), dot(k, float2(246.1, 124.6))) + fmod(floor(t), 977) * float3(12.99, 78.23, 37.72)) * 43758.5453);
float2 forme = float2(cases.y * View.ViewSizeAndInvSize.x / (cases.x * View.ViewSizeAndInvSize.y), 1);
float rayon = lerp(.07, .17, h.z * h.z);
float2 ecart = (q - k - float2(lerp(.3, .7, h.x), lerp(.25, .6, h.y) + .15 * age * age)) * forme;
float r = length(ecart) / rayon;
float la = step(frac(h.z * 7.31 + decale), Mouille) * smoothstep(0, .03, age) * smoothstep(1, .8, age) * smoothstep(1, .8, r);
float2 lu = UV - la * 2.2 * ecart / (forme * cases);
return float3(clamp(lu, .002, .998), 1 - .35 * la * r * r);
"""


def gouttes():
    """Gouttes sur l'objectif : l'image, lue une seule fois, à une place déviée."""
    m = Matiere("M_Gouttes")
    n = m.noeud
    m.actif.set_editor_property("material_domain", unreal.MaterialDomain.MD_POST_PROCESS)
    vue = m.code(GOUTTES, 3, UV=n("ScreenPosition"), Mouille=m.nombre("Mouille", 0), Temps=m.nombre("Temps", 0))
    image = n("SceneTexture", n("ComponentMask", vue, r=True, g=True, b=False, a=False), scene_texture_id=unreal.SceneTextureId.PPI_POST_PROCESS_INPUT0)
    m.finir(EMISSIVE_COLOR=n("Multiply", n("ComponentMask", (image, "Color"), r=True, g=True, b=True, a=False),
                             n("ComponentMask", vue, r=False, g=False, b=True, a=False)))


def portique():
    """Portique de nuit : il éclaire par lui-même, à la clarté de l'ambiance de nuit [Supposé]."""
    m = Matiere("M_Portique")
    m.actif.set_editor_property("shading_model", unreal.MaterialShadingModel.MSM_UNLIT)
    m.actif.set_editor_property("used_with_instanced_static_meshes", True)
    m.finir(EMISSIVE_COLOR=m.noeud("Multiply", m.teinte("Teinte", (1, 0.25, 0)), m.nombre("Force", 0.4)))


def aplat(images):
    """Manga : deux teintes à bord net, sans relief ni reflet."""
    m = Matiere("M_Aplat", f"{DOSSIER}/Manga")
    n = m.noeud
    place = n("Add", n("Divide", n("TextureCoordinate"), const_b=9), n("PerInstanceRandom"))
    t = m.image("Taches", images["Beton"]["Matiere"], "Matiere", place)
    bord = n("Saturate", n("Multiply", n("Subtract", (t, "G"), const_b=0.80), const_b=40))
    m.actif.set_editor_property("used_with_instanced_static_meshes", True)
    return m.finir(BASE_COLOR=n("LinearInterpolate", m.teinte("Dessous"), m.teinte("Peinture"), bord),
                   ROUGHNESS=n("Constant", r=1), SPECULAR=n("Constant", r=0))


# Contours là où la profondeur ou l'orientation change d'un pixel à l'autre, et ombres en deux tons nets.
# Lecture au centre exact des pixels, sinon le trait ondule, et jamais hors de la vue : le tampon peut la dépasser.
# Le bord d'un objet se trace sur ce qui est derrière lui : un portique lointain, fin de deux pixels, garde sa couleur.
# Au loin, les traits s'effacent, et une bosse du sol n'en a pas. Ciel : trois bandes selon la hauteur, et le disque du soleil.
# L'orange des portiques reste vif même à l'ombre : on vole vers eux.
DESSIN = """
float2 T = View.BufferSizeAndInvSize.xy, U = (floor(ViewportUVToBufferUV(UV) * T) + .5) / T, pas[4] = { float2(1, 0), float2(-1, 0), float2(0, 1), float2(0, -1) };
float z = SceneTextureLookup(U, 1, false).r, pres = z, tourne = 0; float3 n = SceneTextureLookup(U, 8, false).rgb; float2 saut = 0; float bosse = 0;
for (int i = 0; i < 4; i++) {
  float2 u = clamp(U + pas[i] / T, View.BufferBilinearUVMinMax.xy, View.BufferBilinearUVMinMax.zw);
  float zu = SceneTextureLookup(u, 1, false).r; float3 nu = SceneTextureLookup(u, 8, false).rgb;
  bosse = max(bosse, step(zu * 1.01, z) * step(.9, min(n.z, nu.z)) * step(2500, zu));
  saut[i / 2] += 1 / zu - 1 / z;
  pres = min(pres, zu);
  tourne = max(tourne, (1 - dot(n, nu)) * step(abs(z / zu - 1), .03));
}
float ciel = step(200000, z);
float trait = max(step(.03, max(saut.x, saut.y) * z) * saturate(1.25 - pres / 5000) * (1 - bosse), step(.35, tourne) * (1 - ciel) * saturate(1.25 - z / 4000));
float3 c = Vue.rgb, b = max(Base.rgb, .02), gris = float3(.3, .59, .11);
float r = dot(c, gris) / max(sqrt(dot(b, gris)), .12);
float niveau = .62 + .2 * smoothstep(Seuil - .24, Seuil - .16, r) + .18 * smoothstep(Seuil - .05, Seuil + .05, r);
niveau = lerp(niveau, 1, step(.5, b.r) * step(.1, b.g) * step(b.b, .04));
float3 plat = sqrt(b) * niveau;
plat = lerp(plat * Ombre, plat, saturate((niveau - .62) / .38));
float haut = -Vers.z;
float3 fond = lerp(lerp(CielBas, CielMilieu, smoothstep(.118, .122, haut)), CielHaut, smoothstep(.318, .322, haut));
fond = lerp(fond, 1, step(.9992, dot(-Vers, ResolvedView.AtmosphereLightDirection[0].xyz)));
return lerp(lerp(lerp(plat, c, saturate(z / 90000) * .7), fond, ciel), Encre, trait);
"""


def brut(teinte):
    """Couleur telle qu'affichée : le matériau d'encre passe après la mise au ton."""
    return tuple(int(teinte[i:i + 2], 16) / 255 for i in (0, 2, 4))


def encre():
    """Manga : matériau posé sur toute l'image, qui dessine les traits."""
    m = Matiere("M_Encre", f"{DOSSIER}/Manga")
    m.actif.set_editor_property("material_domain", unreal.MaterialDomain.MD_POST_PROCESS)
    sorte = unreal.SceneTextureId

    def lue(quoi):
        return (m.noeud("SceneTexture", scene_texture_id=quoi), "Color")

    # Profondeur et orientation ne servent qu'à rendre ces deux lectures possibles dans le code.
    m.finir(EMISSIVE_COLOR=m.code(
        DESSIN, 3, UV=m.noeud("ScreenPosition"), Vue=lue(sorte.PPI_POST_PROCESS_INPUT0), Base=lue(sorte.PPI_BASE_COLOR),
        Loin=lue(sorte.PPI_SCENE_DEPTH), Sens=lue(sorte.PPI_WORLD_NORMAL), Seuil=m.nombre("Seuil", 0.78),
        Vers=m.noeud("CameraVectorWS"), CielBas=m.teinte("CielBas", brut("d8f1fb")), CielMilieu=m.teinte("CielMilieu", brut("8fd0f5")), CielHaut=m.teinte("CielHaut", brut("4d9fe6")),
        Encre=m.teinte("Encre", brut(ENCRE)), Ombre=m.teinte("Ombre", (0.82, 0.88, 1.12))))


toutes = {nom: images(nom) for nom in IMAGES}
base = surface(toutes)
for nom, s in SURFACES.items():
    mi = instance(nom, base)
    for suffixe, image in zip(("", "Autre"), s["images"]):
        for sorte, texture in toutes[image].items():
            graphe.set_material_instance_texture_parameter_value(mi, sorte + suffixe, texture)
    monde = s.get("monde", False)
    for cle, valeur in (("Taille", s["tailles"][0]), ("TailleAutre", s["tailles"][1]), ("Decalage", 0 if monde else 1),
                        ("Melange", s["part"]), ("Salete", s.get("salete", 0)), ("Nuance", s.get("nuance", 0))):
        graphe.set_material_instance_scalar_parameter_value(mi, cle, valeur)
    graphe.set_material_instance_static_switch_parameter_value(mi, "Monde", monde)
    graphe.set_material_instance_vector_parameter_value(mi, "Teinte", unreal.LinearColor(*s["teinte"], 1))
    graphe.update_material_instance(mi)
    actifs.save_loaded_asset(mi)
sol_loin(toutes, "Sol", "M_SolLoin")
sol_loin(toutes, "SousBois", "M_SousBoisLoin")
for nom in OBJETS:
    une_fois([f"SM_{nom}", f"MI_{nom}", *(f"T_{nom}_{s}" for s in ("Couleur", "Relief", "Matiere"))],
             [f"modeles/{OBJETS[nom][0]}/**"], objet, nom, *OBJETS[nom])
for nom in CIELS:
    ciel(nom, toutes)
for essence, *teintes in {a[0]: a for a in ARBRES.values()}.values():
    une_fois([f"M_Feuilles_{essence}", f"T_Feuilles_{essence}"], [f"arbres/T_Feuilles_{essence}.png"], feuilles, essence, *teintes)
for nom in ARBRES:
    une_fois([f"SM_Arbre_{nom}", f"SM_Ombre_{nom}"], [f"arbres/Arbre_{nom}_*.obj", f"arbres/Ombre_{nom}.obj"], arbre, nom, ARBRES[nom][0])
une_fois(["M_Lisiere", "T_Lisiere", *(f"SM_Lisiere_{nom}" for nom in ARBRES)], ["arbres/T_Lisiere.png", "arbres/Lisiere_*.obj"], lisiere, *ARBRES)
pluie()
gouttes()
portique()
filet()
plat = aplat(toutes)
for nom, (peinture, dessous) in MANGA.items():
    mi = instance(nom, plat, f"{DOSSIER}/Manga")
    for cle, teinte in (("Peinture", peinture), ("Dessous", dessous)):
        graphe.set_material_instance_vector_parameter_value(mi, cle, unreal.LinearColor(*couleur(teinte), 1))
    graphe.update_material_instance(mi)
    actifs.save_loaded_asset(mi)
encre()
actifs.delete_directory(f"{DOSSIER}/Import")
# Un seul modèle avec Nanite coûte des millisecondes d'ombres, même dans une scène presque vide.
for chemin in actifs.list_assets(DOSSIER):
    forme = unreal.load_asset(chemin)
    # Un décor sauté garde les matières refaites sous le même nom.
    if isinstance(forme, unreal.StaticMesh) and any(m.material_interface is None for m in forme.static_materials):
        raise RuntimeError(f"matière perdue : {chemin}")
    if isinstance(forme, unreal.MaterialInstanceConstant) and forme.get_editor_property("parent") is None:
        raise RuntimeError(f"matière sans modèle : {chemin}")
    if isinstance(forme, unreal.StaticMesh) and forme.get_editor_property("nanite_settings").get_editor_property("enabled"):
        raise RuntimeError(f"Nanite actif : {chemin}")
unreal.log("DRONESIM_DECORS " + " ".join([*SURFACES, "SolLoin", "SousBoisLoin", *OBJETS, *CIELS, *ARBRES, "Pluie", "Gouttes", "Portique", "Filet", "Manga"]))
