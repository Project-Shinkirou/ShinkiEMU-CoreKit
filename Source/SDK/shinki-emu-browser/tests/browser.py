"""Compile a synthetic v4 producer and exercise it in a fresh Chrome Worker."""
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import os
import shutil
import subprocess
import sys
import tempfile
import threading

from playwright.sync_api import sync_playwright

shared = os.environ.get("COREKIT_SHARED_HEAP") == "1"


class IsolatedHandler(SimpleHTTPRequestHandler):
    def end_headers(self):
        self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
        super().end_headers()


root = Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory() as tmp:
    out = Path(tmp)
    movie = os.environ.get('COREKIT_MOVIE_TOOLS')
    if movie:
        tools = Path(movie).resolve()
        subprocess.run([
            "node", "-e", """
              require('esbuild').buildSync({
                stdin:{contents:'export {installMovie} from ' + JSON.stringify(process.argv[1]) +
                  ';export {AudioResampler} from "./node_modules/mediabunny/dist/modules/src/resample.js"',
                  resolveDir:process.cwd()}, bundle:true, format:'esm',
                nodePaths:[process.cwd() + '/node_modules'], outfile:process.argv[2]
              })
            """, str(root / "movie.js"), str(out / "movie-bundle.mjs"),
        ], cwd=tools, check=True)
        shutil.copy(root / "tests/movie.mjs", out)
        subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "lavfi", "-i",
                        "color=red:size=128x72:rate=24:duration=1", "-f", "lavfi", "-i",
                        "sine=frequency=440:sample_rate=48000:duration=1",
                        "-threads", "1", "-c:v", "libx264", "-bf", "2", "-c:a", "aac",
                        str(out / "movie.mp4")], check=True)
        subprocess.run(["ffmpeg", "-loglevel", "error", "-i", str(out / "movie.mp4"),
                        "-an", "-c:v", "copy", str(out / "silent.mp4")], check=True)
        for rate, channels in [(44100, 2), (32000, 1)]:
            subprocess.run(["ffmpeg", "-loglevel", "error", "-i", str(out / "movie.mp4"),
                            "-f", "lavfi", "-i", f"sine=frequency=440:sample_rate={rate}:duration=1",
                            "-map", "0:v", "-map", "1:a", "-c:v", "copy", "-c:a", "aac",
                            "-threads", "1", "-ac", str(channels), str(out / f"{rate}.mp4")], check=True)
    subprocess.run([
        "em++", "-std=c++17", "-I../../FamilyApi/shinki-emu-abi/include",
        *(["movie.cpp", "tests/movie.cpp"] if movie else []),
        "session.cpp", "tests/portable.cpp", "--no-entry", "-sMODULARIZE",
        "-sEXPORT_NAME=createCore", "-sENVIRONMENT=worker",
        "-sEXPORTED_FUNCTIONS=_malloc,_free,_shinki_emu_query", "-sEXPORTED_RUNTIME_METHODS=UTF8ToString,HEAPU8",
        "-o", str(out / "core.js"),
    ], cwd=root, check=True)
    (out / "module.mjs").write_bytes(b"\n".join(
        path.read_bytes() for path in (out / "core.js", root / "bindings.js", root / "portable.js")
    ))
    shutil.copy(root / "tests/portable.mjs", out)
    if len(sys.argv) > 1:
        shutil.copy(sys.argv[1], out / "worklet.mjs")
    if len(sys.argv) > 2:
        shutil.copy(sys.argv[2], out / "loader.mjs")
    (out / "index.html").write_text("<!doctype html><link rel=icon href=data:,>")
    SimpleHTTPRequestHandler.extensions_map[".mjs"] = "text/javascript"
    handler = partial(IsolatedHandler if shared else SimpleHTTPRequestHandler, directory=tmp)
    with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server, sync_playwright() as pw:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            browser = pw.chromium.launch(channel="chrome", headless=True)
            page = browser.new_page()
            page.on("console", lambda message: print(message.text))
            page.goto(f"http://127.0.0.1:{server.server_port}/")
            if shared:
                assert page.evaluate("crossOriginIsolated")
            if len(sys.argv) > 2:
                page.evaluate("location.hash='manager'")
            result = page.evaluate("""movie => new Promise((resolve, reject) => {
              const w = new Worker('./portable.mjs' + (movie ? '?movie' : '') + location.hash, {type:'module'})
              w.onerror = e => reject(Error(e.message))
              w.onmessage = e => resolve(e.data)
              setTimeout(() => reject(Error('Worker timeout')), 15000)
            })""", bool(movie))
            if len(sys.argv) > 1:
                page.click("html")
                page.evaluate("""async () => {
                  const context = new AudioContext({sampleRate:48000})
                  await context.audioWorklet.addModule('./worklet.mjs')
                  const node = new AudioWorkletNode(context, 'shinki-output',
                    {outputChannelCount:[2]})
                  const mute = context.createGain()
                  mute.gain.value = 0
                  node.connect(mute).connect(context.destination)
                  await context.resume()
                  const {port1, port2} = new MessageChannel()
                  node.port.postMessage({port:port1}, [port1])
                  await new Promise((resolve, reject) => {
                    let sent = false
                    port2.onmessage = ({data}) => {
                      if (data.type === 'played') {
                        if (data.epoch === 42 && data.played === 17) resolve()
                        else reject(Error('Incorrect played clock'))
                        return
                      }
                      const chunk = new Float32Array(data * 2)
                      port2.postMessage({chunk, epoch:42, frames:sent ? 0 : 17}, [chunk.buffer])
                      sent = true
                    }
                    setTimeout(() => reject(Error('Missing worklet receipt')), 5000)
                  })
                  await context.close()
                }""")
                print("Worklet receipt PASS")
            browser.close()
            if result != "PASS":
                raise RuntimeError(result)
            print("Portable Worker PASS")
        finally:
            server.shutdown()
