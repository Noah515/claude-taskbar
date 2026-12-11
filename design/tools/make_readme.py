"""README images -> ../readme/ (hero.gif, hero.png, card.png, stats.png, heat.png, settings.png).
Run: py -I make_readme.py   (needs Edge for the DOM screenshots; the hero animation is composed from the real sprite PNGs)."""
import json, os, re, subprocess, sys
from PIL import Image

D = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
SP, OUT = os.path.join(D, "sprites"), os.path.join(D, "readme")
EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
os.makedirs(OUT, exist_ok=True)
S = 2  # integer pixel scale

def edge(page, *args):
    return subprocess.run([EDGE, "--headless", "--disable-gpu", "--allow-file-access-from-files", *args, "file:///" + page.replace("\\", "/")],
                          capture_output=True, text=True, timeout=120).stdout

def shoot(page, png, w, h):
    edge(page, f"--window-size={w},{h}", "--force-device-scale-factor=2", f"--screenshot={png}")

def rects(page):
    out = edge(page, "--virtual-time-budget=3000", "--dump-dom")
    return json.loads(re.search(r'<pre id="pos">(.*?)</pre>', out, re.S).group(1).replace("&quot;", '"').replace("&amp;", "&"))

# ---------------- page for the strip scenes ----------------
src = open(os.path.join(D, "mockup.html"), encoding="utf8").read()
head = src[:src.index("<body>")]
js = src[src.index("<script>") + 8:src.index("const SC=")]
HERO = ("[ag('api-server','typing',['working','working'],''),ag('pcb-notes','needs-permission',[],'need'),ag('scratch','thinking',[],'k3 fl')]")
body = f"""<body style="padding:0;width:700px;background:#0b0b0d"><div id="out" style="position:relative;height:1100px"></div><script>{js}
const wall='linear-gradient(135deg,#1c2b4d,#101a30 55%,#2b1c40)';
const place=(id,top,html)=>`<div id="${{id}}" style="position:absolute;left:10px;top:${{top}}px">${{html}}</div>`;
const sc=(o)=>scene(o,'dark',0).replace('data-theme="dark" style="','data-theme="dark" style="background:'+wall+';');
const heroScene=sc({{u1:[64,'2h 5m'],agents:{HERO},h:100}}).replace('width:640px','width:500px').replace('class="pins" ','class="pins" ').replace('<div class="pins">','<div class="pins" style="left:340px">');
const cardScene=sc({{u1:[64,'2h 5m'],agents:[AG('api-server','typing',['working','working'],'on'),AG('pcb-notes','asleep'),AG('scratch','thinking',[],'k2')],card:hover,cardX:'88px'}});
const statsScene=sc({{stats:1,statsOpen:1,u1:[64,'2h 5m'],agents:[AG('api-server','typing',['working']),AG('pcb-notes','asleep')]}});
const cap=(t)=>`<span style="font:11px var(--font);color:var(--text-2)">${{t}}</span>`;
const col=(c,t)=>`<div style="display:flex;flex-direction:column;align-items:center;gap:6px;padding:0 14px">${{ag('api-server','typing',[],c)}}${{cap(t)}}</div>`;
const heatScene=`<div class="scene" data-theme="dark" style="width:300px;height:84px;background:${{wall}}"><div class="tb" style="height:84px;align-items:flex-start;justify-content:center"><div class="agents" style="gap:6px;padding-top:6px">${{col('','normal')}}${{col('t2','90% sweats')}}${{col('t3','97% pants')}}</div></div></div>`;
document.getElementById('out').innerHTML=place('hero',0,heroScene)+place('card',150,cardScene)+place('stats',480,statsScene)+place('heat',810,heatScene);
const q=(s,r)=>[...r.querySelectorAll(s)].map(e=>{{const b=e.getBoundingClientRect(),o=r.getBoundingClientRect();return [b.left-o.left,b.top-o.top,b.width,b.height]}});
const P={{}};
for(const id of ['hero','card','stats','heat']){{const r=document.getElementById(id);const b=r.getBoundingClientRect();P[id]={{box:[b.left,b.top,b.width,b.height],pw:q('.row1 > .pw',r),mini:q('.minis .pw',r),flame:q('.flame',r)}};}}
const st=document.createElement('style');st.textContent='#hero .sp,#hero .flame{{visibility:hidden}}';document.head.appendChild(st);
const pre=document.createElement('pre');pre.id='pos';pre.textContent=JSON.stringify(P);document.body.appendChild(pre);
</script></body></html>"""
tmp = os.path.join(D, "_readme_tmp.html")
open(tmp, "w", encoding="utf8").write(head + body)
pos = rects(tmp)
shot = os.path.join(D, "_readme_tmp.png"); shoot(tmp, shot, 700, 1100)
img = Image.open(shot).convert("RGB")
def crop(id, w=None, h=None):
    x, y, bw, bh = pos[id]["box"]
    return img.crop((round(x * S), round(y * S), round((x + (w or bw)) * S), round((y + (h or bh)) * S)))
crop("card", 410).save(os.path.join(OUT, "card.png"), optimize=True)
crop("stats", 330, None).save(os.path.join(OUT, "stats.png"), optimize=True)
crop("heat").save(os.path.join(OUT, "heat.png"), optimize=True)

# ---------------- hero: composite real sprite frames onto the (sprite-less) screenshot ----------------
bg = crop("hero").convert("RGBA")
def frames(name, w, h):
    im = Image.open(os.path.join(SP, name)).convert("RGBA")
    return [im.crop((i * w, 0, (i + 1) * w, h)) for i in range(im.width // w)]
meta = json.load(open(os.path.join(SP, "states.json")))
fps = lambda st: meta[st]["fps"]
MFPS = 4
main = [  # (state, layer files, geometry index)
    ("typing", ["typing.png", "acc/cap-typing.png"]),
    ("needs-permission", ["needs-permission.png", "acc/bow-needs-permission.png"]),
    ("thinking", ["thinking.png", "ctx/pack3-thinking.png", "acc/beanie-thinking.png"]),
]
layers = [(st, fps(st), [frames(f, 24, 24) for f in fl]) for st, fl in main]
minis = [[frames("mini-working.png", 14, 14), frames("acc/cap-mini-working.png", 14, 14)]] * 2
fl = frames("flame.png", 8, 9)
G = pos["hero"]
def put(im, spr, rect):
    im.alpha_composite(spr.resize((spr.width * S, spr.height * S), Image.NEAREST), (round(rect[0] * S), round(rect[1] * S)))
def frame(t):
    im = bg.copy()
    for (st, f, ls), r in zip(layers, G["pw"]):
        for fr in ls: put(im, fr[int(t * f) % len(fr)], r)
    for ls, r in zip(minis, G["mini"]):
        for fr in ls: put(im, fr[int(t * MFPS) % len(fr)], r)
    put(im, fl[int(t * 4) % 3], G["flame"][0])
    return im.convert("RGB")
frame(0.3).save(os.path.join(OUT, "hero.png"), optimize=True)
N, DUR = 80, 50   # 4.0 s loop at 20 fps
fs = [frame(i * DUR / 1000) for i in range(N)]
mosaic = Image.new("RGB", (fs[0].width, fs[0].height * 4))
for i in range(4): mosaic.paste(fs[i * 7], (0, i * fs[0].height))
pal = mosaic.quantize(colors=255, method=Image.Quantize.MEDIANCUT)
ps = [f.quantize(palette=pal, dither=Image.Dither.NONE) for f in fs]
ps[0].save(os.path.join(OUT, "hero.gif"), save_all=True, append_images=ps[1:], duration=DUR, loop=0, optimize=True, disposal=1)

# ---------------- settings window (dark) ----------------
ss = open(os.path.join(D, "settings-mockup.html"), encoding="utf8").read()
inj = """<script>{const w=document.querySelector('[data-theme=dark] .win');const b=w.getBoundingClientRect();
const pre=document.createElement('pre');pre.id='pos';pre.textContent=JSON.stringify({win:[b.left,b.top,b.width,b.height]});document.body.appendChild(pre);}</script></body>"""
stmp = os.path.join(D, "_readme_set.html")
open(stmp, "w", encoding="utf8").write(ss.replace("</body>", "<style>.win{height:430px!important}</style>" + inj))
sp = rects(stmp)["win"]
sshot = os.path.join(D, "_readme_set.png"); shoot(stmp, sshot, 1100, 700)
pad = 8
Image.open(sshot).convert("RGB").crop((round((sp[0] - pad) * S), round((sp[1] - 2) * S), round((sp[0] + sp[2] + pad) * S), round((sp[1] + sp[3] + pad) * S))).save(os.path.join(OUT, "settings.png"), optimize=True)
for f in (tmp, shot, stmp, sshot): os.remove(f)
for n in sorted(os.listdir(OUT)): print(n, os.path.getsize(os.path.join(OUT, n)) // 1024, "KB", Image.open(os.path.join(OUT, n)).size)
