#!/usr/bin/env python3
"""Fige les polices variables de assets/polices en instances statiques.

Le moteur de texte de GPUI sous Linux dessine une police variable à son instance par défaut
(Figtree 300, Bricolage 800) quelle que soit la graisse demandée. À relancer seulement si les
fichiers de assets/polices changent. Demande fontTools. Les deux Bricolage que l'application charge
viennent de `bricolage.py` ; `bricolage-600.ttf` lui sert de source de crénage. L'italique de Figtree est une oblique
fabriquée ici : la police d'origine n'en a pas.
"""
import math
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

ICI = Path(__file__).resolve().parent
SOURCE = ICI.parents[2] / "assets" / "polices"


def pencher(police, angle=10):
    """Italique oblique : Figtree n'en fournit pas, et GPUI n'en fabrique pas sous Linux."""
    pente = math.tan(math.radians(angle))
    glyphes = police["glyf"]
    for nom in police.getGlyphOrder():
        glyphe = glyphes[nom]
        if glyphe.isComposite():
            for composant in glyphe.components:
                if hasattr(composant, "y"):
                    composant.x += round(composant.y * pente)
        elif glyphe.numberOfContours > 0:
            coordonnees = glyphe.coordinates
            for i, (x, y) in enumerate(coordonnees):
                coordonnees[i] = (round(x + y * pente), y)
    for nom in police.getGlyphOrder():
        glyphes[nom].recalcBounds(glyphes)
        police["hmtx"][nom] = (police["hmtx"][nom][0], getattr(glyphes[nom], "xMin", 0))
    police["post"].italicAngle = -angle
    police["head"].macStyle |= 0b10
    # Bit 0 : italique ; bit 6 : « regular », à retirer.
    police["OS/2"].fsSelection = (police["OS/2"].fsSelection | 1) & ~(1 << 6)


def figer(fichier, famille, graisse, axes, sortie, approche=0, italique=False):
    police = instantiateVariableFont(TTFont(SOURCE / fichier), {"wght": graisse, **axes})
    police["OS/2"].usWeightClass = graisse
    # GPUI n'a pas de letter-spacing : celui des titres (-0,01 em) est intégré aux chasses.
    if approche:
        metriques = police["hmtx"].metrics
        for glyphe, (chasse, marge) in metriques.items():
            if chasse:
                metriques[glyphe] = (max(0, chasse + approche), marge)
    if italique:
        pencher(police)
    style = "Italic" if italique else "Regular"
    noms = police["name"]
    noms.names = [n for n in noms.names if n.nameID not in (1, 2, 3, 4, 6, 16, 17, 21, 22, 25)]
    complet = f"{famille} {graisse}" + (" Italic" if italique else "")
    for identifiant, valeur in ((1, famille), (2, style), (3, complet), (4, complet),
                                (6, complet.replace(" ", "-"))):
        noms.setName(valeur, identifiant, 3, 1, 0x409)
    # DirectWrite lit STAT pour nommer la famille : une taille optique figée la renomme.
    if "STAT" in police:
        del police["STAT"]
    if not italique and graisse != 400:
        police["OS/2"].fsSelection &= ~(1 << 6)
    police.save(ICI / sortie)


for graisse in (400, 500, 600):
    figer("Figtree.ttf", "OndCord Figtree", graisse, {}, f"figtree-{graisse}.ttf")
for graisse in (400, 600):
    figer("Figtree.ttf", "OndCord Figtree", graisse, {}, f"figtree-{graisse}-italique.ttf",
          italique=True)
# opsz 12 : c'est l'instance des maquettes (le woff2 « wght » de fontsource).
figer("BricolageGrotesque.ttf", "OndCord Bricolage", 600, {"opsz": 12, "wdth": 100},
      "bricolage-600.ttf", approche=-10)
