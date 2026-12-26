"""Link a producer's Emscripten staticlib to the threaded browser host."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess

root = Path(__file__).resolve().parent


def link(library, out):
    out.mkdir(parents=True, exist_ok=True)
    glue = out / "shinki_emu_core.js"
    subprocess.run([
        shutil.which("em++") or "em++", "-std=c++17", "-pthread", "-fwasm-exceptions",
        "-DSHINKI_BROWSER_THREADED", "-I", str(root / "../../FamilyApi/shinki-emu-abi/include"),
        str(root / "session.cpp"), str(library), "--no-entry", "-sMODULARIZE",
        "-sEXPORT_NAME=createCore", "-sENVIRONMENT=worker", "-sPTHREAD_POOL_SIZE=5",
        "-sPTHREAD_POOL_SIZE_STRICT=2", "-sSTACK_SIZE=4194304",
        "-sINITIAL_MEMORY=134217728", "-sALLOW_MEMORY_GROWTH", "-sFORCE_FILESYSTEM",
        "-sINCOMING_MODULE_JS_API=instantiateWasm,mainScriptUrlOrBlob",
        "-sEXPORTED_FUNCTIONS=_malloc,_free,_shinki_emu_query",
        "-sEXPORTED_RUNTIME_METHODS=UTF8ToString,HEAPU8,FS,wasmMemory",
        "-o", str(glue),
    ], check=True)
    js = glue.read_text(encoding="utf8")
    parts = [js, "const pthreadSource = " + json.dumps(js) + ";"]
    for name in ("bindings.js", "portable.js", "threaded.js"):
        parts.append((root / name).read_text(encoding="utf8"))
    (out / "bindings.js").write_text("\n".join(parts), encoding="utf8", newline="\n")
    glue.unlink()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("library", type=Path)
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    link(args.library, args.out)
