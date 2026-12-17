#!/usr/bin/env python3
"""Unit tests for forma/scripts/package.py."""

from __future__ import annotations

import importlib.util
import json
from pathlib import Path
import plistlib
import tarfile
import tempfile
import unittest
import zipfile

SCRIPT = Path(__file__).with_name("package.py")
SPEC = importlib.util.spec_from_file_location("forma_package", SCRIPT)
assert SPEC and SPEC.loader
MOD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MOD)


class FormaPackageTests(unittest.TestCase):
    def test_packages_all_platforms_and_assembles_github_release_manifest(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            fake_bin = root / "forma-tawks-preview"
            fake_bin.write_bytes(b"#!/bin/sh\necho ok\n")
            icons = root / "icons"
            icons.mkdir()
            (icons / "icon.icns").write_bytes(b"icns")
            (icons / "icon.ico").write_bytes(b"ico")
            (icons / "icon.png").write_bytes(b"png")

            win_out = root / "dist" / "windows"
            mac_out = root / "dist" / "macos"
            lin_out = root / "dist" / "linux"

            win_meta = MOD.package_windows(
                fake_bin, "0.1.99", icons, win_out, skip_installer=True
            )
            (win_out / "meta-windows.json").write_text(json.dumps(win_meta), encoding="utf-8")

            mac_meta = MOD.package_macos(
                "macos", fake_bin, "0.1.99", icons, mac_out, skip_dmg=True
            )
            (mac_out / "meta-macos.json").write_text(json.dumps(mac_meta), encoding="utf-8")

            lin_meta = MOD.package_linux(fake_bin, "0.1.99", icons, lin_out)
            (lin_out / "meta-linux.json").write_text(json.dumps(lin_meta), encoding="utf-8")

            with zipfile.ZipFile(win_out / win_meta["artifacts"][0]["filename"]) as zf:
                self.assertEqual(zf.namelist(), ["Tawks.exe"])

            with tarfile.open(mac_out / mac_meta["artifacts"][0]["filename"], "r:gz") as tf:
                names = tf.getnames()
                self.assertIn("Tawks.app/Contents/Info.plist", names)
                self.assertIn("Tawks.app/Contents/MacOS/forma-tawks-preview", names)
                plist_bytes = tf.extractfile("Tawks.app/Contents/Info.plist").read()
                plist = plistlib.loads(plist_bytes)
                self.assertEqual(plist["CFBundleIdentifier"], "app.tawks.forma")
                self.assertEqual(plist["CFBundleShortVersionString"], "0.1.99")
                self.assertEqual(plist["CFBundleURLTypes"][0]["CFBundleURLSchemes"], ["tawks"])

            with tarfile.open(lin_out / lin_meta["artifacts"][0]["filename"], "r:gz") as tf:
                names = tf.getnames()
                self.assertIn("tawks-forma-0.1.99/tawks-forma", names)
                self.assertIn("tawks-forma-0.1.99/tawks-forma.desktop", names)

            base = "https://github.com/timfeid/tawks-dev/releases/download/forma-v0.1.99"
            manifest, sums = MOD.assemble_manifest(
                "0.1.99",
                "abc1234",
                [
                    win_out / "meta-windows.json",
                    mac_out / "meta-macos.json",
                    lin_out / "meta-linux.json",
                ],
                base_url=base,
            )
            self.assertEqual(manifest["channel"], "forma")
            self.assertEqual(
                set(manifest["platforms"].keys()),
                {"windows-x86_64", "darwin-aarch64", "linux-x86_64"},
            )
            for key, entry in manifest["platforms"].items():
                self.assertTrue(entry["url"].startswith(base), f"{key} bad URL")
                self.assertEqual(len(entry["sha256"]), 64)
            self.assertEqual(len(sums.strip().splitlines()), 3)


if __name__ == "__main__":
    unittest.main()
