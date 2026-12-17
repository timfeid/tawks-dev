#!/usr/bin/env python3
"""Package Forma Tawks desktop builds and assemble release manifests + checksums."""

from __future__ import annotations

import argparse
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tarfile
import tempfile
import zipfile

DEFAULT_BASE_URL = "https://github.com/timfeid/tawks-dev/releases/latest/download"
BIN_NAME = "forma-tawks-preview"
APP_DISPLAY_NAME = "Tawks"
MAC_BUNDLE_ID = "app.tawks.forma"

PLATFORM_META = {
    "windows": {
        "key": "windows-x86_64",
        "stable_primary": "tawks-forma-windows-x86_64-setup.exe",
        "stable_archive": "tawks-forma-windows-x86_64.zip",
    },
    "macos": {
        "key": "darwin-aarch64",
        "stable_primary": "tawks-forma-macos-aarch64.dmg",
        "stable_archive": "tawks-forma-macos-aarch64.app.tar.gz",
    },
    "macos-intel": {
        "key": "darwin-x86_64",
        "stable_primary": "tawks-forma-macos-x86_64.dmg",
        "stable_archive": "tawks-forma-macos-x86_64.app.tar.gz",
    },
    "linux": {
        "key": "linux-x86_64",
        "stable_primary": "tawks-forma-linux-x86_64.tar.gz",
        "stable_archive": "tawks-forma-linux-x86_64.tar.gz",
    },
}


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def build_macos_info_plist(version: str) -> bytes:
    plist = {
        "CFBundleDevelopmentRegion": "en",
        "CFBundleDisplayName": APP_DISPLAY_NAME,
        "CFBundleExecutable": BIN_NAME,
        "CFBundleIconFile": "icon.icns",
        "CFBundleIdentifier": MAC_BUNDLE_ID,
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleName": APP_DISPLAY_NAME,
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": version,
        "LSMinimumSystemVersion": "13.0",
        "NSHighResolutionCapable": True,
        "NSMicrophoneUsageDescription": "Tawks needs access to your microphone for voice chat.",
        "NSCameraUsageDescription": "Tawks needs access to your camera for video lobbies.",
        "CFBundleURLTypes": [
            {
                "CFBundleTypeRole": "Editor",
                "CFBundleURLName": "Tawks Deep Link",
                "CFBundleURLSchemes": ["tawks"],
            }
        ],
    }
    return plistlib.dumps(plist, fmt=plistlib.FMT_XML)


def render_nsis_script(
    version: str,
    exe_path: Path,
    icon_path: Path,
    out_installer: Path,
) -> str:
    def ns(p: Path) -> str:
        return str(p.resolve()).replace("/", "\\")

    return f"""!include "MUI2.nsh"
Name "Tawks (Forma) {version}"
OutFile "{ns(out_installer)}"
InstallDir "$LOCALAPPDATA\\TawksForma"
InstallDirRegKey HKCU "Software\\TawksForma" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ICON "{ns(icon_path)}"
!define MUI_UNICON "{ns(icon_path)}"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Install"
  SetOutPath "$INSTDIR"
  File "/oname=Tawks.exe" "{ns(exe_path)}"
  WriteUninstaller "$INSTDIR\\Uninstall.exe"
  WriteRegStr HKCU "Software\\TawksForma" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\\TawksForma" "Version" "{version}"

  ; Deep-link protocol (tawks://)
  WriteRegStr HKCU "Software\\Classes\\tawks" "" "URL:Tawks Protocol"
  WriteRegStr HKCU "Software\\Classes\\tawks" "URL Protocol" ""
  WriteRegStr HKCU "Software\\Classes\\tawks\\DefaultIcon" "" "$INSTDIR\\Tawks.exe,0"
  WriteRegStr HKCU "Software\\Classes\\tawks\\shell\\open\\command" "" '"$INSTDIR\\Tawks.exe" "%1"'

  ; Start Menu + Desktop shortcuts
  CreateShortcut "$SMPROGRAMS\\Tawks (Forma).lnk" "$INSTDIR\\Tawks.exe" "" "$INSTDIR\\Tawks.exe" 0
  CreateShortcut "$DESKTOP\\Tawks (Forma).lnk" "$INSTDIR\\Tawks.exe" "" "$INSTDIR\\Tawks.exe" 0
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\\Tawks (Forma).lnk"
  Delete "$DESKTOP\\Tawks (Forma).lnk"
  Delete "$INSTDIR\\Tawks.exe"
  Delete "$INSTDIR\\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\\TawksForma"
SectionEnd
"""


def package_windows(
    binary: Path,
    version: str,
    icons_dir: Path,
    out_dir: Path,
    skip_installer: bool = False,
) -> dict:
    out_dir.mkdir(parents=True, exist_ok=True)
    zip_name = f"tawks-forma-{version}-windows-x86_64.zip"
    zip_path = out_dir / zip_name
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        zf.write(binary, arcname="Tawks.exe")

    artifacts = [
        {
            "kind": "archive",
            "filename": zip_name,
            "stable_name": PLATFORM_META["windows"]["stable_archive"],
            "size": zip_path.stat().st_size,
            "sha256": sha256_file(zip_path),
        }
    ]

    makensis = None if skip_installer else shutil.which("makensis")
    icon_ico = icons_dir / "icon.ico"
    if makensis and icon_ico.is_file():
        setup_name = f"tawks-forma-{version}-windows-x86_64-setup.exe"
        setup_path = out_dir / setup_name
        with tempfile.TemporaryDirectory() as tmp:
            nsi = Path(tmp) / "installer.nsi"
            nsi.write_text(
                render_nsis_script(version, binary, icon_ico, setup_path),
                encoding="utf-8",
            )
            subprocess.run([makensis, str(nsi)], check=True)
        artifacts.insert(
            0,
            {
                "kind": "installer",
                "filename": setup_name,
                "stable_name": PLATFORM_META["windows"]["stable_primary"],
                "size": setup_path.stat().st_size,
                "sha256": sha256_file(setup_path),
            },
        )

    return {
        "platform": "windows",
        "key": PLATFORM_META["windows"]["key"],
        "version": version,
        "artifacts": artifacts,
    }


def package_macos(
    platform: str,
    binary: Path,
    version: str,
    icons_dir: Path,
    out_dir: Path,
    skip_dmg: bool = False,
) -> dict:
    out_dir.mkdir(parents=True, exist_ok=True)
    arch_slug = "aarch64" if platform == "macos" else "x86_64"
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        app_dir = tmp_path / "Tawks.app"
        macos_dir = app_dir / "Contents" / "MacOS"
        res_dir = app_dir / "Contents" / "Resources"
        macos_dir.mkdir(parents=True, exist_ok=True)
        res_dir.mkdir(parents=True, exist_ok=True)

        dest_bin = macos_dir / BIN_NAME
        shutil.copy2(binary, dest_bin)
        dest_bin.chmod(0o755)
        (app_dir / "Contents" / "Info.plist").write_bytes(build_macos_info_plist(version))
        icon_icns = icons_dir / "icon.icns"
        if icon_icns.is_file():
            shutil.copy2(icon_icns, res_dir / "icon.icns")

        if shutil.which("codesign"):
            subprocess.run(
                ["codesign", "--force", "--deep", "--sign", "-", str(app_dir)],
                check=True,
            )

        tar_name = f"tawks-forma-{version}-macos-{arch_slug}.app.tar.gz"
        tar_path = out_dir / tar_name
        with tarfile.open(tar_path, "w:gz") as tf:
            tf.add(app_dir, arcname="Tawks.app")

        artifacts = [
            {
                "kind": "archive",
                "filename": tar_name,
                "stable_name": PLATFORM_META[platform]["stable_archive"],
                "size": tar_path.stat().st_size,
                "sha256": sha256_file(tar_path),
            }
        ]

        if not skip_dmg and shutil.which("hdiutil"):
            stage = tmp_path / "dmg-stage"
            stage.mkdir(parents=True, exist_ok=True)
            shutil.copytree(app_dir, stage / "Tawks.app", symlinks=True)
            (stage / "Applications").symlink_to("/Applications")
            dmg_name = f"tawks-forma-{version}-macos-{arch_slug}.dmg"
            dmg_path = out_dir / dmg_name
            subprocess.run(
                [
                    "hdiutil",
                    "create",
                    "-volname",
                    "Tawks (Forma)",
                    "-srcfolder",
                    str(stage),
                    "-ov",
                    "-format",
                    "UDZO",
                    str(dmg_path),
                ],
                check=True,
            )
            artifacts.insert(
                0,
                {
                    "kind": "dmg",
                    "filename": dmg_name,
                    "stable_name": PLATFORM_META[platform]["stable_primary"],
                    "size": dmg_path.stat().st_size,
                    "sha256": sha256_file(dmg_path),
                },
            )

    return {
        "platform": platform,
        "key": PLATFORM_META[platform]["key"],
        "version": version,
        "artifacts": artifacts,
    }


def package_linux(
    binary: Path,
    version: str,
    icons_dir: Path,
    out_dir: Path,
) -> dict:
    out_dir.mkdir(parents=True, exist_ok=True)
    tar_name = f"tawks-forma-{version}-linux-x86_64.tar.gz"
    tar_path = out_dir / tar_name
    with tempfile.TemporaryDirectory() as tmp:
        stage = Path(tmp) / f"tawks-forma-{version}"
        stage.mkdir(parents=True, exist_ok=True)
        dest_bin = stage / "tawks-forma"
        shutil.copy2(binary, dest_bin)
        dest_bin.chmod(0o755)
        icon_png = icons_dir / "icon.png"
        if icon_png.is_file():
            shutil.copy2(icon_png, stage / "tawks-forma.png")
        (stage / "tawks-forma.desktop").write_text(
            "[Desktop Entry]\n"
            "Type=Application\n"
            "Name=Tawks (Forma)\n"
            "Exec=tawks-forma %u\n"
            "Icon=tawks-forma\n"
            "Categories=Network;Chat;\n"
            "MimeType=x-scheme-handler/tawks;\n",
            encoding="utf-8",
        )
        with tarfile.open(tar_path, "w:gz") as tf:
            tf.add(stage, arcname=f"tawks-forma-{version}")

    return {
        "platform": "linux",
        "key": PLATFORM_META["linux"]["key"],
        "version": version,
        "artifacts": [
            {
                "kind": "archive",
                "filename": tar_name,
                "stable_name": PLATFORM_META["linux"]["stable_primary"],
                "size": tar_path.stat().st_size,
                "sha256": sha256_file(tar_path),
            }
        ],
    }


def assemble_manifest(
    version: str,
    commit: str,
    meta_files: list[Path],
    base_url: str = DEFAULT_BASE_URL,
) -> tuple[dict, str]:
    base = base_url.rstrip("/")
    platforms: dict[str, dict] = {}
    checksums: list[str] = []
    for mf in sorted(meta_files):
        data = json.loads(mf.read_text(encoding="utf-8"))
        plat = data["platform"]
        key = data["key"]
        arts = data["artifacts"]
        primary = arts[0]
        entry: dict = {
            "platform": plat,
            "filename": primary["filename"],
            "url": f"{base}/{primary['filename']}",
            "size": primary["size"],
            "sha256": primary["sha256"],
        }
        for a in arts:
            checksums.append(f"{a['sha256']}  {a['filename']}")
        if len(arts) > 1:
            entry["extras"] = [
                {
                    "kind": a["kind"],
                    "filename": a["filename"],
                    "url": f"{base}/{a['filename']}",
                    "size": a["size"],
                    "sha256": a["sha256"],
                }
                for a in arts[1:]
            ]
        platforms[key] = entry

    manifest = {
        "schema_version": 1,
        "channel": "forma",
        "version": version,
        "commit": commit,
        "pub_date": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": platforms,
    }
    return manifest, "\n".join(sorted(checksums)) + ("\n" if checksums else "")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Package Forma Tawks desktop release artifacts")
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_pkg = sub.add_parser("package", help="Package a built Forma binary")
    p_pkg.add_argument("--platform", choices=sorted(PLATFORM_META.keys()), required=True)
    p_pkg.add_argument("--binary", type=Path, required=True)
    p_pkg.add_argument("--version", required=True)
    p_pkg.add_argument("--icons-dir", type=Path, required=True)
    p_pkg.add_argument("--out-dir", type=Path, required=True)
    p_pkg.add_argument("--skip-installer", action="store_true")
    p_pkg.add_argument("--skip-dmg", action="store_true")

    p_man = sub.add_parser("manifest", help="Merge per-platform metadata into latest.json + SHA256SUMS.txt")
    p_man.add_argument("--version", required=True)
    p_man.add_argument("--commit", default="")
    p_man.add_argument("--artifact-dir", type=Path, required=True)
    p_man.add_argument("--output", type=Path, required=True)
    p_man.add_argument("--checksums", type=Path, default=None)
    p_man.add_argument("--base-url", default=DEFAULT_BASE_URL)

    args = parser.parse_args(argv)
    if args.cmd == "package":
        if not args.binary.is_file():
            print(f"Binary not found: {args.binary}", file=sys.stderr)
            return 1
        if args.platform == "windows":
            meta = package_windows(
                args.binary,
                args.version,
                args.icons_dir,
                args.out_dir,
                skip_installer=args.skip_installer,
            )
        elif args.platform in ("macos", "macos-intel"):
            meta = package_macos(
                args.platform,
                args.binary,
                args.version,
                args.icons_dir,
                args.out_dir,
                skip_dmg=args.skip_dmg,
            )
        else:
            meta = package_linux(args.binary, args.version, args.icons_dir, args.out_dir)

        meta_path = args.out_dir / f"meta-{args.platform}.json"
        meta_path.write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")
        print(f"Packaged {args.platform} -> {meta_path}")
        return 0

    meta_files = list(args.artifact_dir.rglob("meta-*.json"))
    if not meta_files:
        print(f"No meta-*.json files found under {args.artifact_dir}", file=sys.stderr)
        return 1
    manifest, sums = assemble_manifest(
        args.version,
        args.commit,
        meta_files,
        base_url=args.base_url,
    )
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    if args.checksums:
        args.checksums.parent.mkdir(parents=True, exist_ok=True)
        args.checksums.write_text(sums, encoding="utf-8")
    print(f"Wrote manifest -> {args.output} ({len(manifest['platforms'])} platforms)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
