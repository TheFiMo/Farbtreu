# How it works

![The chart](images/chart.png)

```mermaid
flowchart LR
  A[RAW photo] --> B[Find markers]
  B --> C[Measure 24 patches]
  C --> D[Remove uneven light]
  D --> E[Neutral point]
  E --> F[Color matrix]
  F --> G[Temperature and tint]
  F --> H[Camera profile]
  G --> I[XMP next to the photo]
  H --> I
```

## 1. Finding the chart

Each half of the chart carries four ArUco markers (dictionary 4x4_1000). The marker numbers encode the serial number, eight per chart, which allows 125 different charts. A marker only counts if all 16 bits match exactly, and three of the four markers of each half must fit the geometry of the chart. Every marker contributes four corners, refined to subpixel precision by fitting straight lines to its edges.

A homography $`H`$ maps chart coordinates to image coordinates:

```math
\begin{pmatrix} u \\ v \\ 1 \end{pmatrix} \sim H \begin{pmatrix} x \\ y \\ 1 \end{pmatrix}
```

$`H`$ has eight degrees of freedom and is found by least squares from up to 16 points per half. The halves are solved separately, so the chart may be folded in the middle.

### Purchased charts

A ColorChecker or SpyderCheckr has no markers. Farbtreu looks for plain areas of similar size, grows a grid from them that may follow the perspective, and tries every 6×4 section in four rotations. A section counts if a matrix maps its 24 colors to the known ones with a mean ΔE of at most 9. The chart with the smallest error wins, so both types are told apart by their colors alone.

| Chart | Patches | Reference values |
|---|---|---|
| ColorChecker Classic, Passport, Mini, Nano, XL, Mega | all 24 | X-Rite, November 2014 onwards |
| SpyderCheckr 24 | all 24 | Datacolor, "SpyderCheckr Color Data V2" |
| SpyderCheckr, SpyderCheckr Photo | right half, columns E to H | the same |

Both list a small color cast for their gray patches, which is divided out. For the SpyderCheckr it is about +4 % in red and −4 % in blue. An [independent measurement](https://www.chromaxion.com/information/SpyderCheckr_Technical_Report.pdf) of one early card from 2010 found −1 % and −2 %. The manufacturer values are used, but the white balance from a SpyderCheckr is uncertain by that difference.

## 2. Measuring

Farbtreu reads the linear sensor data, one RGB value per 2×2 Bayer block, and takes the median over the center of each patch. Medians ignore dust and hot pixels. Patches above 97 % of saturation are discarded.

Light is rarely even across the chart. The gray background is sampled to the left and right of every patch, and a quadratic surface is fitted to it for each half:

```math
L(x,y) = a_0 + a_1 x + a_2 y + a_3 x^2 + a_4 xy + a_5 y^2, \qquad c_i = \tilde c_i \,\frac{\bar L}{L(x_i,y_i)}
```

$`\tilde c_i`$ is the raw reading of patch $`i`$, $`c_i`$ the reading in even light.

### Two halves, two lights

When the case is slightly folded, the halves face different directions. Each half therefore has its own homography and its own light surface. If the *color* of the background differs by more than 2.5 % between the halves, which is more than the unevenness of a print, the halves are matched to their common mean.

### Reflections

A glossy or satin surface adds reflected light. Within one half it is roughly the same everywhere, so patch $`i`$ on half $`h`$ appears as

```math
c_i = I_h\,(r_i + v_h)
```

with the light $`I_h`$, the camera response $`r_i`$ to the patch and the reflection $`v_h`$. A 3×3 matrix has no constant term and cannot absorb $`v_h`$. Farbtreu searches the pair $`(v_1, v_2) \ge 0`$ with the smallest mean ΔE after the matrix fit and subtracts it. Values below 1 % of a white surface are ignored. Purchased charts have one value for all patches.

On the first real walk, four of 15 charts showed reflections of 6 to 15 %. Compared with charts taken minutes before or after, the error fell from ΔE 5.9 to 0.7 in the clearest case.

A patch that misses its color by more than ΔE 10 and by more than five times the average of the others, for example under a finger, is left out. At most three patches can be dropped this way.

### Simulation

`src/sim.rs` renders all chart types through a pinhole camera: turned, tilted, folded, small, blurred, noisy, unevenly lit, reflecting and partly covered. `cargo test --release table -- --ignored --nocapture` prints the complete table. A genuine ColorChecker Passport has since been found in six out of six photos. The SpyderCheckr has only been tested in this simulation so far.

## 3. Neutral point

A printed gray is never quite neutral. During calibration, the chart and a neutral reference $`p`$ are in the same photo, and Farbtreu stores how far each gray patch $`k`$ is off:

```math
e_k^R = \frac{c_k^R / c_k^G}{p^R / p^G}, \qquad e_k^B = \frac{c_k^B / c_k^G}{p^B / p^G}
```

In later photos the reference is no longer needed. The calibrated patches give the camera's response to a true neutral in that light:

```math
n = \left( \frac{1}{K}\sum_k \frac{c_k^R / c_k^G}{e_k^R},\; 1,\; \frac{1}{K}\sum_k \frac{c_k^B / c_k^G}{e_k^B} \right)
```

The darkest patch is left out because stray light distorts it most. The spread between the patches is shown as the uncertainty of the neutral point.

### Calibrating against a purchased chart

If a ColorChecker or SpyderCheckr lies next to the print, its matrix $`M`$ and neutral point $`n`$ are calculated first (sections 3 and 4). They turn the readings of all 24 printed patches into colors, and $`e_k`$ follows with $`n`$ in place of $`p`$. The overall lightness is matched to the previous values by the median ratio, because the light is never equally bright on both charts. In the simulation, a ColorChecker is found from about 10 % of the photo width, a printed chart from about 13 %.

Strictly speaking, $`e_k`$ holds only for light similar to that of the calibration photo, because dyes and reference have different spectra.

## 4. Color matrix

The matrix $`M`$ maps camera RGB $`c_i`$ to linear target colors $`t_i`$. Without weighting, bright patches would dominate, so each patch is weighted by the inverse of its brightness:

```math
\min_M \sum_i w_i^2 \,\lVert M c_i - t_i \rVert^2, \qquad w_i = \frac{1}{\bar t_i + 0.03}
```

A color error in neutral areas is the first thing people notice. Neutral is therefore not just another data point but a hard constraint, $`M n = y\,(1,1,1)^{\mathsf T}`$. With $`A`$ the matrix of weighted camera values, a Lagrange multiplier gives a closed-form update for each row $`m_j`$ of the unconstrained solution:

```math
m_j \leftarrow m_j + \left(y - m_j^{\mathsf T} n\right)\frac{(A^{\mathsf T}A)^{-1} n}{n^{\mathsf T}(A^{\mathsf T}A)^{-1} n}
```

$`y`$ is the luminance the unconstrained matrix gives for neutral. The correction moves the matrix as little as possible, measured by the fit error itself.

The matrix has no offset and only nine parameters for 24 patches. That is deliberate: it stays linear in exposure and cannot bend colors to match noise.

## 5. How good is the fit?

Errors are given as ΔE2000, a color difference formula weighted to human perception. Below 1 a difference is barely visible, from 3 it is obvious.

A small error on the patches used for the fit proves little. The **cross-check** leaves out one patch at a time, fits the matrix to the other 23 and tests it on the missing one:

```math
\mathrm{CV} = \frac{1}{N}\sum_{i=1}^{N} \Delta E_{00}\!\left(M_{(-i)}\,c_i,\; t_i\right)
```

If the cross-check is close to the mean error, the matrix generalizes to colors it has not seen.

## 6. White balance as temperature and tint

The neutral point has to become two slider values. A camera's standard profile contains two color matrices, for warm and cool light, which are interpolated in reciprocal temperature:

```math
C(T) = g\,C_1 + (1-g)\,C_2, \qquad g = \frac{1/T - 1/T_2}{1/T_1 - 1/T_2}
```

The white point in XYZ is $`C(T)^{-1} n`$, but $`C`$ itself depends on the temperature being sought. Farbtreu solves this as a fixed-point iteration:

```math
T_{k+1} = \mathrm{CCT}\!\left( C(T_k)^{-1}\, n \right)
```

CCT is Robertson's method: 31 lines of constant color temperature in the CIE 1960 (u, v) diagram, interpolated between neighbors. The distance from the Planckian locus becomes the tint. The result is only used if it reproduces $`n`$ to within 1 %.

### Without a chart

The eyedropper takes the median over 17×17 raw pixels around the clicked spot as $`n`$ and goes the same way. The photo keeps the standard profile of the camera, so single hues are not corrected. The preview uses $`C(T)^{-1}`$ with the white point moved to D50.

## 7. Camera profile

The DCP profile keeps the color matrices of the standard profile, so temperature and tint mean the same as everywhere else. Its forward matrix carries the measured correction:

```math
F = S\, P\, M\, \mathrm{diag}(n)
```

$`P`$ converts linear sRGB to XYZ at D50. $`S`$ is a diagonal matrix that scales each row so that $`F\,(1,1,1)^{\mathsf T}`$ is exactly the D50 white point.

Lightroom accepts a profile only if the camera name is spelled exactly as Adobe spells it. The layout of the file seems to matter too: with the directory at the end of the file, Lightroom recorded no camera and reported "Profile missing". `dcp_layout` therefore writes it at the beginning.

## 8. Compensating the printer

Printer profiles are averages. From a calibrated print, Farbtreu knows the profile error of every patch, measured minus predicted: $`\varepsilon_i = \mathrm{Lab}^{\text{meas}}_i - f(d_i)`$, where $`f`$ is the ICC prediction for device color $`d`$. For the next print it searches the device color whose expected result is closest to the target:

```math
d_i^{*} = \arg\min_{d}\; \Delta L^2 + 2.25\left(\Delta a^2 + \Delta b^2\right), \qquad \Delta = f(d) + \varepsilon_i - \mathrm{Lab}^{\text{target}}_i
```

Hue counts more than lightness, because a small lightness error is harmless while a cast is not. The search tries the 26 neighbors in RGB space and halves its step from 16 down to 1. For the gray background, $`\varepsilon`$ is interpolated between the six gray patches.

The print file is 1748 × 1181 pixels at 300 dpi, with edges pre-sharpened because dye-sublimation prints are soft.

**Photo lab:** a lab converts files to its printer itself. The file is therefore written in Adobe RGB (1998) with the profile embedded and without sharpening. The prediction $`f`$ runs from Adobe RGB through the profile of the lab, RGB or CMYK, relative colorimetric with black point compensation, and back to Lab. It assumes that the lab converts the same way.

## 9. Scenes

A chart photo applies to photos of the same camera up to $`v`$ minutes before and after it, 10 by default. In practice the subject often comes first and the chart second, so both directions count equally. Between two charts at times $`t_A`$ and $`t_B`$, the border $`k`$ is placed where

```math
k^{*} = \arg\min_{k}\; \sum_{n \lt k}(t_n - t_A) + \sum_{n\ge k}(t_B - t_n) - 2\,(t_k - t_{k-1})
```

The first two terms assign every photo to the nearer chart, the last one moves the border into a pause, so that a series of the same subject is not split. Photos outside the range of any chart stay uncorrected.

Chart photos taken directly after one another share a scene. Farbtreu then uses the one with the smallest mean ΔE and does not average: reflections and shadows push the values in one direction only, so an average would carry the error along.

Charts whose markers are too small at half resolution are searched again at full resolution.

Farbtreu also compares the camera's own light value and auto white balance with those at the chart. Large differences produce the hint "Different light?". It is only a hint, because auto white balance also varies with the subject.

## 10. Finishing (optional)

Finishing is taste, not correction, and can be switched off. The exposure is raised until the 95th luminance percentile reaches a fixed level, by at most 2.5 stops and never downwards. It stops earlier when strong colors on more than 2 % of the photo would push their strongest channel above 90 %, because a red roof would otherwise turn pale long before it is bright. Lamps and their glow stay below that share. Highlights and blacks follow from the 99.5th and 1st percentile. Everything is written as ordinary slider values.

## 11. Marks

Keeper and goner are written as `xmpDM:pick` (1 or -1) and `xmpDM:good`. A removed mark is written as 0, photos that were never marked are not touched. Chart photos can be marked as goners automatically, a mark set by hand wins.

## Limits of the method

- **Metamerism:** two surfaces can match in daylight and differ under LED light. One matrix cannot fix that, a chart in the same light only reduces it.
- **Three channels:** a camera does not see like the human eye. No 3×3 matrix maps every spectrum correctly.
- **Reference chain:** the result can never be better than the neutral reference and the color values of the chart. Section 12 compares it with a genuine ColorChecker, in daylight and under LED light.

## 12. Comparison with a ColorChecker

**Question:** how good is a chart whose color values are only predicted by the printer's ICC profile?

### Daylight

**Setup:** two self-printed charts (SELPHY CP1500), a new ColorChecker Passport from Calibrite and an older one from X-Rite, all in the same photo. Daylight of about 8000 K, three exposures over more than two stops, no overexposed patches. Every correction is tested on the 24 patches of the new ColorChecker, with the method described under "Warm LED light":

| Correction | Mean ΔE2000 | Hue and chroma only | Chroma |
|---|---|---|---|
| Camera JPEG, automatic white balance | 7.9 | 5.7 | 87 % |
| Camera JPEG, neutralized on the gray patches | 5.6 | 2.5 | 90 % |
| Standard camera profile, neutral point from the gray patches | 2.6 | 2.3 | 86 % |
| Printed charts, ICC profile only | 3.2 | 2.6 | 103 % |
| **Printed charts, ICC profile and calibrated gray patches** | **2.4** | **1.7** | **99 %** |
| **Printed charts, color fan deck and calibrated gray patches** | **1.7** | **1.2** | **96 %** |
| *Older ColorChecker* | *1.7* | *1.1* | *101 %* |
| *New ColorChecker, fitted to itself* | *1.4* | *0.8* | *102 %* |

The rows for the printed charts are the average of two charts. With calibrated gray patches, a single one reached 2.6 and 2.2 with the profile, 1.7 and 1.8 with the fan deck.

- **With fan deck colors, the prints are as good as the second ColorChecker.** Neither the fan deck nor the PTFE gray reference was derived from a ColorChecker.
- **The neutral point agrees with the ColorChecker** within 1.5 % in red and blue.
- **Exposure hardly matters:** the results of the charts differ by about 0.1 (standard deviation) between the three exposures.
- **The largest remaining error is cyan** (5.6 to 5.9). It is also the worst patch for the ColorChecker itself (3.6).

### Warm LED light

**Setup:** a new ColorChecker Passport and a self-printed chart in the same plane, six photos, warm LED light of about 2500 K, no overexposed patches. The light falloff was estimated from the white card, the gray patches and the paper borders, and removed.

**Method:** the matrix $`M`$ is calculated from the printed chart alone, including the neutral constraint and the reflection search described above. It is then applied to the 24 patches of the ColorChecker and compared with the manufacturer values. Brightness is matched on three gray patches, because only color is of interest here. Only the assumed color values of the printed chart change between the rows, the photos and raw readings are the same.

| Color values of the printed chart | Neutral point | Mean ΔE2000 |
|---|---|---|
| ICC profile, absolute colorimetric | from the profile | 5.0 |
| ICC profile, absolute colorimetric | calibrated gray patches | 4.0 |
| Color fan deck | calibrated gray patches | 3.5 |
| *ColorChecker, fitted to itself* | *its own gray patches* | *2.1* |

The last row is the floor for a 3×3 matrix with this camera in this light. It is an advantage for the ColorChecker, because it is tested on the patches it was fitted to.

**Effect on a real photo** (the one in the README, taken at dusk), compared with the correction based on the fan deck:

| Color values | Mean ΔE2000 | Visible change |
|---|---|---|
| ICC profile and calibrated gray patches | 0.6 | practically none |
| ICC profile only | 2.1 | yellower |

**Without a chart**, same photos, same patches, same brightness matching:

| Correction | Mean ΔE2000 | Hue and chroma only |
|---|---|---|
| Camera JPEG, automatic white balance | 8.2 | 5.5 |
| Camera JPEG, neutralized on the gray patches | 6.0 | 2.8 |
| Standard camera profile, neutral point from the gray patches | 2.8 | 2.5 |
| *Printed chart, fan deck values* | *3.5* | *3.3* |
| *ColorChecker, fitted to itself* | *2.1* | *1.9* |

“Hue and chroma only” sets the lightness of every patch to its true value and so leaves out the contrast curve of the camera. The standard profile was applied with its matrix and hue/saturation table for tungsten light, without its tone curve. Both neutralized rows use the gray patches of the ColorChecker itself, which is the best case and rarely available in practice. They show that the neutral point decides most of the result.

**Same neutral point for all:** if the printed charts also get the neutral point of the ColorChecker's gray patches, only the colors are compared. Chroma is the sum over the 18 color patches, relative to the manufacturer values, averaged over the six photos:

| Correction | Mean ΔE2000 | Chroma |
|---|---|---|
| Standard camera profile | 2.8 | 92 % |
| Printed chart 1 | 2.9 | 106 % |
| Printed chart 2 | 3.5 | 117 % |
| Printed chart 3 | 3.1 | 109 % |
| *ColorChecker, fitted to itself* | *2.1* | *100 %* |

The standard profile is too dull, the printed charts are too vivid, mostly in yellow and orange.

### White balance by hand

**Question:** how close do you get without a chart, by clicking on something that looks neutral?

**Setup:** the photo from the README, taken at dusk with some warm lamps. Ten surfaces were used as the neutral point, each with the standard camera profile. The distance is the mean ΔE2000 to the correction with the chart, at the same brightness and contrast:

| Neutral point | Distance to the chart correction |
|---|---|
| *Calibrated gray patches of the chart* | *0.8* |
| White building in the background | 2.1 |
| Letter box | 2.9 |
| Stone step | 3.5 |
| **White gable wall (shown in the README)** | **4.0** |
| Gray road | 5.0 |
| Window shutter | 5.5 |
| Cobblestones | 8.4 |
| White wall at the entrance | 9.0 |
| *Camera JPEG, automatic white balance* | *9.6* |
| Concrete base of the garage | 11.3 |
| White wall next to the door | 14.7 |

The median of the ten surfaces is 5.3. All of them make the photo too blue, because the surfaces are slightly warm or lit by the lamps. The chart correction is the reference here, not an absolute truth. How accurate it is was measured with the ColorChecker, see above. The images are simulated with the same tone curve for all versions, not exported from Lightroom.

### All methods in one photo

![The same photo with six corrections, from the camera JPEG to a chart calibrated with a ColorChecker](images/comparison.jpg)

| Correction | Distance (mean ΔE2000) |
|---|---|
| 1 Camera JPEG, automatic white balance | 10.6 |
| 2 White balance clicked on the white gable wall, standard camera profile | 4.8 |
| 3 Chart, printer profile only | 1.7 |
| **4 Chart, printer profile and neutral gray** | **1.3** |
| 5 Chart, color fan deck and neutral gray | 1.1 |
| *6 Chart, calibrated with a ColorChecker in daylight* | *reference* |

**The step from no chart to any chart is the big one.** How the chart was calibrated is hardly visible in this photo. The distances differ slightly from the table above, because the reference here is version 6 instead of version 5.

### Remaining errors under LED light

**What remains:** strong yellows and oranges come out too saturated, by 10 to 16 units in b\* with the fan deck values. The neutral point is 3 to 4 % too high in red, which leaves grays about 2 units too green in a\*. The gray patches were calibrated in daylight, so metamerism is the likely cause.

**Limits:** one printer, one profile, one print, one camera, one light source. The device colors of this print had already been compensated with an earlier measurement (section 8), the profile then predicted the result for these colors. With a poor or unsuitable profile the first two rows will be worse. In daylight all errors are clearly smaller, see above.

## 13. Paper comparison

We analyzed all 35 ICC profiles of one photo lab, [Saal Digital](https://www.saal-digital.de/en/service/professional-zone/softproof-and-icc-profile/), plus the SELPHY used at home. These are the papers offered as photo or fine art prints. Every name links to the paper, every "ICC" to its color profile:

| Paper | Profile | Surface | Paper tint (b\*) | Darkest gray (L\*) | Color range | ΔE2000 to target | Brighteners |
|---|---|---|---|---|---|---|---|
| [**Hahnemühle Photo Rag**](https://www.saal-digital.de/service/profibereich/hahnemuehle-fineart-photo-rag-r/) | [ICC](https://www.saal-digital.eu/fileadmin/downloads/softproof/SaalDigital_FineArt_PhotoRag.zip) | matte cotton | **−0.1** | 27 | 89 % | **2.2** | not known |
| [Hahnemühle Museum Etching](https://www.saal-digital.de/service/profibereich/hahnemuehle-fineart-museum-etching/) | [ICC](https://www.saal-digital.eu/fileadmin/downloads/softproof/SaalDigital_FineArt_MuseumEtching.zip) | matte, textured | +1.9 | 28 | 89 % | 2.4 | not known |
| [Hahnemühle Hemp](https://www.saal-digital.de/service/profibereich/hahnemuehle-hemp-natural-line/) | [ICC](https://www.saal-digital.eu/fileadmin/downloads/softproof/SaalDigital_FineArt_Hemp.zip) | matte, slightly textured | +2.1 | 28 | 90 % | 2.5 | not known |
| [Hahnemühle Bamboo](https://www.saal-digital.de/service/profibereich/hahnemuehle-bamboo-natural-line/) | [ICC](https://www.saal-digital.eu/fileadmin/downloads/softproof/SaalDigital_FineArt_Bamboo.zip) | matte, smooth | +3.6 | 28 | 89 % | 2.7 | not known |
| [Hahnemühle Baryta](https://www.saal-digital.de/service/profibereich/hahnemuehle-fineart-baryta/) | [ICC](https://www.saal-digital.eu/fileadmin/downloads/softproof/SaalDigital_FineArt_Baryta_03-15.zip) | glossy | −4.6 | 21 | 95 % | 2.7 | yes |
| [Photo print, matte](https://www.saal-digital.de/service/profibereich/fujifilm-crystal-archive-dp-ii-professional-matt/) | [ICC](https://www.saal-digital.de/fileadmin/downloads/softproof/SaalDigital_PhotoPrints_matte.zip) | matte | −4.7 | 21 | 93 % | 3.2 | yes |
| [Photo print, silk](https://www.saal-digital.de/service/profibereich/fujifilm-crystal-archive-dp-ii-professional-silk/) | [ICC](https://www.saal-digital.de/fileadmin/downloads/softproof/SaalDigital_PhotoPrints_portrait-silk.zip) | honeycomb texture | −4.4 | 20 | 93 % | 3.2 | yes |
| [Photo print, glossy](https://www.saal-digital.de/service/profibereich/fujifilm-crystal-archive-dp-ii-professional-glaenzend/) | [ICC](https://www.saal-digital.de/fileadmin/downloads/softproof/SaalDigital_PhotoPrints_glossy.zip) | glossy | −4.9 | 20 | 94 % | 3.3 | yes |
| [Kunstdruck (Art Print)](https://www.saal-digital.de/service/profibereich/kunstdruck/) | [ICC](https://www.saal-digital.com/fileadmin/downloads/softproof/SaalDigital_PhotoPrints_ArtPrint.zip) | fine texture | −1.6 | 32 | 83 % | 4.2 | yes |
| [SoftTouch matte](https://www.saal-digital.de/service/profibereich/softtouch-matt/) | [ICC](https://www.saal-digital.eu/fileadmin/downloads/softproof/SaalDigital_PhotoPrints_SoftTouch.zip) | velvety matte | −8.2 | 30 | 82 % | 5.4 | yes |
| [Art Line](https://www.saal-digital.de/service/profibereich/art-line/) | [ICC](https://www.saal-digital.de/fileadmin/downloads/softproof/SaalDigital_Portfolio_ArtLine.zip) | slightly rough | −6.4 | 33 | 75 % | 6.0 | yes |
| Canon SELPHY CP1500, at home | [ICC](https://www.objektiv-guide.de/icc-profil-canon-selphy/) | glossy | −3.1 | 23 | 92 % | 2.6 | unclear |

**How to read it:**

- **Paper tint:** 0 is neutral, negative is bluish, positive is yellowish. Neutral is best, because gray should stay gray in every light.
- **Darkest gray:** the darkest patch of the chart, the target is 20. Lower is better.
- **Color range:** how strong the printed colors are compared with the target colors.
- **ΔE2000 to target:** how closely the paper reproduces the intended colors. This is not the error in a photo, because Farbtreu works with the colors the paper really shows.
- **Brighteners:** optical brighteners glow more in daylight than under LED light, so the paper changes its tint with the light. "Yes" means that the measurements stored in the profile show the typical sign, a clear peak in blue. "Not known" means that the profile contains no spectral measurements.

**Our choice is Photo Rag:** the most neutral white, the smallest distance to the target colors and a matte surface without glare. Its profile matches its own 2433 measured patches with a mean ΔE of 0.3. **The best cheap matte paper is the matte photo print.** SoftTouch and Art Line are not a good choice for a chart.

All values are calculated from the profiles, a finished chart on Photo Rag has not been measured yet. The profiles belong to their providers and are not included here. A ZIP with all Saal profiles is available [here](https://www.saal-digital.eu/fileadmin/downloads/softproof/SaalDigital_ICC.zip).

## 14. The setup it was developed with

| Part | Used here |
|---|---|
| Camera | Nikon Z5 II, 14-bit NEF |
| Printer | Canon SELPHY CP1500, a dye-sublimation photo printer, on postcard-size paper |
| Printer profile | [ICC profile for the CP1500 with Canon KP-36IP paper](https://www.objektiv-guide.de/icc-profil-canon-selphy/) by Der Objektiv-Guide (page in German, also has one for the CP1300). Not included here, please download it there |
| White balance reference | White PTFE thread seal tape, folded into several layers |
| Color reference | Printed color fan deck, photographed next to the first chart in daylight |

**Why plumber's tape?** Sintered PTFE is the classic material for white reflectance standards because it reflects the whole visible spectrum almost equally. Thread seal tape is a cheap relative: in enough layers it is a good neutral white, and it costs about as much as a coffee. It is not a certified standard. A proper gray or white balance card works just as well or better. Clean white [polystyrene foam](https://lists.apple.com/archives/colorsync-users/2015/Sep/msg00030.html) is a good second choice. Copy paper, white fabric and tissues often contain optical brighteners, which make them bluish in daylight, and the tint of white plastic is anyone's guess.

**Why not a printed gray card?** The printer mixes gray from colored dyes. Such a gray looks neutral in one light and tinted in another. Farbtreu therefore measures the residual cast of every print once and divides it out from then on.

### Good to know

- The comparison in section 12 covers one camera, one printer and two kinds of light. Colors are traced to a color fan deck and neutral to PTFE tape.
- The low ΔE in the screenshot in the README comes from the calibration photo itself. It shows that the fit is consistent, not how accurate the chart is.
- A second print, compensated with the measurements of the first, reduced the largest blue deviation of the gray patches from 8.0 % to 2.1 %, both measured in the same photo.
- Results are most reliable in daylight. Under artificial light, dyes and real-world pigments can shift differently (metamerism).
- Prints fade. Store them in the dark and recalibrate from time to time.
- Tested with one camera and one printer. Other Bayer cameras (NEF, NRW, DNG, ARW, CR2, CR3, RAF, ORF, RW2) should work but are untested. Chart photos in Nikon High Efficiency (HE/HE*) are not supported.
- A genuine ColorChecker Passport was found in all six test photos. SpyderCheckr detection has only been tested on synthetic images.

## 15. Your data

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

## Source files

| File | Purpose |
|---|---|
| `src/main.rs` | User interface (egui), settings, workflow |
| `src/scene.rs` | Read photos, build scenes, preview, XMP, transfer |
| `src/core.rs` | Find and measure the chart, compute the correction, write the DCP |
| `src/chart.rs` | Charts, print file, printing, library and backup |
| `src/marker.rs` | Marker patterns |
| `src/guide.rs` | Text of the help |

A chart file (`charts/FT-0001.json`) contains serial number, name, printer, profile, date and the origin of the values, plus `patches` (24 entries with Lab, D50, 2°) and `gray` (the deviations $`e_k`$).

Backup works in both directions for charts: the newer version wins, the older one is kept as `.bak`. Calibration photos and camera profiles are fetched if they are missing locally. Settings are only backed up. Charts deleted in the app are moved to `deleted` in the library and `Deleted charts` in the backup, everything with this number that is older than the deletion follows on the next sync. Nothing else is deleted in the backup, except that "Move …" empties the old place once everything has arrived at the new one.
