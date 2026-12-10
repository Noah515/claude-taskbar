"""Synthesised chimes (sine + soft overtone, exponential decay, fade in/out). Run: py -I make_sounds.py"""
import math, struct, wave, os
SR = 44100
OUT = os.path.join(os.path.dirname(__file__), "..", "sounds")
def note(f, dur, amp, delay_total):
    n = int(SR * dur); out = []
    for i in range(n):
        t = i / SR
        env = min(1, t / 0.008) * math.exp(-t * (5.5 if dur > .2 else 7)) * min(1, (dur - t) / 0.02)
        out.append(amp * env * (math.sin(2*math.pi*f*t) + 0.25*math.sin(2*math.pi*2*f*t)))
    return out
def mix(parts, total):
    buf = [0.0] * int(SR * total)
    for start, samples in parts:
        o = int(SR * start)
        for i, v in enumerate(samples):
            if o + i < len(buf): buf[o + i] += v
    return buf
def save(name, buf):
    pk = max(abs(v) for v in buf) or 1; buf = [v / pk * 0.5 for v in buf]  # peak -6 dBFS: quiet
    with wave.open(os.path.join(OUT, name), "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(SR)
        w.writeframes(b"".join(struct.pack("<h", int(v * 32767)) for v in buf))
    print(name, round(len(buf) / SR * 1000), "ms")
os.makedirs(OUT, exist_ok=True)
# permission: E5 then B5 rising, 560 ms total, B5 rings longer
save("permission.wav", mix([(0, note(659.25, .26, 1, 0)), (.14, note(987.77, .42, 1, 0))], .56))
# done: single falling pair C5 -> G4, softer, 440 ms
save("done.wav", mix([(0, note(523.25, .30, .8, 0)), (.12, note(392.0, .32, .6, 0))], .44))
