# Farbtreu

**Verlässliche Farben für RAW-Fotos, mit einem Testchart, das du selbst druckst.** *(English: [README.md](README.md))*

Du fotografierst das Chart einmal je Szene. Farbtreu findet es in den RAW-Dateien, misst es aus, erkennt, welche Fotos im selben Licht entstanden sind, und legt Weißabgleich und Kameraprofil neben jedes Foto. Lightroom Classic und Camera Raw übernehmen beides beim Import. Die RAW-Dateien werden nie verändert.

![Ein Chart prüfen](docs/bilder/pruefen.png)

## Was es kann

- **Eigenes Chart drucken**: 24 Farbfelder und maschinenlesbare Marker auf einem Foto 10 × 15 cm, gerechnet mit dem ICC-Profil deines Druckers. Jeder Druck hat eine eigene Nummer und eine eigene Eichung.
- **Oder einen ColorChecker verwenden**, mit 24 Feldern (Classic, Passport, Mini; Herstellerwerte ab November 2014).
- **Szenen auf einer Zeitleiste**: Fotos werden nach Chart und Pausen gruppiert, Trenner lassen sich verschieben.
- **Vorher/Nachher und Farbfit** mit ΔE2000 je Feld.
- **Übliche Formate**: Weißabgleich als Temperatur und Tönung, DCP-Kameraprofil und XMP-Dateien. Im Raw-Programm bleibt alles änderbar.
- **Sicherung der Bibliothek** in einen Ordner deiner Wahl, zum Beispiel in der Cloud, gemeinsam für mehrere Rechner.

## Installieren

**Windows 10/11 (64 Bit):** `Farbtreu-1.0.0.msi` ausführen. Installiert wird für den angemeldeten Benutzer, Administratorrechte sind nicht nötig. Das Installationspaket ist nicht signiert, Windows zeigt deshalb womöglich eine Warnung.

**macOS ab 11:** DMG mit `bash dmg-bauen.sh` selbst bauen. Die Mac-Fassung ist noch nicht getestet.

**Aktualisieren:** neues MSI ausführen, die alte Version wird ersetzt. **Entfernen:** Windows-Einstellungen, „Installierte Apps“. Deine Bibliothek bleibt in beiden Fällen erhalten.

## Erste Schritte

1. **Charts → 1 Drucken**: ICC-Profil des Druckers wählen und drucken. Farbverbesserungen im Druckertreiber ausschalten.
2. Den Druck neben einem Neutralgrau bei gleichmäßigem Tageslicht fotografieren.
3. **3 Eichen**: im Foto auf das Neutralgrau klicken. Damit ist das Chart geeicht.
4. Am Anfang jeder Szene ein Foto mit dem Chart machen, danach normal fotografieren.
5. Speicherkarte in Farbtreu öffnen, Zeitleiste prüfen, Korrekturen übertragen.
6. **Lightroom neu starten**, dann ohne Entwicklungsvorgabe importieren.

Die vollständige Anleitung steht im Programm unter „Hilfe“.

## Wie genau ist das?

- Ein selbst gedrucktes Chart ist nur so gut wie sein Bezug. Der Weißabgleich hängt an deinem Neutralgrau. Die Farbfelder beginnen mit der Vorhersage des Druckerprofils, außer du misst den Druck an einem ColorChecker im selben Foto ein.
- Am verlässlichsten ist Tageslicht. Bei Kunstlicht können sich Druckfarben und echte Pigmente unterschiedlich verschieben.
- Drucke bleichen aus. Dunkel lagern und ab und zu neu eichen.
- Entwickelt und getestet mit Nikon Z5 II und Canon SELPHY CP1500. Andere Kameras mit Bayer-Sensor (NEF, NRW, DNG, ARW, CR2, CR3, RAF, ORF, RW2) sollten gehen, sind aber ungetestet. Chartfotos in Nikon High Efficiency (HE/HE*) gehen nicht.
- Die Erkennung des ColorCheckers ist bisher nur an künstlichen Bildern geprüft.

## Deine Daten

Alles bleibt auf deinem Rechner: kein Konto, keine Auswertung, keine Netzwerkzugriffe. Die Bibliothek liegt in `Dokumente/Farbtreu`:

| Ordner oder Datei | Inhalt |
|---|---|
| `charts/` | je Chart eine Datei mit Farbwerten und Eichung |
| `eichfotos/` | Kopie des Fotos, mit dem geeicht wurde (rund 30 MB je Chart) |
| `profile/` | Kopien der geschriebenen Kameraprofile |
| `einstellungen.json`, `zuordnung.json` | Einstellungen und von Hand geänderte Szenen |
| `protokoll.txt` | was wann übertragen wurde |

**Sicherung:** Unter „Charts“ links unten einen Ordner wählen. Farbtreu legt dort „Farbtreu Charts“ an und sichert die ganze Bibliothek beim Start, nach jeder Eichung und nach jedem Übertragen. Deine übrigen Fotos sind nicht dabei. Auf einem neuen Rechner denselben Ordner wählen, dann kommen Charts, Eichfotos und Kameraprofile von selbst zurück. Einstellungen liegen je Rechner unter `Einstellungen/`, bei Bedarf von Hand zurückkopieren.

## Klapphalter

Unter [`hardware/`](hardware/) liegt ein schlanker Klapphalter für den 3D-Druck (3MF, STEP, SolidCraft).

## Mitmachen

[CONTRIBUTING.md](CONTRIBUTING.md) und [Funktionsweise](docs/funktionsweise.md).

## Lizenz

[MIT](LICENSE). Eingebaute Bibliotheken und Schriften: [DRITTLIZENZEN.txt](DRITTLIZENZEN.txt).

Farbtreu ist ein unabhängiges Projekt. ColorChecker, Lightroom, Camera Raw, Nikon, Canon und SELPHY sind Marken ihrer Inhaber, die das Projekt weder fördern noch unterstützen.
