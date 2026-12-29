"""Draws the icon of vntools-gui and writes every format it is used in.

The icon is the seal that the window shows, 蔵 ("storehouse") in vermilion
with a paper rule, on a rounded square of the window's ink. The character is
drawn with Noto Sans JP (SIL Open Font License), which must be installed or
given with --font. Needs Pillow.

    python tools/vntools-gui/assets/make_icon.py

Writes, next to this script: vntools.png (1024 px), vntools-256.png (the
icon of the window, embedded in the program), vntools-seal.png (96 px, only
the seal: the window's icon in Windows, where it is seen small), vntools.ico
(Windows) and vntools.icns (macOS).
"""

import argparse
import os
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

SIZE = 1024
# Drawn larger and scaled down, for smooth edges.
SUPER = 4
OUT = Path(__file__).resolve().parent

# The colours of src/theme.rs.
INK_TOP = (28, 31, 45)
INK = (17, 19, 28)
PAPER = (243, 235, 221)
VERMILION = (232, 92, 66)


def find_font():
    folders = [
        Path(os.environ.get("WINDIR", "C:/Windows")) / "Fonts",
        Path(os.environ.get("LOCALAPPDATA", "")) / "Microsoft/Windows/Fonts",
        Path.home() / "Library/Fonts",
        Path("/Library/Fonts"),
        Path.home() / ".local/share/fonts",
        Path("/usr/share/fonts"),
    ]
    for folder in folders:
        if folder.is_dir():
            for path in folder.rglob("NotoSansJP*"):
                if path.suffix.lower() in (".ttf", ".otf"):
                    return str(path)
    sys.exit("Noto Sans JP not found: install it from Google Fonts or give its file")


def load_font(path, px, weight):
    font = ImageFont.truetype(path, px)
    # Variable fonts are set to the given weight.
    try:
        font.set_variation_by_axes([weight])
    except OSError:
        pass
    return font


def draw(size, font_file, is_small):
    side = size * SUPER
    k = side / SIZE

    def box(margin):
        return [round(margin * k), round(margin * k), round((SIZE - margin) * k), round((SIZE - margin) * k)]

    icon = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    # In small sizes the seal takes the whole icon, or its character could
    # not be told.
    if is_small:
        seal, radius, character, weight = 0, 170, 860, 600
    else:
        seal, radius, character, weight = 150, 95, 500, 700
        ink = Image.linear_gradient("L").resize((side, side))
        ink = Image.composite(
            Image.new("RGBA", ink.size, INK + (255,)), Image.new("RGBA", ink.size, INK_TOP + (255,)), ink
        )
        shape = Image.new("L", ink.size, 0)
        ImageDraw.Draw(shape).rounded_rectangle(box(40), radius=round(210 * k), fill=255)
        icon.paste(ink, (0, 0), shape)
    d = ImageDraw.Draw(icon)
    d.rounded_rectangle(box(seal), radius=round(radius * k), fill=VERMILION)
    if not is_small:
        d.rounded_rectangle(box(seal + 48), radius=round(58 * k), outline=PAPER, width=round(20 * k))
    font = load_font(font_file, round(character * k), weight)
    left, top, right, bottom = d.textbbox((0, 0), "蔵", font=font)
    d.text(((side - left - right) / 2, (side - top - bottom) / 2), "蔵", font=font, fill=PAPER)
    return icon.resize((size, size), Image.LANCZOS)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--font", help="Noto Sans JP font file")
    font = parser.parse_args().font or find_font()

    big = draw(SIZE, font, False)
    big.save(OUT / "vntools.png", optimize=True)
    big.save(OUT / "vntools.icns")
    draw(256, font, False).save(OUT / "vntools-256.png", optimize=True)
    draw(96, font, True).save(OUT / "vntools-seal.png", optimize=True)
    # Every size is drawn on its own rather than scaled.
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    images = [draw(size, font, size < 48) for size in sizes]
    images[-1].save(OUT / "vntools.ico", sizes=[(n, n) for n in sizes], append_images=images[:-1])


if __name__ == "__main__":
    main()
