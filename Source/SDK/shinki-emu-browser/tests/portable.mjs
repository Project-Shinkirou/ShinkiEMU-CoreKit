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
async function testCommits(m, open) {
  const db = await new Promise((resolve, reject) => {
    const r = indexedDB.open('corekit-test', 1)
    r.onupgradeneeded = () => r.result.createObjectStore('files')
    r.onerror = () => reject(r.error)
    r.onsuccess = () => resolve(r.result)
  })
  let abort = false, dispatched = 0
  function commitFile(path, bytes) {
    ++dispatched
    return new Promise((resolve, reject) => {
      const tx = db.transaction('files', 'readwrite')
      tx.oncomplete = () => resolve(true)
      tx.onabort = () => reject(Error('aborted'))
      tx.objectStore('files').put(bytes, path)
      if (abort) tx.abort()
    })
  }
  function saved() {
    return new Promise((resolve, reject) => {
      const r = db.transaction('files').objectStore('files').get('save/b')
      r.onsuccess = () => resolve(r.result)
      r.onerror = () => reject(r.error)
    })
  }
  async function poll(id) {
    for (;;) {
      const status = m._pollSave(id)
      if (status !== 10) return status
      await new Promise(resolve => setTimeout(resolve, 1))
    }
  }
  const opts = {userFiles: ['save/']}
  const s = open({...host, commitFile}, opts)
  check(m._replaceSave(1, 0) === 0 && m._pollSave(1) === 10)
  check(m._replaceSave(2, 1) === 3 && m._cancelSave(1) === 0)
  check(m._pollSave(1) === 5 && m._pollSave(1) === 2)
  check(m._replaceSave(1, 0) === 2 && m._replaceSave(2, 0) === 0)
  await Promise.resolve()
  check(dispatched === 1 && m._cancelSave(2) === 10 && m._readSave() === -1)
  check(await poll(2) === 0 && m._readSave() === 0 && (await saved()).length === 0)
  check(m._replaceSave(3, 2) === 0 && m._readSave() === 0)
  check(await poll(3) === 0 && m._readSave() === 2)
  abort = true
  check(m._replaceSave(4, 0) === 0 && await poll(4) === 6)
  check(m._readSave() === 2 && m._replaceSave(5, 0) === 6)
  s.free()
  const saves = new Map(host.saves)
  saves.set('save/b', await saved())
  let late
  const interrupted = open({...host, saves, commitFile: () => new Promise(r => { late = r })}, opts)
  check(m._readSave() === 2 && m._replaceSave(1, 0) === 0)
  await Promise.resolve()
  interrupted.free()
  const reopened = open({...host, saves, commitFile}, opts)
  late(true)
  await Promise.resolve()
  check(m._readSave() === 2 && m._pollSave(1) === 2)
  reopened.free()
  db.close()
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
    if (crossOriginIsolated) {
      const shared = new Uint8Array(new WebAssembly.Memory({initial:1, maximum:1, shared:true}).buffer)
      shared.set(new TextEncoder().encode('data/a'), 1)
      const read = () => instance().portable.file(shared, 'read', 1, 6, 1, 32, 2, 16)
      check(read() === 0 && shared[16] === 2 && shared[32] === 8 && shared[33] === 9)
      shared[1] = 255
      check(read() === 2)
      console.log('Shared file PASS')
    }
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
  check(instance()._replaceSave(1, 0) === 1)
  plain.free()
  await testCommits(instance(), openPortableSession)
  if (location.search === '?movie') await (await import('./movie.mjs')).testMovie(instance())
  postMessage('PASS')
} catch (error) { postMessage(String(error.stack || error)) }
