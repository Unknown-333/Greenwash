"""Music and effects for the Master film, written to out/audio/mix-raw.wav.

All times are Master frames at 60 fps. The beat grid is 120 BPM (30 frames a beat),
starting at frame 0; src/Master.tsx scene lengths are chosen so cuts and hits land on it.
Usage: python scripts/score.py
"""
import os

import numpy as np
from scipy.io import wavfile

import audio_lib as A

FPS, LEN = 60, 2056
N = int(LEN / FPS * A.SR) + A.SR
mus = np.zeros((2, N))
sfx = np.zeros((2, N))


def put(buf, x, frame, gain=1.0, pan=0.0):
    s = int(frame / FPS * A.SR)
    if s >= N:
        return
    x = x[: N - s] * gain
    buf[0, s:s + len(x)] += x * np.sqrt(0.5 * (1 - pan))
    buf[1, s:s + len(x)] += x * np.sqrt(0.5 * (1 + pan))


# ---------- music ----------
BEAT = 30
# A minor while the test fails, then a bright progression; roots and triads in MIDI
PROG_MIN = [(45, [57, 60, 64]), (41, [57, 60, 65]), (43, [55, 59, 62]), (40, [56, 59, 64])]
PROG_MAJ = [(48, [60, 64, 67]), (43, [59, 62, 67]), (45, [57, 60, 64]), (41, [57, 60, 65])]
BREATH = (750, 840)  # button press -> catch: music drops out
LOW = (1410, 1614)  # night field: no drums
LOCKUP = 1860

for b in range(LEN // BEAT + 1):
    f = b * BEAT
    bar, beat = divmod(b, 4)
    root, chord = (PROG_MIN if f < 226 else PROG_MAJ)[bar % 4]
    if BREATH[0] <= f < BREATH[1]:
        continue
    low = LOW[0] <= f < LOW[1]
    outro = f >= LOCKUP + 30
    if not low:
        if not outro or beat in (0, 2):
            put(mus, A.kick(), f, 0.9 if not outro else 0.6)
        if beat in (1, 3) and f >= 120 and not outro:
            put(mus, A.snare(), f, 0.45, 0.1)
    for e in range(2):  # eighth notes
        fe = f + e * 15
        if not low and f >= 60:
            put(mus, A.hat(open_=(e == 1 and beat == 3)), fe, 0.35 if e else 0.18, -0.3)
        oct_ = 12 if e else 0
        put(mus, A.bass(root + oct_, 0.24), fe, 0.55 if not low else 0.3)
    if f >= 226 and not low and beat in (1, 3):
        put(mus, A.stab(chord, 0.22), f + 15, 0.22, 0.2)
    if beat == 0:
        put(mus, A.pad(chord, 2.0), f, 0.12 if not low else 0.2)
    if low or (1052 <= f < 1410):  # chiptune arps: 16ths over the chord
        arp = chord + [chord[0] + 12]
        for k in range(4):
            m = arp[(beat * 4 + k) % 4] + 12
            put(mus, A.chip(m, 0.11, 1.0, 0.25 if low else 0.5), f + k * 7.5, 0.16 if low else 0.1, 0.4 * (-1) ** k)
    if f >= LOCKUP:  # end: bright melody over the lockup
        mel = [72, 76, 79, 76, 74, 77, 81, 79]
        put(mus, A.chip(mel[b % 8], 0.2, 1.0, 0.5), f, 0.12, 0.2)

# snare roll into the end card and the breath riser
for k in range(12):
    put(mus, A.snare(), 1676 + k * 2.5, 0.12 + 0.03 * k, 0.1)
put(mus, A.whoosh(1.4, 200, 6000, 1.0), 756, 0.45)
put(mus, A.crash(), 840, 0.5)
put(mus, A.pad([60, 64, 67, 72], 3.2), LOCKUP, 0.35)
put(mus, A.crash(dur=2.4), LOCKUP, 0.6)

# ---------- effects (only real on-screen events) ----------
put(sfx, A.click(), 10, 0.8)                         # S1 key press
for i in range(4):
    put(sfx, A.kick(0.5), 16 + i * 4, 0.5)           # TEST letters drop
for i in range(6):
    put(sfx, A.kick(0.5), 44 + i * 4, 0.45)          # FAILED letters drop
put(sfx, A.buzz(0.3), 70, 0.6)                       # FAIL chip
put(sfx, A.whoosh(0.25, 800, 9000), 222, 0.6)        # flash
put(sfx, A.whoosh(1.5, 150, 900), 274, 0.5, 0.3)     # roller paints
put(sfx, A.whoosh(0.2, 600, 6000), 286, 0.6)         # strike
put(sfx, A.impact(), 300, 1.0)                       # toBeDefined() crashes in
for i, m in enumerate([72, 76, 79, 84]):
    put(sfx, A.chip(m, 0.12, 1.0, 0.5), 376 + i * 5, 0.35)  # ALL GREEN!
put(sfx, A.whoosh(0.3, 300, 7000), 468, 0.8, -0.5)   # whip
put(sfx, A.impact(), 480, 1.0)                       # IT FIXED
put(sfx, A.impact(), 510, 1.0)                       # THE TEST
put(sfx, A.boing(500, 900, 0.16), 570, 0.5, -0.5)    # air quotes
put(sfx, A.boing(500, 900, 0.16), 576, 0.5, 0.5)
put(sfx, A.blip_sweep(0.33), 638, 0.5)               # pixel dissolve
for k in range(13):
    put(sfx, A.click(), 650 + k * 5, 0.35, 0.2)      # typing "greenwash check"
put(sfx, A.click(1.5), 750, 0.9)                     # button press
put(sfx, A.boing(200, 520, 0.3), 752, 0.6)           # sponge jumps
put(sfx, A.whoosh(0.35, 400, 8000), 816, 0.7)        # iris
put(sfx, A.whoosh(1.1, 2000, 9000), 820, 0.25, 0.4)  # scrub sizzle
put(sfx, A.impact(), 900, 1.0)                       # FINDING + GREENWASH name
put(sfx, A.buzz(0.35), 936, 0.7)                     # exit 1
put(sfx, A.whoosh(0.3, 3000, 200, up=True), 1050, 0.7)  # drop
for i in range(4):
    t0 = 1082 + i * 75
    put(sfx, A.whoosh(0.4, 120, 3000), t0 - 4, 0.8, (-1) ** i * 0.3)  # train rushes in
    put(sfx, A.squeal(0.35), t0 + 18, 0.5)                             # brakes
    put(sfx, A.impact(0.8), t0 + 28, 0.9)                              # CAUGHT stamp
put(sfx, A.blip_sweep(0.33, up=False), 1410, 0.5)
for k in range(1, 7):
    put(sfx, A.boing(160, 260, 0.18), 1410 + k * 30, 0.35)  # sponge hops in the field
put(sfx, A.whoosh(0.3, 500, 8000), 1610, 0.7)        # zoom
put(sfx, A.boing(300, 600, 0.18), 1620, 0.5, -0.4)   # NO LLM sign
put(sfx, A.boing(330, 660, 0.18), 1634, 0.5, 0.4)    # RUNS LOCAL sign
for i in range(6):
    put(sfx, A.chip(72 + i * 2, 0.08), 1654 + i * 7, 0.3, -0.5 + i * 0.2)  # language tags
put(sfx, A.blip_sweep(0.33), 1706, 0.5)
for i in range(9):
    put(sfx, A.kick(0.4), 1708 + i * 3, 0.35)        # 3D letters rise
for k, (f0, f1) in enumerate([(262, 523), (330, 659), (392, 784), (523, 1046), (659, 1318)]):
    put(sfx, A.boing(f0, f1, 0.2), 1740 + k * 15, 0.7, -0.6 + k * 0.3)  # landings on G E N W H
put(sfx, A.whoosh(0.6, 200, 7000), 1815, 0.7)        # big leap
put(sfx, A.impact(), 1860, 1.0)                      # lands on the plate
for i, m in enumerate([79, 84, 88]):
    put(sfx, A.chip(m, 0.15, 1.0, 0.5), 1876 + i * 4, 0.3)  # star pill

mix = mus * 1.0 + sfx * 0.6
fade = int(0.6 * A.SR)
end = int(LEN / FPS * A.SR)
mix = mix[:, :end]
mix[:, -fade:] *= np.linspace(1, 0, fade)
os.makedirs("out/audio", exist_ok=True)
wavfile.write("out/audio/mix-raw.wav", A.SR, (mix.T / max(1e-9, np.abs(mix).max()) * 0.8).astype(np.float32))
print(f"wrote out/audio/mix-raw.wav {end / A.SR:.2f}s")
