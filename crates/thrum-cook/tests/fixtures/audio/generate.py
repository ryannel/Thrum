"""Offline recipes for original PCM sources and their Vorbis fixtures."""

from array import array
import math
from pathlib import Path
import subprocess
import sys
import wave


def pcm(rate, frames, tones):
    return array("h", (
        round(12_000 * math.sin(math.tau * tone * frame / rate))
        for frame in range(frames) for tone in tones
    )).tobytes()


def wav(path, rate, frames, tones):
    with wave.open(str(path), "wb") as output:
        output.setparams((len(tones), 2, rate, frames, "NONE", "not compressed"))
        output.writeframes(pcm(rate, frames, tones))


def constant_wav(path, frames, level):
    with wave.open(str(path), "wb") as output:
        output.setparams((1, 2, 48_000, frames, "NONE", "not compressed"))
        output.writeframes(array("h", [level] * frames).tobytes())


def main(vorbis, reference, scratch):
    assert sys.byteorder == "little"
    cook_fixtures = Path(__file__).parent
    audio_fixtures = cook_fixtures.parents[4] / "crates/thrum-audio/tests/fixtures/audio"
    for rate in (44_100, 48_000):
        for channels in (1, 2):
            with (cook_fixtures / f"tone-{rate}-{channels}.ogg").open("wb") as output:
                count = rate if rate == 48_000 else rate * 3 // 4
                subprocess.run([vorbis, str(rate), str(channels)], check=True,
                               input=pcm(rate, count, (1000,) * channels), stdout=output)
    with (cook_fixtures / "two-tones-44100.ogg").open("wb") as output:
        subprocess.run([vorbis, "44100", "2"], check=True,
                       input=pcm(44_100, 33_075, (440, 1000)), stdout=output)

    for channels in (1, 2):
        tones = (440, 1000)[:channels]
        source = scratch / f"reference-{channels}.s16le"
        stream = audio_fixtures / f"reference-{channels}.qoa"
        source.write_bytes(pcm(48_000, 5853, tones))
        subprocess.run([reference, "encode", source, stream, str(channels)], check=True)
        subprocess.run([reference, "decode", stream, stream.with_suffix(".s16le")], check=True)
        wav(scratch / f"reference-{channels}.wav", 48_000, 5853, tones)
    wav(scratch / "effect.wav", 48_000, 191, (227, 577))
    wav(scratch / "track-a.wav", 48_000, 911, (431,))
    wav(scratch / "track-b.wav", 48_000, 1123, (193, 697))
    wav(scratch / "track-c.wav", 48_000, 773, (137,))
    for i, frames in enumerate((251, 257, 263, 269, 271)):
        constant_wav(scratch / f"stream-{i}.wav", frames, 4096 + 1024 * i)
    constant_wav(scratch / "quiet.wav", 1, 0)


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], Path(sys.argv[3]))
