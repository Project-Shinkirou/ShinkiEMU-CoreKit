let runtime
export const instance=()=>runtime
export default async function init({module_or_path}) {
 const mod=module_or_path instanceof WebAssembly.Module?module_or_path:await WebAssembly.compile(module_or_path)
 let exports
 runtime=await createCore({instantiateWasm(imports,receive){
   const inst=new WebAssembly.Instance(mod,imports)
   exports=inst.exports
   receive(inst,mod)
   return exports
 }})
 return {...exports,__wbindgen_malloc:exports.malloc,__wbindgen_free:exports.free}
}

// One cooperative session per WebAssembly instance. Both Rust and libretro
// producers keep their own media layout and can intercept device shortcuts.
export function openSession(host, {flush, shortcut, periodic = false} = {}) {
  const m = instance()
  const failure = () => Error(m.UTF8ToString?.(m._lastError()) || 'CoreKit session failed')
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
  if (m._start()) throw failure()
  const ctx = host.canvas.getContext('2d')
  const frame = new OffscreenCanvas(1, 1)
  let paused = false, done = false, closed = false
  let scale = 1, left = 0, top = 0, lastSync = 0, ready = false
  function draw() {
    if (!ready) return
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
    m._finish()
    flush?.()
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
      const view = new Uint8ClampedArray(m.HEAPU8.buffer, p, w * h * 4)
      frame.getContext('2d').putImageData(new ImageData(view, w, h), 0, 0)
      ready = true
      draw()
    },
    input(kind, x, y, code) {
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
      if (!m.menu.some(a => a.control === id) || m._sendControl(id))
        throw Error('Action unavailable')
    },
    pause(mask) {
      if (done || paused === Boolean(mask)) return
      paused = Boolean(mask)
      m._setPaused(Number(paused))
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
