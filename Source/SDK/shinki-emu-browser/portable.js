// Append after bindings.js in the producer module. No native filesystem mount.
const OK = 0, UNSUPPORTED = 1, INVALID = 2, CAPACITY = 4, CANCELLED = 5, ERROR = 6, MISSING = 8
const BUSY = 3, PENDING = 10
const encoder = new TextEncoder()
const decoder = new TextDecoder('utf-8', {fatal: true, ignoreBOM: true})
function valid(path) {
  return typeof path === 'string' && !/[\\:\0]/.test(path) &&
    path.split('/').every(s => s && s !== '.' && s !== '..')
}
function fileTree(host, userFiles) {
  if (!Array.isArray(host.paths) || host.paths.length !== host.files?.length ||
      typeof host.readAt !== 'function' || (userFiles.length &&
      (!(host.saves instanceof Map) || typeof host.write !== 'function' || typeof host.remove !== 'function')))
    throw Error('Missing file tree capabilities')
  const files = new Map(), dirs = new Map([['', new Map()]])
  const prefixes = userFiles.map(name => {
    if (!valid(name.replace(/\/$/, ''))) throw Error('Invalid save grant')
    return name.toLowerCase()
  })
  const writable = path => prefixes.some(p => p.endsWith('/')
    ? path.toLowerCase().startsWith(p) : path.toLowerCase() === p)
  const canonical = new Map()
  function add(path, record) {
    if (!valid(path)) throw Error('Invalid game path')
    const parts = path.split('/')
    let parent = ''
    for (const name of parts) {
      const key = parent ? parent + '/' + name : name
      const folded = key.toLowerCase()
      if (canonical.has(folded) && canonical.get(folded) !== key) throw Error('Ambiguous path')
      canonical.set(folded, key)
      if (key === path) {
        if (dirs.has(key) || files.has(key)) throw Error('Duplicate file')
        files.set(key, record)
      } else {
        if (files.has(key)) throw Error('Expected directory')
        if (!dirs.has(key)) dirs.set(key, new Map())
      }
      dirs.get(parent).set(name, key)
      parent = key
    }
  }
  host.paths.forEach((path, id) => {
    // Manager's save snapshot is authoritative, including pending deletions.
    if (!writable(path)) add(path, {id, size: host.files[id].size})
  })
  for (const [path, bytes] of host.saves ?? []) {
    if (writable(path)) add(path, {bytes, size: bytes.length})
  }
  function forget(path) {
    files.delete(path)
    const i = path.lastIndexOf('/')
    dirs.get(i < 0 ? '' : path.slice(0, i)).delete(path.slice(i + 1))
  }
  let cachedDir, names, request, lastId = 0, failed = false
  function submit(id, path, copy) {
    if (!Number.isInteger(id) || id <= lastId) return INVALID
    // Validate missing ancestors before sending a replacement to the host.
    for (let i = path.indexOf('/'); i >= 0; i = path.indexOf('/', i + 1)) {
      const parent = path.slice(0, i)
      const existing = canonical.get(parent.toLowerCase())
      if (existing && (parent !== existing || files.has(existing))) return INVALID
    }
    lastId = id
    const slot = request = {id, status: PENDING, sent: false}
    queueMicrotask(async () => {
      if (slot !== request || slot.status !== PENDING) return
      slot.sent = true
      try {
        const receipt = host.commitFile(path, copy)
        if (typeof receipt?.then !== 'function' || await receipt !== true)
          throw Error('Missing persistence receipt')
        if (request !== slot) return
        const record = {bytes: copy, size: copy.length}
        if (files.has(path)) files.set(path, record)
        else add(path, record)
        cachedDir = undefined
        slot.status = OK
      } catch {
        // The journal may already have committed before a directory error.
        // Do not issue dependent writes until a new snapshot is mounted.
        failed = true
        slot.status = ERROR
      }
    })
    return OK
  }
  return (heap, op, ptr, len, index, data, size, count, bytes, kind) => {
    if (op === 'close') {
      request = undefined
      return OK
    }
    if (op === 'poll' || op === 'cancel') {
      if (!request || request.id !== index) return INVALID
      if (op === 'cancel') {
        if (request.status !== PENDING) return BUSY
        if (request.sent) return PENDING
        request.status = CANCELLED
        return OK
      }
      const status = request.status
      if (status !== PENDING) request = undefined
      return status
    }
    const view = new DataView(heap.buffer)
    if (len > 4096 || (len && !ptr) || ptr + len > heap.length || data + size > heap.length)
      return INVALID
    let path
    // TextDecoder rejects shared Wasm views. Snapshot only the bounded path.
    try { path = decoder.decode(heap.slice(ptr, ptr + len)) } catch { return INVALID }
    if (!(op === 'entry' && !path) && !valid(path)) return INVALID
    path = canonical.get(path.toLowerCase()) ?? path
    const file = files.get(path)
    try {
      if (op === 'entry') {
        if (!dirs.has(path)) return MISSING
        if (cachedDir !== path) {
          names = Array.from(dirs.get(path).keys())
          cachedDir = path
        }
        if (index >= names.length) return MISSING
        const name = names[index], entry = files.get(dirs.get(path).get(name))
        const raw = encoder.encode(name)
        view.setUint32(count, raw.length, true)
        view.setBigUint64(bytes, BigInt(entry?.size ?? 0), true)
        view.setUint32(kind, entry ? 1 : 2, true)
        if (raw.length > size) return CAPACITY
        heap.set(raw, data)
      } else if (op === 'read') {
        if (!file) return MISSING
        const n = Math.min(size, 1024 * 1024, Math.max(0, file.size - index))
        const dst = heap.subarray(data, data + n)
        if (file.bytes) dst.set(file.bytes.subarray(index, index + n))
        else if (n && host.readAt(file.id, index, dst) !== n) return ERROR
        view.setUint32(count, n, true)
      } else {
        if (!writable(path) || dirs.has(path)) return UNSUPPORTED
        if (failed) return ERROR
        if (request) return BUSY
        cachedDir = undefined
        if (op === 'remove') {
          if (!file) return MISSING
          host.remove(path)
          forget(path)
        } else {
          if (size > 64 * 1024 * 1024) return CAPACITY
          const copy = heap.slice(data, data + size)
          if (op === 'submit') return submit(index, path, copy)
          const record = {bytes: copy, size}
          if (!file) add(path, record)
          try { host.write(path, copy) } catch (e) {
            if (!file) forget(path)
            throw e
          }
          files.set(path, record)
        }
      }
      return OK
    } catch { return ERROR }
  }
}

let generation = 0
function pcmQueue() {
  const epoch = ++generation, ring = new Float32Array(16384 * 2)
  let accepted = 0, sent = 0, played = 0, cancelled = false
  return {
    paused: false,
    write(heap, ptr, frames) {
      if (cancelled) return CANCELLED
      if ((frames && !ptr) || ptr % 4 || ptr + frames * 8 > heap.length) return INVALID
      if (frames > ring.length / 2 - (accepted - sent)) return CAPACITY
      const samples = new Float32Array(heap.buffer, ptr, frames * 2)
      const at = accepted * 2 % ring.length, first = Math.min(samples.length, ring.length - at)
      ring.set(samples.subarray(0, first), at)
      ring.set(samples.subarray(first))
      accepted += frames
      return OK
    },
    pull(out) {
      out.fill(0)
      const frames = this.paused || cancelled ? 0 : Math.min(out.length / 2, accepted - sent)
      const at = sent * 2 % ring.length, first = Math.min(frames * 2, ring.length - at)
      out.set(ring.subarray(at, at + first))
      out.set(ring.subarray(0, frames * 2 - first), first)
      sent += frames
      return {epoch, frames}
    },
    acknowledge(id, total) {
      if (!cancelled && id === epoch && Number.isSafeInteger(total) && total >= played && total <= sent)
        played = total
    },
    progress(heap, a, p) {
      if (cancelled) return CANCELLED
      const view = new DataView(heap.buffer)
      view.setBigUint64(a, BigInt(accepted), true)
      view.setBigUint64(p, BigInt(played), true)
      return OK
    },
    flush() { return cancelled ? CANCELLED : OK },
    cancel() { cancelled = true },
  }
}
export function renderAudio(out) {
  const audio = instance()?.portable?.audio
  if (audio) return audio.pull(out)
  out.fill(0)
}
export function acknowledgeAudio(epoch, played) {
  instance()?.portable?.audio?.acknowledge(epoch, played)
}
export function openPortableSession(host, {userFiles = [], audio = false, ...options} = {}) {
  const m = instance()
  if (m.activeSession) throw Error('Session already open')
  if (audio && (host.sampleRate !== 48000 || host.audioClock !== 1))
    throw Error('48 kHz worklet consumption feedback required')
  m.portable = {
    file: fileTree(host, userFiles),
    commit: userFiles.length > 0 && typeof host.commitFile === 'function',
    audio: audio ? pcmQueue() : null,
  }
  try { return openSession(host, options) }
  catch (error) {
    m.portable.file(null, 'close')
    m.portable = undefined
    throw error
  }
}
