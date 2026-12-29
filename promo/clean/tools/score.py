"""Builds public/score.wav: original 120 BPM score + effects synced to the film's events,
mastered to -14 LUFS integrated with true peak <= -1 dBTP. Run: python tools/score.py"""
import json
import sys
import wave
import numpy as np
from scipy import signal
import synth as S

SR, DUR, BEAT = S.SR, 36.0, 0.5
N = int(SR * DUR)
mus = np.zeros((2, N))
fx = np.zeros((2, N))


def put(bus, x, at, pan=0.0, gain=1.0):
    i = int(round(at * SR))
    if i >= N:
        return
    x = x[: N - i] * gain
    bus[0, i:i + len(x)] += x * np.sqrt(0.5 * (1 - pan))
    bus[1, i:i + len(x)] += x * np.sqrt(0.5 * (1 + pan))


CHORDS = [[53, 57, 60, 64], [57, 60, 64, 67], [50, 53, 57, 60], [46, 50, 53, 57]]  # Fmaj7 Am7 Dm7 Bbmaj7
ROOTS = [41, 45, 38, 34]
ARP = [0, 1, 2, 3, 2, 1, 3, 2]


def section(t):
    if t < 2.5:
        return 'intro'
    if 10.0 <= t < 11.0:
        return 'breath'
    if 22.0 <= t < 25.0:
        return 'night'
    if t >= 33.0:
        return 'outro'
    return 'main'


night = np.zeros((2, N))
for bar in range(18):
    t0 = bar * 2.0
    ch = CHORDS[bar % 4]
    sec = section(t0 + 0.01)
    bus = night if sec == 'night' else mus
    padlen = 2.05 if bar < 17 else 2.0
    put(bus, S.pad([m + 12 for m in ch], padlen, 0.16 if sec != 'breath' else 0.12, cutoff=1400), t0)
    for k in range(8):  # eighth notes
        t = t0 + k * 0.25
        s = section(t)
        b = night if s == 'night' else mus
        if s in ('intro', 'main', 'night', 'outro'):
            lvl = 0.16 if s != 'main' else 0.2
            put(b, S.pluck(ch[ARP[k]] + 24, 0.4, lvl), t, pan=(-0.4 if k % 2 else 0.4))
        if s in ('main', 'night'):
            put(b, S.bass(ROOTS[bar % 4] + (12 if k % 2 else 0), 0.22, 0.42), t + (0.0 if k % 2 == 0 else 0.0))
        if s == 'main':
            if k % 2 == 0:
                put(mus, S.kick(0.85), t)
            if k in (2, 6):
                put(mus, S.clap(0.42), t, pan=0.05)
            put(mus, S.hat(0.10 if k % 2 else 0.05), t + (0.125 if k % 2 == 0 else 0.0), pan=0.3)
# the night section is low-passed and smooth
for c in range(2):
    night[c] = S.lowpass(S.lowpass(night[c], 650), 650)
mus += night
# outro: let the last chord ring, then fade out to silence at the end
fade = np.clip((DUR - 0.3 - np.arange(N) / SR) / 2.7, 0, 1)
mus *= np.where(np.arange(N) / SR > 33.0, fade, 1)

# effects: only real events (hits, landings, clicks, wipes) plus soft whooshes on the sponge-carried cuts
EV = []
for c in [2.0, 4.5, 7.5, 10.0, 14.0, 17.0, 22.0, 25.0, 30.0]:
    EV.append(('whoosh', c - 0.24))
EV += [('thump', 0.53), ('pop', 2.22), ('impact', 5.75)]
EV += [('chip', 7.93 + 0.2 * i) for i in range(5)]
EV += [('tick', 10.28 + 0.03 * i) for i in range(9)]
EV += [('finding', 11.0), ('caught', 15.93), ('blip', 16.75), ('blip', 17.28), ('blip', 18.05), ('blip', 18.62), ('click', 19.25)]
EV += [('back', 22.37), ('back', 22.93), ('clean', 23.5)]
for j in range(4):
    EV += [('scrub', 25.45 + 1.2 * j), ('stamp', 25.62 + 1.2 * j)]
EV += [('thump', 30.22), ('pop', 30.62), ('wink', 31.78)]
for name, at in EV:
    if name == 'whoosh':
        put(fx, S.whoosh(0.48, 0.16), at, pan=0.0)
    elif name == 'thump':
        put(fx, S.thump(0.7), at)
    elif name == 'pop':
        put(fx, S.pop(79, 0.35), at)
        put(fx, S.thump(0.5, 90), at)
    elif name == 'impact':
        put(fx, S.thump(0.8, 60), at)
        put(fx, S.clap(0.5), at)
    elif name == 'chip':
        put(fx, S.pop(84 + 2 * int((at - 8.0) / 0.2), 0.22), at, pan=0.2)
    elif name == 'tick':
        put(fx, S.tick(0.12), at)
    elif name == 'finding':
        put(fx, S.thump(0.7, 55), at)
    elif name == 'caught':
        put(fx, S.thump(1.0, 50), at)
        put(fx, S.clap(0.7), at)
        for m in (72, 76, 79, 84):
            put(fx, S.bell(m, 1.4, 0.09), at)
    elif name == 'blip':
        put(fx, S.pop(88, 0.18), at, pan=-0.2)
    elif name == 'click':
        put(fx, S.click(0.5), at)
    elif name == 'back':
        put(fx, S.lowpass(S.bell(57, 1.0, 0.25, attack=0.04), 1200), at)
    elif name == 'clean':
        put(fx, S.bell(69, 1.4, 0.18, attack=0.03), at)
        put(fx, S.bell(76, 1.4, 0.12, attack=0.03), at)
    elif name == 'scrub':
        put(fx, S.scrub(0.27, 0.12), at, pan=-0.3)
    elif name == 'stamp':
        put(fx, S.thump(0.6, 80), at)
        put(fx, S.clap(0.35), at, pan=0.2)
    elif name == 'wink':
        put(fx, S.pop(91, 0.15), at)

mix = mus * 0.8 + fx

# ---- loudness (ITU-R BS.1770-4) and true peak
KB1, KA1 = [1.53512485958697, -2.69169618940638, 1.19839281085285], [1, -1.69065929318241, 0.73248077421585]
KB2, KA2 = [1.0, -2.0, 1.0], [1, -1.99004745483398, 0.99007225036621]


def lufs(x):
    k = signal.lfilter(KB2, KA2, signal.lfilter(KB1, KA1, x, axis=1), axis=1)
    blk, hop = int(0.4 * SR), int(0.1 * SR)
    ms = np.array([np.sum(np.mean(k[:, i:i + blk] ** 2, axis=1)) for i in range(0, x.shape[1] - blk, hop)])
    lk = -0.691 + 10 * np.log10(ms + 1e-12)
    g = ms[lk > -70]
    rel = -0.691 + 10 * np.log10(np.mean(g)) - 10
    return -0.691 + 10 * np.log10(np.mean(ms[lk > rel]))


def true_peak(x):
    up = signal.resample_poly(x, 4, 1, axis=1)
    return 20 * np.log10(np.max(np.abs(up)) + 1e-12)


def limit(x, ceil_db=-1.6):
    up = signal.resample_poly(x, 4, 1, axis=1)
    pk = np.max(np.abs(up), axis=0).reshape(-1, 4).max(axis=1)[: x.shape[1]]
    pk = np.pad(pk, (0, x.shape[1] - len(pk)), mode='edge')
    c = 10 ** (ceil_db / 20)
    g = np.minimum(1, c / np.maximum(pk, 1e-9))
    w = int(0.004 * SR)
    g = -signal.convolve(np.pad(-g, (w, w), mode='edge'), np.ones(1), mode='same')[w:-w]
    g = np.minimum.reduce([np.roll(g, s) for s in range(-w, w + 1, 8)])  # look-ahead and hold
    g = signal.filtfilt([0.02], [1, -0.98], g)
    return x * np.minimum(g, 1)


for it in range(12):
    mix *= 10 ** ((-14.0 - lufs(mix)) / 20)
    if true_peak(mix) > -1.05:
        mix = limit(mix)
L, TP = lufs(mix), true_peak(mix)
out = sys.argv[1] if len(sys.argv) > 1 else 'public/score.wav'
pcm = (np.clip(mix, -1, 1).T * 32767).astype('<i2')
with wave.open(out, 'wb') as w:
    w.setnchannels(2)
    w.setsampwidth(2)
    w.setframerate(SR)
    w.writeframes(pcm.tobytes())
print(json.dumps({'out': out, 'lufs': round(L, 2), 'true_peak_db': round(TP, 2), 'events': len(EV)}))
