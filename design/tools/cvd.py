"""Check the 6 project-line hues: contrast vs bar (>=3:1) and pairwise distance under colour-vision deficiency (Machado 2009, severity 1.0)."""
import itertools, math
def lin(c): c/=255; return c/12.92 if c<=.04045 else ((c+.055)/1.055)**2.4
def unlin(v): v=max(0,min(1,v)); return round(255*(v*12.92 if v<=.0031308 else 1.055*v**(1/2.4)-.055))
def rgb(h): return [lin(int(h[i:i+2],16)) for i in (1,3,5)]
M={"normal":[[1,0,0],[0,1,0],[0,0,1]],
 "protan":[[.152286,1.052583,-.204868],[.114503,.786281,.099216],[-.003882,-.048116,1.051998]],
 "deutan":[[.367322,.860646,-.227968],[.280085,.672501,.047413],[-.011820,.042940,.968881]],
 "tritan":[[1.255528,-.076749,-.178779],[-.078411,.930809,.147602],[.004733,.691367,.303900]]}
def sim(c,m): return [sum(M[m][i][j]*c[j] for j in range(3)) for i in range(3)]
def lab(c):
    X=.4124*c[0]+.3576*c[1]+.1805*c[2];Y=.2126*c[0]+.7152*c[1]+.0722*c[2];Z=.0193*c[0]+.1192*c[1]+.9505*c[2]
    f=lambda t:t**(1/3) if t>.008856 else 7.787*t+16/116
    x,y,z=f(X/.9505),f(Y),f(Z/1.089); return (116*y-16,500*(x-y),200*(y-z))
def de(a,b): return math.dist(lab(a),lab(b))
def L(c): return .2126*c[0]+.7152*c[1]+.0722*c[2]
def cr(a,b): x,y=sorted((L(a),L(b)),reverse=True); return (x+.05)/(y+.05)
import sys
SETS={"dark":("#232225",{"teal":"#22CDBE","blue":"#3D8BFF","violet":"#D2BEFF","green":"#A8E05C","pink":"#FF7EB6","slate":"#8892A2"},"#FFB224"),
      "light":("#F3F3F3",{"teal":"#0A7A72","blue":"#1550B0","violet":"#8E6FE6","green":"#4B7F10","pink":"#C2185B","slate":"#6F7B8A"},"#8F5700")}
for th,(bar,hues,amber) in SETS.items():
    print("==",th)
    for n,h in hues.items(): print(f"  {n:7s}{h} contrast vs bar {cr(rgb(h),rgb(bar)):.2f}")
    allc=dict(hues,AMBER=amber)
    for m in M:
        worst=sorted(((de(sim(rgb(allc[a]),m),sim(rgb(allc[b]),m)),a,b) for a,b in itertools.combinations(allc,2) if True),key=lambda t:t[0])[:3]
        print(f"  {m:7s}closest pairs (dE76): "+", ".join(f"{a}/{b} {d:.0f}" for d,a,b in worst))
