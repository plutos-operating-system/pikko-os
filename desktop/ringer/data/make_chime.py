#!/usr/bin/env python3
"""Makes chime.wav, the sound of alarms and timers: four soft notes going up.

    python3 desktop/ringer/data/make_chime.py desktop/ringer/data/chime.wav

It is three seconds long and ends in silence, so it can be played again and
again without a click. The lowest note is near 520 Hz with some overtones,
which wakes people better than a high beep. It is made here, from nothing, so
nobody else has rights to it. Only Python's own library is used.
"""
import math
import struct
import sys
import wave

RATE = 24000
SECONDS = 3.0
# Silent from here to the end.
QUIET_FROM = 2.85
FADE = 0.45
PEAK = 0.8
# (start in seconds, frequency in Hz): C5, E5, G5, C6.
NOTES = [(0.00, 523.25), (0.18, 659.26), (0.36, 783.99), (0.54, 1046.50)]
# Overtone: how loud it is. Higher ones die away sooner.
OVERTONES = {1: 1.0, 2: 0.30, 3: 0.22, 4: 0.06, 5: 0.06}
ATTACK = 0.008


def note(t, hz):
    """One note `t` seconds after it was struck."""
    if t < 0:
        return 0.0
    rise = 1.0 if t >= ATTACK else 0.5 - 0.5 * math.cos(math.pi * t / ATTACK)
    return rise * sum(
        loud * math.exp(-t * (1.6 + 0.9 * (k - 1))) * math.sin(2 * math.pi * hz * k * t)
        for k, loud in OVERTONES.items()
    )


def fade(t):
    """1 until the end is near, then down to nothing at QUIET_FROM."""
    left = (QUIET_FROM - t) / FADE
    if left >= 1:
        return 1.0
    return 0.0 if left <= 0 else 0.5 - 0.5 * math.cos(math.pi * left)


def samples():
    raw = [
        fade(i / RATE) * sum(note(i / RATE - start, hz) for start, hz in NOTES)
        for i in range(int(RATE * SECONDS))
    ]
    top = max(abs(v) for v in raw)
    return [round(32767 * PEAK * v / top) for v in raw]


def main():
    data = samples()
    with wave.open(sys.argv[1], "wb") as out:
        out.setnchannels(1)
        out.setsampwidth(2)
        out.setframerate(RATE)
        out.writeframes(struct.pack(f"<{len(data)}h", *data))


if __name__ == "__main__":
    main()
