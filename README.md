<img src="assets/farbtreu.png" width="96" alt="Farbtreu icon: red, yellow, blue and gray color patches">

# Farbtreu

**Photograph a color chart once per scene. Farbtreu does the color correction.**

*Farbtreu* is German for "true to color".

![The same photo before and after the correction](docs/images/before-after.jpg)

*Winter dusk, left as the camera saw it, right corrected with a chart photo taken shortly afterwards (mean ΔE 0.9), with the optional finishing. The colors come from the chart alone, no color slider was touched. Only the exposure was lowered by hand, by 0.3 stops, to keep the mood of the dusk.*

## What is this about?

Farbtreu takes the guesswork out of color correction for RAW photos. It is made for you if:

- **You already own a color chart** (ColorChecker or SpyderCheckr) and want an easier, automated way to use it. Farbtreu finds the chart in your photos, measures it and applies the result to the whole scene.
- **You want to make color grading easier** and do not own a chart yet. Farbtreu lets you print one or order it from a photo lab, for a few euros instead of around 100.

## The workflow

1. **Photograph the chart** once in every new light.
2. **Take your photos** as usual.
3. **Open the memory card in Farbtreu.** It finds the charts, groups the photos into scenes and gives every scene its own white balance and color profile.
4. **Import into Lightroom Classic or Camera Raw.** The corrections are already there, and everything stays editable.

That is all. No sliders, no hunting for something gray in the picture. Your RAW files are never modified.

<img src="docs/images/case.png" width="380" alt="3D model of the folding chart case, half open, with a pocket for one half of the chart on each side">

**Always with you:** the chart fits into a slim [3D-printed folding case](#hardware) that goes into any camera bag.

## What it can do

**One program of about 15 MB** for everything: print the chart, calibrate it, sort the photos, correct the colors, transfer the files. No account, no subscription, no internet connection.

![Checking a chart in Farbtreu](docs/images/check.png)

- **Prints its own chart**: 24 patches and machine-readable markers on a 10 × 15 cm photo print, color managed through your printer's ICC profile, or a PNG for a photo lab (RGB and CMYK profiles). Every print has its own number and its own calibration.
- **Also reads purchased charts**: ColorChecker with 24 patches (Classic, Passport, Mini, Nano, XL, Mega; reference values from November 2014 onwards) and Datacolor SpyderCheckr (SpyderCheckr 24, and the right half of the SpyderCheckr and SpyderCheckr Photo).
- **Scenes on a timeline**: every photo gets the nearest chart, taken before or after it. Drag dividers to correct the grouping.
- **White balance by hand** for photos without a chart: an eyedropper on the RAW data, or temperature and tint.
- **Quick sorting**: mark keepers and goners with a key, filter, and leave goners out of the transfer.
- **Before/after view and fit report** with ΔE2000 for every patch and a cross-check on patches the fit has not seen.
- **Standard output**: temperature and tint, a DCP camera profile and XMP sidecars. Everything stays editable in your raw editor.
- **Library backup** to a folder of your choice, for example in the cloud, shared between your computers.

## Which chart do you need?

If you already own a ColorChecker or SpyderCheckr, you are done: skip this section. Otherwise:

> **Recommended: order a fine art print online.** For a few euros, a photo lab prints your chart on bright white, matte cotton paper. No printer needed, no glare, neutral grays, and the lab provides the matching color profile. A good choice is Hahnemühle Photo Rag, the most neutral white in the [paper comparison](docs/how-it-works.md#13-paper-comparison). Calibrate it once and you are ready to go.

**All four ways, most accurate first:**

| Way | Rough cost | What to expect |
|---|---|---|
| **1. Buy a chart**: ColorChecker or SpyderCheckr | from about 80 € | Most accurate. Works right away, no calibration needed |
| **2. Order a print** on matte fine art paper from a photo lab | about 5 € plus 5 € shipping | **Recommended, best value.** Its accuracy in photos has not been measured yet |
| **3. Print it yourself** on a photo printer within reach | the price of one photo print | With a gray reference, it cuts the color error of the camera JPEG in half. Look online for an ICC profile that matches your printer **and** paper |
| **4. Order a standard matte photo print** | well under 1 € plus shipping | Fine as a spare. The paper is slightly bluish |

**Calibrate every print once** (ways 2 to 4). Use the best reference you can get:

1. **A ColorChecker or SpyderCheckr**, borrowed is fine: put it next to your print in even daylight, take one photo, and Farbtreu transfers all 24 colors.
2. **A neutral gray or white balance card**: one click corrects the color cast. This is enough for most people.
3. **White PTFE thread seal tape** in several layers: the same, for the price of a coffee.

**Ordering from a lab:** in **Charts → Print** choose "Photo lab" and the lab's ICC profile for exactly this paper, save the PNG and order it as a 10 × 15 cm print. Switch off image enhancement and make sure nothing is cropped. Several prints from the same order can share one calibration. The [paper comparison](docs/how-it-works.md#13-paper-comparison) shows what to look for.

## Install

**Windows 10/11 (64-bit):** download `Farbtreu-1.6.0.msi` from the [latest release](https://github.com/TheFiMo/Farbtreu/releases/latest) and run it. It installs for the current user and needs no administrator rights. The installer is not code-signed, so Windows may show a warning.

**macOS 11 or later:** build the DMG with `bash build-dmg.sh`. The macOS version has not been tested on real hardware yet.

On first start, Farbtreu asks where to keep its library and, optionally, where to back it up.

## Quick start

**With a ColorChecker or SpyderCheckr, start at step 4.** No printing, no calibration.

1. **Charts → Print**: save the chart for a photo lab (recommended), or print it yourself with your printer's ICC profile. Switch off all color enhancement.
2. Photograph the print next to a neutral gray reference in even daylight.
3. **Calibrate**: click the reference in that photo. The chart is now calibrated. If you own a ColorChecker or SpyderCheckr, you can measure all 24 patches against it instead.
4. Take one photo of the chart in every new light, shortly before or after your subject.
5. Open the memory card in Farbtreu, check the timeline and transfer the corrections.
6. **Restart Lightroom**, then import without a develop preset.

The full guide is in the app under "Help".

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

As a rough guide, a difference below 1 is practically invisible, 1 to 3 is hard to notice, and above 6 it becomes increasingly obvious.

- **The gray reference brings the biggest gain** on a print and costs next to nothing.
- **The standard camera profile looks good here because its white balance was perfect**: it was set on the very chart it was tested on. In a real scene there is rarely a neutral surface to click on.
- **Similar error, different picture:** the standard profile reaches only 92 % of the true color intensity, the printed charts 106 to 116 %, the ColorChecker 100 %. That is why photos corrected with the print look more vivid, sometimes a little too much in yellow and orange.

This is one printer, a few prints, one camera and one warm LED lamp (about 2500 K), averaged over six photos. The same test in daylight is still to come. Details: [How it works](docs/how-it-works.md#12-comparison-with-a-colorchecker).

### Good to know

- **The comparison above is a first check, not a full validation.** Colors are traced to a color fan deck and neutral to PTFE tape.
- The low ΔE in the screenshot comes from the calibration photo itself. It shows that the fit is consistent, not how accurate the chart is.
- A second print, compensated with the measurements of the first, reduced the largest blue deviation of the gray patches from 8.0 % to 2.1 %, both measured in the same photo.
- Results are most reliable in daylight. Under artificial light, dyes and real-world pigments can shift differently (metamerism).
- Prints fade. Store them in the dark and recalibrate from time to time.
- Tested with one camera and one printer. Other Bayer cameras (NEF, NRW, DNG, ARW, CR2, CR3, RAF, ORF, RW2) should work but are untested. Chart photos in Nikon High Efficiency (HE/HE*) are not supported.
- A genuine ColorChecker Passport was found in all six test photos. SpyderCheckr detection has only been tested on synthetic images.

## Hardware

[`hardware/`](hardware/) contains a slim 3D-printable folding case that protects the chart from light and scratches. The hinge is printed too and clips together without a pin. There are three versions:

| Version | Magnets |
|---|---|
| Full | small ones keep the case closed, two larger ones on the back hold it on metal |
| Without rear magnets | only the small ones that keep it closed |
| Without magnets | none |

## Why this exists

Correcting colors by hand takes time, and the result depends on the light, the screen and how tired your eyes are. Farbtreu measures instead: one photo of a chart with known colors per scene, and every photo of that scene gets the same reliable correction. Every result has a number, so you can check it.

## The math, briefly

The chart is rectified with two homographies and sampled in linear sensor data. A quadratic surface removes uneven light. A 3×3 matrix then maps camera RGB to the known colors by weighted least squares, with one hard constraint: neutral must come out exactly neutral.

```math
\min_M \sum_i w_i \,\lVert M c_i - t_i \rVert^2 \quad\text{subject to}\quad M n = y\,(1,1,1)^{\mathsf T}
```

The derivation, the white balance solver, the camera profile and the print compensation are described in **[How it works](docs/how-it-works.md)**.

## Why Rust?

Because the whole thing is 15 MB. RAW decoding, color management, chart detection, printing and the user interface sit in a single executable, and the installer is about 8 MB. There is no runtime to install and no bundled browser.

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

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Test results with other cameras, printers and genuine color charts are especially welcome.

## License

[MIT](LICENSE). Bundled libraries and fonts: [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

Farbtreu is an independent project. ColorChecker, Lightroom, Camera Raw, Nikon, Canon and SELPHY are trademarks of their respective owners, who neither sponsor nor endorse it.
