# Mitmachen / Contributing

Issues and pull requests are welcome in German or English. Code comments and the user interface are German.

## Bauen

Rust ab 1.95.

- **Programm:** `cargo build --release`. Unter Windows das GNU-Ziel verwenden (`rustup target add x86_64-pc-windows-gnu`), `windres` aus MinGW muss im Pfad liegen. Vorher einmal `git config --global core.longpaths true`.
- **MSI:** `py -3.12 werkzeuge/msi-bauen.py`, Ergebnis in `ausgabe/`. Python 3.12 ist die letzte Version mit `msilib`.
- **DMG:** `bash dmg-bauen.sh`, nur auf einem Mac.
- **Lizenzliste:** nach Änderungen an den Abhängigkeiten `python werkzeuge/lizenzen.py`.

## Testen

`cargo test --release`. Zwei Tests laufen nur mit Umgebungsvariablen:

- `FARBTREU_HOME=<leerer Ordner>`: Sicherung und Verschieben. Schützt zugleich deine echte Bibliothek.
- `FARBTREU_TEST_ICC=<Druckerprofil.icc>`: korrigierter Druck. Druckerprofile liegen aus Lizenzgründen nicht bei.

Beim Ausprobieren `FARBTREU_HOME` und `FARBTREU_PROFILES` auf Testordner setzen, dann bleiben Bibliothek und Kameraprofile unberührt.

## Grundsätze

- RAW-Dateien werden nie verändert.
- Nichts geschieht heimlich: Jeder Eingriff ins Bild ist sichtbar, benannt und abschaltbar.
- Neue Funktionen gehören auch in die Hilfe (`src/guide.rs`) und ins [CHANGELOG](CHANGELOG.md).

Beiträge stehen unter der [MIT-Lizenz](LICENSE).

## Neue Version

1. Version in `Cargo.toml` erhöhen, `CHANGELOG.md` und die Dateinamen in beiden READMEs anpassen.
2. Tests laufen lassen, Lizenzliste erneuern.
3. MSI und DMG bauen. Die `UPGRADE`-Kennung in `werkzeuge/msi-bauen.py` nie ändern, sonst ersetzt Windows die alte Version nicht.
