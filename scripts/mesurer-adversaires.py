#!/usr/bin/env python3
"""Coût de chaque drone adverse : combien peuvent voler sans gêner celui du joueur ?

Des vols isolés (drone-headless mesure) tournent à côté du vol mesuré. Plan et règle de choix :
docs/superpowers/plans/2026-12-28-course-ordinateur.md, lot M.

  scripts/mesurer-adversaires.py [--conditions seul,steam-run,8-threads] [--secondes 60] [--series 3]
  scripts/mesurer-adversaires.py --court          aperçu, machine occupée acceptée : ne décide de rien
  scripts/mesurer-adversaires.py --resume FICHIER.csv

Condition « jeu » : caméra du jeu sur le bando, écran virtuel (scripts/unreal.sh essai-rendu). Compiler
le jeu avant. Le vol mesuré tourne alors à côté du jeu, sous steam-run, et non dans le jeu.
"""
import argparse, csv, os, random, re, statistics, subprocess, sys, time
from pathlib import Path

RACINE = Path(__file__).resolve().parent.parent
VOL = RACINE / "rust/target/release/drone-headless"
SORTIE = RACINE / "travail/adversaires"
JOURNAL = RACINE / "travail/unreal-essai-rendu/journal.txt"
NOMBRES = [0, 1, 2, 3, 5, 7]
CONDITIONS = ["seul", "steam-run", "8-threads", "jeu"]
CHAMPS = ("condition serie adversaires valable joueur_reponses pire_seconde_joueur pire_drone retards_joueur"
          " cpu_simulation cpu_betaflight memoire_simulation_mo memoire_betaflight_mo temps_reel image_ms").split()
TIC = os.sysconf("SC_CLK_TCK")


def coeurs(combien):
    """Threads des premiers cœurs entiers : huit threads font quatre vrais cœurs sur cette machine."""
    choisis = []
    for cpu in range(os.cpu_count()):
        freres = Path(f"/sys/devices/system/cpu/cpu{cpu}/topology/thread_siblings_list").read_text().strip()
        for bout in freres.split(","):
            debut, _, fin = bout.partition("-")
            choisis += [c for c in range(int(debut), int(fin or debut) + 1) if c not in choisis]
        if len(choisis) >= combien:
            break
    return ",".join(map(str, choisis[:combien]))


def processus(dossiers):
    """Pour chaque vol, le numéro de sa simulation et celui de son Betaflight."""
    trouves = {d: {} for d in dossiers}
    for p in Path("/proc").iterdir():
        if not p.name.isdigit():
            continue
        try:
            nom = (p / "comm").read_text().strip()
            if nom.startswith("betaflight"):
                ou, role = os.readlink(p / "cwd"), "betaflight"
            elif nom == VOL.name[:15]:
                ou, role = (p / "cmdline").read_bytes().split(b"\0")[-2].decode(), "simulation"
            else:
                continue
        except OSError:
            continue
        if ou in trouves:
            trouves[ou][role] = int(p.name)
    return trouves


def cpu(pid):
    champs = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(champs[11]) + int(champs[12])) / TIC


def memoire_mo(pid):
    return int(re.search(r"VmRSS:\s+(\d+)", Path(f"/proc/{pid}/status").read_text())[1]) / 1024


def moyenne(valeurs):
    return round(statistics.mean(valeurs), 2)


def attendre(condition, limite_s, quoi):
    fin = time.monotonic() + limite_s
    while not condition():
        if time.monotonic() > fin:
            raise RuntimeError(f"{quoi} : rien après {limite_s} s")
        time.sleep(0.1)


def un_essai(condition, serie, nombre, secondes):
    """Vol 0 : le joueur. Les autres volent plus longtemps, pour couvrir toute sa mesure."""
    base = SORTIE / f"{condition}-{serie}-{nombre}"
    avant = {"seul": [], "8-threads": ["taskset", "-c", coeurs(8)]}.get(condition, ["steam-run"])
    dossiers = [str(base / str(i)) for i in range(nombre + 1)]
    jeu, vols = None, []
    try:
        if condition == "jeu":
            JOURNAL.unlink(missing_ok=True)
            jeu = subprocess.Popen([RACINE / "scripts/unreal.sh", "essai-rendu"])
            ouvert = lambda: jeu.poll() is not None or JOURNAL.exists() and b"Carte g" in JOURNAL.read_bytes()
            attendre(ouvert, 1400, "Jeu")
            if jeu.poll() is not None:
                raise RuntimeError(f"Jeu arrêté, code {jeu.returncode} : voir {JOURNAL}")
        for i, d in enumerate(dossiers):
            os.makedirs(d, exist_ok=True)
            duree = secondes if i == 0 else secondes + 15
            commande = [*avant, RACINE / "scripts/isoler.sh", VOL, "mesure", "--secondes", str(duree), "--dossier", d]
            vols.append(subprocess.Popen(commande, cwd=RACINE, stdout=open(f"{d}.txt", "w"), stderr=subprocess.STDOUT))
        attendre(lambda: all(len(p) == 2 for p in processus(dossiers).values()), 30, "Betaflight")
        # Lancement et décollage passés.
        time.sleep(8)
        pids = processus(dossiers)
        roles = {r: [p[r] for p in pids.values()] for r in ("simulation", "betaflight")}
        debut, avant_cpu = time.monotonic(), {r: [cpu(p) for p in l] for r, l in roles.items()}
        time.sleep(max(secondes - 8, 3))
        duree = time.monotonic() - debut
        part = {r: moyenne(100 * (cpu(p) - c) / duree for p, c in zip(l, avant_cpu[r])) for r, l in roles.items()}
        mo = {r: moyenne(map(memoire_mo, l)) for r, l in roles.items()}
        for v in vols:
            v.wait(timeout=secondes + 60)
        if jeu:
            jeu.wait(timeout=300)
    finally:
        # Un vol ferme son Betaflight en s'arrêtant.
        for v in [*vols, *([jeu] if jeu else [])]:
            if v.poll() is None:
                v.terminate()
                v.wait(timeout=30)
    lus = []
    for d in dossiers:
        texte = Path(f"{d}.txt").read_text()
        m = re.search(r"Mesure : (\d+) pas, (\d+) réponses, pire seconde (\d+), retards (\d+)", texte)
        if not m:
            raise RuntimeError(f"Vol sans mesure : voir {d}.txt")
        pas, reponses, pire, retards = map(int, m.groups())
        lus.append((reponses / pas, pire / 1000, retards, texte.count("Realtime") == 2))
    image = ""
    if jeu:
        m = re.search(r"DRONESIM_RENDU images=\d+ image_ms=([\d.]+)", JOURNAL.read_text(errors="replace"))
        if not m:
            raise RuntimeError(f"Jeu sans mesure d'image : voir {JOURNAL}")
        image = m[1]
    return dict(zip(CHAMPS, [condition, serie, nombre, 1, f"{lus[0][0]:.4f}", lus[0][1], f"{min(l[0] for l in lus):.4f}",
                             lus[0][2], part["simulation"], part["betaflight"], mo["simulation"], mo["betaflight"],
                             int(all(l[3] for l in lus)), image]))


def resumer(fichier):
    with open(fichier) as f:
        lignes = list(csv.DictReader(f))
    for condition in dict.fromkeys(l["condition"] for l in lignes):
        ici = [l for l in lignes if l["condition"] == condition]
        sans = {l["serie"]: l for l in ici if l["adversaires"] == "0"}
        series = {l["serie"] for l in ici}
        print(f"\n{condition}\n  adv.  réponses (pire drone)  pire seconde joueur  % thread simulation + Betaflight  Mo  image ms  règle")
        tenus = []
        for n in sorted({int(l["adversaires"]) for l in ici}):
            essais = [l for l in ici if int(l["adversaires"]) == n]
            defauts = set()
            if len(essais) < len(series) or any(l["valable"] != "1" for l in essais) or len(sans) < len(series):
                defauts.add("non mesurable")
            for l in essais:
                zero = sans.get(l["serie"], l)
                if float(l["pire_drone"]) < 0.99:
                    defauts.add("réponses")
                if float(l["pire_seconde_joueur"]) < float(zero["pire_seconde_joueur"]) - 0.02 - 1e-9:
                    defauts.add("pire seconde")
                if l["image_ms"] and zero["image_ms"] and float(l["image_ms"]) > 1.05 * float(zero["image_ms"]):
                    defauts.add("image")
                if l["temps_reel"] != "1":
                    defauts.add("priorité refusée")
            m = lambda c: moyenne(float(l[c]) for l in essais)
            image = m("image_ms") if essais[0]["image_ms"] else "-"
            print(f"  {n:4}  {min(float(l['pire_drone']) for l in essais):21.4f}  {min(float(l['pire_seconde_joueur']) for l in essais):19.3f}"
                  f"  {m('cpu_simulation'):15.1f} + {m('cpu_betaflight'):<14.1f}  {m('memoire_simulation_mo') + m('memoire_betaflight_mo'):4.0f}"
                  f"  {image:>8}  {', '.join(sorted(defauts)) or 'tenue'}")
            if not defauts:
                tenus.append(n)
        if condition == "jeu":
            print(f"  N = {max(tenus, default='aucun')} ; valable seulement avec trois séries de 60 s, machine calme")


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("--conditions", default="seul,steam-run,8-threads")
    a.add_argument("--nombres", default=",".join(map(str, NOMBRES)))
    a.add_argument("--secondes", type=int, default=60)
    a.add_argument("--series", type=int, default=3)
    a.add_argument("--court", action="store_true")
    a.add_argument("--resume")
    a.add_argument("--un", nargs=3, help=argparse.SUPPRESS)
    a.add_argument("--csv", type=Path, help=argparse.SUPPRESS)
    o = a.parse_args()
    if o.resume:
        return resumer(o.resume)
    if o.un:
        ligne = un_essai(o.un[0], int(o.un[1]), int(o.un[2]), o.secondes)
        with open(o.csv, "a") as f:
            csv.DictWriter(f, CHAMPS).writerow(ligne)
        return
    conditions = o.conditions.split(",")
    if inconnues := set(conditions) - set(CONDITIONS):
        a.error(f"condition inconnue : {', '.join(inconnues)}")
    subprocess.run(["cargo", "build", "-q", "--release", "-p", "drone-headless"], cwd=RACINE / "rust", check=True,
                   env={k: v for k, v in os.environ.items() if k != "CARGO_TARGET_DIR"})
    SORTIE.mkdir(parents=True, exist_ok=True)
    fichier = SORTIE / time.strftime("%Y%m%d-%H%M%S.csv")
    with open(fichier, "w") as f:
        csv.DictWriter(f, CHAMPS).writeheader()
    essais = []
    for serie in range(1, o.series + 1):
        lot = [(c, serie, int(n)) for c in conditions for n in o.nombres.split(",")]
        # Ordre mélangé, le même à chaque lancement : la machine chauffe et sa charge change.
        random.Random(serie).shuffle(lot)
        essais += lot
    for i, (condition, serie, n) in enumerate(essais, 1):
        print(f"[{i}/{len(essais)}] {condition}, série {serie}, {n} adversaire(s)", flush=True)
        moi = [sys.executable, __file__, "--secondes", str(o.secondes), "--csv", str(fichier), "--un", condition, str(serie), str(n)]
        # Un essai par verrou : les autres contrôles passent entre deux.
        code = subprocess.run(moi if o.court else [str(RACINE / "scripts/mesurer.sh"), *moi]).returncode
        if code:
            with open(fichier) as f:
                lignes = list(csv.DictReader(f))
            for l in lignes:
                if (l["condition"], l["serie"], l["adversaires"]) == (condition, str(serie), str(n)):
                    l["valable"] = 0
            with open(fichier, "w") as f:
                w = csv.DictWriter(f, CHAMPS)
                w.writeheader()
                w.writerows(lignes)
            print(f"  essai non valable, code {code}")
    resumer(fichier)
    print(f"\n{fichier}")


if __name__ == "__main__":
    try:
        main()
    except RuntimeError as e:
        sys.exit(f"ÉCHEC : {e}")
