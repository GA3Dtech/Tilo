# Tilo's visual identity

![Board: logo, icon, palette, street by day and by evening, inside a shop, houses of the app](planche.png)

Two images carry Tilo: **a linden tree**, majestic and calm, and **an arcaded market street**
of a Swiss old town (Bern, Murten, Thun, Aarberg). The tree is the brand; the street is the
world you walk through in the app.

All the art is generated from one palette by [`outils/generer.py`](outils/generer.py), so the
logo, the app and the demo always agree. Edit the script, not the SVG files:

```bash
python3 design/outils/generer.py          # SVG (design/, app/assets/, demo-web/)
python3 design/outils/generer.py --png    # also Android launcher icons and PNG favicons (headless chromium)
```

## The linden (`logo.svg`, `icone.svg`)

The linden (*Tilia*, *tilleul*, *Linde*) is the tree of the village square: people met, talked,
danced and settled disputes under it (*Dorflinde*, *Gerichtslinde*). Murten's linden is part of
the town's story. Tilo is named after it.

- A **broad, low dome** on a **short, sturdy trunk** with a flared base: old, rooted, sheltering.
  Wider than tall, so it reads as calm rather than as a pointing arrow.
- Three greens for depth, light from the upper left, a few **blossom clusters** in linden yellow.
- Branches show under the canopy: a network that grows from one trunk.
- Flat shapes only, so it holds at 48 px (launcher icon) and in one colour.

Files: `logo.svg` (light backgrounds), `logo-sombre.svg` (dark backgrounds), `icone.svg` (app icon,
rounded square on lime plaster), `icone-avant.svg` (Android adaptive foreground, safe zone),
`icone-512.png`.

Don'ts: no heart shape (Tilo has no likes), no gradients inside the mark, do not stretch it, do not
put it on busy pictures without its plaster tile.

## The arcaded street (`rue-jour.svg`, `rue-soir.svg`)

A walk under the arcades (*Lauben*): narrow, deep houses, eaves to the street, each with its shop
under a stone arch; cellars (*Keller*) under the pavement reached by wooden hatches
(*Kellerhals*); a café under the arcade, a figure fountain, a clock tower closing the street, the
Alps on the horizon, and the linden at the head of the street.

- **Day** for the light theme, **evening** (lit windows and shop windows, stars) for the dark theme.
- No words in the drawings (the street is the same in all six languages): shops show painted
  signs (cup, book, bread, key, leaf, scissors).

### What the street means in the app

| In the street | In Tilo | State |
|---|---|---|
| A narrow house, its shop and window | A person; their **showcase** in the window | App: Network → Street |
| Stepping into the shop, deep and narrow | A person's **page** (showcase, then current posts) | App: shop header |
| The linden at the head of the street | Trust: sponsorship, **votations**, moderation juries (the old *Gerichtslinde*) | idea |
| The café under the arcades | **Discussions** | idea |
| The cellars | **Articles** and events (Bern's cellars hold theatres, bars, galleries) | idea |
| The fountain | The **neighbourhood** (where local news is shared) | idea |
| The clock tower | **Sync** and its journal | idea |

## Palette

| Name | Hex | Use |
|---|---|---|
| Linden night | `#1e3b17` | dark headers, text on light |
| Linden green | `#2f5a24` | primary, crown shadow |
| Middle green | `#4f7a3a` | Flutter seed colour |
| Leaf | `#6f9a3a` | crown |
| Light leaf | `#9cc66a` | highlights, green on dark |
| Blossom | `#e9c440` | accent, focus rings, blossom |
| Lime plaster | `#f4f1e8` | backgrounds, icon tile |
| Bernese sandstone | `#a6a98c` | facades, arches |
| Murten ochre | `#d9b66e` | facades |
| Terracotta | `#a9573a` | roofs |
| Lamp light | `#f7d488` | lit windows, shop windows in the evening |

Façades also use cream, pink, pale green and blue-grey lime plaster: see `FACADES` in the script.

## Type

- Headings: **Fraunces** (warm serif, like painted shop signs). Text: **Instrument Sans**.
  Used by the web demo (Google Fonts).
- The Flutter app uses the system fonts for now, with the system serif for names painted on shop
  fronts. Bundling Fraunces in the app is a possible next step (OFL licence).

## Where it is used

- Android launcher icon (adaptive: `mipmap-anydpi-v26/ic_launcher.xml`, background `#F4F1E8`).
- App: welcome screen (street banner + logo), Network → Street (one house per person,
  `app/lib/ecrans/rue_dessin.dart`), a person's page (inside the shop), light and dark themes.
- Web demo: favicon, header mark, street banner in the Street tab.
