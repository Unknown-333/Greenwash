"""Small code synth: every sound in the film is made here from oscillators and noise."""
import numpy as np
from scipy.signal import lfilter

SR = 48000
RNG = np.random.default_rng(7)


def tt(d):
    return np.arange(int(d * SR)) / SR


def env(n, a=0.005, r=0.1, d=None):
    """Attack / exponential decay envelope of n samples."""
    t = np.arange(n) / SR
    e = np.minimum(1, t / max(a, 1e-4))
    return e * np.exp(-t / r) if d is None else e * np.clip(1 - (t - d) / r, 0, 1) * (t < d + r)


def hz(m):
    return 440 * 2 ** ((m - 69) / 12)


def square(f, d, duty=0.5):
    ph = np.cumsum(np.full(int(d * SR), f) if np.isscalar(f) else f) / SR
    return np.where((ph % 1) < duty, 1.0, -1.0)


def tri(f, d):
    ph = np.cumsum(np.full(int(d * SR), f) if np.isscalar(f) else f) / SR
    return 4 * np.abs((ph % 1) - 0.5) - 1


def sine(f, d):
    ph = np.cumsum(np.full(int(d * SR), f) if np.isscalar(f) else f) / SR
    return np.sin(2 * np.pi * ph)


def noise(d):
    return RNG.uniform(-1, 1, int(d * SR))


def lp(x, a):
    """One-pole low-pass, a in (0,1): larger = brighter."""
    return lfilter([a], [1, a - 1], x)


def hp(x, a):
    return x - lp(x, a)


def sweep(f0, f1, d, curve=2.0):
    k = np.linspace(0, 1, int(d * SR)) ** curve
    return f0 + (f1 - f0) * k


# ---------- instruments ----------
def kick(d=0.32, amt=1.0):
    f = 45 + 110 * np.exp(-tt(d) / 0.03)
    return sine(f, d) * env(int(d * SR), 0.001, 0.12) * amt


def snare(d=0.2):
    n = int(d * SR)
    return (hp(noise(d), 0.35) * env(n, 0.001, 0.05) * 0.7 + sine(190, d) * env(n, 0.001, 0.04) * 0.5)


def hat(d=0.05, open_=False):
    n = int(d * SR)
    return hp(noise(d), 0.7) * env(n, 0.001, 0.05 if open_ else 0.012) * 0.35


def pluck(m, d=0.18, duty=0.25, amt=0.3):
    n = int(d * SR)
    return square(hz(m), d, duty) * env(n, 0.002, d * 0.35) * amt


def bass(m, d, amt=0.35):
    n = int(d * SR)
    return lp(tri(hz(m), d) * 0.8 + square(hz(m), d, 0.5) * 0.2, 0.25) * env(n, 0.003, 0.03, d - 0.04) * amt


def pad(ms, d, amt=0.12):
    n = int(d * SR)
    x = sum(tri(hz(m) * (1 + 0.003 * k), d) for m in ms for k in (-1, 1))
    a = np.minimum(1, np.arange(n) / (0.25 * SR)) * np.minimum(1, (n - np.arange(n)) / (0.3 * SR))
    return lp(x, 0.12) * a * amt / len(ms)


# ---------- effects ----------
def stamp(amt=1.0):
    """Rubber-stamp slam: thud + wooden clack."""
    d = 0.45
    n = int(d * SR)
    th = sine(40 + 90 * np.exp(-tt(d) / 0.025), d) * env(n, 0.001, 0.11)
    ck = lp(noise(d), 0.5) * env(n, 0.0005, 0.018)
    return (th * 1.0 + ck * 0.8) * amt


def clang(amt=1.0, base=180.0):
    """Metal gate: inharmonic partials with long ring."""
    d = 1.4
    n = int(d * SR)
    x = sum(sine(base * r, d) * env(n, 0.001, 0.5 / (1 + i * 0.6)) * (0.6 / (1 + i * 0.4)) for i, r in enumerate([1, 2.76, 5.4, 8.93, 13.3]))
    return (x + lp(noise(d), 0.6) * env(n, 0.0005, 0.03) * 0.9 + np.pad(kick(0.5), (0, n - int(0.5 * SR))) * 0.9) * amt


def whoosh(d=0.5, up=True, amt=0.5):
    n = int(d * SR)
    x = noise(d)
    k = np.linspace(0, 1, n)
    a = np.sin(np.pi * k) ** 2
    y = lp(x, 0.05) * (1 - k if up else k) + hp(x, 0.6) * (k if up else 1 - k) * 0.6
    return y * a * amt


def boing(m=60, d=0.35, amt=0.4):
    f = hz(m) * (1 + 0.6 * np.exp(-tt(d) / 0.05)) * (1 + 0.04 * np.sin(2 * np.pi * 18 * tt(d)))
    return sine(f, d) * env(int(d * SR), 0.002, 0.12) * amt


def blip(m, d=0.08, amt=0.25, duty=0.5):
    return square(hz(m), d, duty) * env(int(d * SR), 0.001, d * 0.5) * amt


def squeal(m=84, d=0.3, amt=0.25):
    f = hz(m) * np.exp(-tt(d) * 4)
    return square(f, d, 0.25) * env(int(d * SR), 0.002, 0.12) * amt


def rip(d=0.35, amt=0.6):
    n = int(d * SR)
    x = noise(d) * (0.6 + 0.4 * square(70, d))
    return hp(x, 0.3) * env(n, 0.002, 0.12) * amt


def buzzer(d=0.45, amt=0.3):
    n = int(d * SR)
    return lp(square(110, d, 0.5) + square(116.5, d, 0.5), 0.3) * env(n, 0.003, 0.05, d - 0.06) * amt


def chime(m=84, amt=0.3):
    d = 1.2
    n = int(d * SR)
    return (sine(hz(m), d) + 0.4 * sine(hz(m) * 2.01, d) + 0.2 * sine(hz(m) * 3.98, d)) * env(n, 0.002, 0.35) * amt


def tick(amt=0.12):
    d = 0.02
    return hp(noise(d), 0.5) * env(int(d * SR), 0.0005, 0.004) * amt + blip(96, d, amt * 0.4, 0.5)


def hum(d, amt=0.08):
    x = square(55, d, 0.3) * 0.5 + tri(110, d) * 0.5 + 0.4 * lp(noise(d), 0.02)
    return lp(x, 0.08) * (1 + 0.15 * np.sin(2 * np.pi * 6 * tt(d))) * amt
