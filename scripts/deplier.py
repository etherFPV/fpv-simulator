"""Écrit en clair ce qui est compressé dans des fichiers, à n'importe quel endroit de ces fichiers.
Usage : deplier.py SORTIE DOSSIER...   pour scripts/controler-paquet.sh.
Formats : gzip, zlib, xz, bzip2, zip, et zstd à partir de Python 3.14. Une archive dans une autre est
ouverte aussi. Le format Oodle d'Unreal n'est pas lu : son contenu est contrôlé avant compression."""
import bz2, lzma, os, re, struct, sys, zlib

try:
    from compression import zstd
except ImportError:
    zstd = None

DEBUTS = re.compile(rb"\x1f\x8b\x08|\x78[\x01\x5e\x9c\xda]|\xfd7zXZ\x00|BZh[1-9]1AY&SY|PK\x03\x04|\x28\xb5\x2f\xfd")
MORCEAU = 1 << 16
PROFONDEUR = 5
reste = 8 << 30  # octets : au-delà, le contrôle s'arrête au lieu de remplir le disque


def lecteur(donnees, i):
    """Début des données compressées et objet qui les lit."""
    tete = bytes(donnees[i : i + 4])
    if tete[:2] == b"\x1f\x8b":
        return i, zlib.decompressobj(31)
    if tete[:1] == b"\x78":
        return i, zlib.decompressobj(15)
    if tete == b"PK\x03\x04":
        entete = bytes(donnees[i : i + 30])
        if len(entete) < 30 or struct.unpack_from("<H", entete, 8)[0] != 8:
            return i, None
        return i + 30 + sum(struct.unpack_from("<HH", entete, 26)), zlib.decompressobj(-15)
    if tete[:3] == b"BZh":
        return i, bz2.BZ2Decompressor()
    if tete[:1] == b"\xfd":
        return i, lzma.LZMADecompressor()
    return i, zstd.ZstdDecompressor() if zstd else None


def ouvrir(chemin, sortie, profondeur):
    global reste
    if os.path.getsize(chemin) == 0:
        return
    with open(chemin, "rb") as f:
        donnees = memoryview(f.read())
    i = 0
    while trouve := DEBUTS.search(donnees, i):
        debut = trouve.start()
        i = debut + 1
        pos, objet = lecteur(donnees, debut)
        if objet is None:
            continue
        nom, ecrits, fichier = os.path.join(sortie, str(debut)), 0, None
        try:
            while pos < len(donnees) and not objet.eof:
                clair = objet.decompress(donnees[pos : pos + MORCEAU])
                pos += MORCEAU
                if clair:
                    if fichier is None:
                        os.makedirs(sortie, exist_ok=True)
                        fichier = open(nom, "wb")
                    fichier.write(clair)
                    ecrits += len(clair)
                    reste -= len(clair)
                    if reste < 0:
                        sys.exit("trop de données décompressées")
        except (zlib.error, lzma.LZMAError, OSError, ValueError, EOFError) as erreur:
            if isinstance(erreur, OSError) and erreur.errno:
                raise
        except Exception as erreur:
            if zstd is None or not isinstance(erreur, zstd.ZstdError):
                raise
        if fichier is None:
            continue
        fichier.close()
        if objet.eof:
            i = max(i, pos - MORCEAU + max(0, min(MORCEAU, len(donnees) - pos + MORCEAU) - len(objet.unused_data)))
        elif ecrits < 64:
            os.remove(nom)  # quelques octets sans fin : hasard, pas une archive
            continue
        if profondeur < PROFONDEUR:
            ouvrir(nom, nom + ".d", profondeur + 1)


racine = sys.argv[1]
for dossier in sys.argv[2:]:
    for base, _, noms in os.walk(os.path.realpath(dossier)):
        for nom in noms:
            chemin = os.path.join(base, nom)
            if os.path.isfile(chemin) and not os.path.islink(chemin):
                relatif = os.path.relpath(chemin, os.path.realpath(dossier))
                ouvrir(chemin, os.path.join(racine, os.path.basename(dossier), relatif), 1)
