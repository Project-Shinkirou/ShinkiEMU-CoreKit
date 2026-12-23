"""Compile a synthetic v4 producer and exercise it in a fresh Chrome Worker."""
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading

from playwright.sync_api import sync_playwright

root = Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory() as tmp:
    out = Path(tmp)
    subprocess.run([
        "em++", "-std=c++17", "-I../../FamilyApi/shinki-emu-abi/include",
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
    handler = partial(SimpleHTTPRequestHandler, directory=tmp)
    with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server, sync_playwright() as pw:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            browser = pw.chromium.launch(channel="chrome", headless=True)
            page = browser.new_page()
            page.on("console", lambda message: print(message.text))
            page.goto(f"http://127.0.0.1:{server.server_port}/")
            if len(sys.argv) > 2:
                page.evaluate("location.hash='manager'")
            result = page.evaluate("""() => new Promise((resolve, reject) => {
              const w = new Worker('./portable.mjs' + location.hash, {type:'module'})
              w.onerror = e => reject(Error(e.message))
              w.onmessage = e => resolve(e.data)
              setTimeout(() => reject(Error('Worker timeout')), 15000)
            })""")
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
