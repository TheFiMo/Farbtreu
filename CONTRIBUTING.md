# Contributing

Issues and pull requests are welcome. Especially useful are results with other cameras and printers, and comparisons with a genuine color chart.

## Building

Rust 1.95 or later.

- **Program:** `cargo build --release`. On Windows, use the GNU target (`rustup target add x86_64-pc-windows-gnu`) with `windres` from MinGW in the path. Run `git config --global core.longpaths true` once.
- **MSI:** `py -3.12 tools/build_msi.py`, the result is in `dist/`. Python 3.12 is the last version with `msilib`.
- **DMG:** `bash build-dmg.sh`, on a Mac only.
- **License list:** after changing dependencies, run `python tools/licenses.py`.

## Testing

`cargo test --release`. Two tests only run with environment variables:

- `FARBTREU_HOME=<empty folder>`: backup and moving the library. This also protects your real library.
- `FARBTREU_TEST_ICC=<printer profile.icc>`: corrected print. Printer profiles are not included for license reasons.

When trying things out, point `FARBTREU_HOME` and `FARBTREU_PROFILES` to test folders so that your library and camera profiles are not touched. If the folder in `FARBTREU_HOME` does not exist, you will see the first-start dialog.

## Principles

- RAW files are never modified.
- Nothing happens in secret: every change to an image is visible, named and can be switched off.
- Never rely on color alone. Every status also has a number, a name or a symbol.
- New features belong in the help (`src/guide.rs`) and in the [changelog](CHANGELOG.md).

Contributions are licensed under the [MIT license](LICENSE).

## Releasing

1. Raise the version in `Cargo.toml`, update `CHANGELOG.md` and the file name in `README.md`.
2. Run the tests and refresh the license list.
3. Build MSI and DMG. Never change the `UPGRADE` code in `tools/build_msi.py`, otherwise Windows will not replace the old version.
