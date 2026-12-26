"""Schreibt DRITTLIZENZEN.txt: alle eingebauten Bibliotheken und Schriften mit ihren Lizenztexten."""
import json, pathlib, re, subprocess

ROOT = pathlib.Path(__file__).resolve().parent.parent
NAME = re.compile(r"(licen[sc]e|copying|copyright|notice|unlicense|ofl|ufl)", re.I)


def texts(folder):
    return [p for p in sorted(folder.iterdir()) if p.is_file() and NAME.match(p.name) and p.suffix.lower() in ("", ".txt", ".md", ".html") or p.is_file() and re.search(r"-(MIT|APACHE|ZLIB|BSD)$", p.name, re.I)]


def main():
    ids, pk = set(), {}
    for target in ("x86_64-pc-windows-gnu", "aarch64-apple-darwin"):
        m = json.loads(subprocess.run(["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target], cwd=ROOT, check=True, capture_output=True).stdout)
        pk.update({p["id"]: p for p in m["packages"]})
        ids |= {n["id"] for n in m["resolve"]["nodes"]}
    rows, groups, missing = [], {}, []
    for p in sorted((pk[i] for i in ids), key=lambda p: (p["name"], p["version"])):
        if p["name"] == "farbtreu":
            continue
        rows.append(f"{p['name']} {p['version']}  |  {p['license'] or 'siehe Text'}  |  {p['repository'] or ''}")
        d = pathlib.Path(p["manifest_path"]).parent
        found = texts(d)
        # Arbeitsbereiche: Der Lizenztext liegt weiter oben
        for up in list(d.parents)[:2]:
            if not found and "checkouts" in str(up):
                found = texts(up)
        fonts = d / "fonts"
        found += [q for q in sorted(fonts.iterdir()) if q.suffix == ".txt"] if fonts.is_dir() else []
        for f in found:
            t = f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()
            groups.setdefault(t, []).append(p["name"])
        if not found:
            missing.append(f"{p['name']} ({p['license']})")
    out = ["Farbtreu enthält die folgenden Bibliotheken und Schriften anderer Urheber.", "", *rows, ""]
    if missing:
        out += ["Ohne eigenen Lizenztext im Paket, es gilt die genannte Lizenz:", *(f"  {m}" for m in missing), ""]
    for t, names in groups.items():
        out += ["=" * 100, "Gilt für: " + ", ".join(sorted(set(names))), "=" * 100, t, ""]
    (ROOT / "DRITTLIZENZEN.txt").write_text("\n".join(out), encoding="utf-8", newline="\n")
    print(f"{len(rows)} Bibliotheken, {len(groups)} Lizenztexte, {len(missing)} ohne eigenen Text")


main()
