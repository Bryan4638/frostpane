#!/usr/bin/env python3
"""Regenerate every Frostpane icon from packaging/icons/frostpane.svg.

Needs the resvg CLI (cargo install resvg --locked) and Pillow
(pip install pillow). Run from anywhere:

    python -I -X utf8 packaging/icons/render-icons.py

Writes:
  packaging/icons/png/frostpane-{16,20,24,32,40,48,64,128,256,512,1024}.png
  packaging/windows/frostpane.ico        (16..256, PNG-compressed)
  packaging/macos/Frostpane.icns         (16..512 at 1x and 2x, as iconutil lays it out)
  packaging/linux/icons/frostpane-{16,32,48,64,128,256,512}.png
"""
import io
import os
import shutil
import struct
import subprocess
import sys

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
PKG = os.path.dirname(HERE)
SVG = os.path.join(HERE, "frostpane.svg")
SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256, 512, 1024)
LINUX = (16, 32, 48, 64, 128, 256, 512)
ICO = (16, 20, 24, 32, 40, 48, 64, 128, 256)
# ICNS entries, the set iconutil writes: (tag, pixel size). The 16 and 32 point
# icons are run-length ARGB: macOS draws PNG data in icp4/icp5 as noise, which
# is what small lists (System Settings, Spotlight) showed. The rest are PNG;
# ic11..ic14 are the 2x variants of 16, 32, 128 and 256 points.
ICNS_ARGB = ((b"ic04", 16), (b"ic05", 32))
ICNS_PNG = (
    (b"ic11", 32), (b"ic12", 64), (b"ic07", 128), (b"ic13", 256),
    (b"ic08", 256), (b"ic14", 512), (b"ic09", 512), (b"ic10", 1024),
)


def resvg():
    exe = shutil.which("resvg")
    if not exe:
        sys.exit("resvg not found: cargo install resvg --locked")
    return exe


def render(exe, size, out):
    subprocess.run([exe, "-w", str(size), "-h", str(size), SVG, out], check=True)


def rle(plane):
    """ICNS run-length coding: n < 128 copies n + 1 bytes, n >= 128 repeats one byte n - 125 times."""
    out = bytearray()
    i, n = 0, len(plane)
    while i < n:
        run = 1
        while i + run < n and run < 130 and plane[i + run] == plane[i]:
            run += 1
        if run >= 3:
            out += bytes((run + 125, plane[i]))
            i += run
            continue
        j = i + 1
        while j < n and j - i < 128 and not (j + 2 < n and plane[j] == plane[j + 1] == plane[j + 2]):
            j += 1
        out.append(j - i - 1)
        out += plane[i:j]
        i = j
    return bytes(out)


def argb(img):
    """An ic04/ic05 payload: the A, R, G and B planes, each run-length coded."""
    r, g, b, a = (c.tobytes() for c in img.split())
    return b"ARGB" + b"".join(rle(c) for c in (a, r, g, b))


def icns(imgs):
    chunks = b""
    for tag, s in ICNS_ARGB:
        data = argb(imgs[s])
        chunks += tag + struct.pack(">I", len(data) + 8) + data
    for tag, s in ICNS_PNG:
        b = io.BytesIO()
        imgs[s].save(b, "PNG", optimize=True)
        data = b.getvalue()
        chunks += tag + struct.pack(">I", len(data) + 8) + data
    return b"icns" + struct.pack(">I", len(chunks) + 8) + chunks


def main():
    exe = resvg()
    png_dir = os.path.join(HERE, "png")
    os.makedirs(png_dir, exist_ok=True)
    imgs = {}
    for s in SIZES:
        p = os.path.join(png_dir, f"frostpane-{s}.png")
        render(exe, s, p)
        imgs[s] = Image.open(p).convert("RGBA")
        imgs[s].save(p, optimize=True)

    lin = os.path.join(PKG, "linux", "icons")
    os.makedirs(lin, exist_ok=True)
    for s in LINUX:
        shutil.copyfile(os.path.join(png_dir, f"frostpane-{s}.png"), os.path.join(lin, f"frostpane-{s}.png"))

    win = os.path.join(PKG, "windows")
    os.makedirs(win, exist_ok=True)
    imgs[256].save(
        os.path.join(win, "frostpane.ico"),
        format="ICO",
        sizes=[(s, s) for s in ICO],
        append_images=[imgs[s] for s in ICO if s != 256],
    )

    with open(os.path.join(PKG, "macos", "Frostpane.icns"), "wb") as f:
        f.write(icns(imgs))


if __name__ == "__main__":
    main()
