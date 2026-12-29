"""Code-synthesized instruments and effects. Everything is generated from numpy, no samples."""
import numpy as np
from scipy import signal

SR = 48000
RNG = np.random.default_rng(7)


def t_(dur):
    return np.arange(int(dur * SR)) / SR


def env(n, a=0.002, d=0.2, s=0.0, r=0.05, hold=None):
    """Attack / exponential decay to sustain / release envelope with n samples."""
    t = np.arange(n) / SR
    e = np.where(t < a, t / max(a, 1e-6), s + (1 - s) * np.exp(-(t - a) / max(d, 1e-6)))
    if r > 0:
        rn = min(n, int(r * SR))
        e[-rn:] *= np.linspace(1, 0, rn)
    return e


def lp(x, f, order=2):
    b, a = signal.butter(order, min(f, SR * 0.45) / (SR / 2), "low")
    return signal.lfilter(b, a, x)


def hp(x, f, order=2):
    b, a = signal.butter(order, f / (SR / 2), "high")
    return signal.lfilter(b, a, x)


def bp(x, lo, hi, order=2):
    b, a = signal.butter(order, [lo / (SR / 2), min(hi, SR * 0.45) / (SR / 2)], "band")
    return signal.lfilter(b, a, x)


def hz(midi):
    return 440.0 * 2 ** ((midi - 69) / 12)


def saw(f, t):
    return 2 * ((f * t) % 1.0) - 1


def square(f, t, duty=0.5):
    return np.where((f * t) % 1.0 < duty, 1.0, -1.0)


def kick(gain=1.0):
    t = t_(0.32)
    f = 45 + 110 * np.exp(-t / 0.035)
    ph = 2 * np.pi * np.cumsum(f) / SR
    click = RNG.standard_normal(len(t)) * np.exp(-t / 0.003) * 0.3
    return gain * (np.sin(ph) * np.exp(-t / 0.12) + click)


def snare(gain=1.0):
    t = t_(0.25)
    n = bp(RNG.standard_normal(len(t)), 1200, 9000) * np.exp(-t / 0.07)
    tone = np.sin(2 * np.pi * 190 * t) * np.exp(-t / 0.04)
    return gain * (0.9 * n + 0.6 * tone)


def hat(gain=1.0, open_=False):
    t = t_(0.18 if open_ else 0.05)
    n = hp(RNG.standard_normal(len(t)), 7000) * np.exp(-t / (0.06 if open_ else 0.012))
    return gain * 0.5 * n


def crash(gain=1.0, dur=1.6):
    t = t_(dur)
    n = hp(RNG.standard_normal(len(t)), 4000) * np.exp(-t / 0.5)
    return gain * 0.5 * n


def bass(midi, dur, gain=1.0):
    t = t_(dur)
    f = hz(midi)
    x = 0.6 * saw(f, t) + 0.5 * np.sin(2 * np.pi * f * t)
    x = lp(x, 300 + 1500 * np.exp(-t / 0.06).mean() + 400)
    return gain * x * env(len(t), 0.004, dur * 0.6, 0.5, 0.02)


def stab(midis, dur, gain=1.0, bright=2600):
    t = t_(dur)
    x = sum(saw(hz(m) * (1 + d), t) for m in midis for d in (-0.004, 0.004)) / (2 * len(midis))
    x = lp(x, bright)
    return gain * x * env(len(t), 0.004, dur * 0.35, 0.15, 0.03)


def chip(midi, dur, gain=1.0, duty=0.25):
    t = t_(dur)
    return gain * 0.35 * square(hz(midi), t, duty) * env(len(t), 0.001, dur * 0.5, 0.3, 0.01)


def pad(midis, dur, gain=1.0):
    t = t_(dur)
    x = sum(saw(hz(m) * (1 + d), t) for m in midis for d in (-0.006, 0, 0.006)) / (3 * len(midis))
    x = lp(x, 1400)
    e = np.minimum(1, t / 0.4) * np.minimum(1, (dur - t) / 0.6).clip(0, 1)
    return gain * x * e


def whoosh(dur=0.35, lo=300, hi=5000, gain=1.0, up=True):
    """Filtered noise sweep for camera moves and transitions."""
    t = t_(dur)
    n = RNG.standard_normal(len(t))
    k = (t / dur) if up else (1 - t / dur)
    fc = lo * (hi / lo) ** k
    out = np.zeros_like(n)
    z = 0.0
    for i in range(0, len(n), 256):  # cheap time-varying one-pole lowpass in blocks
        a = np.exp(-2 * np.pi * fc[i] / SR)
        seg = signal.lfilter([1 - a], [1, -a], n[i:i + 256], zi=[z * a])
        out[i:i + 256], z = seg[0], seg[0][-1]
    shape = np.sin(np.pi * np.clip(t / dur, 0, 1)) ** 1.5
    return gain * out * shape * 1.6


def boing(f0=330, f1=660, dur=0.22, gain=1.0):
    """Squishy sponge landing: pitch bend up plus a soft thump."""
    t = t_(dur)
    f = f0 + (f1 - f0) * (1 - np.exp(-t / 0.05)) + 30 * np.sin(2 * np.pi * 18 * t)
    x = np.sin(2 * np.pi * np.cumsum(f) / SR) * env(len(t), 0.002, 0.09, 0, 0.02)
    thump = np.sin(2 * np.pi * np.cumsum(90 * np.exp(-t / 0.05) + 50) / SR) * np.exp(-t / 0.06)
    return gain * (0.6 * x + 0.7 * thump)


def impact(gain=1.0):
    """Big slam: sub drop, noise crack and short tail."""
    t = t_(0.9)
    sub = np.sin(2 * np.pi * np.cumsum(30 + 90 * np.exp(-t / 0.08)) / SR) * np.exp(-t / 0.35)
    crack = lp(RNG.standard_normal(len(t)), 3500) * np.exp(-t / 0.05)
    return gain * (1.0 * sub + 0.7 * crack)


def blip_sweep(dur=0.33, gain=1.0, up=True):
    """Pixel dissolve: a run of square-wave blips."""
    out = np.zeros(int(dur * SR))
    steps = 10
    for i in range(steps):
        m = 72 + (i * 3 if up else 27 - i * 3)
        b = chip(m, dur / steps * 0.9, 1.0, 0.5)
        s = int(i * dur / steps * SR)
        out[s:s + len(b)] += b[: len(out) - s]
    return gain * out


def click(gain=1.0):
    t = t_(0.04)
    return gain * bp(RNG.standard_normal(len(t)), 2000, 8000) * np.exp(-t / 0.006)


def buzz(dur=0.35, gain=1.0):
    t = t_(dur)
    return gain * 0.4 * lp(square(110, t) + square(116.5, t), 2200) * env(len(t), 0.003, 0.3, 0.5, 0.04)


def squeal(dur=0.4, gain=1.0):
    t = t_(dur)
    f = 2400 - 600 * t / dur
    x = np.sin(2 * np.pi * np.cumsum(f + 40 * np.sin(2 * np.pi * 31 * t)) / SR)
    return gain * 0.3 * x * env(len(t), 0.01, dur * 0.5, 0.2, 0.05)
