"""Generates the app icon in every accent colour (Option A Premium play badge).

    python tools/accent_icons.py

Writes assets/accent/<rrggbb>.ico, assets/accent/<rrggbb>.png,
assets/streamtube.ico, and assets/logo.png.
"""
import colorsys
import os
from PIL import Image, ImageDraw

ACCENTS = [0xFF0033, 0xF0307E, 0xAB47BC, 0x3EA6FF, 0x00BFA5, 0x2BA640, 0xFFA000]
BRAND = 0xF0307E
RED_PRIMARY = 0xFF0033
ASSETS = os.path.join(os.path.dirname(__file__), "..", "assets")
OUT = os.path.join(ASSETS, "accent")
S = 1024  # drawn large, scaled down for smooth edges


def rgb(c):
    return ((c >> 16) & 255, (c >> 8) & 255, c & 255)


def hsl_shift(c, dh, sk, lk):
    r, g, b = (x / 255 for x in rgb(c))
    h, l, s = colorsys.rgb_to_hls(r, g, b)
    h = (h + dh / 360.0) % 1.0
    s = max(0.0, min(1.0, s * sk))
    l = max(0.0, min(1.0, l * lk))
    r, g, b = colorsys.hls_to_rgb(h, l, s)
    return (round(r * 255), round(g * 255), round(b * 255))


def stops(accent):
    if accent == RED_PRIMARY:
        return [rgb(0xFF103A), rgb(0xEB002A), rgb(0xC30022)]
    if accent == BRAND:
        return [rgb(0xFF5A5F), rgb(0xF0307E), rgb(0x7A3CF5)]
    return [hsl_shift(accent, -12, 1.0, 1.18), rgb(accent), hsl_shift(accent, 32, 0.95, 0.72)]


def lerp(a, b, t):
    return tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3))


def rounded_tri(draw, pts, radius, fill):
    draw.polygon(pts, fill=fill)
    w = int(radius * 2)
    for i in range(3):
        draw.line([pts[i], pts[(i + 1) % 3]], fill=fill, width=w)
    for x, y in pts:
        draw.ellipse([x - radius, y - radius, x + radius, y + radius], fill=fill)


def logo(accent):
    k = S / 64.0
    x0, y0, x1, y1 = 2 * k, 11 * k, 62 * k, 53 * k
    rad = 13 * k
    st = stops(accent)

    grad = Image.new("RGB", (S, S))
    px = grad.load()
    for y in range(S):
        t = max(0.0, min(1.0, (y - y0) / (y1 - y0)))
        col = lerp(st[0], st[1], t * 2) if t < 0.5 else lerp(st[1], st[2], (t - 0.5) * 2)
        for x in range(S):
            px[x, y] = col

    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle([x0, y0, x1, y1], radius=rad, fill=255)
    out = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    out.paste(grad, (0, 0), mask)

    d = ImageDraw.Draw(out)
    tri = [(26 * k, 22.5 * k), (43 * k, 32 * k), (26 * k, 41.5 * k)]
    rounded_tri(d, tri, 2.0 * k, (255, 255, 255, 255))
    return out


def main():
    os.makedirs(OUT, exist_ok=True)
    ico_sizes = [(16, 16), (20, 20), (24, 24), (32, 32), (40, 40), (48, 48), (64, 64), (128, 128), (256, 256)]
    for a in ACCENTS:
        img = logo(a)
        name = f"{a:06x}"
        resized = img.resize((256, 256), Image.LANCZOS)
        resized.save(os.path.join(OUT, name + ".png"))
        resized.save(os.path.join(OUT, name + ".ico"), sizes=ico_sizes)
        if a == RED_PRIMARY:
            resized.save(os.path.join(ASSETS, "logo.png"))
            resized.save(os.path.join(ASSETS, "streamtube.ico"), sizes=ico_sizes)
        print("wrote", name)


if __name__ == "__main__":
    main()
