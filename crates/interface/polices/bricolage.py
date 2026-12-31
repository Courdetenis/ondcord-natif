#!/usr/bin/env python3
"""Fige les deux Bricolage étroits des maquettes, sans rien installer (bibliothèque standard).

`bricolage-titre.ttf` : graisse 750, largeur 84 % (titres, pseudos).
`bricolage-etroit.ttf` : graisse 800, largeur 78 % (étiquettes jaunes, grands titres).

Les contours et les chasses viennent de `gvar`. Le crénage (GPOS, GDEF, GSUB) est repris de
`bricolage-600.ttf`, figé par fontTools : mêmes glyphes, même taille optique. Ce même fichier sert
de contrôle : refait ici, il doit tomber à une unité près.
"""
import struct
from pathlib import Path

ICI = Path(__file__).resolve().parent
SOURCE = ICI.parents[2] / "assets" / "polices" / "BricolageGrotesque.ttf"
REFERENCE = ICI / "bricolage-600.ttf"


def u16(d, i):
    return struct.unpack_from(">H", d, i)[0]


def i16(d, i):
    return struct.unpack_from(">h", d, i)[0]


def u32(d, i):
    return struct.unpack_from(">I", d, i)[0]


def lire(chemin):
    d = chemin.read_bytes()
    tables = {}
    for n in range(u16(d, 4)):
        nom, _, debut, taille = struct.unpack_from(">4sIII", d, 12 + 16 * n)
        tables[nom] = d[debut:debut + taille]
    return tables


def emplacement(t, valeurs):
    """Coordonnées normalisées. La police n'a pas de table `avar`."""
    assert b"avar" not in t
    f = t[b"fvar"]
    debut, nombre, taille = u16(f, 4), u16(f, 8), u16(f, 10)
    coords = []
    for n in range(nombre):
        nom, mini, defaut, maxi = struct.unpack_from(">4siii", f, debut + n * taille)
        mini, defaut, maxi = mini / 65536, defaut / 65536, maxi / 65536
        v = min(max(valeurs[nom], mini), maxi) - defaut
        coords.append(v / (defaut - mini) if v < 0 else v / (maxi - defaut) if v else 0.0)
    return coords


def glyphes(t):
    loca, glyf = t[b"loca"], t[b"glyf"]
    if i16(t[b"head"], 50):
        positions = [u32(loca, i) for i in range(0, len(loca), 4)]
    else:
        positions = [2 * u16(loca, i) for i in range(0, len(loca), 2)]
    return [decoder(glyf[a:b]) for a, b in zip(positions, positions[1:])]


def decoder(g):
    """Glyphe simple : points et fins de contour. Composé : un point (dx, dy) par composant."""
    if not g:
        return {"points": [], "fins": []}
    contours = i16(g, 0)
    i = 10
    if contours < 0:
        composants = []
        while True:
            drapeaux, numero = u16(g, i), u16(g, i + 2)
            i += 4
            assert drapeaux & 2, "composant placé par points"
            if drapeaux & 1:
                x, y = i16(g, i), i16(g, i + 2)
                i += 4
            else:
                x, y = struct.unpack_from(">bb", g, i)
                i += 2
            matrice = g[i:i + (2 if drapeaux & 8 else 4 if drapeaux & 64 else
                               8 if drapeaux & 128 else 0)]
            i += len(matrice)
            composants.append((drapeaux, numero, matrice, (x, y)))
            if not drapeaux & 32:
                break
        return {"points": [c[3] for c in composants], "composants": composants, "fins": []}
    fins = [u16(g, i + 2 * n) for n in range(contours)]
    i += 2 * contours
    i += 2 + u16(g, i)
    total = fins[-1] + 1 if fins else 0
    drapeaux = []
    while len(drapeaux) < total:
        d = g[i]
        i += 1
        drapeaux.append(d)
        if d & 8:
            drapeaux += [d] * g[i]
            i += 1
    axes = []
    for court, meme in ((2, 16), (4, 32)):
        v, valeurs = 0, []
        for d in drapeaux:
            if d & court:
                v += g[i] if d & meme else -g[i]
                i += 1
            elif not d & meme:
                v += i16(g, i)
                i += 2
            valeurs.append(v)
        axes.append(valeurs)
    return {"points": list(zip(*axes)), "fins": fins, "drapeaux": [d & 0x41 for d in drapeaux]}


def points_tasses(d, i):
    """Numéros de points de `gvar`. None : tous les points."""
    n = d[i]
    i += 1
    if not n:
        return None, i
    if n & 128:
        n = (n & 127) << 8 | d[i]
        i += 1
    numeros, courant = [], 0
    while len(numeros) < n:
        c = d[i]
        i += 1
        for _ in range((c & 127) + 1):
            if c & 128:
                courant += u16(d, i)
                i += 2
            else:
                courant += d[i]
                i += 1
            numeros.append(courant)
    return numeros, i


def ecarts_tasses(d, i, n):
    valeurs = []
    while len(valeurs) < n:
        c = d[i]
        i += 1
        k = (c & 63) + 1
        if c & 128:
            valeurs += [0] * k
        elif c & 64:
            valeurs += struct.unpack_from(f">{k}h", d, i)
            i += 2 * k
        else:
            valeurs += struct.unpack_from(f">{k}b", d, i)
            i += k
    return valeurs, i


def poids(coords, pic, debut, fin):
    s = 1.0
    for v, p, a, b in zip(coords, pic, debut, fin):
        if p == 0 or v == p:
            continue
        if v <= a or v >= b:
            return 0.0
        s *= (v - a) / (p - a) if v < p else (b - v) / (b - p)
    return s


def interpoler(origine, connus, fins):
    """Règle IUP : un point sans écart suit ses deux voisins connus du même contour."""
    ecarts = [connus.get(n, (0, 0)) for n in range(len(origine))]
    premier = 0
    for fin in fins:
        contour = range(premier, fin + 1)
        premier = fin + 1
        touches = [n for n in contour if n in connus]
        if not touches:
            continue
        for n in contour:
            if n in connus:
                continue
            avant = max((t for t in touches if t < n), default=touches[-1])
            apres = min((t for t in touches if t > n), default=touches[0])
            res = []
            for axe in (0, 1):
                a, b, v = origine[avant][axe], origine[apres][axe], origine[n][axe]
                da, db = connus[avant][axe], connus[apres][axe]
                if a == b:
                    res.append(da if da == db else 0)
                    continue
                if a > b:
                    a, b, da, db = b, a, db, da
                res.append(da if v <= a else db if v >= b else da + (db - da) * (v - a) / (b - a))
            ecarts[n] = tuple(res)
    return ecarts


def figer(t, valeurs):
    """Glyphes et chasses à l'emplacement demandé."""
    coords = emplacement(t, valeurs)
    axes = len(coords)
    g = t[b"gvar"]
    partages = u32(g, 8)
    nombre, drapeaux, donnees = u16(g, 12), u16(g, 14), u32(g, 16)
    if drapeaux & 1:
        positions = [u32(g, 20 + 4 * n) for n in range(nombre + 1)]
    else:
        positions = [2 * u16(g, 20 + 2 * n) for n in range(nombre + 1)]

    def tuple_a(d, i):
        return [v / 16384 for v in struct.unpack_from(f">{axes}h", d, i)]

    hmtx, longues = t[b"hmtx"], u16(t[b"hhea"], 34)
    formes, chasses = glyphes(t), []
    for numero, forme in enumerate(formes):
        chasse = u16(hmtx, 4 * min(numero, longues - 1))
        marge = (i16(hmtx, 4 * numero + 2) if numero < longues
                 else i16(hmtx, 4 * longues + 2 * (numero - longues)))
        points = forme["points"]
        gauche = (min((x for x, _ in points), default=0) - marge
                  if "composants" not in forme else 0)
        tous = points + [(gauche, 0), (gauche + chasse, 0), (0, 0), (0, 0)]
        somme = [[0.0, 0.0] for _ in tous]
        d = g[donnees + positions[numero]:donnees + positions[numero + 1]]
        if d:
            compte, i, j = u16(d, 0), 4, u16(d, 2)
            communs = None
            if compte & 0x8000:
                communs, j = points_tasses(d, j)
            for _ in range(compte & 0x0FFF):
                taille, index = u16(d, i), u16(d, i + 2)
                i += 4
                if index & 0x8000:
                    pic = tuple_a(d, i)
                    i += 2 * axes
                else:
                    pic = tuple_a(g, partages + 2 * axes * (index & 0x0FFF))
                if index & 0x4000:
                    debut, fin = tuple_a(d, i), tuple_a(d, i + 2 * axes)
                    i += 4 * axes
                else:
                    debut, fin = [min(p, 0) for p in pic], [max(p, 0) for p in pic]
                bloc, j = j, j + taille
                s = poids(coords, pic, debut, fin)
                if not s:
                    continue
                numeros = communs
                if index & 0x2000:
                    numeros, bloc = points_tasses(d, bloc)
                n = len(tous) if numeros is None else len(numeros)
                dx, bloc = ecarts_tasses(d, bloc, n)
                dy, bloc = ecarts_tasses(d, bloc, n)
                if numeros is None:
                    ecarts = zip(dx, dy)
                else:
                    ecarts = interpoler(tous, dict(zip(numeros, zip(dx, dy))), forme["fins"])
                for total, (x, y) in zip(somme, ecarts):
                    total[0] += s * x
                    total[1] += s * y
        nouveaux = [(x + dx, y + dy) for (x, y), (dx, dy) in zip(tous, somme)]
        origine = round(nouveaux[-4][0])
        chasses.append(max(0, round(nouveaux[-3][0]) - origine))
        decalage = 0 if "composants" in forme else origine
        forme["points"] = [(round(x) - decalage, round(y)) for x, y in nouveaux[:-4]]
    return formes, chasses


def boite(formes, numero):
    forme = formes[numero]
    if "composants" not in forme:
        points = forme["points"]
    else:
        points = []
        for (_, autre, matrice, _), (dx, dy) in zip(forme["composants"], forme["points"]):
            assert not matrice, "composant transformé"
            x1, y1, x2, y2 = boite(formes, autre)
            points += [(x1 + dx, y1 + dy), (x2 + dx, y2 + dy)]
    if not points:
        return 0, 0, 0, 0
    xs, ys = zip(*points)
    return min(xs), min(ys), max(xs), max(ys)


def encoder(formes, numero):
    forme = formes[numero]
    if "composants" in forme:
        d = struct.pack(">h4h", -1, *boite(formes, numero))
        for (drapeaux, autre, matrice, _), (x, y) in zip(forme["composants"], forme["points"]):
            # Toujours en mots, sans instructions.
            d += struct.pack(">HHhh", (drapeaux | 1) & ~0x100, autre, x, y) + matrice
    elif not forme["points"]:
        return b""
    else:
        fins, points = forme["fins"], forme["points"]
        d = struct.pack(">h4h", len(fins), *boite(formes, numero))
        d += struct.pack(f">{len(fins)}HH", *fins, 0) + bytes(forme["drapeaux"])
        for axe in (0, 1):
            v = [p[axe] for p in points]
            d += struct.pack(f">{len(v)}h", *(b - a for a, b in zip([0] + v, v)))
    return d + bytes(-len(d) % 4)


def noms(table, famille):
    garde = []
    for n in range(u16(table, 2)):
        plateforme, codage, langue, ident, taille, debut = struct.unpack_from(
            ">6H", table, 6 + 12 * n)
        if plateforme == 3 and ident not in (1, 2, 3, 4, 6, 16, 17, 21, 22, 25) and ident < 256:
            a = u16(table, 4) + debut
            garde.append((plateforme, codage, langue, ident, table[a:a + taille]))
    for ident, valeur in ((1, famille), (2, "Regular"), (3, famille), (4, famille),
                          (6, famille.replace(" ", "-"))):
        garde.append((3, 1, 0x409, ident, valeur.encode("utf-16-be")))
    garde.sort(key=lambda r: r[:4])
    tete = struct.pack(">3H", 0, len(garde), 6 + 12 * len(garde))
    textes = b""
    for *cles, valeur in garde:
        tete += struct.pack(">6H", *cles, len(valeur), len(textes))
        textes += valeur
    return tete + textes


def somme_de_controle(d):
    d += bytes(-len(d) % 4)
    return sum(struct.unpack(f">{len(d) // 4}I", d)) & 0xFFFFFFFF


def ecrire(chemin, tables):
    n = len(tables)
    puissance = n.bit_length() - 1
    sortie = struct.pack(">IHHHH", 0x00010000, n, 16 << puissance, puissance,
                         16 * n - (16 << puissance))
    debut, corps = 12 + 16 * n, b""
    for nom, d in sorted(tables.items()):
        sortie += struct.pack(">4sIII", nom, somme_de_controle(d), debut + len(corps), len(d))
        if nom == b"head":
            tete = debut + len(corps)
        corps += d + bytes(-len(d) % 4)
    sortie = bytearray(sortie + corps)
    struct.pack_into(">I", sortie, tete + 8, (0xB1B0AFBA - somme_de_controle(bytes(sortie))) & 0xFFFFFFFF)
    chemin.write_bytes(sortie)


def produire(source, reference, famille, graisse, largeur, sortie):
    formes, chasses = figer(source, {b"opsz": 12, b"wght": graisse, b"wdth": largeur})
    glyf, loca = b"", [0]
    for numero in range(len(formes)):
        glyf += encoder(formes, numero)
        loca.append(len(glyf))
    boites = [boite(formes, n) for n in range(len(formes))]
    pleines = [b for b in boites if b != (0, 0, 0, 0)]
    tables = {nom: d for nom, d in source.items()
              if nom not in (b"fvar", b"gvar", b"avar", b"HVAR", b"MVAR", b"STAT")}
    for nom in (b"GPOS", b"GDEF", b"GSUB"):
        tables[nom] = reference[nom]
    tables[b"glyf"] = glyf
    tables[b"loca"] = struct.pack(f">{len(loca)}I", *loca)
    tables[b"hmtx"] = b"".join(struct.pack(">Hh", c, b[0]) for c, b in zip(chasses, boites))
    tete = bytearray(source[b"head"])
    struct.pack_into(">I", tete, 8, 0)
    struct.pack_into(">4h", tete, 36, min(b[0] for b in pleines), min(b[1] for b in pleines),
                     max(b[2] for b in pleines), max(b[3] for b in pleines))
    struct.pack_into(">h", tete, 50, 1)
    tables[b"head"] = bytes(tete)
    horizontal = bytearray(source[b"hhea"])
    struct.pack_into(">H", horizontal, 10, max(chasses))
    struct.pack_into(">H", horizontal, 34, len(chasses))
    tables[b"hhea"] = bytes(horizontal)
    systeme = bytearray(source[b"OS/2"])
    struct.pack_into(">H", systeme, 4, graisse)
    struct.pack_into(">H", systeme, 62, u16(systeme, 62) & ~(1 << 6))
    tables[b"OS/2"] = bytes(systeme)
    tables[b"name"] = noms(source[b"name"], famille)
    ecrire(ICI / sortie, tables)


def controler(source, reference):
    """Notre 600 face à celui de fontTools, qui a en plus retiré 10 unités à chaque chasse."""
    formes, chasses = figer(source, {b"opsz": 12, b"wght": 600, b"wdth": 100})
    attendues, hmtx = glyphes(reference), reference[b"hmtx"]
    longues = u16(reference[b"hhea"], 34)
    for n, (forme, attendue) in enumerate(zip(formes, attendues)):
        voulue = u16(hmtx, 4 * min(n, longues - 1))
        assert not voulue or abs(chasses[n] - 10 - voulue) <= 1, f"chasse {n}"
        assert len(forme["points"]) == len(attendue["points"]), f"glyphe {n}"
        for (x, y), (xa, ya) in zip(forme["points"], attendue["points"]):
            assert abs(x - xa) <= 1 and abs(y - ya) <= 1, f"glyphe {n} : {(x, y)} {(xa, ya)}"


if __name__ == "__main__":
    source, reference = lire(SOURCE), lire(REFERENCE)
    controler(source, reference)
    produire(source, reference, "OndCord Bricolage", 750, 84, "bricolage-titre.ttf")
    produire(source, reference, "OndCord Bricolage Etroit", 800, 78, "bricolage-etroit.ttf")
