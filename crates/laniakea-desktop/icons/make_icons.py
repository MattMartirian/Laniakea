"""Draws the app icons from the Laniakea mark (ui/src/components/Logo.svelte).

Run from this folder: python make_icons.py  (needs Pillow)
"""
from PIL import Image, ImageDraw

SIZE = 1024
SCALE = SIZE / 32
BG = (23, 26, 33, 255)
ACCENT = (143, 157, 255, 255)

# The mark's cubic curves, in the 32x32 viewBox of the SVG.
CURVES = [
    [(16, 4), (23, 4), (28, 9), (28, 16)],
    [(16, 28), (9, 28), (4, 23), (4, 16)],
    [(8, 9), (11, 6), (17, 6), (20, 10)],
    [(24, 23), (21, 26), (15, 26), (12, 22)],
]


def bezier(p, steps=200):
    out = []
    for i in range(steps + 1):
        t = i / steps
        u = 1 - t
        x = u**3 * p[0][0] + 3 * u * u * t * p[1][0] + 3 * u * t * t * p[2][0] + t**3 * p[3][0]
        y = u**3 * p[0][1] + 3 * u * u * t * p[1][1] + 3 * u * t * t * p[2][1] + t**3 * p[3][1]
        out.append((x, y))
    return out


def draw() -> Image.Image:
    img = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle((0, 0, SIZE - 1, SIZE - 1), radius=SIZE * 0.22, fill=BG)
    # Shrink the mark a little so it breathes inside the tile.
    inset = 0.8

    def at(x, y):
        c = 16
        return ((c + (x - c) * inset) * SCALE, (c + (y - c) * inset) * SCALE)

    width = round(2.4 * SCALE * inset)
    for curve in CURVES:
        # Stamp round dots along the curve: a clean round-capped stroke.
        r = width / 2
        for x, y in (at(x, y) for x, y in bezier(curve, steps=1500)):
            d.ellipse((x - r, y - r, x + r, y + r), fill=ACCENT)
    cx, cy = at(16, 16)
    r = 3.4 * SCALE * inset
    d.ellipse((cx - r, cy - r, cx + r, cy + r), fill=ACCENT)
    return img


if __name__ == "__main__":
    icon = draw()
    icon.resize((512, 512), Image.LANCZOS).save("icon.png")
    icon.resize((256, 256), Image.LANCZOS).save(
        "icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    )
    for size in (32, 128):
        icon.resize((size, size), Image.LANCZOS).save(f"{size}x{size}.png")
