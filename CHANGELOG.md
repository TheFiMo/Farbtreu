# Changelog

## 1.8.0 (2026-12-28)

- New choice for chart photos when transferring: “mark as goners”. They stay with the others and are flagged as rejected. Marks set by hand win

## 1.7.1 (2026-12-27)

- Finishing starts with gentler values: sharpness 40 instead of 60, contrast 0 instead of 20. Values already saved stay as they are, “Default values” switches to the new ones

## 1.7.0 (2026-12-27)

- The chart in use is outlined in the photo, under Photos as well as when calibrating and checking. This also shows which one counts if there are two ColorCheckers
- The note that a small ΔE is no proof on the calibration photo also appears if the original photo on the memory card is open
- Numbers of deleted charts are no longer given to the next print

## 1.6.1 (2026-12-27)

- Shorter text on the About page

## 1.6.0 (2026-12-26)

- Charts can be deleted, their number becomes free again. The files stay in the folder `deleted` of the library. The deletion also applies to the backup folder and to other computers that use it, once they run this version
- 125 instead of 31 different charts. Existing prints stay valid

## 1.5.0 (2026-12-26)

- Charts from a photo lab: the PNG is saved in Adobe RGB with embedded profile, the ICC profile of the lab predicts the printed colors. CMYK profiles are supported
- Errors in the ICC profile are shown next to the profile instead of only in the status bar

## 1.4.1 (2026-12-26)

- Calibrating a print: choose between neutral gray (standard) and a color chart. The instructions, the list of suitable references and the calibration step follow the choice
- A hint appears if the calibration photo was taken in warm light
- The previous calibration is kept as `.json.bak`
- The window opens the way it was last closed: size, maximized or full screen

## 1.4.0 (2026-12-26)

- Several charts in one photo: all charts found are listed, and you can choose which one gives the correction. The choice is remembered and can be undone
- Calibrating next to a ColorChecker or SpyderCheckr: choose between the neutral reference and measuring all 24 patches. Fixed: this measurement could not be reached, and with several prints it used the most visible one instead of the selected one
- “2 Photograph” lists what can serve as a neutral reference, and what to avoid
- The window opens maximized, F11 switches to full screen

## 1.3.3 (2026-12-26)

- The program icon is shown on the about page
- The name is no longer repeated below the title bar
- The chosen view stays while browsing, chart photos still open with the color fit
- Photos without a correction show the unchanged photo as “After”
- Fixed: if a preview failed, the previous photo stayed visible

## 1.3.2 (2026-12-26)

- White and black point: the exposure is raised less when larger areas of strong color, such as a red roof, would turn pale

## 1.3.1 (2026-12-26)

- Marks use the keys common in raw editors: P keeper, X goner, U unmark. A divider is now placed with D

## 1.3.0 (2026-12-26)

- Datacolor SpyderCheckr: SpyderCheckr 24 and the right half of the SpyderCheckr and SpyderCheckr Photo are found and evaluated
- White balance by hand for photos without a chart: temperature and tint, or an eyedropper in the photo. Can be reused for other photos and whole scenes
- Mark photos as keeper (K) or goner (G), filter by mark, leave goners out when copying or moving. Marks are written to the XMP file as pick flags
- Undo also works in the second step

## 1.2.0 (2026-12-26)

- Reflections on the chart are calculated and subtracted, separately for each half
- Halves in light of different color are matched
- A covered patch is left out
- ColorChecker: found at much steeper angles
- Canon SELPHY: print file for the memory card, the only way to a semi-gloss or satin print
- Simulated chart photos with folded, tilted and reflecting charts as tests

## 1.1.1 (2026-12-26)

- The choice for chart photos is now also available for “In place”
- Chart photos can be deleted after the transfer, on request and after a confirmation

## 1.1.0 (2026-12-26)

After the first real walk with the chart.

- A chart photo now applies to photos shortly before and after it (10 minutes by default). Between two charts, the nearer one counts
- Much smaller charts are found, by a second search at full resolution
- A chart photo can be dragged onto a scene without a chart
- Several charts in a scene: the one with the smallest ΔE is used, another can be chosen
- Hint for chart photos with a high ΔE, usually caused by reflections
- When copying or moving, chart photos can go to a subfolder or be left out

## 1.0.0 (2026-12-26)

First public version.

- Print, photograph, calibrate and check a test chart
- 24-patch ColorChecker as an alternative
- Scenes on a timeline, before/after view, color fit report
- White balance, camera profile and XMP for Lightroom Classic and Camera Raw
- Choice of library and backup folder at first start
- Backup of the whole library, the folder can be moved from within the app
- Windows installer (MSI) without administrator rights
- Libraries from earlier German test versions are converted automatically
