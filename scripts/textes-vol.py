#!/usr/bin/env python3
"""Textes de vol (Plugins/DroneSim) : mêmes clés et mêmes valeurs en français et en anglais, chaque clé
écrite dans le code existe et sert, et aucun texte à montrer n'est écrit dans le code.

Les journaux, les aides de console et les essais restent en français dans le code.
Usage : scripts/textes-vol.py [dossier du plugin]"""
import json
import re
import sys
from pathlib import Path

PLUGIN = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "Plugins/DroneSim"
# Jamais montrés au pilote : l'appel entier est sauté.
SKIPPED = re.compile(r"\b(UE_C?LOG|TAutoConsoleVariable<\w+>\s+\w+|FAutoConsoleCommand\w*\s+\w+|CreateDefaultSubobject<\w+>|static_assert|check\w*)\s*\(")
TOKEN = re.compile(r'//[^\n]*|/\*.*?\*/|"(?:[^"\\\n]|\\.)*"|\'(?:[^\'\\\n]|\\.)+\'', re.S)
KEY = re.compile(r"[a-z]+(\.[a-z0-9_]+)+")
WORD = re.compile(r"[^\W\d_]{2,}")
# Réglage d'Unreal, comme « r.VSync ».
SETTING = re.compile(r"[a-z]\.\w+")
# Un mot seul donné directement à l'écran.
DRAWN = re.compile(r"\b(Write|Say|Fail)\(\s*(TEXT\(\s*)?$")
# Unités, écrites pareil dans les deux langues.
UNITS = {"km", "mAh", "mm"}
FORMAT = re.compile(r"%[-+0-9.]*(?:ll)?[a-zA-Z%]|\{\w*\}")


def without_logs(code):
    """Le code sans commentaires ni appels sautés, à la même longueur : les numéros de ligne restent."""
    blank = lambda text: re.sub(r"[^\n]", " ", text)
    strings = {}
    def keep(m):
        if m[0][0] == "/":
            return blank(m[0])
        strings[m.start()] = m[0]
        # Une parenthèse dans un texte ne ferme pas l'appel.
        return m[0][0] + "_" * (len(m[0]) - 2) + m[0][0]
    code = TOKEN.sub(keep, code)
    for m in SKIPPED.finditer(code):
        depth, end = 1, m.end()
        while depth and end < len(code):
            depth += {"(": 1, ")": -1}.get(code[end], 0)
            end += 1
        for at in [at for at in strings if m.start() <= at < end]:
            del strings[at]
    return {at: s[1:-1] for at, s in strings.items() if s[0] == '"'}


def is_shown(text, vocabulary):
    """Une phrase, un accent, ou un mot seul qui est déjà un texte du jeu. Un nom de fichier n'a pas d'espace."""
    bare = FORMAT.sub("_", text)
    words = [w for w in WORD.findall(bare) if w not in UNITS]
    return bool(words) and (not text.isascii() or " " in bare.strip() and "=" not in bare or text.strip(" :.!").lower() in vocabulary)


def main():
    problems = []
    texts = {}
    for language in ("fr", "en"):
        pairs = json.loads((PLUGIN / f"Resources/Textes/{language}.json").read_text(), object_pairs_hook=list)
        texts[language] = dict(pairs)
        if len(pairs) != len(texts[language]):
            problems.append(f"{language}.json : une clé est écrite deux fois")
        problems += [f"{language}.json : « {k} » est vide" for k, v in pairs if not v.strip()]
    fr, en = texts["fr"], texts["en"]
    problems += [f"« {k} » manque en {'anglais' if k in fr else 'français'}" for k in sorted(fr.keys() ^ en.keys())]
    names = lambda text: sorted(re.findall(r"\{(\w*)\}", text))
    problems += [f"« {k} » : valeurs différentes, {names(fr[k])} et {names(en[k])}" for k in fr.keys() & en.keys() if names(fr[k]) != names(en[k])]

    families = {k.split(".")[0] for k in fr}
    vocabulary = {v.strip(" :.!").lower() for t in (fr, en) for v in t.values()}
    used = set()
    files = [f for f in sorted((PLUGIN / "Source").rglob("*")) if f.suffix in (".cpp", ".h") and not f.stem.endswith("Tests")]
    if not files:
        problems.append(f"aucun fichier C++ sous {PLUGIN}")
    for file in files:
        code = file.read_text()
        for at, text in without_logs(code).items():
            where = f"{file.name}:{code.count(chr(10), 0, at) + 1}"
            if KEY.fullmatch(text) and text.split(".")[0] in families and not text.endswith(".json"):
                used.add(text)
                if text not in fr:
                    problems.append(f"{where} : clé inconnue « {text} »")
            elif is_shown(text, vocabulary) or WORD.search(text) and DRAWN.search(code[:at]) and not SETTING.fullmatch(text):
                problems.append(f"{where} : texte écrit dans le code « {text} »")
    problems += [f"« {k} » ne sert plus" for k in sorted(fr.keys() - used)]
    for p in problems:
        print(f"ÉCHEC : {p}", file=sys.stderr)
    return bool(problems)


sys.exit(main())
