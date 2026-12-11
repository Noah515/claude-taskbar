"""App icon concepts for Pip. Drawn in a 16-unit grid and rasterised at 16/24/32 (48 = 24 x2, 256 = 32 x8, nearest-neighbour, so every size is pixel-crisp).
  py -I make_icons.py                 -> ../icon-concepts.png (contact sheet)
  py -I make_icons.py --export A      -> ../icons/A/icon.png (256) and icon.ico (16/24/32/48/256, exact bitmaps)
Concepts: A face, B ring (usage arc; pass pct), C peek, D sleepy."""
import math, os, struct, sys, io
from PIL import Image, ImageDraw, ImageFont

OUT = os.path.join(os.path.dirname(__file__), "..")
H = lambda s: tuple(int(s[i:i+2], 16) for i in (1, 3, 5)) + (255,)
BODY, SHADE, HI, OUTL, EYE = H("#D8724A"), H("#B5532F"), H("#EE9A74"), H("#4A2418"), H("#2B1710")
SLATE, SLATE_H, ZZ = H("#4A4A56"), H("#8A8A98"), H("#8C93A8")
TRACK, ARC = H("#6B6B78"), H("#3D8BFF")

class L:  # one layer of pixels at size n, drawn in 16-unit coordinates
    def __init__(s, n): s.n, s.u, s.p = n, n / 16, {}
    def r(s, x0, y0, x1, y1, c):
        a, b, c0, d = (max(0, round(v * s.u)) for v in (x0, y0, x0, y0))
        X0, Y0, X1, Y1 = round(x0 * s.u), round(y0 * s.u), round(x1 * s.u), round(y1 * s.u)
        X1, Y1 = max(X1, X0 + 1), max(Y1, Y0 + 1)
        for y in range(Y0, min(Y1, s.n)):
            for x in range(X0, min(X1, s.n)): s.p[(x, y)] = c
    def clear(s, x0, y0, x1, y1):
        for y in range(round(y0 * s.u), max(round(y1 * s.u), round(y0 * s.u) + 1)):
            for x in range(round(x0 * s.u), max(round(x1 * s.u), round(x0 * s.u) + 1)): s.p.pop((x, y), None)
    def rrect(s, x0, y0, x1, y1, c):  # rounded corners = 1 unit cut
        s.r(x0, y0, x1, y1, c); s.clear(x0, y0, x0 + 1, y0 + 1); s.clear(x1 - 1, y0, x1, y0 + 1); s.clear(x0, y1 - 1, x0 + 1, y1); s.clear(x1 - 1, y1 - 1, x1, y1)

def compose(n, layers):
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    for layer, outline in layers:
        if outline:
            for (x, y) in list(layer.p):
                for nx, ny in ((x+1, y), (x-1, y), (x, y+1), (x, y-1)):
                    if (nx, ny) not in layer.p and 0 <= nx < n and 0 <= ny < n and img.getpixel((nx, ny))[3] == 0: img.putpixel((nx, ny), OUTL)
        for (x, y), c in layer.p.items(): img.putpixel((x, y), c)
    return img

def face(l, x0, y0, x1, y1, tuft=True, eyes=True):
    l.rrect(x0, y0, x1, y1, BODY); l.r(x0, y1 - 1, x1, y1, SHADE); l.r(x1 - 1, y0 + 1, x1, y1, SHADE)
    l.r(x0 + 1, y0 + 1, x0 + 3, y0 + 2, HI); l.r(x0 + 1, y0 + 2, x0 + 2, y0 + 3, HI)
    cx = (x0 + x1) / 2
    if tuft: l.r(cx - 1, y0 - 2, cx + 1, y0, BODY); l.r(cx + 1, y0 - 3, cx + 2, y0 - 1, BODY)
    if eyes:
        ey = y0 + (y1 - y0) * 0.4
        l.r(x0 + 2, ey, x0 + 3, ey + 2, EYE); l.r(x1 - 3, ey, x1 - 2, ey + 2, EYE)

def icon(concept, n, pct=0.3):
    if concept == "A":
        l = L(n); face(l, 2, 4, 14, 14); return compose(n, [(l, True)])
    if concept == "B":
        ring = L(n); c = n / 2
        for y in range(n):
            for x in range(n):
                d = math.hypot(x + .5 - c, y + .5 - c) / ring.u
                if 6.0 <= d <= 8.0:
                    ang = (math.degrees(math.atan2(x + .5 - c, -(y + .5 - c))) % 360) / 360
                    ring.p[(x, y)] = ARC if ang <= pct else TRACK
        f = L(n); face(f, 4.5, 6, 11.5, 12, tuft=False); f.r(7.5, 4.5, 9, 6, BODY)
        return compose(n, [(ring, False), (f, True)])
    if concept == "C":
        l = L(n); l.rrect(3, 3, 13, 12, BODY); l.r(3, 11, 13, 12, SHADE); l.r(8, 1, 10, 3, BODY); l.r(10, 2, 11, 3, BODY)
        l.r(4, 4, 6, 5, HI); l.r(5, 6, 6, 8, EYE); l.r(10, 6, 11, 8, EYE)
        l.r(13, 3, 15, 8, BODY); l.r(14, 3, 15, 8, SHADE)  # waving hand
        l.r(0, 11, 16, 16, SLATE); l.r(0, 11, 16, 12, SLATE_H)
        return compose(n, [(l, True)])
    if concept == "D":
        l = L(n); l.rrect(2, 8, 14, 14, BODY); l.r(2, 13, 14, 14, SHADE); l.r(13, 9, 14, 14, SHADE); l.r(3, 9, 5, 10, HI)
        l.r(8, 6, 10, 8, BODY); l.r(10, 7, 11, 8, BODY)
        l.r(4, 10, 6, 11, EYE); l.r(10, 10, 12, 11, EYE)
        z = L(n)
        for (x0, y0, x1, y1) in ((10, 1, 14, 2), (12, 2, 13, 3), (11, 3, 12, 4), (10, 4, 14, 5)): z.r(x0, y0, x1, y1, ZZ)
        return compose(n, [(l, True), (z, True)])

def sizes(concept, pct=0.3):
    b = {16: icon(concept, 16, pct), 24: icon(concept, 24, pct), 32: icon(concept, 32, pct)}
    b[48] = b[24].resize((48, 48), Image.NEAREST); b[256] = b[32].resize((256, 256), Image.NEAREST)
    return b

def write_ico(path, imgs):
    blobs = []
    for s in sorted(imgs):
        bio = io.BytesIO(); imgs[s].save(bio, "PNG"); blobs.append((s, bio.getvalue()))
    out = struct.pack("<HHH", 0, 1, len(blobs)); off = 6 + 16 * len(blobs); body = b""
    for s, d in blobs:
        out += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(d), off + len(body)); body += d
    open(path, "wb").write(out + body)

CONCEPTS = [("A", "A  Pip's face", "A", 0), ("B30", "B  Pip + usage ring, 30%", "B", .30), ("B85", "B  Pip + usage ring, 85%", "B", .85),
            ("C", "C  Pip peeking over the taskbar", "C", 0), ("D", "D  Sleepy Pip", "D", 0)]

def sheet():
    try: f = ImageFont.truetype("C:/Windows/Fonts/segoeui.ttf", 14); fs = ImageFont.truetype("C:/Windows/Fonts/segoeui.ttf", 11)
    except OSError: f = fs = ImageFont.load_default()
    SZ = [16, 24, 32, 48, 256]; gap = 14; pw = sum(SZ) + gap * (len(SZ) + 1) + 70  # +70: 16 px at 4x
    rowh = 256 + 40; W = 2 * pw + 30; Hh = 40 + len(CONCEPTS) * rowh
    img = Image.new("RGB", (W, Hh), (18, 18, 20)); d = ImageDraw.Draw(img)
    d.text((14, 10), "claude-taskbar app icon concepts: 16 / 24 / 32 / 48 / 256 px, plus 16 px at 4x, on the dark (#232225) and light (#F3F3F3) taskbar", fill=(200, 200, 205), font=f)
    for r, (key, label, con, pct) in enumerate(CONCEPTS):
        y0 = 40 + r * rowh; d.text((14, y0 - 2), label, fill=(235, 235, 240), font=f); b = sizes(con, pct)
        for t, (bg, px0) in enumerate((("#232225", 0), ("#F3F3F3", pw + 30))):
            d.rectangle([px0, y0 + 18, px0 + pw - 6, y0 + 18 + 262], fill=tuple(int(bg[i:i+2], 16) for i in (1, 3, 5)))
            x = px0 + gap
            for s in SZ:
                tile = Image.new("RGBA", (s, s), tuple(int(bg[i:i+2], 16) for i in (1, 3, 5)) + (255,)); tile.alpha_composite(b[s])
                img.paste(tile.convert("RGB"), (x, y0 + 18 + 262 - s - 6)); x += s + gap
            big = Image.new("RGBA", (16, 16), tuple(int(bg[i:i+2], 16) for i in (1, 3, 5)) + (255,)); big.alpha_composite(b[16])
            img.paste(big.resize((64, 64), Image.NEAREST).convert("RGB"), (x, y0 + 18 + 262 - 64 - 6))
    img.save(os.path.join(OUT, "icon-concepts.png"))

if __name__ == "__main__":
    if "--export" in sys.argv:
        k = sys.argv[sys.argv.index("--export") + 1]; key, label, con, pct = next(c for c in CONCEPTS if c[0] == k or c[2] == k)
        d = os.path.join(OUT, "icons", key); os.makedirs(d, exist_ok=True); b = sizes(con, pct or .3)
        b[256].save(os.path.join(d, "icon.png")); write_ico(os.path.join(d, "icon.ico"), b); print("wrote", d)
    else: sheet(); print("wrote icon-concepts.png")
