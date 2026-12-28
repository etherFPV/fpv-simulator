#!/usr/bin/env python3
"""Essaie sans Unreal le tri de scripts/decors.py : quels décors sont refaits, lesquels sont gardés."""
import ast, json, os, pathlib, sys, tempfile
from unittest.mock import MagicMock

SCRIPT = pathlib.Path(__file__).with_name("decors.py").read_text(encoding="utf-8")
with tempfile.TemporaryDirectory() as dossier:
    racine = pathlib.Path(dossier)
    source, decor = racine / "travail/decors", racine / "Content/Decor"
    for d in (source, decor, racine / "scripts"):
        d.mkdir(parents=True)
    faits = []

    def charger(script=SCRIPT):
        """Le haut de decors.py, jusqu'à la première fabrique, comme à un nouveau lancement."""
        (racine / "scripts/decors.py").write_text(script, encoding="utf-8")
        unreal = sys.modules["unreal"] = MagicMock()
        unreal.EditorAssetLibrary.does_asset_exist.side_effect = lambda c: (decor / (c.rsplit("/", 1)[1] + ".uasset")).exists()
        os.environ["DRONE_DECORS"] = str(source)
        corps = ast.parse(script).body
        fin = next(i for i, n in enumerate(corps) if getattr(n, "name", "") == "images")
        haut = {}
        exec(compile(ast.Module(corps[:fin], []), "decors.py", "exec"), haut)
        return haut["une_fois"]

    def image_importee(nom, panne=None):
        """Même nom que la vraie : c'est le code de la vraie qui compte dans l'empreinte."""
        faits.append(nom)
        if panne != "muette":
            (decor / f"{nom}.uasset").write_bytes(os.urandom(8))
        if panne == "arrêt":
            raise KeyboardInterrupt

    def passe(contenu, panne=None, script=SCRIPT):
        """Rend 1 si le décor est refait, 0 s'il est sauté."""
        (source / "T.jpg").write_text(contenu)
        faits.clear()

        def image(nom):
            image_importee(nom, panne)

        image.__name__ = "image_importee"
        try:
            charger(script)(["T"], ["T.jpg"], image, "T")
        except (KeyboardInterrupt, RuntimeError):
            assert panne, "échec inattendu"
        else:
            assert panne is None, f"panne « {panne} » non vue"
        return len(faits)

    assert passe("A") == 1 and passe("A") == 0, "un décor inchangé est sauté"
    assert passe("B") == 1, "source modifiée"
    assert passe("B", script=SCRIPT.replace("reglage.TC_MASKS", "reglage.TC_DEFAULT")) == 1, "réglage modifié"
    assert passe("A") == 1 and passe("B", "arrêt") == 1 and passe("A") == 1, "import arrêté, puis ancienne source remise"
    assert passe("B", "muette") == 1 and passe("B") == 1, "import raté sans erreur"
    (decor / "T.uasset").unlink()
    assert passe("B") == 1 and passe("B") == 0, "décor effacé"
    assert list(json.loads((decor / "imports.json").read_text())) == ["T"]
