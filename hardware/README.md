# Chart case

A slim folding case that holds the two halves of the printed chart and protects the patches from light and scratches.

<img src="../docs/images/case.png" width="380" alt="3D model of the case, half open">

## Three versions

Print one left and one right half:

| Version | Thickness of one half / closed | Left half | Right half |
|---|---|---|---|
| **Full**: closes with magnets, sticks to metal | 4.6 / 9.4 mm | `case-left.3mf` | `case-right.3mf` |
| **Without rear magnets**: closes with magnets | 3.6 / 7.4 mm | `case-left-no-rear-magnets.3mf` | `case-right-no-rear-magnets.3mf` |
| **Without magnets**: held only by the friction of the hinge | 3.0 / 6.2 mm | `case-left-no-magnets.3mf` | `case-right-no-magnets.3mf` |

Always print two halves of the same version, the hinge only fits at equal thickness.

Each version also comes as `.step` for any CAD program and as `.sc`, the parametric source for SolidCraft: `chart-case`, `chart-case-no-rear-magnets` and `chart-case-no-magnets`.

**Magnets:** four round ones, 5 mm wide and 2.65 mm high, in the corners. The full version also needs two rectangular ones, 19 × 9 × 2.65 mm, on the back. Check the polarity before you glue them in. None of them sits behind the chart.

The hinge is part of the print and clips together without a pin.

## Size

Each pocket is 75.4 × 100.4 mm and 0.6 mm deep, enough for fine art paper of about 0.46 mm plus thin adhesive tape. It holds one half of a 10 × 15 cm print cut down the middle (75 × 100 mm) and the slightly narrower halves of a postcard print (74 × 100 mm). The open case measures about 168 × 123 mm, including the grip edges. For other prints, change `card_w`, `card_h` and `card_deep`; `card_play` is the clearance.

## Adjusting the fit

Printers differ. These parameters control how tight the hinge is:

| Parameter | Default | Change |
|---|---|---|
| `detent_grip` | 0.6 mm | 0.5 mm if the halves do not clip together |
| `bump_play` | −0.15 mm | −0.1 mm for an easier hinge, −0.2 mm for a stiffer one |

**Status:** the hinge has been printed and works well with the default values. The current versions with larger pockets have not been printed yet.
