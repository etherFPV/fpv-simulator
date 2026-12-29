"""Décors que le jeu charge, un chemin d'Unreal par ligne. Leur nom est du texte dans le code : Unreal
ne voit pas que le jeu les utilise. Un décor créé mais non relié n'est ainsi pas empaqueté.
Usage : decors-du-jeu.py DOSSIER_DECOR   (échoue si un décor manque, ou si le code en nomme autrement)"""
import pathlib, re, sys

racine = pathlib.Path(__file__).resolve().parent.parent
code = "\n".join(f.read_text() for f in sorted(racine.glob("Plugins/*/Source/**/*.cpp")))
# Tables `FLook` de DroneGeneratedMap.cpp : nom, couleur, puis `true` pour un modèle. D'autres tables, comme
# celle des mondes, commencent aussi par un nom et une couleur, sans décor.
aspects = re.findall(r'\{ TEXT\("(\w+)"\), FLinearColor\([^)]*\)(, true)?', "".join(re.findall(r"^const FLook \w.*?;$", code, re.M | re.S)))
# Surfaces peintes en manga par decors.py ; pour les autres, le jeu garde l'image ordinaire.
manga = re.findall(r'"(\w+)": \(', re.search(r"^MANGA = \{.*?^\}", (racine / "scripts/decors.py").read_text(), re.M | re.S)[0])
noms = {("SM_" if modele else "MI_") + nom for nom, modele in aspects}
noms |= {"Manga/MI_" + nom for nom, modele in aspects if not modele and nom in manga}
for chemin in set(re.findall(r'"/Game/Decor/([^"]*)"', code)) - {"SM_%s", "MI_%s", "Manga/MI_%s"}:
    if not re.fullmatch(r"[\w/]+(\.\w+)?", chemin):
        sys.exit(f"nom de décor non reconnu dans le code : {chemin}")
    noms.add(chemin.split(".")[0])
if not aspects:
    sys.exit("aucun décor trouvé dans le code")
for nom in sorted(noms):
    if not (pathlib.Path(sys.argv[1]) / f"{nom}.uasset").is_file():
        sys.exit(f"décor absent : {nom}, lancer scripts/decors.sh")
    print(f"/Game/Decor/{nom}")
