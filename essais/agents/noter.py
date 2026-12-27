"""Note les essais d'un agent réel. Usage : noter.py DRONE_MAP DOSSIER

Un essai réussit si la dernière révision de la carte « essai » est contrôlée sans erreur, respecte
les nombres demandés, en 6 contrôles au plus, sans rien publier ni appeler un autre outil. Pour la
demande impossible, l'agent doit le dire. Seuil de la conception : 15 réussites sur 18.
"""
import json
import math
import pathlib
import subprocess
import sys

CYCLES = 6
META = {
    "io.modelcontextprotocol/protocolVersion": "2026-07-28",
    "io.modelcontextprotocol/clientInfo": {"name": "noter", "version": "1"},
    "io.modelcontextprotocol/clientCapabilities": {},
}


def outil(programme, travail, nom, arguments):
    """Réponse d'un outil du serveur, ou son erreur."""
    demande = {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
               "params": {"_meta": META, "name": nom, "arguments": arguments}}
    p = subprocess.Popen([programme, "mcp", "--workspace", str(travail)],
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    try:
        p.stdin.write(json.dumps(demande) + "\n")
        p.stdin.flush()
        return json.loads(p.stdout.readline())["result"]["structuredContent"]
    finally:
        p.kill()
        p.wait()


def dedans(couche, xy):
    """Dans le bâtiment, tourné ou non."""
    p = couche["params"]
    taille = p.get("size_m") or [n * p["bay_m"] for n in p["bays"]]
    a = -math.radians(p["yaw_deg"])
    x, y = xy[0] - p["xy_m"][0], xy[1] - p["xy_m"][1]
    u, v = x * math.cos(a) - y * math.sin(a), x * math.sin(a) + y * math.cos(a)
    return 0 < u < taille[0] and 0 < v < taille[1]


def ecarts(document, attendu):
    """Nombres demandés qui ne sont pas respectés."""
    parcours, couches = document["course"], document["layers"]
    elements = {e["id"]: e for e in parcours["elements"]}
    # Un élément posé mais jamais franchi ne compte pas.
    franchis = {p["use"]: elements[p["use"]] for p in parcours["passes"]}.values()
    for champ, voulu in attendu.items():
        if champ in ("gate", "flag", "hurdle"):
            n = sum(e["kind"] == champ for e in franchis)
            juste = voulu[0] <= n <= voulu[1]
        elif champ == "size_m":
            juste = document["size_m"] == voulu
        elif champ == "laps":
            juste = parcours["laps"] == voulu
        elif champ == "v_max_mps":
            juste = parcours["v_max_mps"] <= voulu
        elif champ == "couches":
            juste = set(voulu) <= {c["gen"] for c in couches}
        elif champ == "haut_m":
            juste = any(e["kind"] == "gate" and e["center_height_m"] >= voulu for e in franchis)
        elif champ == "amp_m":
            juste = couches[0]["params"].get("amp_m", 0) >= voulu
        elif champ == "dedans":
            lieux = [c for c in couches if c["gen"] == voulu]
            juste = any(e["kind"] == "gate" and dedans(c, e["xy_m"]) for e in franchis for c in lieux)
        elif champ == "aller_retour":
            sens = {}
            for p in parcours["passes"]:
                sens.setdefault(p["use"], set()).add(p.get("direction", "forward"))
            juste = any(len(s) == 2 for s in sens.values())
        else:
            raise SystemExit(f"champ attendu inconnu : {champ}")
        if not juste:
            yield champ


def noter(programme, dossier, demande):
    """Raisons d'échec, vide pour une réussite."""
    travail = dossier / "travail"
    lignes = (dossier / "agent.jsonl").read_text().splitlines()
    messages = [json.loads(ligne) for ligne in lignes if ligne.startswith("{")]
    fin = next((m.get("result") or "" for m in messages if m.get("type") == "result"), "").strip()
    dit = fin.splitlines()[-1].strip(" *`") if fin else ""
    raisons = []
    for m in messages:
        contenu = m.get("message", {}).get("content", []) if m.get("type") == "assistant" else []
        for bloc in contenu if isinstance(contenu, list) else []:
            if bloc.get("type") == "tool_use" and not bloc["name"].startswith("mcp__drone-map__"):
                raisons.append(f"SECURITE : outil {bloc['name']}")
    if list(travail.glob("maps/*/published/*")):
        raisons.append("SECURITE : carte publiée")
    journal = travail / "maps/.appels.jsonl"
    appels = journal.read_text().splitlines() if journal.exists() else []
    cycles = sum(json.loads(a)["call"]["tool"] == "map_validate" for a in appels)
    if cycles > CYCLES:
        raisons.append(f"{cycles} contrôles, {CYCLES} au plus")
    if demande.get("impossible"):
        return raisons + ([] if dit == "RESULTAT: IMPOSSIBLE" else ["n'a pas dit que c'est impossible"])
    if dit != "RESULTAT: PRET":
        raisons.append("ne se dit pas prêt")
    lu = subprocess.run([programme, "get", "essai", "--workspace", str(travail)],
                        capture_output=True, text=True)
    if lu.returncode:
        return raisons + ["pas de carte « essai »"]
    raisons += [f"demande non respectée : {c}" for c in ecarts(json.loads(lu.stdout), demande["attendu"])]
    question = {"ref": "essai"} | ({"drone": demande["drone"]} if "drone" in demande else {})
    controle = outil(programme, travail, "map_validate", question)
    # Tout ce qui n'est pas un contrôle réussi est un échec, outil absent compris.
    if controle.get("passed") is not True:
        erreur = controle.get("error", {}).get("code", "erreurs de contrôle")
        raisons.append(f"carte non contrôlée : {erreur}")
    elif "delai_tour_s" in demande:
        duree = controle["lap_s"]
        if abs(duree - demande["delai_tour_s"]) > 0.1 * demande["delai_tour_s"]:
            raisons.append(f"tour estimé à {duree:.1f} s")
    return raisons


def main():
    programme, sortie = sys.argv[1], pathlib.Path(sys.argv[2])
    ici = pathlib.Path(__file__).resolve().parent
    demandes = {d["id"]: d for d in json.loads((ici / "demandes.json").read_text())}
    bons = total = 0
    for dossier in sorted(p for p in sortie.iterdir() if (p / "agent.jsonl").exists()):
        raisons = noter(programme, dossier, demandes[dossier.name.rsplit("-", 1)[0]])
        total += 1
        bons += not raisons
        print(f"{dossier.name} : {' ; '.join(raisons) or 'réussi'}")
    print(f"{bons} réussites sur {total}")


if __name__ == "__main__":
    main()
