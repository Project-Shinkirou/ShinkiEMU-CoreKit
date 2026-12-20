import assert from 'node:assert/strict'
import init, {openSession} from '../bindings.js'

// Exercise the producer-facing bindings with a synthetic Emscripten module.
const calls = []
const m = {
  HEAPU8: new Uint8Array(8),
  _start() { this.menu.push({control: 1}); return 0 },
  _hasGamepad: () => 0,
  _step(now) { calls.push(now); return 4 },
  _width: () => 1, _height: () => 1, _statusCode: () => 0,
  _setPaused(mask) { calls.push(['pause', mask]) },
  _sendKey(...args) { calls.push(args) },
  _sendControl(id) { calls.push(['control', id]); return 0 },
  _finish() { calls.push('finish') },
}
globalThis.createCore = async ({instantiateWasm}) => {
  instantiateWasm({}, () => {})
  return m
}
globalThis.ImageData = class {
  constructor(bytes) { assert.equal(bytes.byteLength, 4) }
}
globalThis.OffscreenCanvas = class {
  constructor(width, height) { Object.assign(this, {width, height}) }
  getContext() {
    return {putImageData() {}, fillRect() {}, drawImage() { calls.push('draw') }}
  }
}
await init({module_or_path: Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0)})
const host = {canvas: new OffscreenCanvas(4, 2), asyncText: true}
const s = openSession(host, {flush: () => calls.push('flush')})
assert.throws(() => openSession(host), /already open/)
s.step(10)
s.input(1, 2, 1, 0)
s.pause(1)
s.step(11)
s.pause(0)
s.control(1)
s.requestClose()
assert.equal(s.pollEvent().kind, 3)
assert.equal(s.pollEvent(), null)
s.free()
const next = openSession({...host, asyncText: false})
assert.equal(m.requestText, undefined)
assert.throws(() => s.control(1), /unavailable/)
s.resize()
s.step(12)
next.free()
assert.deepEqual(calls, [10, 'draw', [1, .5, .5, 0], ['pause', 1], ['pause', 0],
  ['control', 1], 'finish', 'flush', 'finish'])
