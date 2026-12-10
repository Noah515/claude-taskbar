def L(h):
    c=[int(h[i:i+2],16)/255 for i in (1,3,5)]; c=[x/12.92 if x<=.03928 else ((x+.055)/1.055)**2.4 for x in c]
    return .2126*c[0]+.7152*c[1]+.0722*c[2]
def cr(a,b): x,y=sorted((L(a),L(b)),reverse=True); return (x+.05)/(y+.05)
for name,fg,bg in [("dark text","#F2F2F2","#232225"),("dark text2","#A8A8AE","#232225"),("amber dark","#FFB224","#232225"),
 ("red dark","#FF7A6B","#232225"),("green dark","#6CCB8A","#232225"),("grey dark(usage unavail)","#8E8E96","#232225"),
 ("light text","#1B1B1B","#F3F3F3"),("light text2","#5C5C62","#F3F3F3"),("amber light","#8F5700","#F3F3F3"),("amber light 2","#7A4A00","#F3F3F3"),
 ("amber fill light(graphic)","#E39A00","#F3F3F3"),("red light","#B3261E","#F3F3F3"),("green light","#1E7A3C","#F3F3F3"),("grey light","#6B6B72","#F3F3F3"),
 ("sprite body on dark","#D8724A","#232225"),("sprite body on light","#D8724A","#F3F3F3"),("outline on dark","#4A2418","#232225"),("amber on outline","#FFB224","#4A2418"),
 ("amber chip dark txt on amber","#1B1B1B","#FFB224"),("amber light chip: white on #8F5700","#FFFFFF","#8F5700")]:
    print(f"{name:34s}{fg} on {bg}: {cr(fg,bg):.2f}")
