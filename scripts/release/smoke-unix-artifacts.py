"""Smoke packaged binaries on disposable release runners without installing them."""
import os
import plistlib
import subprocess
import sys
import tempfile
from pathlib import Path


def only(pattern):
    (artifact,) = Path("release-assets").glob(pattern)
    return artifact.resolve()


def launch(exe, home):
    home.mkdir()
    data = home / "data"
    env = dict(os.environ, HOME=str(home), USERPROFILE=str(home), SKILLPORT_DATA_DIR=str(data))
    with subprocess.Popen([exe, "--data-dir", data], env=env, cwd=home) as app:
        try:
            code = app.wait(timeout=10)
            raise RuntimeError(f"{exe.name} exited during startup ({code})")
        except subprocess.TimeoutExpired:
            app.terminate()
            try:
                app.wait(timeout=5)
            except subprocess.TimeoutExpired:
                app.kill()
                raise


def macos(root):
    subprocess.run(["ditto", "-x", "-k", only("*_macos_universal.zip"), root], check=True)
    contents = root / "SkillPort.app/Contents"
    with (contents / "Info.plist").open("rb") as stream:
        info = plistlib.load(stream)
    if not any("skillport" in entry["CFBundleURLSchemes"] for entry in info["CFBundleURLTypes"]):
        raise RuntimeError("Missing skillport URL scheme")
    for binary in ("skillport", "skillport-cli"):
        subprocess.run(["lipo", contents / "MacOS" / binary, "-verify_arch", "arm64", "x86_64"], check=True)
    launch(contents / "MacOS/skillport", root / "home")


def linux(root):
    deb = only("*_linux_*.deb")
    subprocess.run(["dpkg-deb", "-x", deb, root], check=True)
    subprocess.run(["desktop-file-validate", root / "usr/share/applications/skillport.desktop"], check=True)
    rpm_files = subprocess.check_output(["rpm", "-qpl", only("*_linux_*.rpm")], text=True).splitlines()
    for binary in ("usr/bin/skillport", "usr/bin/skillport-cli"):
        if not os.access(root / binary, os.X_OK) or "/" + binary not in rpm_files:
            raise RuntimeError(f"Missing {binary} in DEB or RPM")
    launch(root / "usr/bin/skillport", root / "deb-home")
    app_image = only("*_linux_*.AppImage")
    app_image.chmod(0o755)
    subprocess.run([app_image, "--appimage-extract"], cwd=root, check=True, stdout=subprocess.DEVNULL)
    launch(root / "squashfs-root/AppRun", root / "appimage-home")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        {"macos": macos, "linux": linux}[sys.argv[1]](Path(directory))
