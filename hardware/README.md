# Chart case

A slim folding case that holds the two halves of the printed chart, closes with magnets and protects the patches from light and scratches.

| File | Content |
|---|---|
| `case-left.3mf`, `case-right.3mf` | the two printable halves |
| `chart-case.step` | complete case for any CAD program |
| `chart-case.sc` | parametric source for SolidCraft |

The hinge is part of the print and clips together without a pin. The magnets sit in the frame and the grip edge, not behind the chart.

## Adjusting the fit

Printers differ. These parameters control how tight the hinge is:

| Parameter | Default | Change |
|---|---|---|
| `detent_grip` | 0.6 mm | 0.5 mm if the halves do not clip together |
| `bump_play` | −0.15 mm | −0.1 mm for an easier hinge, −0.2 mm for a stiffer one |

**Status:** this version, with the tighter hinge, has not been test-printed yet.
