#!/usr/bin/env python3
"""Give the packages the Electron app's release names and write the
electron-updater metadata (latest-mac.yml, latest.yml, latest-linux.yml),
so Electron installs see and install the Rust app as their next version.

Usage: release.py mac|win|linux   (run in desktop/, after packaging)
"""
import base64
import datetime
import glob
import hashlib
import os
import re
import shutil
import sys
import zipfile

DIST = "dist"


def version():
    with open("Cargo.toml", encoding="utf-8") as f:
        return re.search(r'^version = "([^"]+)"', f.read(), re.M).group(1)


def digest(path):
    h = hashlib.sha512()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return base64.b64encode(h.digest()).decode()


def one(pattern):
    found = sorted(glob.glob(os.path.join(DIST, pattern)))
    if not found:
        sys.exit(f"missing artifact: {pattern}")
    return found[0]


def rename(src, name):
    dst = os.path.join(DIST, name)
    if os.path.abspath(src) != os.path.abspath(dst):
        shutil.move(src, dst)
    return dst


def metadata(file_name, update_file, extra):
    ver = version()
    files = [update_file] + extra
    lines = [f"version: {ver}", "files:"]
    for path in files:
        lines += [f"  - url: {os.path.basename(path)}", f"    sha512: {digest(path)}", f"    size: {os.path.getsize(path)}"]
    date = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.000Z")
    lines += [f"path: {os.path.basename(update_file)}", f"sha512: {digest(update_file)}", f"releaseDate: '{date}'", ""]
    with open(os.path.join(DIST, file_name), "w", encoding="utf-8") as f:
        f.write("\n".join(lines))
    print(f"wrote {file_name}")


def main():
    target = sys.argv[1] if len(sys.argv) > 1 else ""
    ver = version()
    if target == "mac":
        metadata("latest-mac.yml", one(f"Superior-{ver}-*-mac.zip"), [one(f"Superior-{ver}-*.dmg")])
    elif target == "win":
        setup = rename(one("*.exe"), f"Superior-Setup-{ver}.exe")
        portable = os.path.join(DIST, f"Superior-{ver}-win.zip")
        with zipfile.ZipFile(portable, "w", zipfile.ZIP_DEFLATED) as z:
            z.write(os.path.join("target", "release", "superior.exe"), "Superior/superior.exe")
        metadata("latest.yml", setup, [])
    elif target == "linux":
        image = rename(one("*.AppImage"), f"Superior-{ver}.AppImage")
        one("*.deb")
        metadata("latest-linux.yml", image, [])
    else:
        sys.exit("usage: release.py mac|win|linux")


if __name__ == "__main__":
    main()
