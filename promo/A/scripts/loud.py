"""Normalize a wav to -14 LUFS integrated with true peak <= -1 dBTP (BS.1770-4, numpy only).

Usage: python scripts/loud.py in.wav out.wav [target_lufs] [ceiling_dbtp]
Also usable as a meter: python scripts/loud.py in.wav
"""
import sys

import numpy as np
from scipy import signal
from scipy.io import wavfile
from scipy.ndimage import minimum_filter1d

SR = 48000
B1, A1 = [1.53512485958697, -2.69169618940638, 1.19839281085285], [1, -1.69065929318241, 0.73248077421585]
B2, A2 = [1.0, -2.0, 1.0], [1, -1.99004745483398, 0.99007225036621]


def lufs(x):
    """Integrated loudness of x with shape (n, channels) at 48 kHz."""
    y = signal.lfilter(B2, A2, signal.lfilter(B1, A1, x, axis=0), axis=0)
    blk, hop = int(0.4 * SR), int(0.1 * SR)
    z = np.array([np.mean(y[i:i + blk] ** 2, axis=0).sum() for i in range(0, len(y) - blk, hop)])
    lk = -0.691 + 10 * np.log10(z + 1e-12)
    z1 = z[lk > -70]
    rel = -0.691 + 10 * np.log10(z1.mean()) - 10
    z2 = z1[(-0.691 + 10 * np.log10(z1)) > rel]
    return -0.691 + 10 * np.log10(z2.mean())


def true_peak(x):
    up = signal.resample_poly(x, 4, 1, axis=0)
    return 20 * np.log10(np.abs(up).max() + 1e-12)


def limit(x, ceil_db):
    ceil = 10 ** (ceil_db / 20)
    up = np.abs(signal.resample_poly(x, 4, 1, axis=0)).max(axis=1)
    pk = up[: len(x) * 4].reshape(-1, 4).max(axis=1)
    pk = np.maximum(pk, np.abs(x).max(axis=1))
    g = np.minimum(1.0, ceil / np.maximum(pk, 1e-9))
    look = int(0.005 * SR)
    g = minimum_filter1d(g, size=2 * look + 1)  # gain reaches its floor before the peak
    rel = np.exp(-1 / (0.08 * SR))
    sm = np.empty_like(g)
    cur = 1.0
    for i, v in enumerate(g):  # instant attack, smooth release
        cur = v if v < cur else v + (cur - v) * rel
        sm[i] = cur
    sm = np.convolve(sm, np.ones(look) / look, mode="same")
    return x * sm[:, None]


def main():
    sr, x = wavfile.read(sys.argv[1])
    assert sr == SR, sr
    x = x.astype(np.float64)
    if x.ndim == 1:
        x = x[:, None].repeat(2, 1)
    if len(sys.argv) < 3:
        print(f"{lufs(x):.2f} LUFS, {true_peak(x):.2f} dBTP")
        return
    # band-limit first so AAC (which cuts the top octave) does not overshoot the ceiling
    x = signal.sosfiltfilt(signal.butter(8, 15000 / (SR / 2), output="sos"), x, axis=0)
    target = float(sys.argv[3]) if len(sys.argv) > 3 else -14.0
    ceil = float(sys.argv[4]) if len(sys.argv) > 4 else -1.0
    for _ in range(4):
        x *= 10 ** ((target - lufs(x)) / 20)
        x = limit(x, ceil - 0.4)
        if abs(lufs(x) - target) < 0.15 and true_peak(x) <= ceil:
            break
    print(f"result {lufs(x):.2f} LUFS, {true_peak(x):.2f} dBTP")
    wavfile.write(sys.argv[2], SR, x.astype(np.float32))


if __name__ == "__main__":
    main()
