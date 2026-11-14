#!/usr/bin/env python3
"""Generate deterministic, original PCM cues for chess move events."""
import math
import wave
from pathlib import Path

RATE = 22050
DURATION = 0.14
CLIPS = {
    "move": (660.0, 0.10),
    "capture": (440.0, 0.14),
    "check": (880.0, 0.12),
    "castle": (550.0, 0.12),
    "game_end": (330.0, 0.16),
}


def samples(frequency, gain):
    count = int(RATE * DURATION)
    result = []
    for index in range(count):
        t = index / RATE
        envelope = (1.0 - t / DURATION) ** 2
        tone = math.sin(2.0 * math.pi * frequency * t)
        overtone = math.sin(2.0 * math.pi * frequency * 2.0 * t) * 0.18
        value = max(-1.0, min(1.0, (tone + overtone) * gain * envelope))
        result.append(round(value * 32767))
    return result


def wav_bytes(frequency, gain):
    import io
    import struct

    output = io.BytesIO()
    with wave.open(output, "wb") as clip:
        clip.setnchannels(1)
        clip.setsampwidth(2)
        clip.setframerate(RATE)
        clip.writeframes(b"".join(struct.pack("<h", item) for item in samples(frequency, gain)))
    return output.getvalue()


def generate(directory):
    destination = Path(directory)
    destination.mkdir(parents=True, exist_ok=True)
    for name, (frequency, gain) in CLIPS.items():
        path = destination / f"{name}.wav"
        content = wav_bytes(frequency, gain)
        if path.exists() and path.read_bytes() == content:
            continue
        path.write_bytes(content)


if __name__ == "__main__":
    generate(Path(__file__).resolve().parents[1] / "assets" / "sounds")
