#!/usr/bin/env python3
"""Fige les polices variables de assets/polices en instances statiques.

Le moteur de texte de GPUI sous Linux dessine une police variable à son instance par défaut
(Figtree 300, Bricolage 800) quelle que soit la graisse demandée. À relancer seulement si les
fichiers de assets/polices changent. Demande fontTools.
"""
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

ICI = Path(__file__).resolve().parent
SOURCE = ICI.parents[2] / "assets" / "polices"


def figer(fichier, famille, graisse, axes, sortie, approche=0):
    police = instantiateVariableFont(TTFont(SOURCE / fichier), {"wght": graisse, **axes})
    police["OS/2"].usWeightClass = graisse
    # GPUI n'a pas de letter-spacing : celui des titres (-0,01 em) est intégré aux chasses.
    if approche:
        metriques = police["hmtx"].metrics
        for glyphe, (chasse, marge) in metriques.items():
            if chasse:
                metriques[glyphe] = (max(0, chasse + approche), marge)
    noms = police["name"]
    noms.names = [n for n in noms.names if n.nameID not in (1, 2, 3, 4, 6, 16, 17, 21, 22, 25)]
    complet = f"{famille} {graisse}"
    for identifiant, valeur in ((1, famille), (2, "Regular"), (3, complet), (4, complet),
                                (6, complet.replace(" ", "-"))):
        noms.setName(valeur, identifiant, 3, 1, 0x409)
    police.save(ICI / sortie)


for graisse in (400, 500, 600):
    figer("Figtree.ttf", "OndCord Figtree", graisse, {}, f"figtree-{graisse}.ttf")
# opsz 12 : c'est l'instance des maquettes (le woff2 « wght » de fontsource).
figer("BricolageGrotesque.ttf", "OndCord Bricolage", 600, {"opsz": 12, "wdth": 100},
      "bricolage-600.ttf", approche=-10)
