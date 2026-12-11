"""Procedural pixel sprites for "Pip" (original mascot). Run: py make_sprites.py
Writes ../sprites/<state>.png (1x strips), sheet.png, states.json, preview.png (scaled, both themes)."""
import json, os, sys
from PIL import Image

OUT = os.path.join(os.path.dirname(__file__), "..", "sprites")
os.makedirs(OUT, exist_ok=True)
H = lambda s: tuple(int(s[i:i+2], 16) for i in (1, 3, 5)) + (255,)
BODY, SHADE, HI, DEEP = H("#DB7650"), H("#BC5A36"), H("#F3A27C"), H("#9A432A")   # one light from the top-left: HI rim, BODY, SHADE, DEEP corner
OUTL, OUTL_LIT, EYE, CREAM = H("#3E1D12"), H("#7A3A20"), H("#2B1710"), H("#FFF4EC")   # selective outline: lighter on the lit (top/left) side, darker below/right
AMBER, KEY1, KEY2 = H("#FFB224"), H("#8A8A94"), H("#5E5E68")
DROP, GLASS, GRAY = H("#7CC4FF"), H("#9FD0E8"), H("#8E93A3")


def polish_sheet(tag):
    """Contact sheet built from the PNG files on disk (dark top, light bottom). `--sheet before` is run BEFORE a redesign, `--sheet after` by the normal run."""
    sd = OUT
    def strip_frame(path, i, w, h):
        try: im = Image.open(path).convert("RGBA")
        except FileNotFoundError: return Image.new("RGBA", (w, h))
        return im.crop((i * w, 0, (i + 1) * w, h))
    states = ["asleep", "thinking", "typing", "searching", "running", "needs-permission", "done", "error", "stale"]
    minis = ["asleep", "working", "needs-permission", "done"]
    rows = [(None, 0, 0), ("cap", 1, 0), ("glasses", 2, 1), ("crown", 3, 2), ("headphones", 3, 3), ("bow", 2, 0)]
    cw, pad, sc = 24, 6, 4
    W = (len(states) + len(minis) + 2) * (cw + pad) + pad; Hh = len(rows) * (cw + pad) + pad
    out = Image.new("RGB", (W * sc, Hh * sc * 2), (0, 0, 0))
    for ti, bg in enumerate(("#232225", "#F3F3F3")):
        img = Image.new("RGBA", (W, Hh), H(bg))
        for r, (acc, pk, tint) in enumerate(rows):
            y = pad + r * (cw + pad); fi = 1
            for ci, st in enumerate(states):
                x = pad + ci * (cw + pad)
                base = f"{sd}/tint/tint{tint}-{st}.png" if tint and st != "stale" else f"{sd}/{st}.png"
                n = 1 if st == "stale" else 4
                if st == "error": n = 2
                f = fi % n
                img.alpha_composite(strip_frame(base, f, 24, 24), (x, y))
                if pk: img.alpha_composite(strip_frame(f"{sd}/ctx/pack{pk}-{st}.png", f, 24, 24), (x, y))
                if acc: img.alpha_composite(strip_frame(f"{sd}/acc/{acc}-{st}.png", f, 24, 24), (x, y))
                if tint >= 2 and st != "stale":
                    img.alpha_composite(strip_frame(f"{sd}/overlay-sweat.png", f, 24, 24), (x, y))
                if tint == 3 and st != "stale": img.alpha_composite(strip_frame(f"{sd}/pant/pant-{st}.png", f, 24, 24), (x, y))
            for ci, st in enumerate(minis):
                x = pad + (len(states) + ci) * (cw + pad) + 5; n = {"asleep": 2, "working": 2, "needs-permission": 2, "done": 2}[st]
                base = f"{sd}/tint/tint{tint}-mini-{st}.png" if tint else f"{sd}/mini-{st}.png"
                img.alpha_composite(strip_frame(base, fi % n, 14, 14), (x, y + 5))
                if pk: img.alpha_composite(strip_frame(f"{sd}/ctx/pack{min(pk, 2)}-mini-{st}.png", fi % n, 14, 14), (x, y + 5))
                if acc: img.alpha_composite(strip_frame(f"{sd}/acc/{acc}-mini-{st}.png", fi % n, 14, 14), (x, y + 5))
                if tint >= 2 and os.path.exists(f"{sd}/overlay-sweat-mini.png"):
                    img.alpha_composite(strip_frame(f"{sd}/overlay-sweat-mini.png", fi % 4, 14, 14), (x, y + 5))
            if r == 5:
                fl = Image.open(f"{sd}/flame.png").convert("RGBA").crop((0, 0, 8, 9)); img.alpha_composite(fl, (pad + (len(states) + len(minis)) * (cw + pad) + 4, y + 6))
        out.paste(img.resize((W * sc, Hh * sc), Image.NEAREST).convert("RGB"), (0, ti * Hh * sc))
    out.save(os.path.join(OUT, "..", f"polish-{tag}.png"))

if len(sys.argv) > 2 and sys.argv[1] == "--sheet":
    polish_sheet(sys.argv[2]); sys.exit(0)

CUR = None  # accessory name while building overlay strips, else None

class Cv:
    def __init__(s, w, h): s.w, s.h, s.p = w, h, {}
    def set(s, x, y, c):
        if 0 <= x < s.w and 0 <= y < s.h: s.p[(x, y)] = c
    def rect(s, x0, y0, x1, y1, c):
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1): s.set(x, y, c)
    def pix(s, pts, c, dx=0, dy=0):
        for x, y in pts: s.set(x + dx, y + dy, c)

def render(main, fx, w, h):
    """main layer gets a 1px outline; fx layer is drawn un-outlined on top."""
    out = Cv(w, h)
    for (x, y), c in main.p.items(): out.set(x, y, c)
    for (x, y) in list(main.p):
        for nx, ny in ((x+1, y), (x-1, y), (x, y+1), (x, y-1)):
            if (nx, ny) not in main.p: out.set(nx, ny, OUTL_LIT if (nx < x or ny < y) else OUTL)
    for (x, y), c in main.p.items(): out.set(x, y, c)
    for (x, y), c in fx.p.items(): out.set(x, y, c)
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    for (x, y), c in out.p.items(): img.putpixel((x, y), c)
    return img

EYES = {  # (pixels, colour) lists; left eye centred on x 7-8, right on 15-16 (mirror about x 11.5); glint = top-left cream pixel
 "open":   lambda e: [([(x, y) for x in (7, 8, 15, 16) for y in (e, e+1, e+2)], EYE), ([(7, e), (15, e)], CREAM)],
 "up":     lambda e: [([(x, y) for x in (7, 8, 15, 16) for y in (e-1, e, e+1)], EYE), ([(7, e-1), (15, e-1)], CREAM)],
 "left":   lambda e: [([(x, y) for x in (6, 7, 14, 15) for y in (e, e+1, e+2)], EYE), ([(6, e), (14, e)], CREAM)],
 "right":  lambda e: [([(x, y) for x in (8, 9, 16, 17) for y in (e, e+1, e+2)], EYE), ([(8, e), (16, e)], CREAM)],
 "closed": lambda e: [([(6, e+1), (7, e+2), (8, e+2), (9, e+1), (14, e+1), (15, e+2), (16, e+2), (17, e+1)], EYE)],
 "happy":  lambda e: [([(6, e+2), (7, e+1), (8, e+1), (9, e+2), (14, e+2), (15, e+1), (16, e+1), (17, e+2)], EYE)],
 "x":      lambda e: [([(7, e), (9, e), (8, e+1), (7, e+2), (9, e+2), (14, e), (16, e), (15, e+1), (14, e+2), (16, e+2)], EYE)],
 "wide":   lambda e: [([(x, y) for x in (7, 8, 9, 14, 15, 16) for y in (e, e+1, e+2)], EYE), ([(7, e), (14, e)], CREAM)],
}
MOUTH = {None: [], "smile": lambda m: [(10, m), (13, m), (11, m+1), (12, m+1)], "flat": lambda m: [(11, m+1), (12, m+1)],
         "gasp": lambda m: [(11, m), (12, m), (11, m+1), (12, m+1)], "frown": lambda m: [(11, m), (12, m), (10, m+1), (13, m+1)],
         "smirk": lambda m: [(12, m+1), (13, m+1), (14, m)]}
ARM = {  # rows relative to top t; side L uses x=3,4 and R x=19,20; "out" shifts 1 px outward
 "down": lambda t: (t+4, t+7), "up": lambda t: (t-2, t+3), "low": lambda t: (t+9, t+11),
 "mid": lambda t: (t+2, t+5), "none": None}

def pip(t=6, b=17, eyes="open", la="down", ra="down", legs="stand", tuft="full",
        dx=0, keyboard=None, extra_main=None, extra_fx=None, ground=21, mouth=None):
    if CUR: return acc_main(CUR, t, dx)
    m, f = Cv(24, 24), Cv(24, 24)
    for y in range(t, b + 1):   # dome top (2-step rounding), soft bottom corners
        x0, x1 = (7, 16) if y == t else (6, 17) if y in (t + 1, b) else (5, 18)
        m.rect(x0+dx, y, x1+dx, y, BODY)
    m.rect(6+dx, b, 17+dx, b, SHADE); m.rect(18+dx, t+2, 18+dx, b-1, SHADE); m.pix([(17, t+1)], SHADE, dx)
    m.pix([(16, b), (17, b), (18, b-1)], DEEP, dx)
    m.pix([(8, t), (9, t), (7, t+1), (8, t+1), (6, t+2)], HI, dx)
    if tuft == "full": m.pix([(11, t-1), (12, t-2), (13, t-2), (13, t-3)], BODY, dx); m.pix([(12, t-1)], HI, dx)
    elif tuft == "short": m.pix([(12, t-1), (13, t-1)], BODY, dx)
    elif tuft == "droop": m.pix([(12, t-1), (13, t-1), (14, t)], BODY, dx)
    for side, pose in (("L", la), ("R", ra)):
        spec = ARM.get(pose.replace("out", "")) if pose else None
        if not spec: continue
        y0, y1 = spec(t)
        x0 = (3 if side == "L" else 19) + (-1 if side == "L" else 1) * (1 if pose.endswith("out") else 0)
        m.rect(x0+dx, y0, x0+1+dx, y1, SHADE)
    legs_def = {"stand": [(7, 8, b+1, ground), (15, 16, b+1, ground)],
                "short": [(7, 8, b+1, b+2), (15, 16, b+1, b+2)],
                "runA": [(5, 6, b+1, ground), (15, 16, b+1, b+2)],
                "runB": [(7, 8, b+1, b+2), (17, 18, b+1, ground)],
                "foot": [(7, 8, ground, ground), (15, 16, ground, ground)],
                "none": []}[legs]
    for x0, x1, y0, y1 in legs_def: m.rect(x0+dx, y0, x1+dx, y1, SHADE); m.rect(x0+dx, y1, x1+dx, y1, DEEP)
    e = t + 3
    for pts, col in EYES[eyes](e): m.pix(pts, col, dx)
    m.pix(MOUTH[mouth](t + 7) if mouth else [], EYE, dx)
    if keyboard:
        m.rect(3, 18, 20, 20, KEY2); m.rect(3, 18, 20, 18, KEY1)
        for x in range(4, 20, 2): m.set(x, 19, KEY1)
    if extra_main: extra_main(m)
    if extra_fx: extra_fx(f)
    return render(m, f, 24, 24)

Z = [(0, 0), (1, 0), (2, 0), (1, 1), (0, 2), (1, 2), (2, 2)]
def zs(*pos): return lambda f: [f.pix(Z, GRAY, x, y) for x, y in pos]
def dots(n): return lambda f: [f.set(19 + 2*i, 3 - i, GRAY) or f.set(20 + 2*i, 3 - i, GRAY) for i in range(n)]
BANG = [(20, 0), (21, 0), (20, 1), (21, 1), (20, 2), (21, 2), (20, 3), (21, 3), (20, 5), (21, 5)]
def bang(m): m.pix(BANG, AMBER)
def drop(y): return lambda m: m.pix([(19, y), (19, y+1)], DROP)
def spark(pos): return lambda m: [m.pix([(x, y), (x-1, y), (x+1, y), (x, y-1), (x, y+1)], CREAM) for x, y in pos]
def glass(x, y):
    def f(m):
        m.pix([(x+1, y), (x+2, y), (x, y+1), (x+3, y+1), (x, y+2), (x+3, y+2), (x+1, y+3), (x+2, y+3)], CREAM)
        m.pix([(x+1, y+1), (x+2, y+1), (x+1, y+2), (x+2, y+2)], GLASS)
        m.pix([(x+3, y+4), (x+2, y+5)], KEY1)
    return f
def speed(n):
    return lambda f: [f.rect(0, 12 + 2*i, 1 + (n + i) % 2, 12 + 2*i, GRAY) for i in range(3)]

# ---------------- accessories (overlay layers, one per session/project) ----------------
# Order matters: the app's project hash indexes into ACC. Shapes differ, colours are secondary (colour-blind safe).
# Anchored to the body top row t (and dx), so every pose/frame has its own aligned overlay strip.
# Nothing reaches x>=19 above row 7, so the amber "!" (x20-21, y0-5) and the waving arm are never covered.
ACC = ["cap", "headphones", "glasses", "bow", "beanie", "crown"]
BLUE, BLUE_D, BLUE_H = H("#4A74D9"), H("#2E4A99"), H("#86A6F0")
PHONE, PHONE_C, PHONE_H = H("#3C3C48"), H("#7A7A8C"), H("#B4B4C4")
FRAME, GLINT = H("#2B1710"), H("#FFF4EC")
PINK, PINK_D, PINK_H = H("#E8508C"), H("#B02F66"), H("#F58BB5")
TEAL, TEAL_D, TEAL_H = H("#2E9C94"), H("#1E6E68"), H("#55BDB3")
SILVER, SILVER_D, GEM = H("#E4E8F0"), H("#A9B0C0"), H("#8E6FE6")
PACK, PACK_D, PACK_H = H("#5E8F6A"), H("#3F6B4B"), H("#8DBF98")
NOOUT = {"glasses"}  # thin dark frame is its own outline

def acc_main(name, t, dx=0):
    c = Cv(24, 24)
    def R(x0, x1, y0, y1, col): c.rect(x0+dx, y0, x1+dx, y1, col)
    def P(pts, col): c.pix(pts, col, dx)
    if name == "cap":
        R(8, 15, t-2, t-2, BLUE); R(6, 17, t-1, t, BLUE); R(8, 11, t-1, t-1, BLUE_H); R(2, 5, t, t, BLUE_D); R(2, 4, t+1, t+1, BLUE_D); P([(15, t-2), (16, t-1), (17, t-1), (17, t)], BLUE_D)
    elif name == "headphones":
        R(7, 16, t-2, t-2, PHONE); P([(6, t-1), (17, t-1), (5, t), (18, t), (5, t+1), (18, t+1)], PHONE)
        R(5, 6, t+2, t+5, PHONE_C); R(17, 18, t+2, t+5, PHONE_C); P([(6, t+3), (17, t+3)], PHONE_H); R(5, 5, t+3, t+5, PHONE); R(18, 18, t+3, t+5, PHONE); P([(9, t-2), (10, t-2)], PHONE_C)
    elif name == "glasses":
        for x0 in (6, 13):
            R(x0, x0+4, t+1, t+1, FRAME); R(x0, x0+4, t+6, t+6, FRAME)
            R(x0, x0, t+2, t+5, FRAME); R(x0+4, x0+4, t+2, t+5, FRAME)
        R(11, 12, t+3, t+3, FRAME); P([(5, t+3), (18, t+3), (7, t+2), (14, t+2)], FRAME)
        P([(7, t+2), (14, t+2)], GLINT)
    elif name == "bow":
        R(4, 5, t-1, t+1, PINK); R(8, 9, t-1, t+1, PINK); R(6, 7, t, t, PINK_D); P([(5, t), (8, t)], PINK); P([(4, t-1), (8, t-1)], PINK_H); P([(4, t+1), (5, t+1), (8, t+1), (9, t+1)], PINK_D)
    elif name == "beanie":
        R(11, 12, t-4, t-3, GLINT); R(7, 16, t-2, t-2, TEAL); R(6, 17, t-1, t-1, TEAL); R(5, 18, t, t+1, GLINT)
        P([(6, t+1), (8, t+1), (10, t+1), (12, t+1), (14, t+1), (16, t+1)], SILVER_D); R(15, 16, t-2, t-2, TEAL_D); R(16, 17, t-1, t-1, TEAL_D); P([(8, t-2), (9, t-2)], TEAL_H)
    elif name == "crown":
        P([(7, t-3), (11, t-3), (12, t-3), (16, t-3)], SILVER); R(7, 16, t-2, t-1, SILVER); R(7, 16, t-1, t-1, SILVER_D)
        P([(11, t-1), (12, t-1)], GEM); P([(11, t-1)], H("#B9A4F5")); P([(15, t-2), (16, t-1)], SILVER_D)
    elif name == "pant":  # open mouth + tongue, usage >= 97%
        R(10, 13, t+7, t+7, FRAME); R(11, 12, t+8, t+8, PINK)
    elif name == "pack1":   # small satchel on the left hip: rounded body, flap, strap up the left edge
        R(1, 4, t+6, t+11, PACK); [c.p.pop((x+dx, y), None) for x, y in ((1, t+6), (4, t+6), (1, t+11), (4, t+11))]
        R(2, 3, t+6, t+7, PACK_D); P([(1, t+7), (4, t+7)], PACK_D); P([(2, t+9)], PACK_H); R(5, 5, t+2, t+7, PACK_D); P([(5, t+7)], PACK_H)
    elif name == "pack2":   # fuller pack: flap, buckle, pocket, 2 px strap with a buckle
        R(0, 4, t+4, t+11, PACK); [c.p.pop((x+dx, y), None) for x, y in ((0, t+4), (4, t+4), (0, t+11), (4, t+11))]
        R(1, 3, t+4, t+6, PACK_D); P([(0, t+5), (4, t+5), (0, t+6), (4, t+6)], PACK_D); P([(2, t+6)], PACK_H)
        R(1, 3, t+9, t+10, PACK_D); P([(1, t+8)], PACK_H); R(5, 6, t+1, t+7, PACK_D); P([(5, t+6)], PACK_H)
    elif name == "pack3":   # stuffed: lumpy lid, tight strap with a sheen, stress ticks
        R(0, 4, t+4, t+11, PACK); [c.p.pop((x+dx, y), None) for x, y in ((0, t+11), (4, t+11))]
        R(1, 3, t+3, t+3, PACK); P([(2, t+2)], PACK)
        R(0, 4, t+4, t+5, PACK_D); P([(2, t+5)], PACK_H); R(1, 3, t+8, t+10, PACK_H); P([(1, t+8), (3, t+8), (2, t+10)], PACK_D)
        R(5, 6, t, t+7, PACK_D); P([(5, t+1), (5, t+3), (5, t+5)], PACK_H); P([(0, t+2), (4, t+2), (3, t+1)], GLINT)
    return render(c, Cv(24, 24), 24, 24) if name not in NOOUT else _flat(c, 24, 24)

def acc_mini(name, t):
    c = Cv(14, 14)
    R = lambda x0, x1, y0, y1, col: c.rect(x0, y0, x1, y1, col); P = c.pix
    if name == "cap":
        R(4, 9, t-1, t-1, BLUE); R(3, 10, t, t, BLUE); R(1, 2, t, t, BLUE_D)
    elif name == "headphones":
        R(4, 9, t-1, t-1, PHONE); P([(3, t), (3, t+1), (10, t), (10, t+1)], PHONE); R(3, 3, t+2, t+3, PHONE_C); R(10, 10, t+2, t+3, PHONE_C)
    elif name == "glasses":  # one open rectangle: cream top/bottom bars and end posts, eyes stay visible between
        R(4, 9, t+1, t+1, GLINT); R(4, 9, t+4, t+4, GLINT); R(4, 4, t+2, t+3, GLINT); R(9, 9, t+2, t+3, GLINT)
    elif name == "bow":
        P([(3, t-1), (5, t-1), (3, t), (5, t), (3, t+1), (5, t+1)], PINK); P([(4, t)], PINK_D)
    elif name == "beanie":
        R(6, 7, t-3, t-3, GLINT); R(5, 8, t-2, t-2, TEAL); R(4, 9, t-1, t-1, TEAL); R(3, 10, t, t, GLINT)
    elif name == "crown":
        P([(4, t-2), (6, t-2), (7, t-2), (9, t-2)], SILVER); R(4, 9, t-1, t-1, SILVER)
    elif name == "pant": pass
    elif name == "pack1": R(1, 2, t+3, t+4, PACK)
    elif name == "pack2": R(1, 2, t+2, t+5, PACK); R(1, 2, t+2, t+2, PACK_D); P([(3, t+1)], PACK_D)
    elif name == "pack3": R(0, 2, t+1, t+5, PACK); R(0, 2, t+1, t+2, PACK_D); P([(3, t+1), (3, t+2)], PACK_D); P([(0, t), (2, t)], GLINT)
    return render(c, Cv(14, 14), 14, 14) if name not in NOOUT else _flat(c, 14, 14)

def _flat(c, w, h):
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    for (x, y), col in c.p.items(): img.putpixel((x, y), col)
    return img

# 12x12 icons for the hover-card row (replace the colour dot): b main, d dark, w light, k frame, p pink, t teal, s silver, g gem, c cup
ICONS = {
 "cap": ["............", "............", "....bbbb....", "..bbbbbbbb..", ".bbbbbbbbbb.", "dddddddbbbb.", "............", "............", "............", "............", "............", "............"],
 "headphones": ["............", "...kkkkkk...", "..k......k..", ".k........k.", ".k........k.", "cc........cc", "cc........cc", "cc........cc", "cc........cc", "............", "............", "............"],
 "glasses": ["............", "............", "............", ".kkkk..kkkk.", ".k..kkkk..k.", ".k..k..k..k.", ".kkkk..kkkk.", "............", "............", "............", "............", "............"],
 "bow": ["............", "............", "..pp....pp..", ".pppp..pppp.", ".ppppddpppp.", ".pppp..pppp.", "..pp....pp..", "............", "............", "............", "............", "............"],
 "beanie": ["............", ".....ww.....", ".....ww.....", "...tttttt...", "..tttttttt..", ".tttttttttt.", ".wwwwwwwwww.", ".wdwdwdwdww.", "............", "............", "............", "............"],
 "crown": ["............", "............", ".s...ss...s.", ".ss.ssss.ss.", ".ssssssssss.", ".sssggggsss.", ".ssssssssss.", "............", "............", "............", "............", "............"],
}
ICOL = {"b": BLUE, "d": BLUE_D, "w": GLINT, "k": PHONE, "c": PHONE_C, "p": PINK, "t": TEAL, "s": SILVER, "g": GEM}
def icon(name):
    c = Cv(12, 12)
    ICOL = dict(globals()["ICOL"])  # icons sit on a card, so frames use lighter tones than the sprite overlays
    if name == "glasses": ICOL["k"] = GLINT
    if name == "headphones": ICOL["k"], ICOL["c"] = PHONE_C, PHONE_H
    for y, row in enumerate(ICONS[name]):
        for x, ch in enumerate(row):
            if ch != ".": c.set(x, y, {"d": PINK_D if name == "bow" else ICOL["d"]}.get(ch, ICOL[ch]))
    return render(c, Cv(12, 12), 12, 12)

def build_S():
    S = {}  # state -> (fps, [frames])
    S["asleep"]  = (2, [pip(t=t, b=20, eyes="closed", tuft="droop", legs="foot", extra_fx=zs(*zp), la="down", ra="down")
                        for t, zp in ((11, [(19, 9)]), (12, [(20, 7)]), (11, [(20, 7), (18, 4)]), (12, [(18, 4)]))])
    S["thinking"]= (3, [pip(eyes="up", ra="mid", mouth="smirk", extra_fx=dots(n)) for n in (1, 2, 3, 2)])
    S["typing"]  = (8, [pip(eyes="open", la=a, ra=r, legs="none", keyboard=True, mouth="flat") for a, r in
                        (("low", "down"), ("down", "low"), ("low", "down"), ("down", "low"))])
    S["searching"]=(4, [pip(eyes=e, ra="mid", mouth="gasp", extra_main=glass(20, y)) for e, y in
                        (("right", 5), ("right", 6), ("up", 5), ("left", 6))])
    S["running"] = (8, [pip(t=t, legs=l, eyes="right", la="mid", ra="mid", mouth="flat", extra_fx=speed(n)) for t, l, n in
                        ((6, "runA", 0), (7, "stand", 1), (6, "runB", 0), (7, "stand", 1))])
    S["needs-permission"] = (5, [pip(eyes="wide", ra=a, mouth="gasp", extra_main=bang) for a in ("up", "upout", "up", "upout")])
    S["done"]    = (6, [pip(t=t, b=b_, eyes="happy", la="up", ra="up", legs=l, mouth="smile", extra_main=spark(p)) for t, b_, l, p in
                        ((8, 18, "stand", [(2, 3)]), (5, 16, "short", [(2, 3), (21, 5)]), (3, 14, "short", [(21, 5)]), (5, 16, "short", [(2, 6)]))])  # first frame squashes (11 rows), then stretches up
    S["error"]   = (2, [pip(t=t, b=17+(t-6)*0, eyes="x", tuft="droop", la="down", ra="down", mouth="frown") for t in (6, 7)])
    QM = [(20, 0), (21, 0), (22, 1), (21, 2), (21, 4)]
    st = pip(eyes="open", tuft="short", extra_fx=lambda f: f.pix(QM, GRAY))
    S["stale"]   = (1, [Image.merge("RGBA", (*(Image.merge("RGB", st.split()[:3]).convert("L"),)*3, st.split()[3]))])
    return S


# Sweat sits ON the face (cheek/forehead, inside the silhouette of every pose: rows 12-14 are body in all poses), outlined so it reads on orange or red.
SWEAT_L = [[(7, 12)], [(7, 12), (7, 13)], [(7, 13), (7, 14)], [(7, 14)]]            # drip running down the left cheek
SWEAT_R = [[(15, 13), (15, 14)], [(15, 14)], [], [(15, 12)]]                          # a slower bead on the right cheek
DROP_HI = H("#C8E8FF")
def _drop(i):
    m = Cv(24, 24); pts = SWEAT_L[i] + SWEAT_R[i]
    for (x, y) in pts: m.set(x, y, DROP_HI if (x, y - 1) not in pts and (x, y + 1) in pts else DROP)
    return render(m, Cv(24, 24), 24, 24)
OV = {"overlay-sweat": (3, [_drop(i) for i in range(4)])}   # main Pips only: minis never sweat
# ---- mini (14x14, 8x7 body, 2 frames) ----
def mini(t=4, eyes="open", leg=True, arm=None, extra=None, fxl=None):
    if CUR: return acc_mini(CUR, t)
    m, f = Cv(14, 14), Cv(14, 14)
    for y in range(t, t + 7):
        x0, x1 = (4, 9) if y in (t, t + 6) else (3, 10)
        m.rect(x0, y, x1, y, BODY)
    m.rect(4, t+6, 9, t+6, SHADE); m.rect(10, t+1, 10, t+5, SHADE); m.pix([(9, t+6)], DEEP)
    m.pix([(5, t), (4, t+1)], HI); m.pix([(6, t-1), (7, t-1)], BODY)
    if leg: m.pix([(4, t+7), (4, t+8), (9, t+7), (9, t+8)], SHADE); m.pix([(4, t+8), (9, t+8)], DEEP)
    ey = {"open": [(5, t+2), (5, t+3), (8, t+2), (8, t+3)], "closed": [(5, t+3), (6, t+3), (7, t+3), (8, t+3)],
          "happy": [(5, t+3), (6, t+2), (7, t+3), (8, t+3)][:0] or [(4, t+3), (5, t+2), (6, t+3), (7, t+3), (8, t+2), (9, t+3)],
          "wide": [(5, t+2), (5, t+3), (8, t+2), (8, t+3), (6, t+2), (7, t+2)][:4]}[eyes]
    m.pix(ey, EYE)
    if arm: m.pix(arm, SHADE)
    if extra: extra(m)
    if fxl: fxl(f)
    return render(m, f, 14, 14)
def build_M():
    M = {}
    M["asleep"] = (2, [mini(t=6, eyes="closed", leg=False, fxl=lambda f: f.pix([(0, 0), (1, 0), (1, 1), (0, 2), (1, 2)], GRAY, 10, 1 + i)) for i in (0, 1)])
    M["working"] = (4, [mini(t=t, eyes="open", arm=a) for t, a in ((4, [(2, 7), (2, 8)]), (5, [(11, 7), (11, 8)]))])
    M["thinking"] = (3, [mini(eyes="open", fxl=lambda f, n=n: f.pix([(11 + (i % 2), 1 - i//2) for i in range(n)], GRAY)) for n in (1, 2, 3)])
    M["needs-permission"] = (5, [mini(eyes="wide", arm=[(11, 2), (11, 3), (11, 4), (11, 5)] if i == 0 else [(12, 3), (12, 4), (12, 5), (11, 6)],
                                      extra=lambda m: m.pix([(0, 2), (0, 3), (0, 5)], AMBER)) for i in (0, 1)])
    M["done"] = (6, [mini(t=t, eyes="happy", arm=[(2, t+2), (2, t+3), (11, t+2), (11, t+3)]) for t in (5, 3)])
    return M

S = build_S()
M = build_M()

def strip(frames):
    w, h = frames[0].size
    s = Image.new("RGBA", (w*len(frames), h), (0, 0, 0, 0))
    for i, fr in enumerate(frames): s.paste(fr, (i*w, 0))
    return s

meta = {}
for name, (fps, fr) in S.items():
    strip(fr).save(os.path.join(OUT, f"{name}.png")); meta[name] = dict(size=[24, 24], frames=len(fr), fps=fps)
for name, (fps, fr) in OV.items():
    strip(fr).save(os.path.join(OUT, f"{name}.png")); meta[name] = dict(size=list(fr[0].size), frames=len(fr), fps=fps)
for name, (fps, fr) in M.items():
    strip(fr).save(os.path.join(OUT, f"mini-{name}.png")); meta["mini-" + name] = dict(size=[14, 14], frames=len(fr), fps=fps)
json.dump(meta, open(os.path.join(OUT, "states.json"), "w"), indent=1)

# sheet + preview (6x, dark and light taskbar colours)
rows = [(n, strip(f)) for n, (_, f) in list(S.items()) + list(OV.items()) + [("mini-" + k, v) for k, v in M.items()]]
W = max(r.width for _, r in rows); Hs = sum(r.height + 2 for _, r in rows)
sheet = Image.new("RGBA", (W, Hs), (0, 0, 0, 0)); y = 0
for _, r in rows: sheet.paste(r, (0, y)); y += r.height + 2
sheet.save(os.path.join(OUT, "sheet.png"))
for bg, tag in (("#232225", "dark"), ("#F3F3F3", "light")):
    sc = 6; c = Image.new("RGBA", (W*sc, Hs*sc), H(bg)); c.alpha_composite(sheet.resize((W*sc, Hs*sc), Image.NEAREST))
    c.convert("RGB").save(os.path.join(OUT, f"preview-{tag}.png"))
print(json.dumps(meta))

# ---- accessory overlays ----
AOUT = os.path.join(OUT, "acc"); os.makedirs(AOUT, exist_ok=True)
base_S, base_M = S, M
acc_meta = {"order": ACC, "icons": {a: f"acc/icon-{a}.png" for a in ACC}, "icon_size": [12, 12],
            "main": "acc/<accessory>-<state>.png (24x24 frames, same frame count and fps as sprites/<state>.png)",
            "mini": "acc/<accessory>-mini-<state>.png (14x14 frames, same as sprites/mini-<state>.png)"}
OVL = {}
for a in ACC:
    CUR = a
    Sa, Ma = build_S(), build_M()
    CUR = None
    OVL[a] = (Sa, Ma)
    for st_name, (fps, fr) in Sa.items():
        assert len(fr) == len(base_S[st_name][1]); strip(fr).save(os.path.join(AOUT, f"{a}-{st_name}.png"))
    for st_name, (fps, fr) in Ma.items():
        assert len(fr) == len(base_M[st_name][1]); strip(fr).save(os.path.join(AOUT, f"{a}-mini-{st_name}.png"))
    icon(a).save(os.path.join(AOUT, f"icon-{a}.png"))
json.dump(acc_meta, open(os.path.join(OUT, "accessories.json"), "w"), indent=1)

# contact sheet: accessories x states (first frame), dark and light, 4x
def contact(bg, path, sc=4):
    states = ["asleep", "thinking", "typing", "searching", "running", "needs-permission", "done", "error", "stale"]
    minis = ["asleep", "working", "needs-permission", "done"]
    cw, pad = 24, 4
    cols = len(states) + len(minis) + 1
    W = cols * (cw + pad) + pad; Hh = (len(ACC) + 1) * (cw + pad) + pad
    img = Image.new("RGBA", (W, Hh), bg)
    for r, a in enumerate([None] + ACC):
        y = pad + r * (cw + pad)
        for ci, s_ in enumerate(states):
            img.alpha_composite(base_S[s_][1][0], (pad + ci * (cw + pad), y))
            if a: img.alpha_composite(OVL[a][0][s_][1][0], (pad + ci * (cw + pad), y))
        for ci, s_ in enumerate(minis):
            x = pad + (len(states) + ci) * (cw + pad) + 5
            img.alpha_composite(base_M[s_][1][0], (x, y + 5))
            if a: img.alpha_composite(OVL[a][1][s_][1][0], (x, y + 5))
        if a: img.alpha_composite(icon(a), (pad + (cols - 1) * (cw + pad) + 6, y + 6))
    img.resize((W * sc, Hh * sc), Image.NEAREST).convert("RGB").save(path)
contact(H("#232225"), os.path.join(OUT, "..", "accessories-dark.png"))
contact(H("#F3F3F3"), os.path.join(OUT, "..", "accessories-light.png"))

# ---- context backpack overlays (stage 1: 40-70%, 2: 70-90%, 3: 90%+) and the burn flame ----
COUT = os.path.join(OUT, "ctx"); os.makedirs(COUT, exist_ok=True)
PK = {}
for n in (1, 2, 3):
    CUR = f"pack{n}"
    Sp, Mp = build_S(), build_M()
    CUR = None
    PK[n] = (Sp, Mp)
    for st_name, (fps, fr) in Sp.items(): strip(fr).save(os.path.join(COUT, f"pack{n}-{st_name}.png"))
    for st_name, (fps, fr) in Mp.items(): strip(fr).save(os.path.join(COUT, f"pack{n}-mini-{st_name}.png"))
FB, FW = H("#3D8BFF"), H("#EAF4FF")
FLAME = [["...o..", "..oo..", ".ooo..", ".oomo.", "oommoo", "oowmoo", ".oooo."],
         ["....o.", "..ooo.", "..ooo.", ".oomo.", "oommoo", "oowmoo", ".oooo."],
         ["......", "..oo..", ".oooo.", ".oomo.", "oommoo", "oowwoo", ".oooo."]]
FM = H("#7FC2FF")
def flame(i):
    c = Cv(8, 9)
    for y, row in enumerate(FLAME[i]):
        for x, ch in enumerate(row):
            if ch != ".": c.set(x + 1, y + 1, {"o": FB, "m": FM, "w": FW}[ch])
    return render(c, Cv(8, 9), 8, 9)
flames = [flame(i) for i in range(3)]
strip(flames).save(os.path.join(OUT, "flame.png"))
json.dump({"stages": {"1": "40-69%", "2": "70-89%", "3": ">=90% (adds a sweat drop: about to compact)", "0": "below 40%: no overlay"},
           "main": "ctx/pack<stage>-<state>.png (24x24, same frames/fps as the base state; draw above the base sprite, below the accessory)",
           "mini": "ctx/pack<stage>-mini-<state>.png (14x14)",
           "flame": {"file": "flame.png", "frame": [8, 9], "frames": 3, "fps": 4, "anchor": "left: -6px; bottom: 0 of the 24 px sprite box (sits in the 10 px group gap), shown for the burnHot session only"}},
          open(os.path.join(OUT, "context.json"), "w"), indent=1)

def ctx_sheet(bg, path, sc=4):
    states = ["asleep", "thinking", "typing", "searching", "running", "needs-permission", "done", "error", "stale"]
    minis = ["asleep", "working", "needs-permission", "done"]
    rows = [(None, None), (1, None), (2, None), (3, None), (3, "cap"), (3, "crown"), (3, "headphones"), (2, "beanie")]
    cw, pad = 24, 6
    cols = len(states) + len(minis) + 1
    W = cols * (cw + pad) + pad; Hh = len(rows) * (cw + pad) + pad
    img = Image.new("RGBA", (W, Hh), bg)
    for r, (n, a) in enumerate(rows):
        y = pad + r * (cw + pad)
        for ci, s_ in enumerate(states):
            x = pad + ci * (cw + pad)
            img.alpha_composite(base_S[s_][1][0], (x, y))
            if n: img.alpha_composite(PK[n][0][s_][1][0], (x, y))
            if a: img.alpha_composite(OVL[a][0][s_][1][0], (x, y))
        for ci, s_ in enumerate(minis):
            x = pad + (len(states) + ci) * (cw + pad) + 5
            img.alpha_composite(base_M[s_][1][0], (x, y + 5))
            if n: img.alpha_composite(PK[n][1][s_][1][0], (x, y + 5))
            if a: img.alpha_composite(OVL[a][1][s_][1][0], (x, y + 5))
        if r == 3: img.alpha_composite(flames[0], (pad + (cols - 1) * (cw + pad) + 8, y + 8))
    img.resize((W * sc, Hh * sc), Image.NEAREST).convert("RGB").save(path)
ctx_sheet(H("#232225"), os.path.join(OUT, "..", "context-dark.png"))
ctx_sheet(H("#F3F3F3"), os.path.join(OUT, "..", "context-light.png"))

# ---- usage tint (3 steps) and pant ----
TINT = {1: ("#DE5A44", "#B83F2D", "#F28068", "#962F25"), 2: ("#DA4A42", "#B03230", "#EE7368", "#8E2528"), 3: ("#CB323B", "#9E2231", "#E65C5E", "#781927")}
TOUT = os.path.join(OUT, "tint"); os.makedirs(TOUT, exist_ok=True)
POUT = os.path.join(OUT, "pant"); os.makedirs(POUT, exist_ok=True)
TS = {}
_orig = (BODY, SHADE, HI, DEEP)
for n, cols in TINT.items():
    BODY, SHADE, HI, DEEP = (H(c) for c in cols)   # palette swap of the BASE sprite only; accessories/overlays keep their colours
    St, Mt = build_S(), build_M()
    BODY, SHADE, HI, DEEP = _orig
    TS[n] = (St, Mt)
    for st_name, (fps, fr) in St.items():
        if st_name != "stale": strip(fr).save(os.path.join(TOUT, f"tint{n}-{st_name}.png"))
    for st_name, (fps, fr) in Mt.items(): strip(fr).save(os.path.join(TOUT, f"tint{n}-mini-{st_name}.png"))
CUR = "pant"; PANT = build_S(); CUR = None
for st_name, (fps, fr) in PANT.items():
    if st_name != "stale": strip(fr).save(os.path.join(POUT, f"pant-{st_name}.png"))
def lum(h):
    c = [int(h[i:i+2], 16) / 255 for i in (1, 3, 5)]; c = [x/12.92 if x <= .04045 else ((x+.055)/1.055)**2.4 for x in c]
    return .2126*c[0] + .7152*c[1] + .0722*c[2]
print("body luminance by step:", {0: round(lum("#D8724A"), 3), **{n: round(lum(c[0]), 3) for n, c in TINT.items()}})

def tint_sheet(bg, path, sc=4):
    states = ["asleep", "thinking", "typing", "searching", "running", "needs-permission", "done", "error"]
    minis = ["asleep", "working", "needs-permission", "done"]
    rows = [(0, "cap"), (1, "cap"), (2, "cap"), (3, "cap"), (3, None), (3, "crown")]
    cw, pad = 24, 6
    cols = len(states) + len(minis)
    W = cols * (cw + pad) + pad; Hh = len(rows) * (cw + pad) + pad
    img = Image.new("RGBA", (W, Hh), bg)
    for r, (n, a) in enumerate(rows):
        y = pad + r * (cw + pad)
        Sx = base_S if n == 0 else TS[n][0]; Mx = base_M if n == 0 else TS[n][1]
        for ci, s_ in enumerate(states):
            x = pad + ci * (cw + pad)
            img.alpha_composite(Sx[s_][1][0], (x, y))
            if a: img.alpha_composite(OVL[a][0][s_][1][0], (x, y))
            if n >= 2: img.alpha_composite(OV["overlay-sweat"][1][1], (x, y))
            if n == 3: img.alpha_composite(PANT[s_][1][0], (x, y))
        for ci, s_ in enumerate(minis):
            x = pad + (len(states) + ci) * (cw + pad) + 5
            img.alpha_composite(Mx[s_][1][0], (x, y + 5))
            if a: img.alpha_composite(OVL[a][1][s_][1][0], (x, y + 5))
    img.resize((W * sc, Hh * sc), Image.NEAREST).convert("RGB").save(path)
tint_sheet(H("#232225"), os.path.join(OUT, "..", "usage-tint-dark.png"))
tint_sheet(H("#F3F3F3"), os.path.join(OUT, "..", "usage-tint-light.png"))
flames[0].save(os.path.join(OUT, "flame-icon.png"))  # 8x9, for the hover-card "Using x%" row
polish_sheet("after")  # design/polish-after.png (polish-before.png was made with --sheet before)
