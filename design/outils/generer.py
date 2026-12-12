#!/usr/bin/env python3
"""Generates Tilo's visual assets (SVG) from one palette, so the logo, the app and the demo agree.

    python3 design/outils/generer.py          # SVG only
    python3 design/outils/generer.py --png    # also the Android launcher icons and favicons (needs chromium)

Outputs:
    design/logo.svg, design/logo-sombre.svg      the linden mark (light / dark backgrounds)
    design/icone.svg, design/icone-avant.svg     app icon (full) and Android adaptive foreground
    design/rue-jour.svg, design/rue-soir.svg     the arcaded market street (banner)
    design/boutique.svg                          inside a narrow, deep shop (a person's page)
    app/assets/logo.svg, app/assets/boutique.svg
    app/assets/rue/maison_<n>_<jour|soir>.svg    one house per contact on the app's main street
    demo-web/favicon.svg

House geometry is shared with the app (app/lib/ecrans/rue_dessin.dart): keep MAISON_* in sync.
"""
import math
import os
import random
import subprocess
import sys
import tempfile

RACINE = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))

# --- Palette -------------------------------------------------------------------------------------
# Linden greens and blossom (the brand), and the materials of Bern, Murten, Thun and Aarberg:
# grey-green Bernese sandstone, Murten's ochre limestone, lime plaster, terracotta tiles.
P = {
    "vert_nuit": "#1e3b17", "vert": "#2f5a24", "vert_moyen": "#4f7a3a", "feuille": "#6f9a3a",
    "feuille_claire": "#9cc66a", "tendre": "#c9e3a4", "fleur": "#e9c440", "platre": "#f4f1e8",
    "tronc": "#5b4636", "tronc_fonce": "#3b2d22",
    "gres": "#a6a98c", "gres_ombre": "#80856b", "gres_clair": "#c3c5aa",
    "ocre": "#d9b66e", "ocre_ombre": "#b38f4a",
    "tuile": "#a9573a", "tuile_fonce": "#7a3c27", "tuile_claire": "#c07050",
    "volet_vert": "#3f6b4a", "volet_rouge": "#9c3b2e", "volet_bleu": "#4a6680",
    "verre": "#55636b", "reflet": "#93a8b2", "lumiere": "#f7d488", "lumiere_vive": "#f2b04f",
    "laube": "#2b2620", "vitre_boutique": "#f8edd3", "bois": "#6b4a33", "geranium": "#d2463a",
    "ciel_haut": "#cfe0e8", "ciel_bas": "#f4f1e8", "alpes": "#c3cfd8", "neige": "#f3f6f8",
    "nuit_haut": "#1d2740", "nuit_bas": "#c98b5e", "pave": "#9b9583", "pave_joint": "#7c7666",
    "terre": "#4a3d30", "cave": "#3a2f25",
}

# Facades: (wall, wall shadow, stone trim)
FACADES = [
    ("#a6a98c", "#8d9075", "#8a8e72"),   # Bernese sandstone (Bern, Thun)
    ("#dcc07c", "#c4a462", "#b3934f"),   # Murten ochre limestone
    ("#efe2c4", "#dccdab", "#b8ad8f"),   # cream lime plaster
    ("#e7c9b3", "#d2b19a", "#b59a84"),   # pink plaster (Aarberg)
    ("#d3dcc0", "#bcc6a8", "#9ea88a"),   # pale green plaster
    ("#cfd6d6", "#b6bfbf", "#98a3a3"),   # blue-grey plaster
]
VOLETS = ["volet_vert", "volet_rouge", "volet_bleu", None]

# Shared with app/lib/ecrans/rue_dessin.dart
MAISON_L, MAISON_H = 300, 560
ENSEIGNE = (34, 387, 232, 22)     # x, y, w, h: fascia where the shop name is painted
VITRINE = (58, 452, 184, 96)      # x, y, w, h: shop window where the showcase is shown
NB_MAISONS = 6


def nuit(c, soir, f=0.52):
    """Evening tint: darken and shift towards blue."""
    if not soir:
        return c
    r, g, b = int(c[1:3], 16), int(c[3:5], 16), int(c[5:7], 16)
    r, g, b = r * (1 - f) + 0x1a * f, g * (1 - f) + 0x22 * f, b * (1 - f) + 0x38 * f
    return "#%02x%02x%02x" % (int(r), int(g), int(b))


def lisse(points):
    """Closed Catmull-Rom curve through the points, as an SVG path."""
    n = len(points)
    d = "M%.1f %.1f" % points[0]
    for i in range(n):
        p0, p1, p2, p3 = points[i - 1], points[i], points[(i + 1) % n], points[(i + 2) % n]
        c1 = (p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6)
        c2 = (p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6)
        d += " C%.1f %.1f %.1f %.1f %.1f %.1f" % (c1 + c2 + p2)
    return d + "Z"


def couronne(cx, cy, rx, haut, bas, lobes=9, amp=0.045, phase=0.0, n=144):
    """A linden crown: a broad dome with soft lobes, flatter underneath."""
    pts = []
    for i in range(n):
        th = 2 * math.pi * i / n
        c, s = math.cos(th), math.sin(th)
        k = 1 + amp * (abs(math.sin(lobes * th / 2 + phase)) ** 0.6 - 0.55)
        x = math.copysign(abs(c) ** 0.82, c)          # full shoulders
        ry = haut if s > 0 else bas
        pts.append((cx + rx * x * k, cy - ry * s * k))
    return lisse(pts)


# --- The linden mark -----------------------------------------------------------------------------
def arbre(sombre=False, avec_sol=True, soir=False):
    """The mark, drawn in a 512 × 512 box. Light from the upper left, blossom in the crown."""
    clair = P["tendre"] if sombre and not soir else P["feuille_claire"]
    tronc = "#7a6250" if sombre and not soir else P["tronc"]
    v = {k: nuit(P[k], soir, 0.4) for k in ("vert", "vert_moyen", "feuille", "fleur")}
    clair, tronc = nuit(clair, soir, 0.4), nuit(tronc, soir, 0.4)
    o = []
    if avec_sol:
        o.append('<ellipse cx="256" cy="446" rx="150" ry="11" fill="%s" opacity=".16"/>'
                 % ("#000" if sombre else P["vert_nuit"]))
    # A short, sturdy trunk with a wide flared base: an old village linden
    o.append('<path d="M188 450 C214 440 228 420 232 392 C236 364 232 344 222 326 L290 326 '
             'C280 344 276 364 280 392 C284 420 298 440 324 450 Z" fill="%s"/>' % tronc)
    # Crown: a broad, low dome. Shadow, body, light from the upper left
    o.append('<path d="%s" fill="%s"/>' % (couronne(256, 226, 222, 168, 112, lobes=11, phase=0.3, amp=0.04), v["vert"]))
    o.append('<path d="%s" fill="%s"/>' % (couronne(250, 214, 208, 160, 92, lobes=10, phase=1.1, amp=0.04), v["vert_moyen"]))
    # Branches seen under the canopy
    o.append('<g fill="none" stroke="%s" stroke-linecap="round">' % tronc)
    o.append('<path d="M256 334 C250 304 226 286 180 276" stroke-width="13"/>')
    o.append('<path d="M256 334 C264 302 290 284 336 272" stroke-width="13"/>')
    o.append('<path d="M256 334 C256 306 256 288 252 262" stroke-width="10"/>')
    o.append('<path d="M196 279 C166 276 140 284 114 302" stroke-width="7"/>')
    o.append('<path d="M318 276 C350 276 374 286 398 304" stroke-width="7"/></g>')
    o.append('<path d="%s" fill="%s"/>' % (couronne(244, 194, 182, 136, 62, lobes=9, phase=0.4, amp=0.045), v["feuille"]))
    o.append('<path d="%s" fill="%s" opacity=".7"/>' % (couronne(204, 140, 86, 62, 34, lobes=7, phase=2.0, amp=0.06), clair))
    # Linden blossom: small, delicate clusters
    for x, y in [(150, 218), (300, 146), (346, 226), (226, 112), (200, 256), (392, 196), (112, 252), (270, 206), (318, 100)]:
        for dx, dy, r in [(0, 0, 4.2), (7, 4, 3.6), (1, 8, 3.2)]:
            o.append('<circle cx="%d" cy="%d" r="%s" fill="%s"/>' % (x + dx, y + dy, r, v["fleur"]))
    return "\n".join(o)


def svg(vb_w, vb_h, contenu, titre=None, extra=""):
    t = "<title>%s</title>" % titre if titre else ""
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 %d %d"%s>%s\n%s\n</svg>\n'
            % (vb_w, vb_h, extra, t, contenu))


# --- A house of the arcaded street ---------------------------------------------------------------
def maison(w, etages, var, soir, graine, vitrine_vide=True, nom_peint=None, symbole=None):
    """One narrow house, eaves to the street, with its shop under the arcade.
    Returns (svg group, height). Local coordinates: (0, 0) is the top left of the roof."""
    rnd = random.Random(graine)
    mur, mur_ombre, pierre = [nuit(c, soir) for c in FACADES[var % len(FACADES)]]
    volet = VOLETS[(var + graine) % len(VOLETS)]
    h_toit, h_etage, h_bas = 112, 134, 180
    H = h_toit + h_etage * etages + h_bas
    y_corniche = h_toit + h_etage * etages
    o = []
    tuile, tuile_f = nuit(P["tuile"], soir), nuit(P["tuile_fonce"], soir)
    # Roof seen from the street: a band of tiles, deep eaves
    o.append('<path d="M6 20 L%d 20 L%d 100 L-8 100 Z" fill="%s"/>' % (w - 6, w + 8, tuile))
    for i in range(1, 6):
        y = 20 + i * 14
        o.append('<path d="M%.1f %d H%.1f" stroke="%s" stroke-width="1.4" opacity=".55"/>'
                 % (6 - i * 2.8, y, w - 6 + i * 2.8, tuile_f))
    if rnd.random() < 0.8:  # dormer
        dx = w / 2 + rnd.choice([-1, 0, 1]) * w * 0.18
        o.append('<path d="M%.1f 92 V58 L%.1f 34 L%.1f 58 V92 Z" fill="%s"/>' % (dx - 26, dx, dx + 26, mur))
        o.append('<path d="M%.1f 60 L%.1f 30 L%.1f 60" fill="none" stroke="%s" stroke-width="7" stroke-linejoin="round"/>'
                 % (dx - 31, dx, dx + 31, tuile_f))
        fen = nuit(P["lumiere"], False) if soir and rnd.random() < 0.6 else nuit(P["verre"], soir)
        o.append('<rect x="%.1f" y="60" width="22" height="26" rx="2" fill="%s"/>' % (dx - 11, fen))
    cx = rnd.choice([0.22, 0.75]) * w  # chimney
    o.append('<rect x="%.1f" y="0" width="18" height="30" fill="%s"/><rect x="%.1f" y="-4" width="24" height="7" fill="%s"/>'
             % (cx, nuit("#8b6f5c", soir), cx - 3, nuit("#6d5546", soir)))
    o.append('<rect x="-8" y="100" width="%d" height="12" fill="%s"/>' % (w + 16, nuit(P["bois"], soir)))
    for x in range(0, w + 1, 22):
        o.append('<rect x="%d" y="104" width="7" height="8" fill="%s"/>' % (x - 4, nuit("#4b3424", soir)))
    # Facade
    o.append('<rect x="0" y="112" width="%d" height="%d" fill="%s"/>' % (w, y_corniche - 112, mur))
    o.append('<rect x="0" y="112" width="%d" height="10" fill="%s" opacity=".6"/>' % (w, mur_ombre))
    o.append('<rect x="0" y="112" width="6" height="%d" fill="%s"/><rect x="%d" y="112" width="6" height="%d" fill="%s"/>'
             % (y_corniche - 112, pierre, w - 6, y_corniche - 112, pierre))
    n_fen = 3 if w >= 270 else 2
    oriel = rnd.random() < 0.25 and etages >= 2
    for e in range(etages):
        top = 112 + e * h_etage
        if e > 0:
            o.append('<rect x="0" y="%d" width="%d" height="5" fill="%s"/>' % (top - 2, w, pierre))
        for i in range(n_fen):
            fx = w * (i + 0.5) / n_fen
            if oriel and i == n_fen // 2 and n_fen == 3:
                continue
            o.append(fenetre(fx, top + 26, volet, soir, rnd))
    if oriel:  # a Bernese oriel (Erker) over the floors
        ox, ow = w / 2 - 40, 80
        ot, ob = 112 + 18, y_corniche - 14
        o.append('<rect x="%.1f" y="%d" width="%d" height="%d" fill="%s"/>' % (ox + 6, ot + 6, ow, ob - ot, nuit("#000000", False) + "22"))
        o.append('<rect x="%.1f" y="%d" width="%d" height="%d" fill="%s" stroke="%s" stroke-width="3"/>'
                 % (ox, ot, ow, ob - ot, nuit(FACADES[(var + 2) % len(FACADES)][0], soir), pierre))
        o.append('<path d="M%.1f %d L%.1f %d L%.1f %d L%.1f %d Z" fill="%s"/>'
                 % (ox - 6, ot, ox + 10, ot - 16, ox + ow - 10, ot - 16, ox + ow + 6, ot, tuile_f))
        for e in range(etages):
            fy = ot + 20 + e * h_etage
            for k in range(3):
                lum = soir and rnd.random() < 0.5
                o.append('<rect x="%.1f" y="%.1f" width="18" height="60" rx="2" fill="%s"/>'
                         % (ox + 9 + k * 23, fy, P["lumiere"] if lum else nuit(P["verre"], soir)))
    # Cornice and fascia (the shop's name goes here)
    o.append('<rect x="-4" y="%d" width="%d" height="10" fill="%s"/>' % (y_corniche - 4, w + 8, pierre))
    ex, ey, ew, eh = ENSEIGNE
    o.append('<rect x="0" y="%d" width="%d" height="%d" fill="%s"/>' % (y_corniche + 6, w, 30, mur_ombre))
    o.append('<rect x="%d" y="%d" width="%d" height="%d" rx="3" fill="%s"/>'
             % (ex, y_corniche + 7, ew, eh, nuit("#3c4a2e", soir)))
    if symbole is not None:
        o.append(symbole_enseigne(w / 2, y_corniche + 18, symbole, nuit("#e9d9a0", soir, 0.2)))
    if nom_peint:
        o.append('<text x="%d" y="%d" text-anchor="middle" font-family="Fraunces, Georgia, serif" font-weight="700" '
                 'font-size="14" fill="%s">%s</text>' % (w / 2, y_corniche + 22, nuit("#f1e3b0", soir, 0.2), nom_peint))
    # Arcade: pillars, segmental arch, the dark walkway, the shop window at the back
    ya = y_corniche + 36
    o.append('<rect x="0" y="%d" width="%d" height="%d" fill="%s"/>' % (ya, w, H - ya, mur))
    arc = "M22 %d C22 %d %d %d %d %d" % (ya + 78, ya - 6, w - 22, ya - 6, w - 22, ya + 78)
    o.append('<path d="%s V%d H22 Z" fill="%s"/>' % (arc, H, nuit(P["laube"], False)))
    o.append('<path d="%s" fill="none" stroke="%s" stroke-width="7"/>' % (arc, pierre))
    o.append('<path d="M%d %d l-11 -18 h22 Z" fill="%s"/>' % (w / 2, ya + 18, pierre))  # keystone
    # Vault ribs, receding
    o.append('<path d="M40 %d Q%d %d %d %d" fill="none" stroke="#000" stroke-opacity=".25" stroke-width="3"/>'
             % (ya + 56, w / 2, ya + 12, w - 40, ya + 56))
    # Shop front (wood), window, door
    vx, vy, vw, vh = VITRINE
    vy = ya + 36
    bois = nuit(P["bois"], soir, 0.3)
    o.append('<rect x="%d" y="%d" width="%d" height="%d" fill="%s"/>' % (vx - 12, vy - 12, vw + 24, H - vy + 12, bois))
    vitre = P["lumiere"] if soir else P["vitre_boutique"]
    o.append('<rect x="%d" y="%d" width="%d" height="%d" rx="3" fill="%s"/>' % (vx, vy, vw, vh, vitre))
    if soir:
        o.append('<rect x="%d" y="%d" width="%d" height="%d" rx="3" fill="url(#halo)"/>' % (vx, vy, vw, vh))
    if vitrine_vide:
        o.append(objets_vitrine(vx, vy, vw, vh, rnd, soir))
    o.append('<rect x="%d" y="%d" width="%d" height="%d" fill="#000" opacity=".22"/>' % (vx, vy + vh, vw, H - vy - vh))
    # Pillars catch the light
    o.append('<rect x="22" y="%d" width="%d" height="10" fill="%s"/>' % (H - 10, w - 44, nuit("#8f8a78", soir)))
    for px in (0, w - 22):
        o.append('<rect x="%d" y="%d" width="22" height="%d" fill="%s"/>' % (px, ya + 70, H - ya - 70, mur))
        o.append('<rect x="%d" y="%d" width="22" height="8" fill="%s"/>' % (px, ya + 70, pierre))
        o.append('<rect x="%d" y="%d" width="22" height="10" fill="%s"/>' % (px, H - 10, pierre))
    if soir:  # lantern under the arch
        o.append('<circle cx="%d" cy="%d" r="34" fill="url(#lueur)"/>' % (w / 2, ya + 34))
        o.append('<rect x="%d" y="%d" width="8" height="12" rx="2" fill="%s"/>' % (w / 2 - 4, ya + 28, P["lumiere"]))
    return "<g>%s</g>" % "".join(o), H


def symbole_enseigne(cx, cy, n, c):
    """Small painted signs instead of words (the banner is language-free)."""
    formes = [
        '<path d="M-9 -5 h14 v7 a7 7 0 0 1 -14 0 Z M5 -2 a4 4 0 0 1 0 7" fill="none" stroke="{c}" stroke-width="2.4"/>',  # cup
        '<path d="M-12 -6 h10 a2 2 0 0 1 2 2 v11 a2 2 0 0 0 -2 -2 h-10 Z M12 -6 h-10 a2 2 0 0 0 -2 2 v11 a2 2 0 0 1 2 -2 h10 Z" fill="{c}"/>',  # book
        '<path d="M-12 4 c0 -10 24 -10 24 0 Z" fill="{c}"/><path d="M-6 -2 l2 4 M0 -3 l1 5 M6 -2 l-1 4" stroke="#3c4a2e" stroke-width="1.6"/>',  # bread
        '<circle cx="-6" cy="0" r="5" fill="none" stroke="{c}" stroke-width="2.4"/><path d="M-1 0 h13 v4 M8 0 v3" fill="none" stroke="{c}" stroke-width="2.4"/>',  # key
        '<path d="M0 6 C-10 -2 -8 -8 0 -8 C8 -8 10 -2 0 6 Z M0 6 v4" fill="{c}" stroke="{c}" stroke-width="1.5"/>',  # linden leaf
        '<path d="M-10 6 l20 -12 M-10 -6 l20 12" stroke="{c}" stroke-width="2.4"/><circle cx="-11" cy="-7" r="3.5" fill="none" stroke="{c}" stroke-width="2"/><circle cx="-11" cy="7" r="3.5" fill="none" stroke="{c}" stroke-width="2"/>',  # scissors
    ]
    return '<g transform="translate(%.1f %.1f)">%s</g>' % (cx, cy, formes[n % len(formes)].replace("{c}", c))


def fenetre(cx, y, volet, soir, rnd):
    w, h = 46, 74
    x = cx - w / 2
    o = []
    if volet:
        c = nuit(P[volet], soir)
        o.append('<rect x="%.1f" y="%d" width="21" height="%d" fill="%s"/><rect x="%.1f" y="%d" width="21" height="%d" fill="%s"/>'
                 % (x - 22, y, h, c, x + w + 1, y, h, c))
        for k in range(1, 7):
            o.append('<path d="M%.1f %d h19 M%.1f %d h19" stroke="#000" stroke-opacity=".18"/>'
                     % (x - 21, y + k * 10.5, x + w + 2, y + k * 10.5))
    allume = soir and rnd.random() < 0.55
    verre = P["lumiere"] if allume else nuit(P["verre"], soir)
    o.append('<rect x="%.1f" y="%d" width="%d" height="%d" fill="%s" stroke="%s" stroke-width="4"/>'
             % (x, y, w, h, verre, nuit("#e9e4d6", soir, 0.45)))
    o.append('<path d="M%.1f %d v%d M%.1f %d h%d" stroke="%s" stroke-width="3"/>'
             % (cx, y, h, x, y + h * 0.42, w, nuit("#e9e4d6", soir, 0.45)))
    if not allume:
        o.append('<path d="M%.1f %d l14 0 l-14 18 Z" fill="%s" opacity=".35"/>' % (x + 4, y + 4, P["reflet"]))
    o.append('<rect x="%.1f" y="%d" width="%d" height="6" fill="%s"/>' % (x - 5, y + h, w + 10, nuit("#c9c2ac", soir)))
    if rnd.random() < 0.45:  # geraniums
        o.append('<rect x="%.1f" y="%d" width="%d" height="9" fill="%s"/>' % (x - 2, y + h + 4, w + 4, nuit("#7a5a3c", soir)))
        for k in range(7):
            o.append('<circle cx="%.1f" cy="%.1f" r="4.2" fill="%s"/>'
                     % (x + 2 + k * 7, y + h + 2 - (k % 2) * 3, nuit(P["geranium"] if k % 3 else "#4f7a3a", soir, 0.35)))
    return "".join(o)


def objets_vitrine(x, y, w, h, rnd, soir):
    """Things in an empty shop window: jars, books, a plant."""
    o = ['<rect x="%d" y="%d" width="%d" height="4" fill="%s"/>' % (x, y + h * 0.55, w, nuit(P["bois"], soir, 0.2)),
         '<rect x="%d" y="%d" width="%d" height="4" fill="%s"/>' % (x, y + h - 6, w, nuit(P["bois"], soir, 0.2))]
    for etage, base in enumerate((y + h * 0.55, y + h - 6)):
        cx = x + 10
        while cx < x + w - 22:
            kind = rnd.choice(["pot", "livres", "bouteille", "plante"])
            col = rnd.choice(["#b5603a", "#4f7a3a", "#d9b66e", "#4a6680", "#9c3b2e", "#e9c440"])
            if kind == "pot":
                o.append('<rect x="%.1f" y="%.1f" width="14" height="16" rx="3" fill="%s"/>' % (cx, base - 16, col))
                cx += 22
            elif kind == "livres":
                for k in range(3):
                    hh = 18 + k * 3 % 7
                    o.append('<rect x="%.1f" y="%.1f" width="5" height="%d" fill="%s"/>'
                             % (cx + k * 6, base - hh, hh, rnd.choice(["#9c3b2e", "#2f5a24", "#4a6680", "#d9b66e"])))
                cx += 26
            elif kind == "bouteille":
                o.append('<path d="M%.1f %.1f v-14 h3 v-6 h4 v6 h3 v14 Z" fill="%s"/>' % (cx, base, "#3f6b4a"))
                cx += 18
            else:
                o.append('<rect x="%.1f" y="%.1f" width="12" height="9" fill="#a9573a"/>' % (cx, base - 9))
                o.append('<circle cx="%.1f" cy="%.1f" r="9" fill="#6f9a3a"/>' % (cx + 6, base - 16))
                cx += 24
    return "".join(o)


DEFS = ('<defs><radialGradient id="lueur"><stop offset="0" stop-color="#ffd98a" stop-opacity=".75"/>'
        '<stop offset="1" stop-color="#ffd98a" stop-opacity="0"/></radialGradient>'
        '<radialGradient id="halo" cx=".5" cy=".3" r=".8"><stop offset="0" stop-color="#fff3cf" stop-opacity=".7"/>'
        '<stop offset="1" stop-color="#f2b04f" stop-opacity=".35"/></radialGradient>'
        '<linearGradient id="ciel_jour" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="%s"/><stop offset="1" stop-color="%s"/></linearGradient>'
        '<linearGradient id="ciel_soir" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="%s"/><stop offset=".75" stop-color="#5b4a63"/><stop offset="1" stop-color="%s"/></linearGradient>'
        '<linearGradient id="sous_sol" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#5a4a3a"/><stop offset="1" stop-color="#2e251d"/></linearGradient>'
        '</defs>') % (P["ciel_haut"], P["ciel_bas"], P["nuit_haut"], P["nuit_bas"])


# --- The street banner ---------------------------------------------------------------------------
def rue(soir):
    W, H, SOL = 2260, 760, 640
    o = [DEFS, '<rect width="%d" height="%d" fill="url(#%s)"/>' % (W, H, "ciel_soir" if soir else "ciel_jour")]
    if soir:
        rnd = random.Random(3)
        for _ in range(60):
            o.append('<circle cx="%d" cy="%d" r="%.1f" fill="#fff" opacity="%.2f"/>'
                     % (rnd.randint(0, W), rnd.randint(0, 220), rnd.uniform(.6, 1.6), rnd.uniform(.3, .9)))
    # The Alps on the horizon (as seen from Bern's or Thun's old town)
    alpes = nuit(P["alpes"], soir, 0.6)
    o.append('<path d="M0 300 L120 250 L190 270 L300 180 L360 220 L430 160 L520 230 L610 200 L700 250 '
             'L820 170 L880 205 L960 140 L1040 210 L1130 180 L1220 240 L1330 190 L1420 230 L1520 175 '
             'L1600 220 L1720 190 L1820 240 L2000 210 V420 H0 Z" fill="%s"/>' % alpes)
    o.append('<path d="M300 180 L330 202 L312 204 L300 192 L288 206 L270 200 Z M960 140 L995 172 L975 168 L960 156 '
             'L944 170 L925 166 Z M820 170 L846 192 L820 186 L800 192 Z M1520 175 L1548 198 L1520 192 L1497 199 Z" fill="%s"/>'
             % nuit(P["neige"], soir, 0.55))
    # Houses, left to right
    largeurs = [(250, 2), (300, 3), (230, 2), (290, 2), (260, 3), (240, 2)]
    x = 480
    maisons_x = []
    for i, (w, et) in enumerate(largeurs):
        g, h = maison(w, et, i, soir, 11 + i * 7, symbole=i)
        o.append('<g transform="translate(%d %d)">%s</g>' % (x, SOL - h, g))
        maisons_x.append((x, w))
        x += w
    # The clock tower closing the street (Zytglogge, Thun, Murten's gates)
    tx = x + 10
    o.append(tour(tx, SOL, soir))
    # The linden tree at the head of the street, with a bench
    o.append('<g transform="translate(-90 %d) scale(1.42)">%s</g>' % (SOL - 450 * 1.42 + 2, arbre(avec_sol=False, soir=soir)))
    o.append('<g fill="%s"><rect x="40" y="%d" width="86" height="7" rx="2"/><rect x="46" y="%d" width="5" height="16"/>'
             '<rect x="115" y="%d" width="5" height="16"/><rect x="40" y="%d" width="86" height="5" rx="2"/></g>'
             % (nuit(P["bois"], soir), SOL - 22, SOL - 16, SOL - 16, SOL - 38))
    # Pavement and cobbles
    o.append('<rect x="0" y="%d" width="%d" height="36" fill="%s"/>' % (SOL, W, nuit(P["pave"], soir)))
    rnd = random.Random(5)
    for yy in (SOL + 8, SOL + 20, SOL + 32):
        xx = (yy * 7) % 23
        while xx < W:
            o.append('<rect x="%d" y="%d" width="18" height="9" rx="3" fill="%s" opacity=".55"/>'
                     % (xx, yy - 6, nuit(P["pave_joint"], soir)))
            xx += 23 + rnd.randint(-2, 2)
    # Underground: the cellars of the old town
    o.append('<rect x="0" y="%d" width="%d" height="%d" fill="url(#sous_sol)"/>' % (SOL + 36, W, H - SOL - 36))
    cx, cw = maisons_x[1]
    o.append(cave(cx + 20, SOL + 36, cw - 40, H, soir))
    cx3, cw3 = maisons_x[4]
    o.append(cave(cx3 + 16, SOL + 36, cw3 - 32, H, soir, vin=True))
    # Cellar hatches (Kellerhals) open on the pavement
    for (hx, hw) in (maisons_x[1], maisons_x[4]):
        o.append(trappe(hx + hw - 90, SOL, soir))
    # A café under the arcade of the third house
    fx, fw = maisons_x[2]
    o.append('<g transform="translate(%.1f %d) scale(1.35)">%s</g>' % (fx + fw / 2, SOL, cafe(0, 0, soir)))
    # A figure fountain in front of the tower
    o.append(fontaine(tx - 60, SOL, soir))
    # People strolling
    for px, c, s in [(700, "#4a6680", 1), (1010, "#9c3b2e", 0.95), (1300, "#3f6b4a", 1.05), (1660, "#6b4a33", 0.9)]:
        o.append(passant(px, SOL, nuit(c, soir, 0.35), s))
    return svg(W, H, "\n".join(o), "Tilo — la rue à arcades")


def tour(x, sol, soir):
    w, h = 150, 520
    pierre, pierre_o = nuit("#b9a47c", soir), nuit("#9a8660", soir)
    o = ['<rect x="%d" y="%d" width="%d" height="%d" fill="%s"/>' % (x, sol - h, w, h, pierre),
         '<rect x="%d" y="%d" width="10" height="%d" fill="%s"/>' % (x + w - 10, sol - h, h, pierre_o),
         '<path d="M%d %d L%d %d L%d %d Z" fill="%s"/>' % (x - 12, sol - h, x + w / 2, sol - h - 150, x + w + 12, sol - h, nuit(P["tuile_fonce"], soir)),
         '<rect x="%d" y="%d" width="4" height="30" fill="%s"/>' % (x + w / 2 - 2, sol - h - 178, nuit("#c9a04a", soir)),
         '<circle cx="%d" cy="%d" r="44" fill="%s" stroke="%s" stroke-width="8"/>' % (x + w / 2, sol - h + 110, nuit("#22304a", soir), nuit("#c9a04a", soir))]
    for k in range(12):
        a = k * math.pi / 6
        o.append('<circle cx="%.1f" cy="%.1f" r="3" fill="%s"/>' % (x + w / 2 + 34 * math.sin(a), sol - h + 110 - 34 * math.cos(a), nuit("#e9c440", soir, .2)))
    o.append('<path d="M%d %d l0 -26 M%d %d l18 10" stroke="%s" stroke-width="5" stroke-linecap="round"/>'
             % (x + w / 2, sol - h + 110, x + w / 2, sol - h + 110, nuit("#e9c440", soir, .2)))
    o.append('<path d="M%d %d V%d Q%d %d %d %d V%d Z" fill="%s"/>'
             % (x + 30, sol, sol - 120, x + w / 2, sol - 190, x + w - 30, sol - 120, sol, nuit(P["laube"], False)))
    for k in range(2):
        o.append('<rect x="%d" y="%d" width="22" height="40" rx="11" fill="%s"/>'
                 % (x + 36 + k * 56, sol - h + 200, P["lumiere"] if soir else nuit(P["verre"], soir)))
    return "".join(o)


def cave(x, y, w, ybas, soir, vin=False):
    """A vaulted cellar under a house: a shop, a bar or a wine cellar, seen in section."""
    h = ybas - y - 8
    o = ['<path d="M%d %d V%d Q%d %d %d %d V%d Z" fill="%s"/>'
         % (x, y + h, y + 34, x + w / 2, y - 10, x + w, y + 34, y + h, P["cave"]),
         '<path d="M%d %d V%d Q%d %d %d %d V%d" fill="none" stroke="#7a6650" stroke-width="5"/>'
         % (x, y + h, y + 34, x + w / 2, y - 10, x + w, y + 34, y + h),
         '<ellipse cx="%d" cy="%d" rx="%d" ry="%d" fill="url(#lueur)"/>' % (x + w / 2, y + 40, w * 0.45, 46)]
    o.append('<rect x="%d" y="%d" width="6" height="10" fill="%s"/>' % (x + w / 2 - 3, y + 20, P["lumiere"]))
    if vin:
        for k in range(3):
            o.append('<ellipse cx="%d" cy="%d" rx="18" ry="22" fill="#6b4a33" stroke="#3b2d22" stroke-width="3"/>'
                     % (x + 40 + k * 46, y + h - 26))
    else:
        o.append('<rect x="%d" y="%d" width="%d" height="22" fill="#6b4a33"/>' % (x + 24, y + h - 26, w - 48))
        for k in range(int((w - 60) / 20)):
            o.append('<rect x="%d" y="%d" width="10" height="14" rx="2" fill="%s"/>'
                     % (x + 30 + k * 20, y + h - 42, ["#d9b66e", "#9c3b2e", "#4f7a3a", "#4a6680"][k % 4]))
    # Steps up to the hatch
    for k in range(4):
        o.append('<rect x="%d" y="%d" width="%d" height="6" fill="#7a6650"/>' % (x + w - 70 + k * 12, y + h - 12 - k * 16, 60 - k * 12))
    return "".join(o)


def trappe(x, sol, soir):
    """An open Kellerhals: two wooden leaves standing up from the pavement."""
    bois = nuit("#7d5a3a", soir)
    return ('<path d="M%d %d L%d %d L%d %d L%d %d Z" fill="%s" stroke="%s" stroke-width="2"/>'
            '<path d="M%d %d L%d %d" stroke="%s" stroke-width="2"/>'
            '<rect x="%d" y="%d" width="44" height="5" fill="#1b1612"/>'
            % (x, sol, x + 8, sol - 46, x + 52, sol - 46, x + 44, sol, bois, nuit("#4b3424", soir),
               x + 26, sol, x + 30, sol - 46, nuit("#4b3424", soir), x, sol - 2))


def cafe(cx, sol, soir):
    metal = nuit("#3b3b3b", soir)
    o = []
    for dx in (-58, 34):
        x = cx + dx
        o.append('<ellipse cx="%d" cy="%d" rx="20" ry="4" fill="%s"/><rect x="%d" y="%d" width="3" height="26" fill="%s"/>'
                 % (x, sol - 30, nuit("#e9e4d6", soir), x - 1, sol - 28, metal))
        o.append('<rect x="%d" y="%d" width="8" height="6" rx="1" fill="%s"/>' % (x - 6, sol - 38, nuit("#ffffff", soir)))
        for s in (-1, 1):
            o.append('<path d="M%d %d v-22 M%d %d h%d v14" fill="none" stroke="%s" stroke-width="3"/>'
                     % (x + s * 30, sol, x + s * 30, sol - 14, -s * 12, metal))
    o.append('<path d="M%d %d l10 -44 h28 l10 44" fill="%s" stroke="%s" stroke-width="3"/>'
             % (cx - 14, sol, nuit("#24302a", soir), nuit(P["bois"], soir)))
    o.append('<text x="%d" y="%d" text-anchor="middle" font-family="Georgia, serif" font-style="italic" font-size="11" fill="#f4f1e8">Café</text>'
             % (cx + 10, sol - 26))
    return "".join(o)


def fontaine(cx, sol, soir):
    pierre = nuit("#9ea48c", soir)
    return ('<path d="M%d %d L%d %d H%d L%d %d Z" fill="%s"/>'
            '<rect x="%d" y="%d" width="%d" height="6" fill="%s"/>'
            '<rect x="%d" y="%d" width="14" height="96" fill="%s"/>'
            '<path d="M%d %d l-8 34 h32 l-8 -34 Z" fill="%s"/>'
            '<circle cx="%d" cy="%d" r="9" fill="%s"/>'
            '<path d="M%d %d l-12 -12 l4 -6 l12 12 Z" fill="%s"/>'
            '<path d="M%d %d q16 4 18 30" fill="none" stroke="#9cc9e0" stroke-width="3" opacity=".8"/>'
            % (cx - 56, sol, cx - 50, sol - 34, cx + 50, cx + 56, sol, pierre,
               cx - 54, sol - 38, 108, nuit("#b8bea4", soir),
               cx - 7, sol - 132, pierre,
               cx - 8, sol - 166, nuit("#c0392b", soir, .3),
               cx, sol - 172, nuit("#e9c440", soir, .3),
               cx - 8, sol - 160, nuit("#2f5a24", soir, .3),
               cx + 7, sol - 92))


def passant(x, sol, couleur, s=1.0):
    return ('<g transform="translate(%d %d) scale(%.2f)"><rect x="-9" y="-62" width="18" height="40" rx="8" fill="%s"/>'
            '<rect x="-7" y="-24" width="5" height="24" rx="2" fill="#2e2a26"/><rect x="2" y="-24" width="5" height="24" rx="2" fill="#2e2a26"/>'
            '<circle cx="0" cy="-72" r="9" fill="#d9b59a"/></g>' % (x, sol, s, couleur))


# --- Inside a narrow, deep shop (a person's page) ------------------------------------------------
def boutique():
    W, H = 900, 380
    fx, fy = 450, 176          # vanishing point
    bx0, by0, bx1, by1 = 380, 118, 520, 246   # back wall
    o = [DEFS,
         '<linearGradient id="mur_g" x1="0" x2="1"><stop offset="0" stop-color="#8a7559"/><stop offset="1" stop-color="#c9b38a"/></linearGradient>'
         '<linearGradient id="mur_d" x1="1" x2="0"><stop offset="0" stop-color="#8a7559"/><stop offset="1" stop-color="#c9b38a"/></linearGradient>'
         '<radialGradient id="fond_lumiere" cx=".5" cy=".55" r=".6"><stop offset="0" stop-color="#fff1c8"/><stop offset="1" stop-color="#e2b866"/></radialGradient>',
         '<rect width="%d" height="%d" fill="#3b3026"/>' % (W, H)]
    # Vaulted ceiling
    o.append('<path d="M0 0 H%d L%d %d Q%d %d %d %d Z" fill="#6f604c"/>' % (W, bx1, by0, fx, by0 - 40, bx0, by0))
    for k in range(1, 6):
        t = k / 6
        lx, rx = 0 + (bx0 - 0) * t, W + (bx1 - W) * t
        yb = 0 + (by0 - 0) * t
        o.append('<path d="M%.1f %.1f Q%.1f %.1f %.1f %.1f" fill="none" stroke="#5a4c3b" stroke-width="%.1f"/>'
                 % (lx, yb + 40 * (1 - t), fx, yb - 30 * (1 - t) - 10, rx, yb + 40 * (1 - t), 6 * (1 - t) + 1))
    # Side walls with shelves
    o.append('<path d="M0 0 L%d %d L%d %d L0 %d Z" fill="url(#mur_g)"/>' % (bx0, by0, bx0, by1, H))
    o.append('<path d="M%d 0 L%d %d L%d %d L%d %d Z" fill="url(#mur_d)"/>' % (W, bx1, by0, bx1, by1, W, H))
    rnd = random.Random(8)
    for side in (-1, 1):
        for k in range(4):
            y_front = 70 + k * 72
            y_back = by0 + (y_front / H) * (by1 - by0)
            x_front = 0 if side < 0 else W
            x_back = bx0 if side < 0 else bx1
            o.append('<path d="M%d %.1f L%d %.1f" stroke="#5b4636" stroke-width="%d"/>'
                     % (x_front, y_front, x_back, y_back, 6))
            # objects along the shelf, shrinking with depth
            for j in range(9):
                t = (j + 0.5) / 9
                xx = x_front + (x_back - x_front) * t
                yy = y_front + (y_back - y_front) * t
                s = 1 - t * 0.8
                col = rnd.choice(["#b5603a", "#4f7a3a", "#d9b66e", "#4a6680", "#9c3b2e", "#e9c440", "#efe2c4"])
                o.append('<rect x="%.1f" y="%.1f" width="%.1f" height="%.1f" rx="%.1f" fill="%s"/>'
                         % (xx - 9 * s, yy - 30 * s, 18 * s, 30 * s, 3 * s, col))
    # Floor tiles
    o.append('<path d="M0 %d L%d %d L%d %d L%d %d Z" fill="#7a5d44"/>' % (H, bx0, by1, bx1, by1, W, H))
    for k in range(-6, 7):
        o.append('<path d="M%.1f %d L%.1f %d" stroke="#5e4633" stroke-width="2"/>' % (fx + k * 150, H, fx + k * 11.7, by1))
    for k in range(1, 6):
        t = (k / 6) ** 1.8
        y = by1 + (H - by1) * t
        o.append('<path d="M0 %.1f H%d" stroke="#5e4633" stroke-width="2"/>' % (y, W))
    # Back: counter, window onto the garden, warm light
    o.append('<rect x="%d" y="%d" width="%d" height="%d" fill="url(#fond_lumiere)"/>' % (bx0, by0, bx1 - bx0, by1 - by0))
    o.append('<rect x="%d" y="%d" width="56" height="64" rx="28" fill="%s"/>' % (fx - 28, by0 + 14, P["feuille_claire"]))
    o.append('<path d="M%d %d v64 M%d %d h56" stroke="#efe2c4" stroke-width="3"/>' % (fx, by0 + 14, fx - 28, by0 + 50))
    o.append('<rect x="%d" y="%d" width="%d" height="34" fill="#6b4a33"/>' % (bx0 + 14, by1 - 34, bx1 - bx0 - 28))
    # Hanging lamps
    for t in (0.35, 0.65, 0.85):
        yy = by0 * t
        o.append('<path d="M%d 0 V%.1f" stroke="#2b2620" stroke-width="2"/>' % (fx, yy + 10))
        o.append('<circle cx="%d" cy="%.1f" r="%.1f" fill="url(#lueur)"/>' % (fx, yy + 24, 70 * (1.2 - t)))
        o.append('<path d="M%.1f %.1f h%.1f l-%.1f -%.1f h-%.1f Z" fill="#2f5a24"/>'
                 % (fx - 18 * (1.2 - t), yy + 22, 36 * (1.2 - t), 8 * (1.2 - t), 12 * (1.2 - t), 20 * (1.2 - t)))
        o.append('<circle cx="%d" cy="%.1f" r="%.1f" fill="%s"/>' % (fx, yy + 24, 5 * (1.2 - t), P["lumiere"]))
    # Front arch (the arcade one stepped through)
    o.append('<path d="M0 0 H%d V%d H%d V120 Q%d -20 70 120 V%d H0 Z" fill="#a6a98c"/>' % (W, H, W - 70, W / 2, H))
    o.append('<path d="M70 %d V120 Q%d -20 %d 120 V%d" fill="none" stroke="#80856b" stroke-width="6"/>' % (H, W / 2, W - 70, H))
    return svg(W, H, "\n".join(o), "Tilo — dans la boutique", ' preserveAspectRatio="xMidYMid slice"')


# --- Icons ---------------------------------------------------------------------------------------
def icone(complete=True):
    """App icon. Full version: rounded square with the light plaster background.
    Adaptive foreground: the tree alone, inside Android's 66 % safe zone."""
    if complete:
        fond = ('<defs><linearGradient id="f" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fbf8ef"/>'
                '<stop offset="1" stop-color="#e9e3cf"/></linearGradient></defs>'
                '<rect width="512" height="512" rx="112" fill="url(#f)"/>')
        return svg(512, 512, fond + '<g transform="translate(40 36) scale(.84)">%s</g>' % arbre())
    return svg(512, 512, '<g transform="translate(103 98) scale(.6)">%s</g>' % arbre(avec_sol=False))


def ecrire(chemin, contenu):
    chemin = os.path.join(RACINE, chemin)
    os.makedirs(os.path.dirname(chemin), exist_ok=True)
    with open(chemin, "w", encoding="utf-8") as f:
        f.write(contenu)
    return chemin


def rendre_png(svg_chemin, png_chemin, taille, fond="transparent"):
    """Rasterises an SVG with headless Chromium (exact rendering, no extra dependency)."""
    with tempfile.TemporaryDirectory() as d:
        page = os.path.join(d, "p.html")
        with open(page, "w") as f:
            f.write('<html><body style="margin:0;background:%s"><img src="file://%s" style="width:%dpx;height:%dpx;display:block"></body></html>'
                    % (fond, svg_chemin, taille, taille))
        sortie = os.path.join(RACINE, png_chemin)
        os.makedirs(os.path.dirname(sortie), exist_ok=True)
        subprocess.run(["chromium", "--headless", "--disable-gpu", "--hide-scrollbars", "--allow-file-access-from-files",
                        "--default-background-color=00000000", "--window-size=%d,%d" % (taille, taille),
                        "--screenshot=%s" % sortie, "file://" + page],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def main():
    logo = svg(512, 512, arbre(), "Tilo")
    ecrire("design/logo.svg", logo)
    ecrire("app/assets/logo.svg", logo)
    ecrire("design/logo-sombre.svg", svg(512, 512, arbre(sombre=True), "Tilo"))
    ecrire("design/icone.svg", icone(True))
    ecrire("design/icone-avant.svg", icone(False))
    ecrire("demo-web/favicon.svg", icone(True))
    for soir, nom in ((False, "jour"), (True, "soir")):
        r = rue(soir)
        ecrire("design/rue-%s.svg" % nom, r)
        ecrire("app/assets/rue/bandeau_%s.svg" % nom, r)
        ecrire("demo-web/rue-%s.svg" % nom, r)
    b = boutique()
    ecrire("design/boutique.svg", b)
    ecrire("app/assets/boutique.svg", b)
    for n in range(NB_MAISONS):
        for soir in (False, True):
            g, h = maison(MAISON_L, 2, n, soir, 100 + n * 13, vitrine_vide=False)  # the app fills the window
            ecrire("app/assets/rue/maison_%d_%s.svg" % (n, "soir" if soir else "jour"),
                   svg(MAISON_L, MAISON_H, DEFS + '<g transform="translate(0 %d)">%s</g>' % (MAISON_H - h, g)))
    if "--png" in sys.argv:
        res = "app/android/app/src/main/res"
        complet = os.path.join(RACINE, "design/icone.svg")
        avant = os.path.join(RACINE, "design/icone-avant.svg")
        for dossier, dp in [("mdpi", 1), ("hdpi", 1.5), ("xhdpi", 2), ("xxhdpi", 3), ("xxxhdpi", 4)]:
            rendre_png(complet, "%s/mipmap-%s/ic_launcher.png" % (res, dossier), int(48 * dp))
            rendre_png(avant, "%s/mipmap-%s/ic_launcher_foreground.png" % (res, dossier), int(108 * dp))
        rendre_png(complet, "design/icone-512.png", 512)
        rendre_png(complet, "demo-web/icone-192.png", 192)
    print("ok")


if __name__ == "__main__":
    main()
