<img src="assets/farbtreu.png" width="96" alt="Farbtreu icon: red, yellow, blue and gray color patches">

# Farbtreu

**Repeatable, measured color for RAW photos, using a test chart you print yourself.**

*Farbtreu* is German for "true to color".

![The same photo before and after the correction](docs/images/before-after.jpg)

*Winter dusk, left as the camera saw it, right corrected with a chart photo taken shortly afterwards (mean ΔE 0.9), with the optional finishing. The colors come from the chart alone, no color slider was touched. Only the exposure was lowered by hand, by 0.3 stops, to keep the mood of the dusk.*

## Why this exists

Correcting colors by hand takes time, and the result depends on the light, the screen and how tired your eyes are. Farbtreu measures instead: one photo of a chart with known colors per scene, and every photo of that scene gets the same reliable correction. Every result has a number, so you can check it.

## What it does

Photograph the chart once per scene. Farbtreu finds it in your RAW files, measures it, works out which photos were taken in the same light, and writes white balance and a camera profile next to every photo. Lightroom Classic and Camera Raw pick them up on import. Your RAW files are never modified.

**The whole workflow fits into one program of about 15 MB:** print the chart, calibrate it, sort the photos, correct the colors, transfer the files. No account, no subscription, no internet connection.

![Checking a chart in Farbtreu](docs/images/check.png)

- **Prints its own chart**: 24 patches and machine-readable markers on a 10 × 15 cm photo print, color managed through your printer's ICC profile, or a PNG for a photo lab (RGB and CMYK profiles). Every print has its own number and its own calibration.
- **Also reads purchased charts**: ColorChecker with 24 patches (Classic, Passport, Mini, Nano, XL, Mega; reference values from November 2014 onwards) and Datacolor SpyderCheckr (SpyderCheckr 24, and the right half of the SpyderCheckr and SpyderCheckr Photo).
- **Scenes on a timeline**: every photo gets the nearest chart, taken before or after it. Drag dividers to correct the grouping.
- **White balance by hand** for photos without a chart: an eyedropper on the RAW data, or temperature and tint.
- **Quick sorting**: mark keepers and goners with a key, filter, and leave goners out of the transfer.
- **Before/after view and fit report** with ΔE2000 for every patch and a cross-check on patches the fit has not seen.
- **Standard output**: temperature and tint, a DCP camera profile and XMP sidecars. Everything stays editable in your raw editor.
- **Library backup** to a folder of your choice, for example in the cloud, shared between your computers.

## Install

**Windows 10/11 (64-bit):** download `Farbtreu-1.6.0.msi` from the [latest release](https://github.com/TheFiMo/Farbtreu/releases/latest) and run it. It installs for the current user and needs no administrator rights. The installer is not code-signed, so Windows may show a warning.

**macOS 11 or later:** build the DMG with `bash build-dmg.sh`. The macOS version has not been tested on real hardware yet.

On first start, Farbtreu asks where to keep its library and, optionally, where to back it up.

## Quick start

1. **Charts → Print**: choose your printer's ICC profile and print. Switch off all color enhancement in the printer driver.
2. Photograph the print next to a neutral gray reference in even daylight.
3. **Calibrate**: click the reference in that photo. The chart is now calibrated. If you own a ColorChecker or SpyderCheckr, you can measure all 24 patches against it instead.
4. Take one photo of the chart in every new light, shortly before or after your subject.
5. Open the memory card in Farbtreu, check the timeline and transfer the corrections.
6. **Restart Lightroom**, then import without a develop preset.

The full guide is in the app under "Help".

## The math, briefly

The chart is rectified with two homographies and sampled in linear sensor data. A quadratic surface removes uneven light. A 3×3 matrix then maps camera RGB to the known colors by weighted least squares, with one hard constraint: neutral must come out exactly neutral.

```math
\min_M \sum_i w_i \,\lVert M c_i - t_i \rVert^2 \quad\text{subject to}\quad M n = y\,(1,1,1)^{\mathsf T}
```

The derivation, the white balance solver, the camera profile and the print compensation are described in **[How it works](docs/how-it-works.md)**.

## The setup it was developed with

| Part | Used here |
|---|---|
| Camera | Nikon Z5 II, 14-bit NEF |
| Printer | Canon SELPHY CP1500, a dye-sublimation photo printer, on postcard-size paper |
| Printer profile | [ICC profile for the CP1500 with Canon KP-36IP paper](https://www.objektiv-guide.de/icc-profil-canon-selphy/) by Der Objektiv-Guide (page in German, also has one for the CP1300). Not included here, please download it there |
| White balance reference | White PTFE thread seal tape, folded into several layers |
| Color reference | Printed color fan deck, photographed next to the first chart in daylight |

**Why plumber's tape?** Sintered PTFE is the classic material for white reflectance standards because it reflects the whole visible spectrum almost equally. Thread seal tape is a cheap relative: in enough layers it is a good neutral white, and it costs about as much as a coffee. It is not a certified standard. A proper gray or white balance card works just as well or better. Clean white [polystyrene foam](https://lists.apple.com/archives/colorsync-users/2015/Sep/msg00030.html) is a good second choice. Copy paper, white fabric and tissues often contain optical brighteners, which make them bluish in daylight, and the tint of white plastic is anyone's guess.

**Why not a printed gray card?** The printer mixes gray from colored dyes. Such a gray looks neutral in one light and tinted in another. Farbtreu therefore measures the residual cast of every print once and divides it out from then on.

## Which print to choose

**Recommended: a fine art print from a photo lab, on matte cotton paper.** Gray should stay gray in every light, so the paper white should be neutral and the surface free of glare. These are the values predicted from the ICC profiles of four papers:

| Print | Paper tint (b\*, 0 is neutral) | Darkest gray (L\*, target 20) | Mean distance to the target colors (ΔE2000) |
|---|---|---|---|
| **Saal Digital FineArt, Hahnemühle Photo Rag** | **−0.1** | 27 | **2.2** |
| Canon SELPHY CP1500, at home | −3.1 | 23 | 2.6 |
| Saal Digital Art Line | −6.4 | 33 | not compared |
| Saal Digital SoftTouch matte | −8.2 | 30 | 5.4 |

A bluish paper white often points to optical brighteners, which glow more in daylight than under LED light. Calibration removes a constant tint, but not one that changes with the light. The SELPHY print remains the quick and cheap option.

To order one:

1. In **Charts → Print**, choose "Photo lab" and the lab's ICC profile for exactly this paper.
2. Save the PNG and order it as a 10 × 15 cm print. Switch off automatic image enhancement and check that no marker is cropped.
3. Calibrate the print like any other. The profile only predicts the colors.

These numbers are predictions. A chart on Photo Rag has not been measured yet.

## Accuracy: what to expect

### Is a home-printed chart good enough?

Yes. A photo print and some plumber's tape **cut the color error of the camera JPEG in half**, from 8.2 to 4.0. That is about 70 % of the way to a genuine ColorChecker.

This was tested with a new ColorChecker Passport, side by side in the same photos. Every row shows how far its 24 patches are from their true colors:

| Correction | Mean error (ΔE2000) |
|---|---|
| None: JPEG straight from the camera, automatic white balance | 8.2 |
| **Home-printed chart, color values from:** | |
| Printer's ICC profile only | 5.0 |
| **ICC profile + neutral gray reference** | **4.0** |
| Color fan deck + neutral gray reference | 3.5 |
| **For comparison:** | |
| Standard camera profile, white balance set perfectly on the ColorChecker's gray patches | 2.8 |
| The ColorChecker itself | 2.1 |

What do these numbers mean? As a rough guide, it depends on the color and the viewer:

| ΔE2000 | What you see |
|---|---|
| below 1 | practically nothing |
| 1 to 3 | a slight difference, hard to notice unless both versions are side by side |
| 3 to 6 | visible side by side, rarely noticed in a single photo |
| above 6 | increasingly obvious |

**So a good ICC profile and a calibrated gray patch are probably all you need.** The gray reference costs next to nothing and brings the biggest single gain on the print. The fan deck improves the numbers a little more, but in the photo at the top of this page the difference is only ΔE 0.6 on average, which is practically invisible. Without the gray reference, the same photo turns visibly yellower (ΔE 2.1).

**White balance does most of the work, and it is the hard part.** The 2.8 of the standard camera profile is a best case: its white balance was set on the gray patches of the very ColorChecker it was tested on. In a real scene there is rarely a neutral surface to click on, and judging it by eye is what this project wants to avoid. With the same perfect white balance, the printed charts reach 2.9 to 3.5.

**A similar error does not mean a similar picture.** The two miss in opposite directions:

| Correction | Color intensity (chroma, true value = 100 %) |
|---|---|
| Standard camera profile | 92 % (duller, green only 79 %) |
| Home-printed charts | 106 to 116 % (more vivid, yellow 120 to 140 %) |
| ColorChecker | 100 % |

That is why photos corrected with the printed chart look clearly more vivid. The truth lies in between. If you own a ColorChecker, calibrate your print against it once.

Part of the JPEG's error is not a mistake either: the camera adds contrast and keeps some of the warm light on purpose.

The largest remaining errors are strong yellows and oranges, which come out too saturated.

This is one printer, one print, one camera and one warm LED lamp (about 2500 K), averaged over six photos. The same test in daylight is still to come. Details: [How it works](docs/how-it-works.md#12-comparison-with-a-colorchecker).

### Good to know

- **The comparison above is a first check, not a full validation.** Colors are traced to a color fan deck and neutral to PTFE tape.
- The low ΔE in the screenshot comes from the calibration photo itself. It shows that the fit is consistent, not how accurate the chart is.
- A second print, compensated with the measurements of the first, reduced the largest blue deviation of the gray patches from 8.0 % to 2.1 %, both measured in the same photo.
- Results are most reliable in daylight. Under artificial light, dyes and real-world pigments can shift differently (metamerism).
- Prints fade. Store them in the dark and recalibrate from time to time.
- Tested with one camera and one printer. Other Bayer cameras (NEF, NRW, DNG, ARW, CR2, CR3, RAF, ORF, RW2) should work but are untested. Chart photos in Nikon High Efficiency (HE/HE*) are not supported.
- A genuine ColorChecker Passport was found in all six test photos. SpyderCheckr detection has only been tested on synthetic images.

## Your data

Everything stays on your computer. Farbtreu has no account, no telemetry and makes no network requests. Uninstalling does not touch the library. It contains:

| Item | Content |
|---|---|
| `charts/` | one file per chart with color values and calibration |
| `deleted/` | charts deleted in the app, with their calibration photos. You can empty it, but wait until all your computers have synced |
| `calibration-photos/` | copy of the photo each chart was calibrated with (about 30 MB each) |
| `profiles/` | copies of the camera profiles written |
| `settings.json`, `scenes.json` | settings and scenes changed by hand |
| `log.txt` | what was transferred and when |

The default location is `Documents/Farbtreu`. The location you choose at first start is remembered in `library.txt` in your user settings folder (`%APPDATA%\Farbtreu` on Windows, `~/Library/Application Support/Farbtreu` on macOS).

## Hardware

[`hardware/`](hardware/) contains a slim 3D-printable folding case for the chart (3MF, STEP, SolidCraft source).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Test results with other cameras, printers and genuine color charts are especially welcome.

## License

[MIT](LICENSE). Bundled libraries and fonts: [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

Farbtreu is an independent project. ColorChecker, Lightroom, Camera Raw, Nikon, Canon and SELPHY are trademarks of their respective owners, who neither sponsor nor endorse it.
