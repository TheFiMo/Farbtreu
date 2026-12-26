# Chart case

A slim folding case that holds the two halves of the printed chart, closes with magnets and protects the patches from light and scratches.

| File | Content |
|---|---|
| `case-left.3mf`, `case-right.3mf` | the two printable halves |
| `chart-case.step` | complete case for any CAD program |
| `chart-case.sc` | parametric source for SolidCraft |

The hinge is part of the print and clips together without a pin. The magnets sit in the frame and the grip edge, not behind the chart.

## Size

Each pocket is 75.4 × 100.4 mm and 0.6 mm deep, enough for fine art paper of about 0.46 mm plus thin adhesive tape. It holds one half of a 10 × 15 cm print cut down the middle (75 × 100 mm) and the slightly narrower halves of a postcard print (74 × 100 mm). The open case measures about 168 × 123 mm, including the grip edges. For other prints, change `card_w`, `card_h` and `card_deep`; `card_play` is the clearance.

## Adjusting the fit

Printers differ. These parameters control how tight the hinge is:

| Parameter | Default | Change |
|---|---|---|
| `detent_grip` | 0.6 mm | 0.5 mm if the halves do not clip together |
| `bump_play` | −0.15 mm | −0.1 mm for an easier hinge, −0.2 mm for a stiffer one |

**Status:** the hinge has been printed and works well with the default values. The larger pockets have not been printed yet.
