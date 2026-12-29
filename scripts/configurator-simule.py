#!/usr/bin/env python3
"""Lance une commande de vol et tient le rôle de Betaflight Configurator tant qu'elle tourne.
Usage, dans un réseau isolé : scripts/configurator-simule.py COMMANDE...
Mesure de la cadence avec le relais du jeu (machine calme) :
  scripts/mesurer.sh scripts/isoler.sh scripts/configurator-simule.py rust/target/release/drone-headless \\
    mesure --secondes 20 --reseau relais --dossier travail/cadence-relais
Il pose des questions sans pause pendant 3 s, se tait 2 s sans partir, puis part et revient.
Rend le code de la commande, ou 1 si Betaflight n'a presque rien répondu."""
import socket
import subprocess
import sys
import time

PORT = 5761
# Messages MSP lus par les écrans de Configurator : état étendu, attitude, voies, moteurs, batterie.
QUESTIONS = (150, 108, 105, 104, 110)


def lire(flux, n):
    recu = b""
    while len(recu) < n:
        morceau = flux.recv(n - len(recu))
        if not morceau:
            raise ConnectionError("fermé")
        recu += morceau
    return recu


def demander(flux, code):
    flux.sendall(b"$M<" + bytes([0, code, code]))
    tete = lire(flux, 5)
    if tete[:3] != b"$M>" or tete[4] != code:
        raise ConnectionError("réponse inattendue")
    lire(flux, tete[3] + 1)


vol = subprocess.Popen(sys.argv[1:])
reponses = visites = 0
attentes = []
while vol.poll() is None:
    try:
        with socket.create_connection(("127.0.0.1", PORT), timeout=1) as flux:
            visites += 1
            fin = time.monotonic() + 3
            while time.monotonic() < fin and vol.poll() is None:
                for code in QUESTIONS:
                    debut = time.monotonic()
                    demander(flux, code)
                    attentes.append(time.monotonic() - debut)
                    reponses += 1
            time.sleep(2)
    except OSError:
        pass
    time.sleep(0.2)
attentes.sort()
pire = f", 99 % en moins de {1e3 * attentes[len(attentes) * 99 // 100]:.0f} ms" if attentes else ""
print(f"Configurator simulé : {visites} connexions, {reponses} réponses{pire}")
sys.exit(vol.returncode or (reponses < 100))
