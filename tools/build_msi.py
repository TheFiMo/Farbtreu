"""Builds Farbtreu for Windows and packages it as an MSI (per user, no administrator rights).

Usage:  py -3.12 tools/build_msi.py        Result: dist/Farbtreu-<version>.msi
Needs Rust with the GNU target, windres (MinGW) and Python 3.12 (the last version with msilib).
"""
import os, pathlib, re, shutil, subprocess, sys, uuid, warnings

warnings.simplefilter("ignore", DeprecationWarning)
import msilib
from msilib import schema, sequence

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "dist"
# Never change: this is how Windows recognizes new versions of the same program.
UPGRADE = "{5B0E6A53-7C1D-4C0B-9E55-3F1B0D6C8A21}"
COMPONENT = "{E2A4C7D0-41C7-4B0C-8B1E-6A7B0F9D2C14}"


def build():
    home = pathlib.Path.home()
    env = dict(os.environ, CARGO_NET_GIT_FETCH_WITH_CLI="true")
    # no paths of the build machine in the executable
    env["RUSTFLAGS"] = f"--remap-path-prefix={ROOT}=farbtreu --remap-path-prefix={home}=home"
    subprocess.run(["cargo", "build", "--release", "--locked", "--target", "x86_64-pc-windows-gnu"], cwd=ROOT, env=env, check=True)
    exe = ROOT / "target/x86_64-pc-windows-gnu/release/farbtreu.exe"
    if home.name.encode() in exe.read_bytes():
        sys.exit("Aborted: the executable still contains the user name of the build machine.")
    return exe


def package(exe, version):
    OUT.mkdir(exist_ok=True)
    msi = OUT / f"Farbtreu-{version}.msi"
    msi.unlink(missing_ok=True)
    db = msilib.init_database(str(msi), schema, "Farbtreu", "{" + str(uuid.uuid4()).upper() + "}", version, "Farbtreu")
    run = lambda sql: db.OpenView(sql).Execute(None)
    run("UPDATE `Property` SET `Value`='1033' WHERE `Property`='ProductLanguage'")
    info = db.GetSummaryInformation(8)
    info.SetProperty(msilib.PID_TITLE, "Farbtreu Installer")
    info.SetProperty(msilib.PID_SUBJECT, "Farbtreu")
    info.SetProperty(msilib.PID_AUTHOR, "Farbtreu")
    info.SetProperty(msilib.PID_TEMPLATE, "x64;1033")
    info.SetProperty(msilib.PID_WORDCOUNT, 2 | 8)  # compressed, no elevated rights needed
    info.Persist()

    add = lambda table, rows: msilib.add_data(db, table, rows)
    # remove the old version before copying, the user's library is not touched
    steps = [r if r[0] != "RemoveExistingProducts" else (r[0], r[1], 1450) for r in sequence.InstallExecuteSequence]
    for t in sequence.tables:
        add(t, steps if t == "InstallExecuteSequence" else getattr(sequence, t))
    add("Property", [
        ("UpgradeCode", UPGRADE), ("ARPPRODUCTICON", "farbtreu.ico"), ("ARPNOMODIFY", "1"), ("ARPCOMMENTS", "Color correction with a test chart"),
        ("SecureCustomProperties", "OLDFOUND;NEWERFOUND"),
    ])
    add("Upgrade", [
        (UPGRADE, None, version, None, 512, None, "OLDFOUND"),
        (UPGRADE, version, None, None, 2, None, "NEWERFOUND"),
    ])
    add("LaunchCondition", [("NOT NEWERFOUND", "A newer version of Farbtreu is already installed.")])
    add("Icon", [("farbtreu.ico", msilib.Binary(str(ROOT / "assets/farbtreu.ico")))])
    add("Directory", [
        ("TARGETDIR", None, "SourceDir"), ("LocalAppDataFolder", "TARGETDIR", "."), ("ProgramMenuFolder", "TARGETDIR", "."),
        ("PROGRAMS", "LocalAppDataFolder", "Programs"), ("INSTALLDIR", "PROGRAMS", "Farbtreu"),
    ])
    add("Feature", [("Program", None, "Farbtreu", None, 1, 1, None, 0)])
    add("Component", [("Program", COMPONENT, "INSTALLDIR", 4 | 256, None, "Key")])
    add("FeatureComponents", [("Program", "Program")])
    add("Registry", [("Key", 1, r"Software\Farbtreu", "Version", version, "Program")])
    add("RemoveFile", [("Folder1", "Program", None, "INSTALLDIR", 2), ("Folder2", "Program", None, "PROGRAMS", 2)])
    add("Shortcut", [("StartMenu", "ProgramMenuFolder", "Farbtreu", "Program", "[#Farbtreu.exe]", None, "Color correction with a test chart", None, "farbtreu.ico", 0, 1, "INSTALLDIR")])

    cab = msilib.CAB("Farbtreu.cab")
    for key, short, name, path, ver in [
        ("Farbtreu.exe", None, "Farbtreu.exe", exe, version + ".0"),
        ("License", None, "LICENSE", ROOT / "LICENSE", None),
        ("ThirdParty", "THIRD-~1.TXT", "THIRD-PARTY-LICENSES.txt", ROOT / "THIRD-PARTY-LICENSES.txt", None),
    ]:
        cab.append(str(path), name, key)
        add("File", [(key, "Program", f"{short}|{name}" if short else name, path.stat().st_size, ver, "1033" if ver else None, 512, cab.index)])
    cab.commit(db)
    db.Commit()
    return msi


if __name__ == "__main__":
    version = re.search(r'^version = "(.+)"', (ROOT / "Cargo.toml").read_text(encoding="utf-8"), re.M)[1]
    exe = build()
    msi = package(exe, version)
    shutil.copy2(exe, OUT / "Farbtreu.exe")
    print(f"Done: {msi} ({msi.stat().st_size / 1e6:.1f} MB)")
