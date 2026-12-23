"""Draws the mod's textures and makes its sounds. Run from anywhere: python tools/assets.py
Needs Pillow, numpy and ffmpeg (with libvorbis)."""
import math, os, subprocess, tempfile, wave
import numpy as np
from PIL import Image

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "ringworld_teleports")
PLATE = [(58, 62, 70), (66, 70, 79), (74, 79, 88), (47, 50, 57)]
CYAN = [(28, 122, 140), (52, 200, 222), (150, 246, 255)]
AMBER = [(150, 84, 14), (238, 152, 38), (255, 218, 130)]
DEAD = [(38, 40, 46), (44, 47, 54), (52, 55, 63)]
GREEN = [(38, 120, 52), (92, 204, 96), (190, 255, 176)]


def save(img, kind, name):
    folder = os.path.join(ROOT, "textures", kind)
    os.makedirs(folder, exist_ok=True)
    img.save(os.path.join(folder, name + ".png"))


def ring(x, y):
    return math.hypot(x - 7.5, y - 7.5)


def plate_top():
    img = Image.new("RGBA", (16, 16))
    for x in range(16):
        for y in range(16):
            edge = min(x, y, 15 - x, 15 - y)
            c = PLATE[0 if edge == 0 else 2 if edge == 1 else 1]
            if (x in (7, 8) or y in (7, 8)) and ring(x, y) > 5.6 and edge > 0:
                c = PLATE[3]
            if edge == 2 and x in (2, 13) and y in (2, 13):
                c = PLATE[3]
            img.putpixel((x, y), c + (255,))
    return img


def inlay(colours, core):
    """What glows: a ring, four ticks and, when `core`, the middle."""
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    for x in range(16):
        for y in range(16):
            r = ring(x, y)
            c = None
            if 4.2 <= r < 5.4:
                c = colours[1]
            elif (x in (7, 8) or y in (7, 8)) and 5.4 <= r < 6.9:
                c = colours[0]
            elif r < 1.2 or (core and r < 2.6):
                c = colours[2] if core else colours[0]
            elif core and r < 3.4:
                c = colours[1]
            if c:
                img.putpixel((x, y), c + (255,))
    return img


def side():
    img = Image.new("RGBA", (16, 16), PLATE[0] + (255,))
    for x in range(16):
        img.putpixel((x, 14), PLATE[2] + (255,))
        img.putpixel((x, 15), (PLATE[3] if x % 4 else PLATE[1]) + (255,))
    return img


def disc(colours, mark):
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    for x in range(16):
        for y in range(16):
            r = ring(x, y)
            if r > 6.6:
                continue
            c = PLATE[3] if r > 5.7 else colours[1] if 4.4 < r <= 5.5 else PLATE[1]
            if c == PLATE[1] and x + y < 11:
                c = PLATE[2]
            img.putpixel((x, y), c + (255,))
    for x, y in mark:
        img.putpixel((x, y), colours[2] + (255,))
    return img


# A person, a paw, a crate.
PLAYER = [(7, 4), (8, 4), (7, 5), (8, 5)] + [(x, 7) for x in range(6, 10)] + [(x, 8) for x in range(6, 10)] + [
    (7, 9), (8, 9), (7, 10), (8, 10)]
MOB = [(5, 6), (7, 5), (8, 5), (10, 6)] + [(x, 8) for x in range(6, 10)] + [(x, 9) for x in range(6, 10)] + [(7, 10), (8, 10)]
CRATE = [(x, y) for x in range(5, 11) for y in range(5, 11) if x in (5, 10) or y in (5, 10) or x == y]

save(plate_top(), "block", "pad_top")
save(side(), "block", "pad_side")
save(inlay(CYAN, False), "block", "receiver_idle")
save(inlay(CYAN, True), "block", "receiver_arrival")
save(inlay(DEAD, False), "block", "transmitter_empty")
save(inlay(AMBER, False), "block", "transmitter_linked")
save(inlay(AMBER, True), "block", "transmitter_charging")
save(disc(CYAN, PLAYER), "item", "teleport_disc")
save(disc(GREEN, MOB), "item", "teleport_disc_mobs")
save(disc(AMBER, CRATE), "item", "teleport_disc_items")

RATE = 44100
rng = np.random.default_rng(5)


def tone(f, t):
    """A sine whose frequency `f` changes over `t`."""
    return np.sin(2 * np.pi * np.cumsum(f) / RATE)


def seconds(s):
    return np.arange(int(RATE * s)) / RATE


def fade(t, attack, release):
    return np.clip(t / attack, 0, 1) * np.clip((t[-1] - t) / release, 0, 1)


def soft_noise(n, width):
    return np.convolve(rng.standard_normal(n), np.ones(width) / width, "same") * math.sqrt(width) * 0.4


def sound(name, data):
    folder = os.path.join(ROOT, "sounds")
    os.makedirs(folder, exist_ok=True)
    data = np.int16(data / np.abs(data).max() * 0.8 * 32767)
    with tempfile.TemporaryDirectory() as tmp:
        wav = os.path.join(tmp, "s.wav")
        with wave.open(wav, "wb") as w:
            w.setnchannels(1), w.setsampwidth(2), w.setframerate(RATE)
            w.writeframes(data.tobytes())
        out = os.path.join(folder, name + ".ogg")
        subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", wav, "-map_metadata", "-1", "-fflags", "+bitexact",
                        "-c:a", "libvorbis", "-q:a", "3", out], check=True)


# Rises for as long as a passenger has to stand still (1.5 s).
t = seconds(1.55)
rise = 180 + 520 * (t / t[-1]) ** 2
hum = tone(rise, t) + 0.5 * tone(rise * 1.5, t) + 0.25 * tone(rise * 3.01, t)
sound("charge", hum * (0.7 + 0.3 * np.sin(2 * np.pi * (6 + 10 * t / t[-1]) * t)) * fade(t, 0.15, 0.08) * (0.3 + t))
# Drops away.
t = seconds(0.9)
fall = 1500 * np.exp(-5 * t) + 90
sound("send", (tone(fall, t) + 0.6 * soft_noise(len(t), 6) * np.exp(-7 * t)) * np.exp(-3.5 * t) * fade(t, 0.004, 0.1))
# Swells, then rings.
t = seconds(1.2)
swell = soft_noise(len(t), 10) * np.exp(-((t - 0.22) / 0.12) ** 2)
bell = sum(a * np.sin(2 * np.pi * f * t) for f, a in ((523, 1), (784, 0.7), (1318, 0.4)))
sound("arrive", 0.7 * swell + 0.6 * bell * np.clip((t - 0.2) / 0.02, 0, 1) * np.exp(-4 * np.clip(t - 0.2, 0, None)) * fade(t, 0.01, 0.1))
# Two notes, as a machine that hands something over.
t = seconds(0.45)
notes = np.where(t < 0.12, np.sin(2 * np.pi * 660 * t), np.sin(2 * np.pi * 990 * t) * np.exp(-9 * (t - 0.12)))
click = soft_noise(len(t), 3) * np.exp(-120 * t)
sound("receiver_disc", (notes + 0.6 * click) * fade(t, 0.004, 0.08))
