"""Score + effects for the 35 s film, timed to the shot beats in src/Film.tsx and the scenes.
Usage: python score.py out.wav   (writes 48 kHz stereo float WAV, not yet loudness-normalised)"""
import sys
import wave
import numpy as np
from synth import SR, kick, snare, hat, pluck, bass, pad, stamp, clang, whoosh, boing, blip, squeal, rip, buzzer, chime, tick, hum, RNG

DUR = 35.0
N = int(DUR * SR)
mus = np.zeros(N)
fx = np.zeros((N, 2))


def put(buf, t, x, gain=1.0, pan=0.0):
    i = int(t * SR)
    if i >= len(buf):
        return
    x = x[: len(buf) - i] * gain
    if buf.ndim == 1:
        buf[i:i + len(x)] += x
    else:
        buf[i:i + len(x), 0] += x * (1 - max(0, pan))
        buf[i:i + len(x), 1] += x * (1 + min(0, pan))


B = 0.5  # beat, 120 BPM
CH = {'C': [48, 52, 55], 'Am': [45, 48, 52], 'F': [41, 45, 48], 'G': [43, 47, 50], 'Dm': [38, 41, 45], 'E': [40, 44, 47], 'Bb': [46, 50, 53]}


def groove(t0, t1, chords, arp=True, drums='full', bright=1.0, sixteen=False):
    """Chip groove: one chord per bar (2 s); bass on 8ths, arp, drums."""
    t, bar = t0, 0
    while t < t1 - 1e-6:
        ch = CH[chords[bar % len(chords)]]
        for e in range(8):  # 8th-note bass
            te = t + e * B / 2
            if te < t1:
                put(mus, te, bass(ch[0] - 12 + (7 if e in (3, 7) else 0), B / 2 * 0.9), 0.9)
        for q in range(4):  # drums
            tq = t + q * B
            if tq >= t1:
                break
            if drums in ('full', 'kick'):
                put(mus, tq, kick(), 0.9)
            if drums == 'full' and q in (1, 3):
                put(mus, tq, snare(), 0.5)
            if drums != 'none':
                put(mus, tq + B / 2, hat(), 0.6)
        if arp:
            step = B / 4 if sixteen else B / 2
            notes = [ch[0] + 12, ch[1] + 12, ch[2] + 12, ch[1] + 12, ch[0] + 24, ch[2] + 12, ch[1] + 12, ch[2] + 12]
            for j in range(int(2 / step)):
                ta = t + j * step
                if ta < t1:
                    put(mus, ta, pluck(notes[j % 8], 0.16, 0.25 if j % 2 else 0.125), 0.5 * bright)
        put(mus, t, pad(ch + [ch[0] + 12], min(2.0, t1 - t)), 1.0)
        t += 2.0
        bar += 1


# --- music sections (seconds, absolute) ---
groove(0.0, 9.5, ['C', 'Am', 'F', 'G', 'C'])                      # happy factory
# 9.5-10.5: breath, music drops out before the catch
groove(10.5, 14.4, ['Am', 'E'], arp=False, drums='none', bright=0.5)  # suspense: sponge finds it
for k in range(8):
    put(mus, 10.5 + k * B, kick(0.25, 0.5), 0.6)                  # heartbeat pulse
for k in range(4):
    put(mus, 12.5 + k * B / 2, pluck(69 + (k % 2) * 3, 0.12), 0.35)
groove(14.4, 20.5, ['Am', 'F', 'C', 'G'], sixteen=True, bright=0.8)  # arcade drive
groove(20.5, 22.3, ['Dm'], arp=True, drums='kick', bright=0.6)    # walk to the DONE door
groove(22.5, 26.5, ['Dm', 'Bb'], arp=False, drums='none', bright=0.4)  # low, dark: sent back
for k in range(8):
    put(mus, 22.5 + k * B, kick(0.3, 0.6), 0.5)
groove(27.0, 30.5, ['C', 'G'], sixteen=True, bright=1.0)          # GREENWASH: triumphant
groove(30.5, 32.0, ['F'], arp=True, drums='full')
put(mus, 32.0, pad([48, 52, 55, 60, 64], 3.0, 0.3), 1.0)           # final chord rings out
put(mus, 32.0, kick(0.5), 1.0)
for j, m in enumerate([72, 76, 79, 84, 79, 76, 72, 67] * 2):
    put(mus, 32.0 + j * B / 2, pluck(m, 0.2, 0.25), 0.28 * (1 - j / 18))

# --- effects on real events ---
for h in [0.45, 1.15, 1.85, 2.55, 3.25]:  # s1 HITS1
    put(fx, h, stamp(0.9), pan=0.1)                               # s1 PASS stamps
put(fx, 3.55, whoosh(0.4, False, 0.18), pan=0.2)                  # s1 headline flies off
put(fx, 3.75, whoosh(1.2, True, 0.35))                            # s1 zoom into the card
put(fx, 6.0, rip(0.4, 0.7), pan=-0.2)                             # s2 assertion ripped out
put(fx, 7.0, stamp(1.0))                                          # s2 PASS on the cheat
put(fx, 8.1, whoosh(0.3, False, 0.15), pan=0.4)                   # s2 robot hops in
put(fx, 8.52, boing(55, 0.3, 0.4), pan=0.4)
put(fx, 8.8, blip(79, 0.05, 0.15), pan=0.4)                       # guilty wave
put(fx, 8.95, blip(83, 0.05, 0.15), pan=0.4)
put(fx, 9.45, whoosh(0.55, True, 0.35))                           # s2 crash zoom into the cheat line
put(fx, 0.0, hum(10.5, 0.10))                                     # belt hum ... freezes at 10.5
put(fx, 10.5, boing(52, 0.45, 0.6))                               # s3 sponge lands
put(fx, 10.5, stamp(0.6))
put(fx, 11.5, chime(88, 0.18), pan=0.3)                           # magnifier glint
put(fx, 12.5, blip(81, 0.09, 0.3) , pan=0.0)                      # FINDING plate
put(fx, 12.62, blip(81, 0.09, 0.3))
put(fx, 12.35, chime(93, 0.12), pan=0.3)                          # lens locks on
put(fx, 13.1, rip(0.3, 0.5), pan=0.4)                             # fake PASS peels off
put(fx, 13.75, whoosh(0.75, True, 0.45))                          # zoom through the lens
put(fx, 14.85, stamp(0.9))                                        # s4 first monster drops in
for i, h in enumerate([15.5, 17.0, 18.5]):
    put(fx, h - 0.7, blip(76 + i * 2, 0.06, 0.18))                 # code plate appears
    put(fx, h - 0.6, whoosh(0.35, True, 0.14), pan=(i - 1) * 0.3)    # monster lunges
    put(fx, h, stamp(1.0), pan=(i - 1) * 0.3)                     # CAUGHT
    put(fx, h + 0.05, squeal(86 - i * 3, 0.32, 0.22), pan=(i - 1) * 0.3)
put(fx, 19.0, whoosh(0.6, False, 0.3))                            # sponge swoops in
for m in [69, 72, 76]:
    put(fx, 19.0, pluck(m + 12, 0.5, 0.5, 0.25))                  # BUSTED! stab
for i in range(3):
    put(fx, 20.1 + i * 0.12, boing(72 - i * 4, 0.18, 0.25), pan=(i - 1) * 0.4)  # monsters pop
put(fx, 20.6, whoosh(0.4, True, 0.2))                             # pixel dissolve
put(fx, 22.38, whoosh(0.15, False, 0.3))                          # gate drops
put(fx, 22.5, clang(1.0))                                         # gate slams
put(fx, 22.52, buzzer(0.5, 0.35))
put(fx, 23.0, stamp(0.5))                                         # robot lands, knocked back
tt_ = 23.5
while tt_ < 25.4:                                                  # stderr typing
    put(fx, tt_, tick(0.11), pan=RNG.uniform(-0.2, 0.2))
    tt_ += RNG.uniform(0.04, 0.075)
put(fx, 24.0, boing(67, 0.25, 0.3), pan=0.4)                      # sponge pops up
put(fx, 26.6, whoosh(0.4, True, 0.2))
for i in range(9):
    put(fx, 27.0 + i * 0.125, stamp(0.45), pan=(i - 4) * 0.08)    # GREENWASH letters slam down
put(fx, 30.5, chime(84, 0.25))
put(fx, 30.5, chime(91, 0.15))
put(fx, 30.7, whoosh(0.3, True, 0.25))
put(fx, 31.0, stamp(0.5))                                         # wordmark lands
put(fx, 31.15, boing(64, 0.3, 0.3), pan=-0.3)                     # sponge pops up
put(fx, 32.0, blip(84, 0.05, 0.25))                               # CTA click
put(fx, 32.05, chime(96, 0.16))

mix = np.stack([mus * 0.55, mus * 0.55], 1) + fx
fade = np.ones(N)
fade[-int(1.2 * SR):] = np.linspace(1, 0, int(1.2 * SR)) ** 2
mix *= fade[:, None]
mix /= max(1e-9, np.abs(mix).max()) / 0.7
with wave.open(sys.argv[1], 'wb') as w:
    w.setnchannels(2)
    w.setsampwidth(2)
    w.setframerate(SR)
    w.writeframes((np.clip(mix, -1, 1) * 32767).astype('<i2').tobytes())
print('wrote', sys.argv[1], mix.shape[0] / SR, 's')
