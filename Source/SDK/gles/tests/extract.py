"""Read Java constant expressions as data, without compiling or running the application."""

import json
import re
import sys
from pathlib import Path


def shader(path, name, noise=None):
    text = path.read_text(encoding="utf-8")
    offset = re.search(r"\bString\s+" + name + r"\s*=\s*", text).end()
    parts = []
    while True:
        if noise and text.startswith("NoiseSpecial.SHADER", offset):
            parts.append(noise)
            offset += len("NoiseSpecial.SHADER")
        else:
            value, offset = json.JSONDecoder().raw_decode(text, offset)
            if not isinstance(value, str):
                raise ValueError(name)
            parts.append(value)
        sep = re.compile(r"\s*([+;])\s*").match(text, offset)
        if not sep:
            raise ValueError(text[offset : offset + 60])
        if sep[1] == ";":
            return "".join(parts)
        offset = sep.end()


source = Path(sys.argv[1]) / "android/app/src/main/java/org/mahoyo/port"
noise = shader(source / "NoiseSpecial.java", "SHADER")
with Path(sys.argv[2]).open("w", encoding="utf-8") as out:
    for name in [
        "VERTEX",
        "FRAGMENT",
        "MASK_FRAGMENT",
        "MOVIE_VERTEX",
        "MOVIE_FRAGMENT",
    ]:
        value = shader(source / "SceneRenderer.java", name, noise)
        out.write(f'constexpr char {name}[] = R"GLSL({value})GLSL";\n')
