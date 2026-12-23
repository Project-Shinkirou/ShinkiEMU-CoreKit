async function openModule() {
  const wasm = await (await fetch('./core.wasm')).arrayBuffer()
  if (location.hash === '#manager') {
    const {instantiate} = await import('./loader.mjs')
    const glue = await (await fetch('./module.mjs')).arrayBuffer()
    const adapter = 'export const open = (m, query, host, opts) => m.openPortableSession(host, opts)'
    const loaded = await instantiate({glue, wasm, adapter})
    return {...loaded.module, openPortableSession: (host, opts) =>
      loaded.adapter.open(loaded.module, loaded.query, host, opts)}
  }
  const module = await import('./module.mjs')
  await module.default({module_or_path: wasm})
  return module
}

function check(value) {
  if (!value) throw Error('Portable session assertion failed')
}
const canvas = new OffscreenCanvas(1, 1)
const reader = new FileReaderSync()
const writes = []
const host = {
  canvas, sampleRate: 48000, audioClock: 1,
  paths: ['data/a'], files: [new File([Uint8Array.of(1, 8, 9)], 'a')],
  saves: new Map([['save/a', Uint8Array.of(7)]]),
  readAt(id, offset, out) {
    const bytes = reader.readAsArrayBuffer(this.files[id].slice(offset, offset + out.length))
    out.set(new Uint8Array(bytes))
    return bytes.byteLength
  },
  write(path, bytes) { writes.push([path, bytes]) },
  remove(path) { writes.push([path, null]) },
}
const options = {audio: true, userFiles: ['save/']}
try {
  const {instance, openPortableSession, renderAudio, acknowledgeAudio} = await openModule()
  let refused = false
  try { openPortableSession({...host, audioClock: undefined}, options) }
  catch { refused = true }
  check(refused)
  for (let i = 0; i < 2; ++i) {
    writes.length = 0
    const s = openPortableSession(host, options)
    const audio = instance().portable.audio
    const heap = new Uint8Array(16384 * 8 + 4)
    check(audio.write(heap, 4, 16384) === 4)
    s.step(5)
    check(canvas.getContext('2d').getImageData(0, 0, 1, 1).data[0] === 12)
    const out = new Float32Array(8)
    s.pause(1)
    check(renderAudio(out).frames === 0)
    s.pause(0)
    const {epoch, frames} = renderAudio(out)
    check(frames === 2 && out[0] === .5 && out[3] === -.25 && out[4] === 0)
    acknowledgeAudio(epoch - 1, 2)
    acknowledgeAudio(epoch, 3)
    check(instance()._played() === 0)
    acknowledgeAudio(epoch, 2)
    check(instance()._played() === 2)
    check(audio.write(heap, 4, 16384) === 0)
    check(audio.write(heap, 4, 1) === 4)
    s.requestClose()
    check(audio.write(heap, 4, 1) === 5)
    check(s.pollEvent().kind === 3)
    s.free()
    check(writes.length === 3 && writes[0][1][1] === 121 && writes[1][1] === null &&
          writes[2][1].length === 0)
  }
  instance()._useFilesOnly()
  const plain = openPortableSession({...host, audioClock: undefined}, {...options, audio: false})
  plain.step(10)
  plain.free()
  postMessage('PASS')
} catch (error) { postMessage(String(error.stack || error)) }
