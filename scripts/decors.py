"""Crée les matériaux des cartes dans /Game/Decor. Lancé dans Unreal par scripts/decors.sh."""
import os

import unreal

DOSSIER = "/Game/Decor"
SOURCE = os.environ["DRONE_DECORS"]
# Images prises chez Poly Haven, voir decors.liste.
IMAGES = ("Beton", "Mur", "Enduit", "Crepi", "Brique", "Sol", "Pre", "Ecorce")
# Deux images mêlées par taches : la seconde, sa part, la taille de chaque motif en mètres, la teinte.
# « salete » : coulures sous le haut de la pièce et terre à son pied. « nuance » : écart de clarté d'une
# pièce à l'autre. « monde » : le sol est fait de tuiles jointives, tout décalage montrerait les joints.
# Réglé à l'œil sur des images du jeu.
SURFACES = {
    "Beton": dict(images=("Mur", "Beton"), part=0.35, tailles=(2.7, 2.0), teinte=(0.72, 0.73, 0.75), salete=0.5, nuance=1),
    "Enduit": dict(images=("Enduit", "Crepi"), part=0.85, tailles=(1.85, 3.2), teinte=(0.80, 0.79, 0.75), salete=1, nuance=1),
    "Brique": dict(images=("Brique", "Enduit"), part=0.6, tailles=(2.0, 1.85), teinte=(0.8, 0.76, 0.7), salete=1, nuance=1),
    "Sol": dict(images=("Pre", "Sol"), part=0.6, tailles=(2.0, 2.0), teinte=(0.95, 1.05, 0.8), monde=True),
    "Bois": dict(images=("Ecorce", "Ecorce"), part=0, tailles=(2.0, 2.0), teinte=(0.9, 0.85, 0.8), nuance=1),
}
# Style manga, palette « été » : peinture claire et peinture dessous, là où elle s'écaille.
MANGA = {
    "Sol": ("86c06a", "a5d37c"), "Beton": ("c9ccd6", "b7bccb"), "Enduit": ("f6e3bd", "efc99a"),
    "Brique": ("e98a6d", "f2a98a"), "Bois": ("9a6b4f", "87593f"), "FutRouge": ("e23b3b", "e23b3b"),
    "FutBleu": ("2f7fd6", "2f7fd6"), "Pneu": ("33343f", "33343f"), "Tuyau": ("d9572f", "b9441f"),
}
ENCRE = "20243a"
# Moyenne du canal vert de l'image de matière du béton [Mesuré].
MILIEU = 0.824
outils = unreal.AssetToolsHelpers.get_asset_tools()
graphe = unreal.MaterialEditingLibrary
actifs = unreal.EditorAssetLibrary


def images(nom):
    """Les trois images d'une surface, importées et réglées."""
    resultat = {}
    for sorte in ("Couleur", "Relief", "Matiere"):
        importer(f"{SOURCE}/T_{nom}_{sorte}.jpg", DOSSIER)
        resultat[sorte] = unreal.load_asset(f"{DOSSIER}/T_{nom}_{sorte}")
        regler(resultat[sorte], sorte)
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


def regler(image, sorte, vert_inverse=False):
    reglage = unreal.TextureCompressionSettings
    image.set_editor_property("srgb", sorte == "Couleur")
    image.set_editor_property("compression_settings", {
        "Couleur": reglage.TC_DEFAULT, "Relief": reglage.TC_NORMALMAP, "Matiere": reglage.TC_MASKS}[sorte])
    image.set_editor_property("flip_green_channel", vert_inverse)
    actifs.save_loaded_asset(image)


def objet(nom, base):
    modele, maillage, prefixe, taille, centre = OBJETS[nom]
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


def surface(images):
    m = Matiere("M_Surface")
    n, beton = m.noeud, images["Beton"]
    metres = n("TextureCoordinate")
    ecart = n("Multiply", n("PerInstanceRandom"), m.nombre("Decalage", 1))
    # Un modèle 3D a une seule image, sans tache ni saleté : une version à part, bien moins chère.
    def selon(simple, riche):
        return n("StaticSwitchParameter", simple, riche, parameter_name="Modele", default_value=False)

    place = n("Add", n("Divide", metres, m.nombre("Taille", 2)), ecart)
    place_autre = n("Add", n("Divide", metres, m.nombre("TailleAutre", 2)), ecart)
    seule = {s: m.image(s, beton[s], s, place) for s in ("Couleur", "Relief", "Matiere")}
    autre = {s: m.image(s + "Autre", beton[s], s, place_autre) for s in seule}

    milieu = m.nombre("Milieu", MILIEU)

    def tache(lieu, largeur, contraste):
        """Taches de plusieurs mètres, de 0 à 1 : l'image de matière du béton, lue très agrandie."""
        t = m.image("Taches", beton["Matiere"], "Matiere", n("Divide", lieu, const_b=largeur))
        return n("Saturate", n("Add", n("Multiply", n("Subtract", (t, "G"), milieu), const_b=contraste), const_b=0.5))

    # Sol : taches lues dans le monde, sur deux grilles tournées, pour ne montrer ni joints ni rangées.
    ici = m.code("return float4(dot(P.xy, float2(.8, .6)), dot(P.xy, float2(-.6, .8)), dot(P.xy, float2(.39, -.92)), dot(P.xy, float2(.92, .39))) / 100;", 4, P=n("WorldPosition"))
    un = n("ComponentMask", ici, r=True, g=True, b=False, a=False)
    deux = n("ComponentMask", ici, r=False, g=False, b=True, a=True)
    sol = n("Multiply", n("Add", tache(un, 19, 9), tache(deux, 47, 9)), const_b=0.5)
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
    return m.finir(
        BASE_COLOR=n("Multiply", selon((seule["Couleur"], "RGB"), peint), m.teinte("Teinte")),
        NORMAL=selon((seule["Relief"], "RGB"), meles["Relief"]),
        AMBIENT_OCCLUSION=canal("r"), ROUGHNESS=canal("g"), METALLIC=canal("b"))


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
# Lecture au centre exact des pixels, sinon le trait ondule. Au loin, les traits s'effacent.
DESSIN = """
float2 T = View.BufferSizeAndInvSize.xy, U = (floor(UV * T) + .5) / T, pas[4] = { float2(1, 0), float2(-1, 0), float2(0, 1), float2(0, -1) };
float z = SceneTextureLookup(U, 1, false).r; float3 n = SceneTextureLookup(U, 8, false).rgb; float tourne = 0; float2 saut = 0;
for (int i = 0; i < 4; i++) {
  float2 u = U + pas[i] / T;
  saut[i / 2] += 1 / SceneTextureLookup(u, 1, false).r - 1 / z;
  tourne = max(tourne, 1 - dot(n, SceneTextureLookup(u, 8, false).rgb));
}
float ciel = step(200000, z);
float trait = saturate(step(.03, max(abs(saut.x), abs(saut.y)) * z) + step(.35, tourne)) * (1 - ciel) * saturate(1.25 - z / 16000);
float3 c = Vue.rgb, b = max(Base.rgb, .02), gris = float3(.3, .59, .11);
float r = dot(c, gris) / max(sqrt(dot(b, gris)), .12);
float niveau = .62 + .2 * smoothstep(Seuil - .24, Seuil - .16, r) + .18 * smoothstep(Seuil - .05, Seuil + .05, r);
float3 plat = sqrt(b) * niveau;
plat = lerp(plat * Ombre, plat, saturate((niveau - .62) / .38));
float g = dot(c, gris);
float3 fond = saturate(c * (floor(g * 7 + .5) / 7 / max(g, .01)) * 1.12);
return lerp(lerp(lerp(plat, c, saturate(z / 90000) * .7), fond, ciel), Encre, trait);
"""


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
        Encre=m.teinte("Encre", tuple(int(ENCRE[i:i + 2], 16) / 255 for i in (0, 2, 4))), Ombre=m.teinte("Ombre", (0.82, 0.88, 1.12))))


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
for nom in OBJETS:
    objet(nom, base)
for nom in CIELS:
    ciel(nom, toutes)
plat = aplat(toutes)
for nom, (peinture, dessous) in MANGA.items():
    mi = instance(nom, plat, f"{DOSSIER}/Manga")
    for cle, teinte in (("Peinture", peinture), ("Dessous", dessous)):
        graphe.set_material_instance_vector_parameter_value(mi, cle, unreal.LinearColor(*couleur(teinte), 1))
    graphe.update_material_instance(mi)
    actifs.save_loaded_asset(mi)
encre()
actifs.delete_directory(f"{DOSSIER}/Import")
unreal.log("DRONESIM_DECORS " + " ".join([*SURFACES, *OBJETS, *CIELS, "Manga"]))
