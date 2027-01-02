"""Read-only checks by default. Only release jobs stamp their disposable checkout."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
DOC = ROOT / "docs/licensing-v1"
BASE = "f2034037bcfe8d8c7f9a217f61ccf9cd31c3b2f0"
REPO = "https://github.com/Davidonchik/rustify"
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
TAG = "v" + VERSION
EDITION = "MIT AND LicenseRef-Rustify-1.0"
COVERED_PATHS = frozenset({
    "crates/rustify-core/src/playplay/block.rs",
    "crates/rustify-core/src/playplay/mod.rs",
    "crates/rustify-core/src/playplay/winvm.rs",
    "crates/rustify/src/winter.rs",
    "crates/rustify/src/winter/snow.rs",
})
LICENSE_ID = "LicenseRef-Rustify-1.0"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT).decode().strip()


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def content(path):
    return path.read_text(encoding="utf-8")


def documents():
    files = {p.relative_to(DOC).as_posix(): p for p in DOC.rglob("*") if p.is_file()}
    files["RUSTIFY-LICENSE.md"] = DOC / "LICENSE.md"
    files["LICENSE"] = ROOT / "LICENSE"
    return files


def check_versions():
    import xml.etree.ElementTree as ET
    meta = tomllib.loads(content(ROOT / "Cargo.toml"))["workspace"]
    members = {tomllib.loads(content(ROOT / p / "Cargo.toml"))["package"]["name"]
               for p in meta["members"]}
    locked = {p["name"]: p["version"] for p in tomllib.loads(content(ROOT / "Cargo.lock"))["package"]
              if "source" not in p and p["name"] in members}
    require(locked == dict.fromkeys(members, VERSION), "workspace version mismatch in Cargo.lock")
    preview = "-" in VERSION
    snap = content(ROOT / "snap/snapcraft.yaml").splitlines()
    require(f"version: '{VERSION}'" in snap and
            ("grade: devel" if preview else "grade: stable") in snap, "Snap version or grade mismatch")
    for kind in ("aur", "linux", "flatpak"):
        path = ROOT / "packaging" / kind / "io.github.davidonchik.Rustify.metainfo.xml"
        entry = ET.parse(path).find("./releases/release")
        require(entry is not None and entry.get("version") == VERSION and
                entry.get("type", "stable") == ("development" if preview else "stable"),
                f"AppStream version or type mismatch: {path}")


def check_terms(text):
    require(text.startswith("# Rustify Public Source and Binary License\n") and
            "Version 1.0" in text and BASE in text and "RUSTIFY-RELEASE.json" in text,
            "missing Rustify license, historical boundary or release reference")
    require("Personal builds and use." in text and "debug and run Rustify locally" in text and
            "No separate acceptance, registration or confirmation is required" in text,
            "personal build, run and no-prompt terms must be preserved")
    schedule = text.partition("### A.1. Covered Source and assets\n")[2].partition("### A.2. Official Releases\n")
    rows = [line for line in schedule[0].splitlines() if line.startswith("| ")][2:]
    paths = [row.split("|")[1].strip().strip("\x60") for row in rows]
    require(schedule[1] and sorted(paths) == sorted(COVERED_PATHS),
            "Schedule A.1 must match the approved source paths")


def check_source():
    check_versions()
    require(content(DOC / "LICENSES/Rustify-MIT.txt").strip() == git("show", BASE + ":LICENSE"),
            "historical MIT notice changed")
    require(content(ROOT / "LICENSE").endswith(content(DOC / "LICENSES/Rustify-MIT.txt")),
            "preserve the complete MIT notice")
    license_text = content(DOC / "LICENSE.md")
    check_terms(license_text)
    require(LICENSE_ID in content(ROOT / "LICENSE") and all(p in content(ROOT / "LICENSE") for p in COVERED_PATHS),
            "root license missing Schedule A.1 boundary")
    tagged = {p.relative_to(ROOT).as_posix() for p in (ROOT / "crates").rglob("*.rs")
              if f"SPDX-License-Identifier: {LICENSE_ID}" in content(p)}
    require(tagged == COVERED_PATHS, "Rustify license marker on missing or unexpected Rust file")
    require(content(DOC / "BUILD.txt").strip() == "development", "do not commit stamped builds")
    require(content(DOC / "LICENSES/Onest-OFL.txt").strip() == git("show", BASE + ":docs/licensing-v1/LICENSES/Onest-OFL.txt"),
            "Onest notice changed")
    rust = content(ROOT / "crates/rustify-core/src/licensing.rs")
    embedded = documents()
    require("LICENSES/PlayPlay-NOTICE.md" in embedded and
            not any(name.startswith("LICENSES/SpotiRip-") for name in embedded),
            "missing PlayPlay notice or obsolete SpotiRip notice present")
    playplay_notice = content(DOC / "LICENSES/PlayPlay-NOTICE.md")
    require(playplay_notice == content(ROOT / "crates/rustify-core/src/playplay/data/NOTICE.md"),
            "PlayPlay notices differ")
    for name in ("win_playplay.bin", "win_tables.bin"):
        recorded = digest(ROOT / "crates/rustify-core/src/playplay/data" / name)
        require(f"`data/{name}`: `{recorded}`" in playplay_notice,
                f"PlayPlay notice digest mismatch: {name}")
    for name in embedded:
        if name == "LICENSE":
            require('include_str!("../../../LICENSE")' in rust, "missing MIT and component guide")
        elif name != "RUSTIFY-LICENSE.md":
            require(f'document!("{name}")' in rust, f"not embedded: {name}")
    packages = tomllib.loads(content(ROOT / "Cargo.lock"))["package"]
    actual = {(p["name"], p["version"]) for p in packages if p.get("source","").startswith("registry+")}
    inventory = content(DOC / "LICENSES/Cargo-inventory.md")
    recorded = set(re.findall(r"^\| \[([^ ]+) ([^]]+)]\(https://docs.rs/", inventory, re.M))
    require(actual == recorded, "regenerate inventory and review Cargo.lock changes")
    meta = tomllib.loads(content(ROOT / "Cargo.toml"))["workspace"]
    require(meta["package"].get("license") == "MIT" and "license-file" not in meta["package"],
            "workspace licensing mismatch")
    mixed = {"crates/rustify": "../../LICENSE",
             "crates/rustify-core": "../../docs/licensing-v1/THIRD-PARTY-NOTICES.md"}
    for path in meta["members"]:
        pkg = tomllib.loads(content(ROOT / path / "Cargo.toml"))["package"]
        if path in mixed:
            ok = pkg.get("license-file") == mixed[path] and "license" not in pkg
        else:
            ok = pkg.get("license") == {"workspace": True} and "license-file" not in pkg
        require(ok and pkg.get("publish") is False, f"{path}: wrong package licensing")
    gaps = re.findall(r"^\| \[([^]]+)\].*Review source headers",inventory,re.M)
    extra = content(DOC / "LICENSES/Cargo-headers.md")
    require(all(f"## [{name}]" in extra for name in gaps), "supplemental notices need review")
    for lang in (ROOT / "crates/rustify/src/i18n").glob("*_b.json"):
        labels = json.loads(content(lang)) | json.loads(content(lang.with_name(lang.name.replace("_b.", "_a."))))
        require(all(labels.get(k) for k in ("View license", "Save documents", "Close")),str(lang))
    for file in ("README.md", "README_RU.md"):
        text = content(ROOT / file)
        require("docs/licensing-v1/LICENSE.md" in text and "MIT" in text and
                "https://contact.rustify.fearlink.cc/" in text and
                (file != "README.md" or "### Licensing and permissions\n" in text) and
                all(name in text for name in COVERED_PATHS) and "THIRD-PARTY-NOTICES.md" in text,
                f"missing license boundaries: {file}")
    for file in (ROOT / "packaging").glob("*/*.metainfo.xml"):
        require("LicenseRef-proprietary AND MIT AND OFL-1.1 AND MPL-2.0"
                in content(file), str(file))
    for file in ("scripts/package-linux.sh", "packaging/aur/PKGBUILD.in"):
        require(LICENSE_ID in content(ROOT / file), f"missing Rustify license: {file}")
    require("license: Proprietary" in content(ROOT / "snap/snapcraft.yaml"), "Snap license")
    require("unfree" in content(ROOT / "flake.nix"), "Nix license")
    print(f"Source OK: {len(actual)} registry entries, {len(meta['members'])} crates")


def changes(staged=False):
    """Compare Git blobs against the reviewed base, including deleted paths."""
    git("merge-base", "--is-ancestor", BASE, "HEAD")
    refs = ("--cached", BASE) if staged else (BASE, "HEAD")
    rows = git("diff", "--no-renames", "--raw", "--no-abbrev", "-z", *refs, "--",
               ".", ":(exclude)docs/licensing-v1/scope.json").rstrip("\0").split("\0")
    return {path: meta.split()[3] for meta, path in zip(rows[::2], rows[1::2])}


def proposal(staged=False):
    return dict(base=BASE, reviewed=False, version=VERSION, reviewer=None, component_review=None,
                changes=[dict(path=k, blob=v, status="pending", description="", holder="")
                         for k, v in changes(staged).items()])


def review(scope, changed, version):
    require(scope["base"] == BASE and scope["reviewed"] is True and scope["version"] == version,
            "no verified distribution review for this version")
    for key in ("reviewer", "component_review"):
        require(isinstance(scope[key], str) and scope[key].strip(), f"missing {key}")
    require(len(scope["changes"]) == len(changed) and changed and
            {x["path"]: x["blob"] for x in scope["changes"]} == changed,
            "distribution review does not match the source delta")
    require(COVERED_PATHS.issubset(changed), "Covered module missing from reviewed delta")
    for x in scope["changes"]:
        path = x["path"]
        status = x["status"]
        require(status in ("mit", "covered", "preserved", "separate")
                and x["description"].strip(), f"unreviewed contribution: {path}")
        require((status == "covered") == (path in COVERED_PATHS), f"incorrect Schedule A.1 scope: {path}")
        if status in ("mit", "covered"):
            require(x["holder"].strip() and x["blob"] != "0"*40 and not path.startswith((
                "vendor/", "assets/", "docs/licensing-v1/LICENSES/", "crates/rustify-core/src/playplay/data/",
                "crates/rustify-core/src/readings/data/")), f"invalid claim: {path}")


def check_release():
    check_source()
    require(tuple(map(int, VERSION.split("-")[0].split("."))) > (0, 2, 3), "v0.2.3 and earlier excluded")
    require(not git("status", "--porcelain", "--untracked-files=no"), "reviewed checkout must be clean")
    require(not git("ls-files", "--others", "--exclude-standard", "--", "crates", "vendor", "assets", "docs/licensing-v1"), "untracked release inputs")
    review(json.loads(content(DOC / "scope.json")), changes(), VERSION)
    require(re.search(r"(?<![\w.-])" + re.escape(TAG) + r"(?![\w.-])", content(ROOT / "RELEASE_NOTES.md")) and "RUSTIFY-RELEASE.json" in content(ROOT / "RELEASE_NOTES.md"),
            "add version and release manifest to release notes")


def stamp():
    check_release()
    require(os.getenv("GITHUB_REPOSITORY") == "Davidonchik/rustify" and
            os.getenv("GITHUB_SHA") == git("rev-parse","HEAD") and os.getenv("GITHUB_ACTIONS") == "true",
            "only stamp an official CI checkout")
    (DOC / "BUILD.txt").write_text(f"{TAG} · {os.environ['GITHUB_SHA']}\n", encoding="utf-8", newline="\n")


def verify_files(get):
    for name, src in documents().items():
        require(get(name).replace(b"\r\n",b"\n") == src.read_bytes().replace(b"\r\n",b"\n"),
                f"invalid packaged document: {name}")


def check_binary(raw):
    for marker in (b"--review-license", b"accepted-v1.0", b"Type ACCEPT to accept these terms"):
        require(marker not in raw, "obsolete license prompt in packaged binary")
    for name, path in documents().items():
        if name == "RUSTIFY-LICENSE.md":
            continue
        data = content(path).encode()
        require(data in raw or data.replace(b"\n", b"\r\n") in raw,
                f"missing or incorrect embedded document: {name}")


def archive(path):
    if path.name.endswith(".zip"):
        with zipfile.ZipFile(path) as z:
            prefix = "Rustify.app/Contents/Resources/" if "-macos-" in path.name else ""
            verify_files(lambda name: z.read(prefix + name))
            if prefix:
                for exe in ("Rustify", "rustify-cli"):
                    check_binary(z.read("Rustify.app/Contents/MacOS/" + exe))
    elif path.suffix == ".exe" or path.name.endswith("-linux-x86_64"):
        check_binary(path.read_bytes())
    else:
        raise ValueError(f"unsupported archive {path}")
    print("Verified", path.name)


def expected_assets():
    required = {f"Rustify-{VERSION}-{s}" for s in (
        "windows-x86_64.exe", "windows-x86_64-Setup.exe", "licenses.zip", "macos-universal.zip",
        "macos-universal.dmg", "linux-x86_64", "x86_64.AppImage", "x86_64.flatpak")}
    required.update((f"rustify-{VERSION}-1-x86_64.pkg.tar.zst", f"rustify-{VERSION}-1.x86_64.rpm",
                     f"rustify-{VERSION}-linux-x86_64.tar.gz", f"rustify_{VERSION}_amd64.deb",
                     f"rustify_{VERSION}_amd64.snap", "Onest-OFL.txt", "RUSTIFY-LICENSE.md",
                     "THIRD-PARTY-NOTICES.md", "scope.json"))
    return required


def release_record(out):
    files = {p.name: p for p in out.iterdir() if p.is_file()}
    required = expected_assets()
    require(set(files) == required, f"release asset mismatch: {set(files)^required}")
    for name,p in files.items():
        require(p.stat().st_size, "empty asset: " + name)
        if name in documents():
            require(content(p) == content(documents()[name]), "wrong sidecar: " + name)
        elif name == "Onest-OFL.txt":
            require(content(p) == content(DOC / "LICENSES/Onest-OFL.txt"), "wrong font notice")
        elif name.endswith((".zip",".exe","-linux-x86_64")):
            archive(p)
    url = f"{REPO}/releases/download/{TAG}/"
    def platform(name):
        if name.endswith((".md",".txt",".json","-licenses.zip")):
            return "notices"
        return "windows" if name.endswith(".exe") else "macos" if "-macos-" in name else "linux"
    record = dict(project_licenses=EDITION, components="THIRD-PARTY-NOTICES.md", version=VERSION, tag=TAG, source=git("rev-parse","HEAD"),
                  build=os.environ["GITHUB_RUN_ID"] + "." + os.environ["GITHUB_RUN_ATTEMPT"],
                  publication=dict(url=f"{REPO}/releases/tag/{TAG}", date_field="published_at",
                                   api=f"https://api.github.com/repos/Davidonchik/rustify/releases/tags/{TAG}"),
                  assets=[dict(name=n, platform=platform(n), url=url+n, sha256=digest(files[n]))
                          for n in sorted(files)])
    (out/"RUSTIFY-RELEASE.json").write_text(json.dumps(record,indent=2)+"\n", encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["source","proposal","check","stamp","archive","folder","record"])
    parser.add_argument("--staged", action="store_true", help="use staged changes for the proposal only")
    parser.add_argument("paths", type=Path, nargs="*")
    args = parser.parse_args()
    if args.command == "proposal":
        print(json.dumps(proposal(args.staged), indent=2, ensure_ascii=False))
    elif args.command in ("source","check","stamp"):
        {"source":check_source,"check":check_release,"stamp":stamp}[args.command]()
    else:
        require(args.paths, "missing path")
        if args.command == "record":
            stamp()
            release_record(args.paths[0])
        for path in args.paths:
            if args.command == "archive":
                archive(path)
            if args.command == "folder":
                verify_files(lambda n: (path/n).read_bytes())
                print("Verified", path.name)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, OSError, subprocess.CalledProcessError) as error:
        sys.exit(f"Licensing check blocked: {error}")
