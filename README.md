# Farbtreu

**Repeatable colour for RAW photos, using a test chart you print yourself.** *(Deutsch: [README.de.md](README.de.md))*

Photograph the chart once per scene. Farbtreu finds it in your RAW files, measures it, works out which photos were taken in the same light, and writes white balance and a camera profile next to every photo. Lightroom Classic and Camera Raw pick them up on import. Your RAW files are never modified.

![Checking a chart in Farbtreu](docs/bilder/pruefen.png)

The user interface is currently **German only**.

## What it does

- **Print your own chart**: 24 patches and machine-readable markers on a 10 × 15 cm photo print, colour managed through your printer's ICC profile. Every print has its own number and its own calibration.
- **Or use a ColorChecker** with 24 patches (Classic, Passport, Mini; reference values from November 2014 onwards).
- **Scenes on a timeline**: photos are grouped by chart and by pauses. Drag dividers to correct the grouping.
- **Before/after view and fit report** with ΔE2000 for every patch.
- **Standard output**: white balance as temperature and tint, a DCP camera profile and XMP sidecars. Everything stays editable in your RAW converter.
- **Library backup** to a folder of your choice, for example in the cloud, shared between your computers.

## Install

**Windows 10/11 (64-bit):** run `Farbtreu-1.0.0.msi`. It installs for the current user and needs no administrator rights. The installer is not code-signed, so Windows may show a warning.

**macOS 11 or later:** build the DMG yourself with `bash dmg-bauen.sh`. The macOS version has not been tested yet.

## Quick start

1. **Charts → 1 Drucken**: choose your printer's ICC profile and print. Turn off all colour enhancement in the printer driver.
2. Photograph the print next to a neutral grey reference in even daylight.
3. **3 Eichen**: click the grey reference in that photo. The chart is now calibrated.
4. Put the chart into the first photo of every scene, then shoot normally.
5. Open the memory card in Farbtreu, check the timeline and transfer the corrections.
6. **Restart Lightroom**, then import without a develop preset.

## Accuracy: what to expect

- A home-printed chart is only as good as its reference. White balance relies on your neutral grey reference. The colour patches start from the printer profile's prediction, unless you measure the print against a ColorChecker in the same photo.
- Results are most reliable in daylight. Under artificial light, printed inks and real-world pigments can shift differently.
- Prints fade. Store them in the dark and recalibrate from time to time.
- Developed and tested with a Nikon Z5 II and a Canon SELPHY CP1500. Other Bayer cameras (NEF, NRW, DNG, ARW, CR2, CR3, RAF, ORF, RW2) should work but are untested. Chart photos in Nikon High Efficiency (HE/HE*) are not supported.
- ColorChecker detection has only been tested on synthetic images so far.

## Your data

Everything stays on your computer. Farbtreu has no account, no telemetry and makes no network requests. The library is in `Documents/Farbtreu`. Uninstalling does not touch it.

## Hardware

[`hardware/`](hardware/) contains a slim 3D-printable folding case for the chart (3MF, STEP, SolidCraft source).

## Build and contribute

See [CONTRIBUTING.md](CONTRIBUTING.md) and [how it works](docs/funktionsweise.md) (German).

## License

[MIT](LICENSE). Bundled libraries and fonts: [DRITTLIZENZEN.txt](DRITTLIZENZEN.txt).

Farbtreu is an independent project. ColorChecker, Lightroom, Camera Raw, Nikon, Canon and SELPHY are trademarks of their respective owners, who neither sponsor nor endorse it.
