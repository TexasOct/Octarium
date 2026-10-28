#!/usr/bin/env python3
"""Import pinned Atom Material artwork and associations without executing upstream TS.

Writes a runtime asset directory that is not tracked by git: SVG artwork plus
index.json. Only the small `core/` fallback set, licenses and notices are tracked.
"""

import argparse
import ast
import io
import json
import re
import shutil
import tarfile
import tempfile
from pathlib import Path
from urllib.request import urlopen

THEME_REVISION = "329cfa9d91f25e7f2a9e06d5d7e82e3712228b0e"
ART_REVISION = "ed98d2327eb9e84e845a828652b08eb4c7f26b09"
SCHEMA = 1
ROOT = Path(__file__).resolve().parents[1]
DEFAULT_DEST = ROOT / "crates/ui-files/resources/atom-material-icons"
CORE = {
    "file": "files/file",
    "folder": "folders/folder",
    "folder-open": "foldersOpen/folder",
    "link": "files/link",
    "loading": "ui/loading",
    "warning": "ui/warning",
    "error": "ui/error",
}
TOKEN = re.compile(r"\s+|//[^\n]*|/\*[\s\S]*?\*/|'(?:[^'\\]|\\.)*'|\"(?:[^\"\\]|\\.)*\"|[A-Za-z_]\w*(?:\.\w+)*|[\[\]{},:;]")


def fetch(repo, revision, target):
    with urlopen(f"https://codeload.github.com/AtomMaterialUI/{repo}/tar.gz/{revision}") as response:
        data = response.read()
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
        for member in archive.getmembers():
            relative = Path(*Path(member.name).parts[1:])
            if not member.isfile() or relative.is_absolute() or ".." in relative.parts:
                continue
            if not (str(relative).startswith(("src/", "assets/icons/")) or relative.name in ("LICENSE", "LICENSE.md")):
                continue
            path = target / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            stream = archive.extractfile(member)
            if stream is None:
                raise ValueError(f"Missing archive content: {member.name}")
            path.write_bytes(stream.read())


def literal_array(path):
    """Accept only literal arrays/records and IconPack enum members, never eval."""
    source = path.read_text(encoding="utf-8").split("=", 1)[1].strip().removesuffix(";")
    lexemes = []
    offset = 0
    for match in TOKEN.finditer(source):
        if match.start() != offset:
            raise ValueError(f"Unexpected TS syntax in {path}: {source[offset:match.start()]!r}")
        offset = match.end()
        lexeme = match.group()
        if lexeme.isspace() or lexeme.startswith(("//", "/*")):
            continue
        if lexeme.startswith(("'", '"')):
            lexeme = json.dumps(ast.literal_eval(lexeme), ensure_ascii=False)
        elif lexeme.startswith("IconPack."):
            lexeme = json.dumps(lexeme.split(".")[1].lower())
        elif lexeme not in ("true", "false", "null") and lexeme[0].isalpha():
            lexeme = json.dumps(lexeme)
        lexemes.append(lexeme)
    if offset != len(source):
        raise ValueError(f"Unexpected TS ending in {path}")
    try:
        normalized = [lexeme for ix, lexeme in enumerate(lexemes)
                      if not (lexeme == "," and ix + 1 < len(lexemes) and lexemes[ix + 1] in ("]", "}"))]
        return json.loads("".join(normalized))
    except json.JSONDecodeError as error:
        raise ValueError(f"Invalid literal association data in {path}") from error


def safe_key(key):
    """Reject absolute or parent-relative asset keys before touching the filesystem."""
    parts = Path(key).parts
    return bool(parts) and not Path(key).is_absolute() and ".." not in parts


def asset_target(theme_dir, key):
    """Resolve a generated asset path and prove it stays inside the theme dir."""
    root = theme_dir.resolve()
    target = (theme_dir / f"{key}.svg").resolve()
    if not target.is_relative_to(root):
        raise ValueError(f"Asset escapes theme directory: {key}")
    return target


def generate(source, dest):
    theme = source / "a-file-icon-vscode"
    art = source / "iconGenerator"
    groups = {}
    for directory in ("files", "folders"):
        for path in (theme / "src/icons" / directory).glob("*.ts"):
            if path.name == "index.ts":
                continue
            declaration = re.search(r"export const (\w+)", path.read_text())
            if declaration is None:
                raise ValueError(f"Missing association declaration: {path}")
            value = literal_array(path)
            groups[declaration.group(1)] = value if isinstance(value, list) else [value]
    order = re.findall(r"\.\.\.(\w+)", (theme / "src/icons/fileIcons.ts").read_text())
    folders = [row for letter in "abcdefghijklmnopqrstuvwxyz" for row in groups[letter + "Folders"]]
    files = [row for symbol in order for row in groups[symbol]]
    available = {str(p.relative_to(art / "assets/icons")).removesuffix(".svg"): p
                 for p in (art / "assets/icons").rglob("*.svg")}
    names, extensions, folder_names, dark = {}, {}, {}, {}
    used = set(CORE.values())
    missing = set()

    def enabled(row):
        return not row.get("disabled", False) and (
            not row.get("enabledFor") or set(row["enabledFor"]) & {"angular", "rails"})

    def register(key):
        if not safe_key(key) or key not in available:
            missing.add(key)
            return False
        used.add(key)
        if key + "_dark" in available:
            used.add(key + "_dark")
            dark[key] = key + "_dark"
        return True

    for row in files:
        if not enabled(row):
            continue
        key = "files/" + row["name"]
        if not register(key):
            continue
        for field, target in (("fileNames", names), ("fileExtensions", extensions)):
            for value in row.get(field, []):
                target[value.lower()] = key
    for row in folders:
        if not enabled(row):
            continue
        closed, opened = "folders/" + row["name"], "foldersOpen/" + row["name"]
        if closed not in available or opened not in available:
            missing.update(key for key in (closed, opened) if key not in available)
            continue
        register(closed)
        register(opened)
        for name in row.get("folderNames", []):
            for prefix in ("", ".", "_"):
                folder_names[(prefix + name).lower()] = (closed, opened)
    for key in used:
        if key not in available:
            raise ValueError(f"Required default missing: {key}")
        if not safe_key(key):
            raise ValueError(f"Unsafe generated asset key: {key}")

    theme_dir = dest / "theme"
    theme_dir.mkdir(parents=True, exist_ok=True)
    # Remove previously generated artwork; the directory is intentionally
    # untracked so it can be regenerated or installed per machine.
    for stale in theme_dir.rglob("*.svg"):
        stale.unlink()
    for legacy in ("files", "folders", "foldersOpen", "ui"):
        if (dest / legacy).is_dir():
            try:
                shutil.rmtree(dest / legacy)
            except OSError as error:
                raise OSError(f"Cannot remove legacy asset directory {legacy}") from error
    for key in sorted(used):
        target = asset_target(theme_dir, key)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(available[key].read_bytes())
    core_dir = dest / "core"
    core_dir.mkdir(parents=True, exist_ok=True)
    for name, key in CORE.items():
        target = asset_target(core_dir, name)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(available[key].read_bytes())
    index = {"schema": SCHEMA, "theme_revision": THEME_REVISION,
             "artwork_revision": ART_REVISION, "dark": dark,
             "file_names": names, "extensions": extensions,
             "folders": {key: list(value) for key, value in folder_names.items()}}
    (theme_dir / "index.json").write_text(
        json.dumps(index, indent=0, sort_keys=True, ensure_ascii=False) + "\n")
    (dest / ".gitignore").write_text("# Generated by scripts/import-atom-material-icons.py.\ntheme/\n")
    (dest / "LICENSE-theme.md").write_bytes((theme / "LICENSE.md").read_bytes())
    (dest / "LICENSE-artwork").write_bytes((art / "LICENSE").read_bytes())
    manifest = {"theme_revision": THEME_REVISION, "artwork_revision": ART_REVISION,
                "active_packs": ["angular", "rails"], "folder_theme": "specific",
                "tracked": "core/ artwork and the core fallback list; theme/ is generated",
                "missing_upstream_artwork": sorted(missing),
                "counts": {"file_names": len(names), "extensions": len(extensions),
                           "folder_names": len(folder_names), "assets": len(used)}}
    (dest / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(json.dumps(manifest, indent=2))
    print(f"theme written to {theme_dir}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-root", type=Path,
                        help="pinned source checkouts for offline regeneration")
    parser.add_argument("--dest", type=Path, default=DEFAULT_DEST,
                        help="asset directory (defaults to the untracked crate theme dir)")
    args = parser.parse_args()
    if args.source_root:
        generate(args.source_root, args.dest)
    else:
        with tempfile.TemporaryDirectory() as temp:
            source = Path(temp)
            fetch("a-file-icon-vscode", THEME_REVISION, source / "a-file-icon-vscode")
            fetch("iconGenerator", ART_REVISION, source / "iconGenerator")
            generate(source, args.dest)
