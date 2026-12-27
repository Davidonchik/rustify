"""Makes the icons of the app from the large pictures in assets/icons.

    python scripts/app-icons.py

Needs Pillow. The pictures come from assets/macos/Rustify.icon, drawn by Icon Composer without margins.
Below 48 pixels glass turns to mud, so these sizes are drawn here: a plain body and bars on whole pixels.
"""
import io
import struct
from pathlib import Path

from PIL import Image, ImageDraw
from PIL.PngImagePlugin import PngInfo

ASSETS = Path(__file__).resolve().parent.parent / "assets"
# The body from top to bottom, and the bars.
LOOKS = {
    "glass": (("8a63ff", "4a1fa8"), ("ffffff", "f1eaff")),
    "dark": (("343436", "141416"), ("b39dff", "7d55f7")),
    "silver": (("9b9b9d", "7b7b7d"), ("ffffff", "ffffff")),
    "graphite": (("4c4c4e", "2a2a2c"), ("ffffff", "ececec")),
    "midnight": (("1d1240", "0a0618"), ("9471ff", "6a41e6")),
    "classic": (("4b2499", "6b45da"), ("f8f0ff", "f8f0ff")),
}
# Width of a bar, the gap and the heights.
SMALL = {
    16: (2, 1, (4, 8, 12, 7, 4)),
    20: (2, 1, (5, 10, 14, 8, 4)),
    24: (2, 2, (6, 12, 16, 10, 6)),
    32: (3, 2, (9, 16, 22, 14, 8)),
    40: (4, 3, (11, 20, 28, 17, 10)),
}
LARGE = (48, 64, 128, 256)
FINE = 16


def gradient(n, ends):
    top, bottom = ([int(c[i:i + 2], 16) for i in (0, 2, 4)] for c in ends)
    line = Image.new("RGB", (1, n))
    for y in range(n):
        k = y / (n - 1)
        line.putpixel((0, y), tuple(round(a + (b - a) * k) for a, b in zip(top, bottom)))
    return line.resize((n, n))


def body(n, corner=0.31, power=2.6):
    size, r = n * FINE, corner * n * FINE
    mask = Image.new("L", (size, size))
    draw = ImageDraw.Draw(mask)
    for y in range(size):
        up = min(max(r - y - 0.5, y + 0.5 - (size - r), 0) / r, 1)
        inset = round(r * (1 - (1 - up ** power) ** (1 / power)))
        draw.line((inset, y, size - 1 - inset, y), fill=255)
    return mask.resize((n, n), Image.LANCZOS)


def small(n, look):
    back, front = LOOKS[look]
    width, gap, heights = SMALL[n]
    mask = Image.new("L", (n * FINE, n * FINE))
    draw = ImageDraw.Draw(mask)
    x = (n - 5 * width - 4 * gap) // 2
    for h in heights:
        y = (n - h) / 2
        draw.rounded_rectangle((x * FINE, y * FINE, (x + width) * FINE - 1, (y + h) * FINE - 1), width * FINE / 2, 255)
        x += width + gap
    out = gradient(n, back)
    out.paste(gradient(n, front), (0, 0), mask.resize((n, n), Image.BOX))
    out = out.convert("RGBA")
    out.putalpha(body(n))
    return out


def png(image):
    # By this the app knows its own files in the folders of a Linux desktop.
    note = PngInfo()
    note.add_text("Software", "Rustify icon")
    out = io.BytesIO()
    image.save(out, "PNG", optimize=True, pnginfo=note)
    return out.getvalue()


def ico(images):
    entries, data, at = b"", b"", 6 + 16 * len(images)
    for image in images:
        bytes_ = png(image)
        n = image.width % 256
        entries += struct.pack("<BBBBHHII", n, n, 0, 0, 1, 32, len(bytes_), at + len(data))
        data += bytes_
    return struct.pack("<HHH", 0, 1, len(images)) + entries + data


for look in LOOKS:
    # The usual one is where the packages take it from.
    usual = look == "glass"
    large = Image.open(ASSETS / ("rustify_logo_512.png" if usual else f"icons/{look}.png")).convert("RGBA")
    sizes = [small(n, look) for n in SMALL] + [large.resize((n, n), Image.LANCZOS) for n in LARGE]
    path = ASSETS / ("rustify.ico" if usual else f"icons/{look}.ico")
    path.write_bytes(ico(sizes))
    print(path.name, path.stat().st_size)
