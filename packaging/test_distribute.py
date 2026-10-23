"""Installed layout invariants, including rejection of private runtimes/user state."""

import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import distribute


class LayoutTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="MiniPi layout ")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)

    def binary(self, name):
        binary = self.root / name
        binary.parent.mkdir(parents=True)
        binary.write_text("#!/bin/sh\nexit 0\n")
        binary.chmod(0o755)

    def test_macos_layout_with_spaces(self):
        app = self.root / "MiniPi.app"
        self.binary("MiniPi.app/Contents/MacOS/minipi-ui")
        distribute.verify_layout(app)

    def test_linux_real_binary_and_relative_launcher(self):
        self.binary("usr/lib/minipi-ui/minipi-ui")
        (self.root / "usr/bin").mkdir()
        (self.root / "usr/bin/minipi-ui").symlink_to("../lib/minipi-ui/minipi-ui")
        distribute.verify_layout(self.root)

    def test_forbids_runtime_credentials_and_history(self):
        self.binary("usr/lib/minipi-ui/minipi-ui")
        for name in ["runtime", "node_modules", "auth.json", "sessions"]:
            with self.subTest(name=name):
                p = self.root / name
                p.mkdir()
                with self.assertRaises(RuntimeError):
                    distribute.verify_layout(self.root)
                p.rmdir()

    def test_forbids_escaping_symlink(self):
        self.binary("usr/lib/minipi-ui/minipi-ui")
        (self.root / "escape").symlink_to("/usr/bin")
        with self.assertRaises(RuntimeError):
            distribute.verify_layout(self.root)

    def test_linux_package_staging_and_dependency_control(self):
        binary = self.root / "binary"
        binary.write_text("fixture")
        binary.chmod(0o755)
        stage = self.root / "stage"
        stage.mkdir()
        (stage / "licenses").mkdir()
        tool = self.root / "tool"
        tool.touch()

        def command(*args, **kwargs):
            if args[0] == "ldd":
                return "libc.so.6 => /lib/libc.so.6"
            if args[0] == "dpkg-shlibdeps":
                return "shlibs:Depends=libc6 (>= 2.39)"
            return ""

        with (
            patch.object(distribute, "run", side_effect=command),
            patch.object(distribute, "download", return_value=tool),
        ):
            distribute.linux(stage, binary)
        distribute.verify_layout(stage / "MiniPi.AppDir")
        distribute.verify_layout(stage / "deb-root")
        self.assertIn(
            "libc6 (>= 2.39)", (stage / "deb-root/DEBIAN/control").read_text()
        )
        self.assertIn('"$@"', (stage / "MiniPi.AppDir/AppRun").read_text())
        subprocess.run(["sh", "-n", str(stage / "MiniPi.AppDir/AppRun")], check=True)


if __name__ == "__main__":
    unittest.main()
