"""Generate original AsterHand brand art (no upstream image bytes are used)."""
from PIL import Image, ImageDraw, ImageFilter
from pathlib import Path
import math

ROOT = Path(__file__).resolve().parent.parent
N = 1024


def lerp(a, b, t):
    return tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3))


def gradient(size, start, end):
    w = h = size
    img = Image.new("RGB", (size, size))
    px = img.load()
    for y in range(h):
        for x in range(w):
            t = min(1.0, max(0.0, (x + y) / (w + h - 2)))
            # Mid-point easing keeps the dark brand tile rich rather than washed out.
            px[x, y] = lerp(start, end, t ** 1.15)
    return img


def rounded_mask(size, inset=26, radius=236):
    m = Image.new("L", (size, size), 0)
    ImageDraw.Draw(m).rounded_rectangle((inset, inset, size - inset - 1, size - inset - 1), radius=radius, fill=255)
    return m


def star_points(cx, cy, outer, inner, rotation=-math.pi / 2):
    pts = []
    for i in range(8):
        r = outer if i % 2 == 0 else inner
        # A slightly softer waist gives the asterisk its own silhouette.
        a = rotation + i * math.pi / 4
        pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return pts


def make(active=True):
    bg = gradient(N, (17, 24, 39) if active else (51, 58, 70), (17, 94, 129) if active else (82, 88, 99))
    # Subtle diagonal highlight in the upper-left.
    sheen = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    sd = ImageDraw.Draw(sheen)
    if active:
        sd.ellipse((-160, -300, 720, 500), fill=(99, 102, 241, 66))
        sd.ellipse((520, 560, 1350, 1300), fill=(34, 211, 238, 32))
    else:
        sd.ellipse((-160, -300, 720, 500), fill=(255, 255, 255, 18))
    sheen = sheen.filter(ImageFilter.GaussianBlur(110))
    bg = Image.alpha_composite(bg.convert("RGBA"), sheen)

    # Aster star with rounded joins: polygon + disk at every vertex.
    star_mask = Image.new("L", (N, N), 0)
    d = ImageDraw.Draw(star_mask)
    pts = star_points(512, 512, 362, 104)
    d.polygon(pts, fill=255)
    r = 24
    for x, y in pts:
        d.ellipse((x - r, y - r, x + r, y + r), fill=255)
    # Core bloom behind the star.
    glow = star_mask.filter(ImageFilter.GaussianBlur(42))
    glow_color = (255, 176, 64) if active else (200, 205, 214)
    glow_layer = Image.new("RGBA", (N, N), glow_color + (0,))
    glow_layer.putalpha(glow.point(lambda v: round(v * (0.34 if active else 0.12))))
    out = Image.alpha_composite(bg, glow_layer)

    # Vertical warm-gradient fill for the star.
    if active:
        sg = Image.new("RGB", (N, N))
        sp = sg.load()
        top, bot = (255, 240, 179), (255, 146, 64)
        for y in range(N):
            color = lerp(top, bot, y / (N - 1))
            for x in range(N):
                sp[x, y] = color
        sg = sg.convert("RGBA")
    else:
        sg = Image.new("RGBA", (N, N), (203, 213, 225, 255))
    out.paste(sg, (0, 0), star_mask)

    if active:
        # A small hand-like accent dot: the only secondary motif, keeps 16px silhouette clean.
        dot = Image.new("RGBA", (N, N), (0, 0, 0, 0))
        dd = ImageDraw.Draw(dot)
        dd.ellipse((735, 232, 817, 314), fill=(94, 234, 212, 255))
        out = Image.alpha_composite(out, dot)

    out.putalpha(rounded_mask(N))
    return out


def main():
    assets = ROOT / "assets"
    docs = ROOT / "docs" / "images"
    docs.mkdir(parents=True, exist_ok=True)
    sizes = [(16, 16), (20, 20), (24, 24), (28, 28), (32, 32), (40, 40), (48, 48), (64, 64), (96, 96), (128, 128), (256, 256)]
    for active, name in [(True, "icon.ico"), (False, "icon-off.ico")]:
        im = make(active)
        im.save(docs / (name[:-4] + "-256.png"))
        # Resize explicitly for each requested frame to keep edges clean on Windows.
        frames = [im.resize(s, Image.Resampling.LANCZOS) for s in sizes]
        frames[-1].save(assets / name, format="ICO", append_images=frames[:-1])
    logo = make(True)
    logo.resize((512, 512), Image.Resampling.LANCZOS).save(docs / "asterhand-logo.png")
    print("generated", *(str(p.relative_to(ROOT)) for p in [assets / "icon.ico", assets / "icon-off.ico", docs / "asterhand-logo.png"]))


if __name__ == "__main__":
    main()
