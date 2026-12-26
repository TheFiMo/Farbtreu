# Funktionsweise

## Aufbau des Quellcodes

| Datei | Aufgabe |
|---|---|
| `src/main.rs` | Oberfläche (egui), Einstellungen, Ablauf |
| `src/scene.rs` | Fotos einlesen, Szenen bilden, Vorschau, XMP, Übertragen |
| `src/core.rs` | Chart finden und messen, Korrektur rechnen, DCP schreiben |
| `src/chart.rs` | Charts, Druckdatei, Drucken, Sicherung |
| `src/marker.rs` | Markermuster (ArUco 4x4_250) |
| `src/guide.rs` | Text der Hilfe |

## Vom Foto zur Korrektur

1. **Finden:** Acht Marker je Chart verraten Lage und Seriennummer. Je Chart sind acht Markernummern belegt, daher sind höchstens 31 eigene Charts möglich. Beide Hälften werden getrennt entzerrt, das Chart darf also geknickt sein.
2. **Messen:** Gemessen wird in den RAW-Daten der Kamera, nicht in einem JPEG. Der graue Hintergrund liefert den Helligkeitsverlauf, der herausgerechnet wird. Ausgefressene Felder zählen nicht.
3. **Neutralpunkt:** Er kommt aus den geeichten Graufeldern. Beim Eichen wird einmal festgehalten, wie weit jedes Graufeld vom Neutralgrau abweicht.
4. **Farbmatrix:** Eine 3×3-Matrix bringt die Kamerawerte möglichst nah an die Sollfarben. Der Farbfit zeigt ΔE2000 je Feld und eine Kreuzprüfung, bei der jedes Feld einmal ausgelassen wird.
5. **Ausgeben:** Weißabgleich als Temperatur und Tönung, passend zu den Matrizen des Standardprofils der Kamera, dazu ein DCP-Profil mit der Farbmatrix und je Foto eine XMP-Datei.

## Szenen

Jede Szene hat ein Ankerfoto, meist das Chartfoto. Ein neues Chart oder eine lange Pause beginnt eine neue Szene. Liegt das erste Chart weiter hinten, gilt es auch für die Fotos davor. Von Hand gesetzte Trenner stehen in `zuordnung.json`.

## Kameraprofil (DCP)

Lightroom nimmt ein Profil nur an, wenn der Kameraname genau so geschrieben ist wie bei Adobe. Außerdem zählt offenbar der Dateiaufbau: Stand das Verzeichnis am Dateiende, trug Lightroom keine Kamera ein und meldete „Profil fehlt“. `dcp_layout` schreibt es deshalb an den Anfang und ergänzt Signatur, Kopiererlaubnis und Urheber. Neue Profile liest Lightroom erst beim Start ein.

## Chart-Datei

`charts/FT-0001.json` enthält Nummer, Name, Drucker, ICC-Profil, Datum und Herkunft der Werte, dazu:

- `patches`: 24 Felder mit Kennung, Name und Lab-Wert (D50, 2°)
- `gray`: je Graufeld das Verhältnis Rot/Grün und Blau/Grün zum Neutralgrau

## Drucken

Die Druckdatei hat 1748 × 1181 Pixel bei 300 dpi. Das ICC-Profil ist schon eingerechnet, deshalb muss der Druckertreiber Farbkorrekturen auslassen. „Farbstich ausgleichen nach“ nutzt die Messung eines früheren Drucks und sucht je Feld die Gerätefarbe, die dem Sollwert am nächsten kommt.

## Sicherung

Charts werden in beide Richtungen abgeglichen: Die neuere Fassung gilt, die ältere bleibt als `.bak`. Eichfotos und Kameraprofile werden hin kopiert und geholt, wenn sie hier fehlen. Einstellungen werden nur gesichert. In der Sicherung wird nichts gelöscht, nur „Verschieben …“ leert den alten Ort, nachdem am neuen alles liegt.
