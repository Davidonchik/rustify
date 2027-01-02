"""Offline release checks. No remote, credentials or publications."""
import unittest
from unittest.mock import patch
from pathlib import Path
import tempfile
import zipfile

import licensing as lic


class LicensingTests(unittest.TestCase):
    def setUp(self):
        self.path = "crates/example/new.rs"
        self.changes = {self.path: "1" * 40}
        self.scope = dict(base=lic.BASE, reviewed=True, version="test", reviewer="fixture",
                          component_review="fixture", changes=[
            dict(status="mit", path=self.path, blob=self.changes[self.path],
                 description="test only", holder="fixture")
        ])

        for path in sorted(lic.COVERED_PATHS):
            self.changes[path] = "2" * 40
            self.scope["changes"].append(dict(status="covered", path=path, blob=self.changes[path],
                                                description="test only", holder="fixture"))

    def test_playplay_notice_replaces_spotirip(self):
        names = lic.documents()
        self.assertIn("LICENSES/PlayPlay-NOTICE.md", names)
        self.assertFalse(any(name.startswith("LICENSES/SpotiRip-") for name in names))

    def test_playplay_notice_matches_assets(self):
        notice = lic.content(lic.DOC / "LICENSES/PlayPlay-NOTICE.md")
        self.assertEqual(
            notice,
            lic.content(lic.ROOT / "crates/rustify-core/src/playplay/data/NOTICE.md"),
        )
        for name in ("win_playplay.bin", "win_tables.bin"):
            asset = lic.ROOT / "crates/rustify-core/src/playplay/data" / name
            self.assertIn(f"`data/{name}`: `{lic.digest(asset)}`", notice)

    def test_package_versions_match(self):
        lic.check_versions()
        with patch.object(lic, "VERSION", "0.0.0-invalid"):
            with self.assertRaises(ValueError):
                lic.check_versions()

    def test_exact_delta(self):
        lic.review(self.scope, self.changes, "test")
        for edits in [dict(reviewed=False), dict(base="old"), dict(component_review=""),
                      dict(version="stale"), dict(changes=[])]:
            with self.assertRaises(ValueError):
                lic.review({**self.scope, **edits}, self.changes, "test")
        with self.assertRaises(ValueError):
            lic.review(self.scope, {self.path: "0" * 40}, "test")

    def test_shared_license_scope_and_personal_use(self):
        text = lic.content(lic.DOC / "LICENSE.md")
        lic.check_terms(text)
        for before in ("Rustify Public Source and Binary License", "debug and run Rustify locally",
                       "No separate acceptance, registration or confirmation is required",
                       "crates/rustify/src/winter.rs", "### A.2. Official Releases"):
            with self.subTest(before=before), self.assertRaises(ValueError):
                lic.check_terms(text.replace(before, "other"))

    def test_missing_covered_modules_block_review(self):
        with self.assertRaisesRegex(ValueError, "Covered module missing"):
            lic.review({**self.scope, "changes": self.scope["changes"][:1]},
                       {self.path: self.changes[self.path]}, "test")

    def test_only_named_modules_can_use_rustify_terms(self):
        for name in (*lic.COVERED_PATHS, "crates/rustify/src/apple.rs", "crates/rustify/src/winter/other.rs"):
            for status in ("mit", "covered", "pending", "unknown"):
                entry = {**self.scope["changes"][0], "path": name, "status": status}
                entries = [entry] + [{**entry, "status": "covered", "path": p} for p in lic.COVERED_PATHS if p != name]
                args = ({**self.scope, "changes": entries}, {x["path"]: x["blob"] for x in entries}, "test")
                if status == ("covered" if name in lic.COVERED_PATHS else "mit"):
                    lic.review(*args)
                else:
                    with self.assertRaises(ValueError):
                        lic.review(*args)

    def test_protected_component(self):
        for name in ("assets/fonts/Onest.ttf", "vendor/lib", "docs/licensing-v1/LICENSES/Rustify-MIT.txt"):
            self.scope["changes"][0]["path"] = name
            with self.assertRaises(ValueError):
                lic.review(self.scope, {x["path"]: x["blob"] for x in self.scope["changes"]}, "test")

    def test_no_implied_rights(self):
        for field in ("description", "holder", "status"):
            entry = {**self.scope["changes"][0], field: ""}
            with self.assertRaises(ValueError):
                lic.review({**self.scope, "changes":[entry, *self.scope["changes"][1:]]}, self.changes, "test")

    def test_incomplete_or_altered_bundle(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp)/"bundle.zip"
            for omit, change in [(False, False), (True, False), (False, True)]:
                with zipfile.ZipFile(path, "w") as archive:
                    for name, src in lic.documents().items():
                        if omit and name == "scope.json":
                            continue
                        archive.writestr(name, b"changed" if change and name == "LICENSE.md" else src.read_bytes())
                if omit or change:
                    with self.assertRaises((ValueError, KeyError)):
                        lic.archive(path)
                else:
                    lic.archive(path)
            with self.assertRaises(ValueError):
                lic.release_record(Path(temp))

    def test_legacy_releases_excluded(self):
        for version in ("0.1.8","0.2.3","0.2.3-beta"):
            with patch.object(lic, "VERSION", version), patch.object(lic, "check_source"):
                with self.assertRaisesRegex(ValueError, "earlier excluded"):
                    lic.check_release()

    def test_record_uses_real_input_hashes_and_exact_platform_set(self):
        import hashlib
        import json
        with tempfile.TemporaryDirectory() as temp, patch.object(lic, "VERSION", "fixture"), \
                patch.object(lic, "TAG", "vfixture"), patch.object(lic, "archive"), \
                patch.dict(lic.os.environ, GITHUB_RUN_ID="fixture", GITHUB_RUN_ATTEMPT="test"):
            folder = Path(temp)
            for name in lic.expected_assets():
                src = lic.documents().get(name)
                if name == "Onest-OFL.txt":
                    src = lic.DOC / "LICENSES/Onest-OFL.txt"
                (folder/name).write_bytes(src.read_bytes() if src else b"fixture")
            lic.release_record(folder)
            record = json.loads((folder/"RUSTIFY-RELEASE.json").read_text())
            self.assertEqual(record["tag"], "vfixture")
            self.assertEqual(record["source"], lic.git("rev-parse","HEAD"))
            self.assertEqual({a["platform"] for a in record["assets"]},
                             {"linux", "macos", "windows", "notices"})
            for item in record["assets"]:
                self.assertEqual(item["sha256"], hashlib.sha256((folder/item["name"]).read_bytes()).hexdigest())

    def test_binary_recipe_in_disposable_directory(self):
        import runpy
        import shutil
        with tempfile.TemporaryDirectory() as temp:
            aur = Path(temp)
            for path in (lic.ROOT/"packaging/aur").glob("*"):
                if path.is_file():
                    shutil.copy(path, aur)
            update = runpy.run_path(str(lic.ROOT/"scripts/update-linux-packaging.py"))["update_aur"]
            with patch.dict(update.__globals__, AUR_DIR=aur, ROOT=aur):
                self.assertEqual(update("0.2.3", None), [])
                with self.assertRaises(SystemExit):
                    update("0.2.3", "a"*64)
                update("99.99.99", "a"*64)
                info = (aur/".SRCINFO").read_text()
                self.assertIn("releases/download/v99.99.99/rustify-99.99.99-linux-x86_64.tar.gz", info)
                self.assertIn(lic.LICENSE_ID, info)
                self.assertIn("options = !strip", info)
                self.assertNotIn("cargo build", (aur/"PKGBUILD").read_text())

    def test_legacy_prompt_in_binary_is_rejected(self):
        with patch.object(lic, "documents", return_value={}):
            lic.check_binary(b"--license")
            for marker in (b"--review-license", b"accepted-v1.0", b"Type ACCEPT to accept these terms"):
                with self.subTest(marker=marker), self.assertRaisesRegex(ValueError, "obsolete"):
                    lic.check_binary(marker)

    def test_embedded_documents_required(self):
        with self.assertRaises(ValueError):
            lic.check_binary(lic.EDITION.encode())


if __name__ == "__main__":
    unittest.main()
