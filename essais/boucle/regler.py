"""Prépare un dossier eeprom.bin pour Betaflight SITL 4.3.1, à partir des réglages publiés avec les vols TII.
Usage : regler.py <elf> <cli publié> <dossier neuf> [--inverse] [--suivre] [--gain p=1.3,i=1.3]
"""
import argparse, os, re, socket, subprocess, sys, time

a = argparse.ArgumentParser()
a.add_argument("elf"); a.add_argument("cli"); a.add_argument("dossier")
a.add_argument("--inverse", action="store_true", help="hélices inversées, montage 3")
a.add_argument("--suivre", action="store_true", help="rates larges, pour tenir la rotation mesurée")
a.add_argument("--rates", default="1", help="profil de rates publié, 0 ou 1")
a.add_argument("--gain", default="", help="facteurs, par exemple p=1.3,i=1.3")
o = a.parse_args()

facteur = {k: float(v) for k, v in (x.split("=") for x in o.gain.split(",") if x)}
lignes, bloc = [], ""
for l in open(o.cli).read().splitlines():
    if re.match(r"(rate)?profile \d", l):
        bloc = l
    # Ni ports, ni batterie, ni voies de secours : SITL ne les a pas, et remet la compensation à 0.
    if bloc in ("profile 0", "rateprofile " + o.rates) and re.match(r"set (?!simplified_|vbat_sag)", l):
        m = re.match(r"set ([pid])_(roll|pitch|yaw) = (\d+)", l)
        if m and m[1] in facteur:
            l = f"set {m[1]}_{m[2]} = {round(int(m[3]) * facteur[m[1]])}"
        if o.suivre:
            l = re.sub(r"(rc_rate =) \d+", r"\1 220", l)
        lignes.append((bloc, l))
globales = [
    "feature -GPS", "feature -TELEMETRY",
    "aux 0 0 0 1300 1700 0 0",
    "set rc_smoothing_auto_factor = 25", "set rc_smoothing_auto_factor_throttle = 25",
    "set small_angle = 180", "set serial_update_rate_hz = 2000",
    # Même échelle que DShot avec le ralenti par défaut de 5,5 %.
    "set motor_pwm_protocol = MULTISHOT", "set min_throttle = 1055", "set max_throttle = 2000",
    # Garde-fou de décollage : sans boucle fermée, il couperait à tort.
    "set runaway_takeoff_prevention = OFF",
]
if o.inverse:
    globales.append("set yaw_motors_reversed = ON")
envoi, courant = list(globales), ""
for b, l in lignes:
    if b != courant:
        envoi.append(b); courant = b
    envoi.append(l)

os.makedirs(o.dossier)
elf = os.path.abspath(o.elf)

def ouvrir():
    p = subprocess.Popen([elf], cwd=o.dossier, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(2)
    s = socket.create_connection(("127.0.0.1", 5761), 3); s.settimeout(1.0)
    return p, s

def dire(s, l):
    s.sendall((l + "\n").encode()); r = b""
    while not r.rstrip().endswith(b"#"):
        try: x = s.recv(4096)
        except TimeoutError: break
        if not x: break
        r += x
    return r.decode(errors="replace")

p, s = ouvrir()
dire(s, "#")
for l in envoi:
    r = dire(s, l)
    if "ERROR" in r or "INVALID" in r.upper():
        p.kill(); sys.exit(f"refusé : {l}\n{r}")
s.sendall(b"save\n")
p.wait(10)

# Relecture après relance : les valeurs doivent être en place.
p, s = ouvrir()
dire(s, "#")
faux = []
for l in envoi:
    m = re.match(r"set (\S+) = (\S+)", l)
    if m:
        r = dire(s, "get " + m[1])
        if not re.search(rf"^{m[1]} = {re.escape(m[2])}\s*$", r, re.M):
            faux.append((l, r))
etat = dire(s, "diff all")
open(os.path.join(o.dossier, "diff.txt"), "w").write(etat + dire(s, "status") + dire(s, "tasks"))
p.kill(); p.wait()
if faux:
    sys.exit(f"mal relus : {faux}")
print("prêt :", o.dossier)
