import tempfile
import unittest
import wave
from pathlib import Path

import generate_sounds


class SoundGenerationTests(unittest.TestCase):
    def test_generation_is_deterministic_pcm_mono_16_bit_and_bounded(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            generate_sounds.generate(directory)
            first = {path.name: path.read_bytes() for path in directory.iterdir()}
            generate_sounds.generate(directory)
            self.assertEqual(first, {path.name: path.read_bytes() for path in directory.iterdir()})
            self.assertEqual(set(first), {f"{name}.wav" for name in generate_sounds.CLIPS})
            for content in first.values():
                with tempfile.NamedTemporaryFile() as stream:
                    stream.write(content)
                    stream.flush()
                    with wave.open(stream.name, "rb") as clip:
                        self.assertEqual(clip.getnchannels(), 1)
                        self.assertEqual(clip.getsampwidth(), 2)
                        self.assertEqual(clip.getframerate(), 22050)
                        self.assertLessEqual(clip.getnframes(), 22050)
                        self.assertLessEqual(len(content), 65_536)


if __name__ == "__main__":
    unittest.main()
