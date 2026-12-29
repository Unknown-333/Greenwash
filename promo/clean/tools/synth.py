"""Small synth kit for the score: every sound is made from numpy, no samples."""
import numpy as np
from scipy import signal

SR = 48000
rng = np.random.default_rng(7)


def t_(dur):
    return np.arange(int(dur * SR)) / SR


def env(n, a=0.002, d=0.2, s=0.0, r=0.05, hold=None):
    """Attack, exponential decay to sustain, release (seconds); n samples."""
    t = np.arange(n) / SR
    e = np.minimum(1, t / max(a, 1e-4))
    e = np.where(t > a, s + (1 - s) * np.exp(-(t - a) / max(d, 1e-4)), e)
    if hold is not None:
        rel = np.clip((t - hold) / max(r, 1e-4), 0, 1)
        e = e * (1 - rel)
    return e


def hz(midi):
    return 440.0 * 2 ** ((midi - 69) / 12)


def kick(level=1.0):
    t = t_(0.42)
    f = 46 + 90 * np.exp(-t / 0.035)
    ph = 2 * np.pi * np.cumsum(f) / SR
    body = np.sin(ph) * np.exp(-t / 0.16)
    click = rng.standard_normal(len(t)) * np.exp(-t / 0.003) * 0.15
    return level * (body + click)


def clap(level=1.0):
    t = t_(0.3)
    n = rng.standard_normal(len(t))
    b, a = signal.butter(2, [900 / (SR / 2), 4200 / (SR / 2)], 'band')
    n = signal.lfilter(b, a, n)
    e = np.zeros_like(t)
    for k, off in enumerate([0, 0.011, 0.022]):
        e += np.where(t >= off, np.exp(-(t - off) / (0.006 if k < 2 else 0.09)), 0)
    return level * n * e * 0.8


def hat(level=1.0, dur=0.06):
    t = t_(dur)
    n = rng.standard_normal(len(t))
    b, a = signal.butter(2, 7000 / (SR / 2), 'high')
    return level * signal.lfilter(b, a, n) * np.exp(-t / (dur / 4))


def pluck(midi, dur=0.5, level=1.0, bright=1.0):
    t = t_(dur)
    f = hz(midi)
    x = sum((0.6 ** k) * np.sin(2 * np.pi * f * (k + 1) * t) * np.exp(-t * (6 + 5 * k / bright)) for k in range(5))
    x += 0.25 * np.sin(2 * np.pi * f * 2.0 * t + np.sin(2 * np.pi * f * t) * 1.5) * np.exp(-t * 14)
    return level * x * env(len(t), a=0.003, d=dur, r=0.02, hold=dur - 0.02)


def bass(midi, dur=0.24, level=1.0):
    t = t_(dur)
    f = hz(midi)
    x = np.sin(2 * np.pi * f * t) + 0.25 * np.sin(4 * np.pi * f * t)
    return level * x * env(len(t), a=0.005, d=0.3, s=0.5, r=0.04, hold=dur - 0.04)


def pad(midis, dur, level=1.0, cutoff=1800):
    t = t_(dur)
    x = np.zeros_like(t)
    for m in midis:
        for det in (-0.08, 0.0, 0.08):
            ph = 2 * np.pi * hz(m + det) * t + rng.uniform(0, 6.28)
            x += signal.sawtooth(ph) * 0.2
    b, a = signal.butter(2, cutoff / (SR / 2), 'low')
    x = signal.lfilter(b, a, x)
    return level * x * env(len(t), a=0.35, d=10, s=1, r=0.4, hold=dur - 0.4)


def whoosh(dur=0.5, level=1.0, up=True):
    t = t_(dur)
    n = rng.standard_normal(len(t))
    out = np.zeros_like(t)
    seg = 256
    for i in range(0, len(t), seg):
        u = i / len(t)
        fc = 400 + 5000 * (u if up else 1 - u)
        b, a = signal.butter(2, [max(60, fc * 0.6) / (SR / 2), min(SR / 2 - 100, fc * 1.6) / (SR / 2)], 'band')
        out[i:i + seg] = signal.lfilter(b, a, n[max(0, i - 2048):i + seg])[-len(n[i:i + seg]):]
    shape = np.sin(np.pi * np.clip(t / dur, 0, 1)) ** 2
    return level * out * shape


def thump(level=1.0, f0=70):
    t = t_(0.3)
    f = f0 + 60 * np.exp(-t / 0.02)
    return level * np.sin(2 * np.pi * np.cumsum(f) / SR) * np.exp(-t / 0.08)


def pop(midi=84, level=1.0):
    t = t_(0.12)
    f = hz(midi) * (1 + 0.6 * np.exp(-t / 0.01))
    return level * np.sin(2 * np.pi * np.cumsum(f) / SR) * np.exp(-t / 0.035)


def click(level=1.0):
    t = t_(0.03)
    n = rng.standard_normal(len(t))
    b, a = signal.butter(2, 2500 / (SR / 2), 'high')
    return level * (signal.lfilter(b, a, n) * np.exp(-t / 0.004) + 0.5 * np.sin(2 * np.pi * 1800 * t) * np.exp(-t / 0.006))


def tick(level=1.0):
    t = t_(0.025)
    return level * np.sin(2 * np.pi * 3200 * t) * np.exp(-t / 0.004)


def bell(midi, dur=1.2, level=1.0, attack=0.002):
    t = t_(dur)
    f = hz(midi)
    x = np.sin(2 * np.pi * f * t) + 0.35 * np.sin(2 * np.pi * f * 2.76 * t) * np.exp(-t * 3)
    return level * x * env(len(t), a=attack, d=dur / 3, r=0.1, hold=dur - 0.1)


def scrub(dur=0.27, level=1.0):
    t = t_(dur)
    n = rng.standard_normal(len(t))
    b, a = signal.butter(2, [1500 / (SR / 2), 6000 / (SR / 2)], 'band')
    n = signal.lfilter(b, a, n)
    wob = 0.55 + 0.45 * np.sin(2 * np.pi * 26 * t)
    return level * n * wob * np.sin(np.pi * t / dur)


def lowpass(x, fc):
    b, a = signal.butter(2, fc / (SR / 2), 'low')
    return signal.lfilter(b, a, x)
