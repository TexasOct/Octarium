#!/usr/bin/env python3
"""Native MiniPi-only artifacts; Node, Pi and plugins remain user-managed."""

import argparse
import hashlib
import json
import os
import platform
import plistlib
import shutil
import subprocess
import tomllib
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target/distribution/minipi-only"
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"][
    "version"
]


def run(*args, **kw):
    return subprocess.check_output([str(a) for a in args], text=True, **kw).strip()


def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def js(p, obj):
    p.write_text(json.dumps(obj, indent=2) + "\n")


def download(url, digest, name):
    p = OUT / "downloads" / name
    p.parent.mkdir(parents=True, exist_ok=True)
    if not url.startswith("https://github.com/AppImage/"):
        raise ValueError("Only the fixed AppImage tool origin is permitted")
    if not p.exists():
        urllib.request.urlretrieve(url, p)
    if sha(p) != digest:
        raise RuntimeError(f"Integrity mismatch: {p}")
    return p


def sums(root):
    (root.parent / (root.name + "-SHA256SUMS")).write_text(
        "".join(
            f"{sha(p)}  {p.relative_to(root)}\n"
            for p in sorted(root.rglob("*"))
            if p.is_file() and not p.is_symlink()
        )
    )


def collect_notices(stage, native):
    triple = (
        "aarch64-apple-darwin"
        if native == "darwin-arm64"
        else "x86_64-unknown-linux-gnu"
    )
    metadata = json.loads(
        run(
            "cargo",
            "metadata",
            "--format-version",
            "1",
            "--locked",
            "--filter-platform",
            triple,
            cwd=ROOT,
        )
    )
    selected = {n["id"] for n in metadata["resolve"]["nodes"]}
    notices = stage / "licenses"
    notices.mkdir()
    inventory = []
    for package in metadata["packages"]:
        if package["id"] not in selected:
            continue
        inventory.append(
            {
                key: package.get(key)
                for key in ("name", "version", "license", "license_file", "repository")
            }
        )
        source = Path(package["manifest_path"]).parent
        candidates = [
            p
            for p in source.iterdir()
            if p.is_file()
            and p.name.lower().startswith(("license", "licence", "copying", "notice"))
        ]
        if package.get("license_file"):
            candidates.append(source / package["license_file"])
        for path in candidates:
            if path.is_file():
                dest = (
                    notices / (package["name"] + "-" + package["version"]) / path.name
                )
                dest.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(path, dest)
    js(notices / "cargo-graph-inventory.json", inventory)
    (notices / "README.txt").write_text(
        "Cargo dependency graph inventory and available upstream notices. Includes "
        "workspace/development dependencies; not an exact binary SBOM. License "
        "expressions are upstream metadata, not a legal redistribution approval.\n"
    )


def macos(stage, binary):
    app = stage / "MiniPi.app"
    c = app / "Contents"
    (c / "MacOS").mkdir(parents=True)
    (c / "Resources").mkdir()
    shutil.copytree(stage / "licenses", c / "Resources/licenses")
    shutil.copy2(binary, c / "MacOS/minipi-ui")
    with (c / "Info.plist").open("wb") as f:
        plistlib.dump(
            {
                "CFBundleExecutable": "minipi-ui",
                "CFBundleIdentifier": "dev.minipi.ui",
                "CFBundleName": "MiniPi",
                "CFBundlePackageType": "APPL",
                "CFBundleShortVersionString": VERSION,
                "CFBundleVersion": VERSION,
                "LSMinimumSystemVersion": "13.0",
                "NSHighResolutionCapable": True,
            },
            f,
        )
    identity = os.environ.get("MINIPI_SIGN_IDENTITY")
    if identity:
        for p in sorted(c.rglob("*")):
            if p.is_file() and not p.is_symlink() and "Mach-O" in run("file", "-b", p):
                args = [
                    "codesign",
                    "--force",
                    "--timestamp",
                    "--options",
                    "runtime",
                    "--sign",
                    identity,
                ]
                run(*args, p)
        run(
            "codesign",
            "--force",
            "--timestamp",
            "--options",
            "runtime",
            "--sign",
            identity,
            app,
        )
    else:
        run("codesign", "--force", "--deep", "--sign", "-", app)
    run("codesign", "--verify", "--deep", "--strict", app)
    sums(app)
    image = stage / "dmg-root"
    image.mkdir()
    shutil.copytree(app, image / app.name, symlinks=True)
    (image / "Applications").symlink_to("/Applications")
    label = "signed" if identity else "unsigned"
    dmg = stage / f"MiniPi-{VERSION}-macos-arm64-{label}.dmg"
    run(
        "hdiutil",
        "create",
        "-volname",
        "MiniPi",
        "-srcfolder",
        image,
        "-format",
        "UDZO",
        dmg,
    )
    profile = os.environ.get("MINIPI_NOTARY_PROFILE")
    if profile:
        if not identity:
            raise RuntimeError("Notarization requires MINIPI_SIGN_IDENTITY")
        run(
            "xcrun",
            "notarytool",
            "submit",
            dmg,
            "--keychain-profile",
            profile,
            "--wait",
        )
        run("xcrun", "stapler", "staple", dmg)
    return [dmg]


def linux(stage, binary):
    app = stage / "MiniPi.AppDir"
    lib = app / "usr/lib/minipi-ui"
    lib.mkdir(parents=True)
    shutil.copy2(binary, lib / "minipi-ui")
    shutil.copytree(stage / "licenses", app / "usr/share/doc/minipi-ui/licenses")
    (app / "usr/bin").mkdir()
    (app / "usr/bin/minipi-ui").symlink_to("../lib/minipi-ui/minipi-ui")
    desktop = (
        "[Desktop Entry]\nType=Application\nName=MiniPi\nExec=minipi-ui\n"
        "Icon=minipi\nCategories=Development;\nTerminal=false\n"
    )
    (app / "minipi.desktop").write_text(desktop)
    shutil.copy2(ROOT / "packaging/minipi.svg", app / "minipi.svg")
    for folder, name, text in [
        ("applications", "minipi.desktop", desktop),
        ("icons/hicolor/scalable/apps", "minipi.svg", (app / "minipi.svg").read_text()),
    ]:
        dest = app / "usr/share" / folder
        dest.mkdir(parents=True)
        (dest / name).write_text(text)
    (app / "AppRun").write_text(
        '#!/bin/sh\nHERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)\n'
        'exec "$HERE/usr/lib/minipi-ui/minipi-ui" "$@"\n'
    )
    (app / "AppRun").chmod(0o755)
    sums(app)
    linked = run("ldd", lib / "minipi-ui")
    (stage / "ldd.txt").write_text(linked)
    if "not found" in linked:
        raise RuntimeError("Missing shared libraries; inspect ldd.txt")
    debroot = stage / "deb-root"
    shutil.copytree(app / "usr", debroot / "usr", symlinks=True)
    (debroot / "DEBIAN").mkdir()
    context = stage / "dependency-context"
    (context / "debian").mkdir(parents=True)
    (context / "debian/control").write_text(
        "Source: minipi-ui\n\nPackage: minipi-ui\nArchitecture: any\n"
    )
    deps = run(
        "dpkg-shlibdeps",
        "-O",
        "-e" + str(lib / "minipi-ui"),
        cwd=context,
    )
    if "shlibs:Depends=" not in deps:
        raise RuntimeError("No Debian shared library dependencies discovered")
    (debroot / "DEBIAN/control").write_text(
        f"Package: minipi-ui\nVersion: {VERSION}\nArchitecture: amd64\n"
        "Maintainer: MiniPi contributors\nDescription: MiniPi native desktop UI\n"
        "Depends: "
        + "libvulkan1, libegl1, libwayland-client0, "
        + "libxkbcommon-x11-0, libfontconfig1, "
        + deps.split("shlibs:Depends=")[1].strip()
        + "\n"
    )
    deb = stage / f"MiniPi-{VERSION}-linux-x86_64.deb"
    run("dpkg-deb", "--root-owner-group", "--build", debroot, deb)
    tool = download(
        "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage",
        "95cbe7cce9717fce90c484e34052ee7c7f1d7635b33c12525b4776826a7d29b6",
        "appimagetool",
    )
    engine = download(
        "https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64",
        "617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46",
        "runtime-x86_64",
    )
    tool.chmod(0o755)
    image = stage / f"MiniPi-{VERSION}-linux-x86_64.AppImage"
    run(
        tool,
        "--appimage-extract-and-run",
        "--runtime-file",
        engine,
        "--no-appstream",
        app,
        image,
        env=dict(os.environ, ARCH="x86_64"),
    )
    return [deb, image]


def verify_layout(root):
    root = root.resolve()
    for p in root.rglob("*"):
        if p.name in {"node_modules", "runtime", "auth.json", "sessions"}:
            raise RuntimeError(f"Forbidden payload: {p}")
        if p.is_symlink() and not p.resolve().is_relative_to(root):
            raise RuntimeError(f"Escaping symlink: {p}")
    binary = root / (
        "Contents/MacOS/minipi-ui"
        if root.suffix == ".app"
        else "usr/lib/minipi-ui/minipi-ui"
    )
    if not binary.is_file() or not os.access(binary, os.X_OK):
        raise RuntimeError(f"Missing executable: {binary}")
    print(f"MiniPi-only layout passed: {root}", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--verify", type=Path)
    args = parser.parse_args()
    OUT.mkdir(parents=True, exist_ok=True)
    if args.verify:
        verify_layout(args.verify)
        return
    native = {("Darwin", "arm64"): "darwin-arm64", ("Linux", "x86_64"): "linux-x64"}[
        (platform.system(), platform.machine())
    ]
    stage = OUT / native
    stage.mkdir(exist_ok=False)
    run("cargo", "build", "--release", "--locked", "--bin", "minipi-ui", cwd=ROOT)
    js(
        stage / "build-provenance.json",
        {
            "source_commit": run("git", "rev-parse", "HEAD", cwd=ROOT),
            "source_dirty": bool(run("git", "status", "--porcelain", cwd=ROOT)),
            "rust": run("rustc", "--version"),
            "target": native,
            "cargo_lock_sha256": sha(ROOT / "Cargo.lock"),
            "payload": "MiniPi only; user-managed Node/Pi/plugins",
        },
    )
    collect_notices(stage, native)
    artifacts = (macos if native == "darwin-arm64" else linux)(
        stage, ROOT / "target/release/minipi-ui"
    )
    verify_layout(
        stage / ("MiniPi.app" if native == "darwin-arm64" else "MiniPi.AppDir")
    )
    (stage / "SHA256SUMS").write_text(
        "".join(f"{sha(p)}  {p.name}\n" for p in artifacts)
    )
    print("\n".join(str(p) for p in artifacts))


if __name__ == "__main__":
    main()
