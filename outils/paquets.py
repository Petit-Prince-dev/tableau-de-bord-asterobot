"""Construit uniquement les deux archives importables, sans embarquer l'environnement local."""
from pathlib import Path
import json
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED

racine = Path(__file__).resolve().parents[1]
sortie = racine / "archives"


def construire(source, nom):
    entrees = {}
    for nom_fichier in ("asterobot.json", "index.js"):
        chemin = racine / source / nom_fichier
        if chemin.resolve() != chemin:
            raise ValueError(f"Lien non autorisé dans {source}")
        entrees[nom_fichier] = chemin.read_bytes()
    manifeste = json.loads(entrees["asterobot.json"])
    if set(manifeste) - {"dependencies", "permissions", "compatibleVersion"}:
        raise ValueError("Le manifeste contient des données de l'installation locale.")
    archive = sortie / f"{nom}-1.0.0.zip"
    with ZipFile(archive, "w") as z:
        for fichier, contenu in entrees.items():
            info = ZipInfo(fichier)
            info.create_system = 3
            info.external_attr = 0o100644 << 16
            z.writestr(info, contenu, compress_type=ZIP_DEFLATED)
    with ZipFile(archive) as z:
        if z.testzip() is not None or {k: z.read(k) for k in z.namelist()} != entrees:
            raise ValueError("Archive non conforme aux sources")
    print(archive.name)


if __name__ == "__main__":
    sortie.mkdir(exist_ok=True)
    construire("paquet", "tableau-de-bord")
    construire("exemple", "exemple-tableau")
