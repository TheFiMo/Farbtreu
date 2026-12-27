<img src="assets/farbtreu.png" width="96" alt="Farbtreu icon: red, yellow, blue and gray color patches">

# Farbtreu

**True colors for RAW photos. Photograph a color chart, Farbtreu does the rest.**

![The same photo before and after the correction](docs/images/before-after.jpg)

*Left as the camera saw it, right corrected by the chart. No color slider was touched, only the exposure was lowered by 0.3 stops.*

## How it works

1. **Photograph the chart** once in every new light.
2. **Open the memory card in Farbtreu.** It finds the chart, groups your photos into scenes and corrects the white balance and colors of each scene.
3. **Import into Lightroom Classic or Camera Raw.** Everything is already set and stays editable.

Your RAW files are never modified. One program of 15 MB, no account, no subscription, no internet connection.

## Is it for you?

- **You own a ColorChecker or SpyderCheckr:** Farbtreu reads it automatically. Install it and start.
- **You do not own a chart:** get one for a few euros instead of around 100. Farbtreu creates it for you.

![Checking a chart in Farbtreu](docs/images/check.png)

## Get your chart

**The best way: order it as a fine art print.** Bright white, matte cotton paper, neutral grays, no glare.

1. In **Charts → Print**, choose "Photo lab" and the color profile of the paper, then save the PNG.
2. Order it as a 10 × 15 cm print, without cropping and without image enhancement.
3. Calibrate it once: photograph it in daylight next to a gray card and click the card. Done.

| Paper | Cost | |
|---|---|---|
| **[Hahnemühle Photo Rag](https://www.saal-digital.de/service/profibereich/hahnemuehle-fineart-photo-rag-r/)** ([profile](https://www.saal-digital.eu/fileadmin/downloads/softproof/SaalDigital_FineArt_PhotoRag.zip)) | about 5 € plus shipping | **Our recommendation**, the most neutral paper |
| [Matte photo print](https://www.saal-digital.de/service/profibereich/fujifilm-crystal-archive-dp-ii-professional-matt/) ([profile](https://www.saal-digital.de/fileadmin/downloads/softproof/SaalDigital_PhotoPrints_matte.zip)) | under 1 € plus shipping | The best cheap option |
| Your own photo printer, e.g. Canon SELPHY ([profile](https://www.objektiv-guide.de/icc-profil-canon-selphy/)) | one photo print | Ready in a minute |

We compared the papers of a photo lab: **[see all results with links to the profiles](docs/how-it-works.md#13-paper-comparison)**.

**No gray card?** Several layers of white PTFE thread seal tape work too. **Know someone with a ColorChecker?** Farbtreu can transfer all 24 colors from it to your print.

## How accurate is it?

Mean color error (ΔE2000, lower is better), measured on a ColorChecker in the same photos:

| | Daylight | Warm LED light |
|---|---|---|
| JPEG straight from the camera | 7.9 | 8.2 |
| Gray card and the standard camera profile, best case | 2.6 | 2.8 |
| **Home-printed chart, calibrated with a gray reference** | **2.4** | **4.0** |
| Home-printed chart, colors measured as well | 1.7 | 3.5 |
| ColorChecker | 1.4 | 2.1 |

**Is a gray card enough?** With a modern camera, in most cases yes. The right white balance does most of the work. But you have to put something in the photo anyway, and the chart is a gray card that also gives you the color profile. No extra work: Farbtreu finds it, sets the white balance and writes the profile.

- **In daylight** the profile brings livelier colors. With measured colors, the print is as accurate as a second ColorChecker (1.7).
- **Under warm artificial light** the standard profile was better. Turn off "Color matrix" and Farbtreu uses the chart as a gray card only.

[Method and all results](docs/how-it-works.md#12-comparison-with-a-colorchecker)

## Why not just click on something white?

![Camera JPEG, white balance clicked on the white wall, and Farbtreu](docs/images/white-balance.jpg)

Because white is rarely neutral. The gable wall is slightly cream, so clicking on it turns the whole photo too blue. We tried ten "neutral" surfaces in this photo, and every one gave a different result: ΔE 2 to 15 away from the chart correction. The chart takes out the guessing. [All ten surfaces](docs/how-it-works.md#white-balance-by-hand) · [All methods in one photo](docs/how-it-works.md#all-methods-in-one-photo)

## Always with you

<img src="docs/images/case.png" width="320" alt="3D model of the folding chart case, half open">

A slim folding case for the 3D printer protects the chart in your camera bag. The hinge simply clips together. Three versions, with and without magnets: **[hardware](hardware/)**

## Install

**Windows 10/11:** download `Farbtreu-1.7.1.msi` from the [latest release](https://github.com/TheFiMo/Farbtreu/releases/latest) and run it. No administrator rights needed. The installer is not code-signed, so Windows may show a warning.

**macOS 11 or later (not tested yet):** download `Farbtreu-1.7.1.dmg` from the [latest release](https://github.com/TheFiMo/Farbtreu/releases/latest), open it and drag Farbtreu into Applications. The app is not notarized by Apple. If macOS blocks the first start, allow it under System Settings → Privacy & Security → “Open Anyway”. You can also build it yourself with `bash build-dmg.sh`. Please report what works and what does not under [Issues](https://github.com/TheFiMo/Farbtreu/issues).

After the transfer, restart Lightroom once and import without a develop preset. The full guide is in the app under "Help".

## Why I built it

Correcting colors by hand takes time, and the result depends on the light, the screen and how tired your eyes are. Farbtreu measures instead: one photo of a chart with known colors per scene, and every photo of that scene gets the same reliable correction. Every result has a number, so you can check it.

**Why Rust?** Because the whole thing is 15 MB.

## More

- [How it works](docs/how-it-works.md): the math, the measurements, the limits and where your data is stored
- [Contributing](CONTRIBUTING.md): results with other cameras and printers are very welcome
- [Changelog](CHANGELOG.md)

[MIT license](LICENSE). Bundled libraries and fonts: [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt). Farbtreu is an independent project. ColorChecker, SpyderCheckr, Lightroom, Camera Raw, Nikon, Canon, SELPHY, Hahnemühle and Saal Digital are trademarks of their respective owners, who neither sponsor nor endorse it.
