#!/usr/bin/env python3
"""Writes all themes into the one file that the Themes page of the app loads.

    python3 scripts/build-theme-gallery.py <themes.json>

`crates/rustify/src/themes.rs` reads it, and its tests check the themes.
"""
import json
import re
import sys
from pathlib import Path

FOLDER = Path(__file__).resolve().parent.parent / "themes"


def name(css):
    found = re.search(r"^\W*@name\s+(.+)$", css, re.M)
    return found.group(1).strip().lower() if found else ""


def main():
    out = Path(sys.argv[1])
    themes = [{"id": p.stem, "css": p.read_text("utf-8").replace("\r\n", "\n")} for p in FOLDER.glob("*.css")]
    themes.sort(key=lambda t: (name(t["css"]), t["id"]))
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps({"format": 1, "themes": themes}, ensure_ascii=False, indent=1) + "\n", "utf-8")
    print(f"{len(themes)} themes, {out.stat().st_size} bytes")


main()
