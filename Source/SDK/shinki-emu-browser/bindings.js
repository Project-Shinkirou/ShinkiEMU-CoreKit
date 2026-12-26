let runtime
export const instance=()=>runtime
export default async function init({module_or_path}) {
  const mod = module_or_path instanceof WebAssembly.Module
    ? module_or_path : await WebAssembly.compile(module_or_path)
  let exports
  const worker = typeof pthreadSource === 'string'
    ? URL.createObjectURL(new Blob([pthreadSource], {type: 'text/javascript'})) : null
  try {
    runtime = await createCore({
      ...(worker ? {mainScriptUrlOrBlob: worker} : {}),
      instantiateWasm(imports, receive) {
        const inst = new WebAssembly.Instance(mod, imports)
        exports = inst.exports
        receive(inst, mod)
        return exports
      },
    })
  } finally {
    if (worker) URL.revokeObjectURL(worker)
  }
  return {...exports, memory: exports.memory ?? runtime.wasmMemory,
    __wbindgen_malloc: exports.malloc, __wbindgen_free: exports.free}
}

// One cooperative session per WebAssembly instance. Both Rust and libretro
// producers keep their own media layout and can intercept device shortcuts.
export function openSession(host, {flush, shortcut, boolSettings = [], periodic = false} = {}) {
  const m = instance()
  const failure = () => Error(m.UTF8ToString?.(m._lastError()) || 'CoreKit session failed')
  if (m.activeSession) throw Error('Session already open')
  const ctx = host.canvas.getContext('2d')
  if (!ctx) throw Error('Canvas unavailable')
  const frame = new OffscreenCanvas(1, 1)
  m.menu = []
  m.methods = new Map()
  const pending = new Map()
  let request = 0
  m.reply = (id, code, data) => {
    const slot = pending.get(id)
    if (!slot) return
    pending.delete(id)
    clearTimeout(slot.timeout)
    if (code) slot.reject(Error('CoreKit callback status '+code))
    else {
      try { slot.resolve(JSON.parse(data)) }
      catch(e) { slot.reject(e) }
    }
  }
  m.requestText = undefined
  if (host.asyncText) m.requestText = batch => {
    const channel = new MessageChannel()
    channel.port1.onmessage = ({data}) => {
      channel.port1.close()
      if (m.textBatch !== batch) return
      try {
        const encoder = new TextEncoder()
        let total = 0
        batch.rows = batch.items.map(({id}) => {
          const text = data?.[id]
          if (typeof text !== 'string' || text.includes('\0')) throw Error('Invalid text')
          const row = encoder.encode(text)
          total += row.length
          if (total > 1048576) throw Error('Too much text')
          return row
        })
        batch.bytes = {length:total}
      } catch { batch.failed = true }
    }
    postMessage({type:'async-text',batch},[channel.port2])
    batch.port = channel.port1
  }
  m.onCaption ??= (text,draft) => postMessage({type:'caption', text, draft})
  for (const id of boolSettings) {
    const value = host.settings?.[id]
    if (typeof value !== 'boolean') continue
    const bytes = new TextEncoder().encode(id)
    const p = m._malloc(bytes.length)
    if (!p) throw Error('Configuration allocation failed')
    try {
      m.HEAPU8.set(bytes,p)
      if (m._configureBool(p,bytes.length,Number(value))) throw Error('Invalid boolean setting')
    } finally { m._free(p) }
  }
  if (m._start()) {
    m.shinkiMovie?.dispose()
    throw failure()
  }
  m.activeSession = true
  let paused = false, done = false, closed = false
  let scale = 1, left = 0, top = 0, lastSync = 0, ready = false
  function draw() {
    if (done || !ready) return
    const {width, height} = host.canvas
    scale = Math.min(width / frame.width, height / frame.height)
    left = (width - frame.width * scale) / 2
    top = (height - frame.height * scale) / 2
    ctx.fillStyle = 'black'
    ctx.fillRect(0, 0, width, height)
    ctx.imageSmoothingEnabled = false
    ctx.drawImage(frame, left, top, frame.width * scale, frame.height * scale)
  }
  function finish() {
    if (done) return
    done = true
    for (const [id, slot] of pending) {
      clearTimeout(slot.timeout)
      m._invoke(slot.index,id,0,0,1)
      slot.reject(Error('Session closed'))
    }
    pending.clear()
    try {
      m._finish()
      flush?.()
      if (m._statusCode()) throw failure()
    } finally {
      m.shinkiMovie?.dispose()
      m.portable?.file(null, 'close')
      m.portable?.audio?.cancel()
      m.portable = undefined
      m.activeSession = false
    }
  }
  return {
    step(now) {
      if (paused || done) return
      const p = m._step(now)
      if (m._statusCode()) throw failure()
      if (periodic && now - lastSync > 1500) {
        flush?.()
        lastSync = now
      }
      if (!p) return
      const w = m._width(), h = m._height()
      if (frame.width !== w || frame.height !== h) {
        frame.width = w
        frame.height = h
      }
      const view = new Uint8ClampedArray(m.HEAPU8.buffer, p >>> 0, w * h * 4)
      // ImageData expects top-down unshared RGBA. Never mutate a leased frame.
      const opaque = m._ignoreAlpha?.()
      let pixels = view
      if (m._bottomUp?.()) {
        pixels = new Uint8ClampedArray(view.length)
        const stride = 4 * w
        for (let y = 0; y < h; ++y)
          pixels.set(view.subarray(y * stride, (y + 1) * stride), (h - y - 1) * stride)
      } else if (opaque || !(view.buffer instanceof ArrayBuffer)) {
        pixels = view.slice()
      }
      if (opaque) for (let i = 3; i < pixels.length; i += 4) pixels[i] = 255
      frame.getContext('2d').putImageData(new ImageData(pixels, w, h), 0, 0)
      ready = true
      draw()
    },
    gamepad: !!m._hasGamepad(),
    input(kind, x, y, code) {
      if (kind === 8) {
        if (!done) m._sendKey(kind,x,0,code)
        return
      }
      if (done || !scale || shortcut?.(kind, code)) return
      m._sendKey(kind, (x - left) / scale, (y - top) / scale, code)
    },
    resize: draw,
    methods: Array.from(m.methods.keys()),
    invoke(name, args) {
      if (done || !m.methods.has(name)) throw Error('Callback unavailable')
      const bytes = new TextEncoder().encode(JSON.stringify(args))
      if (bytes.length > 65536 || pending.size >= 32) throw Error('Callback capacity')
      const index = m.methods.get(name)
      const id = ++request
      const p = m._malloc(bytes.length)
      if (!p) throw Error('Callback allocation failed')
      return new Promise((resolve,reject) => {
        try {
          m.HEAPU8.set(bytes,p)
          const timeout = setTimeout(() => {
            pending.delete(id)
            m._invoke(index,id,0,0,1)
            reject(Error('Callback expired'))
          }, 1000)
          pending.set(id,{index,resolve,reject,timeout})
          const status = m._invoke(index,id,p,bytes.length,0)
          if (status) m.reply(id,status,'')
        } finally { m._free(p) }
      })
    },
    menuActions: () => m.menu,
    control(id) {
      if (done || !m.menu.some(a => a.control === id) || m._sendControl(id))
        throw Error('Action unavailable')
    },
    pause(mask) {
      if (done || paused === Boolean(mask)) return
      paused = Boolean(mask)
      const status = m._setPaused(Number(paused))
      if (status && status !== 1) throw Error('Pause failed: '+status)
      if (m.portable?.audio) m.portable.audio.paused = paused
    },
    snapshot: () => host.readSurface(),
    requestClose() { finish(); closed = true },
    pollEvent() {
      if (!closed) return null
      closed = false
      return {kind: 3, free() {}}
    },
    free: finish,
  }
}
