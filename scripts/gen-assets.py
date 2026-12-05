#!/usr/bin/env python3
"""Draw and synthesise the game's assets into assets/: two sprites (PNG) and the
sounds (16-bit mono WAV at 22 050 Hz). Standard library only, deterministic, so
running it again gives the same bytes. The output is committed: the game reads
it as `asset:arcade/<file>`, and nothing builds it at compile time.

    python3 scripts/gen-assets.py
"""

import math
import os
import random
import struct
import wave
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "assets")
RATE = 22050


def png(path, size, pixel):
    """A size x size RGBA PNG, `pixel(x, y)` giving each (r, g, b, a)."""
    rows = b""
    for y in range(size):
        row = bytearray([0])  # filter: none
        for x in range(size):
            row.extend(pixel(x, y))
        rows += bytes(row)

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    data = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(data)


def ship(x, y):
    """A ship pointing up: a triangle with a lit cockpit."""
    cx, top, bottom = 15.5, 2, 29
    if y < top or y > bottom:
        return (0, 0, 0, 0)
    half = (y - top) / (bottom - top) * 14
    if abs(x - cx) > half:
        return (0, 0, 0, 0)
    if (x - cx) ** 2 + (y - 18) ** 2 < 10:
        return (120, 220, 255, 255)
    if abs(x - cx) > half - 1.5 or y > bottom - 1.5:
        return (250, 250, 250, 255)
    return (90, 140, 200, 255)


def meteor(x, y):
    """A rough rock with craters, lumpy enough that its turning shows."""
    cx = cy = 15.5
    angle = math.atan2(y - cy, x - cx)
    radius = 13 + 1.6 * math.sin(3 * angle) + 0.9 * math.cos(5 * angle + 1)
    d = math.hypot(x - cx, y - cy)
    if d > radius:
        return (0, 0, 0, 0)
    for (kx, ky, kr) in ((10, 11, 3.2), (20, 19, 2.6), (19, 9, 1.8)):
        if math.hypot(x - kx, y - ky) < kr:
            return (95, 75, 60, 255)
    shade = int(150 - 40 * d / radius)
    return (shade + 30, shade, shade - 25, 255)


def wav(path, samples):
    with wave.open(path, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        clipped = [max(-32767, min(32767, int(s * 32767))) for s in samples]
        w.writeframes(struct.pack("<%dh" % len(clipped), *clipped))


def envelope(i, n, attack=0.01):
    a = int(RATE * attack)
    rise = min(1.0, i / a) if a else 1.0
    return rise * (1.0 - i / n)


def tone(seconds, f0, f1, gain=0.5, wobble=0.0):
    """A sweep from f0 to f1 Hz that fades out."""
    n = int(RATE * seconds)
    phase = 0.0
    out = []
    for i in range(n):
        f = f0 + (f1 - f0) * i / n
        phase += 2 * math.pi * f * (1 + wobble * math.sin(i / 40)) / RATE
        out.append(math.sin(phase) * envelope(i, n) * gain)
    return out


def noise(seconds, gain, cutoff_from, cutoff_to, seed):
    """Filtered noise whose brightness slides, a whoosh or a crash."""
    rng = random.Random(seed)
    n = int(RATE * seconds)
    out, low = [], 0.0
    for i in range(n):
        cut = cutoff_from + (cutoff_to - cutoff_from) * i / n
        k = 1 - math.exp(-2 * math.pi * cut / RATE)
        low += k * (rng.uniform(-1, 1) - low)
        # Swells in and dies away.
        shape = math.sin(math.pi * i / n) ** 1.5
        out.append(low * shape * gain * 3)
    return out


def main():
    os.makedirs(OUT, exist_ok=True)
    png(os.path.join(OUT, "ship.png"), 32, ship)
    png(os.path.join(OUT, "meteor.png"), 32, meteor)
    # A meteor coming: a long whoosh that gets brighter as it nears.
    wav(os.path.join(OUT, "whoosh.wav"), noise(1.6, 0.6, 300, 2500, 1))
    # The shield's shot up the lane.
    wav(os.path.join(OUT, "shot.wav"), tone(0.25, 1200, 300, 0.45))
    # A meteor hit the ship.
    wav(os.path.join(OUT, "hit.wav"), [a + b for a, b in zip(noise(0.5, 0.9, 1800, 120, 2), tone(0.5, 140, 50, 0.5))])
    # The shield is full.
    wav(os.path.join(OUT, "charged.wav"), tone(0.18, 880, 1320, 0.35))
    # A point.
    wav(os.path.join(OUT, "score.wav"), tone(0.08, 990, 990, 0.3) + tone(0.1, 1480, 1480, 0.3))


if __name__ == "__main__":
    main()
