"""Writes the thunder made from noise, two of each distance: far (soft), mid (hard), near (a loud crack).
Run it in this folder."""
import math
import random
import struct
import wave

RATE = 22050
# Length in seconds, peak, drive of the soft limiter, how much of the high end arrives, rumbles after the first,
# cracks.
KINDS = {
    "far": (7.0, 0.7, 2.0, 0.02, 4, 0),
    "mid": (6.0, 0.95, 2.0, 0.04, 5, 0),
    "near": (7.0, 0.98, 2.0, 0.10, 7, 14),
}


def thunder(seconds, level, gain, high, rumbles, cracks):
    # Each: when it starts, how loud it is, how fast it rises and dies.
    rolls = [(0.0, 0.7, 0.5, 0.6)] if not cracks else [(0.03, 2.2, 0.02, 0.5), (0.25, 1.4, 0.1, 1.1)]
    for _ in range(rumbles):
        rolls.append((random.uniform(0.4, seconds / 2), random.uniform(0.3, 1.0), 0.5, random.uniform(0.8, 1.8)))
    # The tearing sound of a lightning close by: sharp bursts, close together.
    snaps = [(random.uniform(0.0, 0.45) ** 1.3, random.uniform(0.4, 1.0), random.uniform(0.008, 0.04)) for _ in range(cracks)]
    slow = slower = drift = 0.0
    low, sharp = [], []
    for i in range(int(RATE * seconds)):
        t = i / RATE
        noise = random.uniform(-1, 1)
        # Low-passed noise: from far away only the low end arrives.
        slow += high * (noise - slow)
        slower += high * (slow - slower)
        drift += 0.002 * (slower - drift)
        loud = sum(a * min((t - at) / rise, 1.0) * math.exp(-(t - at) / die) for at, a, rise, die in rolls if t > at)
        end = min((seconds - t) / 1.5, 1.0)
        low.append((slower - drift) * loud * end)
        sharp.append(noise * sum(a * math.exp(-(t - at) / die) for at, a, die in snaps if at < t < at + 0.4))
    top = max(abs(s) for s in low)
    # The cracks over the rumble. Overdriven: a loud sound, not only a loud peak.
    drive = 2.5 if cracks else 1.0
    mixed = [math.tanh(drive * (l / top + 0.5 * s)) if cracks else l / top for l, s in zip(low, sharp)]
    top = max(abs(s) for s in mixed)
    # A soft limiter: the body of the sound comes up, the peak stays at `level`.
    scale = level * 32767 / math.tanh(gain)
    return [round(math.tanh(gain * s / top) * scale) for s in mixed]


for place, (kind, how) in enumerate(KINDS.items()):
    for number in (1, 2):
        random.seed(10 * place + number)
        samples = thunder(*how)
        with wave.open(f"thunder_{kind}_{number}.wav", "wb") as out:
            out.setparams((1, 2, RATE, 0, "NONE", ""))
            out.writeframes(b"".join(struct.pack("<h", s) for s in samples))
