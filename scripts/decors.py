"""Crée les matériaux des cartes dans /Game/Decor. Lancé dans Unreal par scripts/decors.sh."""
import os

import unreal

DOSSIER = "/Game/Decor"
SOURCE = os.environ["DRONE_DECORS"]
# Taille du motif en mètres, décalage propre à chaque pièce, teinte, autre surface mêlée par taches.
SURFACES = {
    "Beton": (2.0, 1.0, (0.85, 0.85, 0.85), "Enduit", 0.0),
    "Enduit": (1.85, 1.0, (0.9, 0.9, 0.88), "Beton", 0.75),
    # Le sol est fait de tuiles jointives : un décalage montrerait les joints. 64 m = 32 motifs.
    "Sol": (2.0, 0.0, (0.42, 0.42, 0.36), "Beton", 0.35),
}
# Moyenne du canal vert de l'image de matière du béton [Mesuré].
MILIEU = 0.824
outils = unreal.AssetToolsHelpers.get_asset_tools()
graphe = unreal.MaterialEditingLibrary
actifs = unreal.EditorAssetLibrary


def images(nom):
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
    # Coordonnées propres au modèle : ni échelle, ni décalage, ni taches.
    for cle, valeur in (("Taille", 1.0), ("Decalage", 0.0), ("Melange", 0.0)):
        graphe.set_material_instance_scalar_parameter_value(mi, cle, valeur)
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


def instance(nom, base):
    chemin = f"{DOSSIER}/MI_{nom}"
    if actifs.does_asset_exist(chemin):
        actifs.delete_asset(chemin)
    mi = outils.create_asset(f"MI_{nom}", DOSSIER, unreal.MaterialInstanceConstant, unreal.MaterialInstanceConstantFactoryNew())
    graphe.set_material_instance_parent(mi, base)
    return mi


def materiau(modele):
    chemin = f"{DOSSIER}/M_Surface"
    if actifs.does_asset_exist(chemin):
        actifs.delete_asset(chemin)
    m = outils.create_asset("M_Surface", DOSSIER, unreal.Material, unreal.MaterialFactoryNew())

    def noeud(sorte, x, y, **champs):
        n = graphe.create_material_expression(m, getattr(unreal, "MaterialExpression" + sorte), x, y)
        for cle, valeur in champs.items():
            n.set_editor_property(cle, valeur)
        return n

    def lier(a, sortie, b, entree):
        if not graphe.connect_material_expressions(a, sortie, b, entree):
            raise RuntimeError(f"liaison refusée : {a.get_name()} vers {b.get_name()}.{entree}")

    def rendre(a, sortie, propriete):
        if not graphe.connect_material_property(a, sortie, getattr(unreal.MaterialProperty, propriete)):
            raise RuntimeError(f"sortie refusée : {propriete}")

    # Coordonnées en mètres / taille du motif, plus un décalage tiré pour chaque pièce posée.
    metres = noeud("TextureCoordinate", -1300, 0)
    taille = noeud("ScalarParameter", -1300, 150, parameter_name="Taille", default_value=2.0)
    motif = noeud("Divide", -1100, 0)
    lier(metres, "", motif, "A")
    lier(taille, "", motif, "B")
    hasard = noeud("PerInstanceRandom", -1300, 300)
    decalage = noeud("ScalarParameter", -1300, 400, parameter_name="Decalage", default_value=1.0)
    ecart = noeud("Multiply", -1100, 300)
    lier(hasard, "", ecart, "A")
    lier(decalage, "", ecart, "B")
    place = noeud("Add", -900, 0)
    lier(motif, "", place, "A")
    lier(ecart, "", place, "B")

    lecture_masque = unreal.MaterialSamplerType.SAMPLERTYPE_MASKS

    def image(sorte, y, lecture):
        n = noeud("TextureSampleParameter2D", -650, y, parameter_name=sorte, texture=modele[sorte], sampler_type=lecture)
        lier(place, "", n, "UVs")
        return n

    lecture = unreal.MaterialSamplerType
    # Taches de plusieurs mètres : elles cachent la répétition de l'image. Le masque vient du béton,
    # lu sept fois plus grand, dont les deux moitiés claire et sombre se séparent autour de sa moyenne.
    loin = noeud("Multiply", -900, 900, const_b=0.143)
    lier(place, "", loin, "A")
    tache = noeud("TextureSampleParameter2D", -650, 900, parameter_name="Taches", texture=modele["Matiere"], sampler_type=lecture_masque)
    lier(loin, "", tache, "UVs")
    milieu = noeud("ScalarParameter", -650, 1150, parameter_name="Milieu", default_value=0.5)
    centre = noeud("Subtract", -450, 900)
    lier(tache, "G", centre, "A")
    lier(milieu, "", centre, "B")
    contraste = noeud("Multiply", -350, 900, const_b=14.0)
    lier(centre, "", contraste, "A")
    demi = noeud("Add", -250, 900, const_b=0.5)
    lier(contraste, "", demi, "A")
    borne = noeud("Saturate", -150, 900)
    lier(demi, "", borne, "")
    force = noeud("ScalarParameter", -350, 1150, parameter_name="Melange", default_value=0.0)
    masque = noeud("Multiply", -50, 900)
    lier(borne, "", masque, "A")
    lier(force, "", masque, "B")

    couleur = image("Couleur", 0, lecture.SAMPLERTYPE_COLOR)
    relief = image("Relief", 300, lecture.SAMPLERTYPE_NORMAL)
    matiere = image("Matiere", 600, lecture.SAMPLERTYPE_MASKS)
    teinte = noeud("VectorParameter", -650, -250, parameter_name="Teinte", default_value=unreal.LinearColor(1, 1, 1, 1))
    peint = noeud("Multiply", -350, 0)
    autre = noeud("TextureSampleParameter2D", -650, -550, parameter_name="Autre", texture=modele["Couleur"], sampler_type=lecture.SAMPLERTYPE_COLOR)
    lier(place, "", autre, "UVs")
    mele = noeud("LinearInterpolate", -450, -100)
    lier(couleur, "RGB", mele, "A")
    lier(autre, "RGB", mele, "B")
    lier(masque, "", mele, "Alpha")
    lier(mele, "", peint, "A")
    lier(teinte, "", peint, "B")
    rendre(peint, "", "MP_BASE_COLOR")
    rendre(relief, "RGB", "MP_NORMAL")
    rendre(matiere, "R", "MP_AMBIENT_OCCLUSION")
    rendre(matiere, "G", "MP_ROUGHNESS")
    rendre(matiere, "B", "MP_METALLIC")
    m.set_editor_property("used_with_instanced_static_meshes", True)
    graphe.recompile_material(m)
    actifs.save_loaded_asset(m)
    return m


toutes = {nom: images(nom) for nom in SURFACES}
base = materiau(toutes["Beton"])
for nom, (taille, decalage, teinte, autre, melange) in SURFACES.items():
    mi = instance(nom, base)
    for sorte, image in toutes[nom].items():
        graphe.set_material_instance_texture_parameter_value(mi, sorte, image)
    graphe.set_material_instance_texture_parameter_value(mi, "Autre", toutes[autre]["Couleur"])
    graphe.set_material_instance_scalar_parameter_value(mi, "Melange", melange)
    graphe.set_material_instance_scalar_parameter_value(mi, "Milieu", MILIEU)
    graphe.set_material_instance_scalar_parameter_value(mi, "Taille", taille)
    graphe.set_material_instance_scalar_parameter_value(mi, "Decalage", decalage)
    graphe.set_material_instance_vector_parameter_value(mi, "Teinte", unreal.LinearColor(*teinte, 1))
    graphe.update_material_instance(mi)
    actifs.save_loaded_asset(mi)
for nom in OBJETS:
    objet(nom, base)
actifs.delete_directory(f"{DOSSIER}/Import")
unreal.log("DRONESIM_DECORS " + " ".join([*toutes, *OBJETS]))
