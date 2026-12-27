#!/usr/bin/env python3
"""Fiche .desktop et icône des paquets, lues dans crates/capture-linux/src/identite.rs.

usage : identite.py linux <AppDir>    écrit fr.ondcord.OndCord.desktop et .svg
        identite.py ico <fichier.ico> refait l'icône Windows (demande rsvg-convert et Pillow)
"""
import io
import pathlib
import re
import subprocess
import sys

SOURCE = pathlib.Path(__file__).parent.parent / "crates/capture-linux/src/identite.rs"


def lire(motif, texte):
    trouve = re.search(motif, texte, re.S)
    if not trouve:
        sys.exit(f"{SOURCE} a changé : {motif} introuvable")
    return trouve[1]


def identite():
    rust = SOURCE.read_text(encoding="utf-8")
    nom = lire(r'const APPLICATION: &str = "([^"]+)";', rust)
    icone = lire(r'const ICONE: &str = r##"(.*?)"##;', rust)
    fiche = lire(r'format!\(\s*"(\[Desktop Entry\](?:\\.|[^"\\])*)"', rust)
    fiche = re.sub(r"\\\n\s*", "", fiche).replace("\\n", "\n").replace('\\"', '"')
    # Dans l'AppImage, le programme se nomme sans chemin.
    fiche = fiche.replace("{APPLICATION}", nom).replace('"{chemin}"', "ondcord")
    if re.search(r"[{}\\]", fiche) or "Exec=ondcord\n" not in fiche:
        sys.exit(f"{SOURCE} a changé : fiche mal lue\n{fiche}")
    return nom, icone, fiche


def main():
    nom, icone, fiche = identite()
    match sys.argv[1:]:
        case ["linux", dossier]:
            dossier = pathlib.Path(dossier)
            (dossier / f"{nom}.desktop").write_text(fiche, encoding="utf-8")
            (dossier / f"{nom}.svg").write_text(icone, encoding="utf-8")
        case ["ico", sortie]:
            from PIL import Image

            images = [
                Image.open(io.BytesIO(subprocess.run(
                    ["rsvg-convert", "-w", str(t), "-h", str(t)],
                    input=icone.encode(), stdout=subprocess.PIPE, check=True).stdout))
                for t in (256, 64, 48, 32, 24, 16)
            ]
            images[0].save(sortie, sizes=[i.size for i in images], append_images=images[1:],
                           bitmap_format="bmp")
        case _:
            sys.exit(__doc__)


main()
