# Local-only inputs. Keep everything under .work and out of distribution archives.
from pathlib import Path
import struct
import sys
import subprocess

root, out, decoder = map(Path, sys.argv[1:])
out.mkdir(parents=True, exist_ok=True)
wanted = {"title_bg1.cbg", "opening_zc.mp4", "x_m64.hw"}
for pack in root.glob("data*.hfa"):
    with pack.open("rb") as file:
        magic, n = struct.unpack("<12sI", file.read(16))
        if magic != b"HUNEXGGEFA10" or n > 524288:
            raise ValueError(pack)
        table = file.read(128 * n)
        for i in range(n):
            name, off, size = struct.unpack_from("<96sII", table, 128 * i)
            key = name.split(b"\0")[0].decode().lower()
            if key not in wanted:
                continue
            base = 16 + len(table) + off
            if base + size > pack.stat().st_size:
                raise ValueError(key)
            file.seek(base)
            if key == "title_bg1.cbg":
                (out / key).write_bytes(file.read(size))
            elif key == "opening_zc.mp4":
                decoded = subprocess.run(
                    [
                        str(decoder.resolve()),
                        str(pack),
                        str(base),
                        str(size),
                        str(384 * 1024 * 1024),
                        str(out / "frame.bgra"),
                    ],
                    check=True,
                    stdout=subprocess.PIPE,
                    text=True,
                )
                width, height, pts, duration, generation = map(
                    int, decoded.stdout.split()
                )
                if (
                    (width, height) != (1920, 1080)
                    or generation < 1
                    or not 9900000 <= pts <= 10100000
                ):
                    raise ValueError(decoded.stdout)
                (out / "video.txt").write_text(f"{pts} {duration} {generation}\n")
                print(decoded.stdout.strip())
            else:
                data = file.read(size)
                if data[64:68] != b"OggS":
                    raise ValueError(key)
                subprocess.run(
                    [
                        "ffmpeg",
                        "-nostdin",
                        "-v",
                        "error",
                        "-y",
                        "-i",
                        "pipe:0",
                        "-ss",
                        "1",
                        "-t",
                        "1",
                        "-ar",
                        "48000",
                        "-ac",
                        "2",
                        "-f",
                        "f32le",
                        str(out / "audio.f32"),
                    ],
                    input=data[64:],
                    check=True,
                )
            wanted.remove(key)
if wanted:
    raise ValueError(wanted)
