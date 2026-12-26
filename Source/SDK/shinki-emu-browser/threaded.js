// Files remain owned by Manager. Back read-only MEMFS nodes with bounded reads
// so archives are never materialized in the Wasm address space.
export function openThreadedSession(host, userFiles = []) {
  const {FS} = instance()
  if (!globalThis.crossOriginIsolated) throw Error('Shared memory is unavailable')
  const prefix = '/game/'
  const writable = path => userFiles.some(grant => grant.endsWith('/')
    ? path.toLowerCase().startsWith(grant.toLowerCase())
    : path.toLowerCase() === grant.toLowerCase())
  const saves = new Map()
  const cache = new Map()
  const directory = name => {
    if (!valid(name)) throw Error('Invalid game path')
    const full = prefix + name
    FS.mkdirTree(full.slice(0, full.lastIndexOf('/')))
    return full
  }
  FS.mkdirTree('/game')
  host.paths.forEach((path, id) => {
    if (writable(path)) return
    const full = directory(path)
    const size = host.files[id].size
    if (!Number.isSafeInteger(size) || size < 0) throw Error('Invalid file size')
    const node = FS.create(full, 0o444)
    node.usedBytes = size
    node.stream_ops = {...node.stream_ops,
      read(stream, buffer, offset, count, position) {
        const length = Math.min(count, size - position)
        if (length <= 0) return 0
        if (length >= 65536) return host.readAt(id, position, buffer.subarray(offset, offset + length))
        let page = cache.get(id)
        if (!page || position < page.start || position + length > page.start + page.bytes.length) {
          const bytes = new Uint8Array(Math.min(131072, size - position))
          if (host.readAt(id, position, bytes) !== bytes.length) throw Error('Short game file read')
          page = {start:position, bytes}
          if (cache.size >= 32) cache.delete(cache.keys().next().value)
          cache.set(id, page)
        }
        buffer.set(page.bytes.subarray(position-page.start,position-page.start+length), offset)
        return length
      },
      write() { throw new FS.ErrnoError(69) },
    }
  })
  for (const [name, data] of host.saves) {
    if (!writable(name)) continue
    FS.writeFile(directory(name), data)
    saves.set(name, data.slice())
  }
  function flush() {
    const pending = new Set(saves.keys())
    function visit(dir) {
      for (const item of FS.readdir(prefix + dir)) {
        if (item === '.' || item === '..') continue
        const path = dir + item
        const info = FS.lstat(prefix + path)
        if (FS.isDir(info.mode)) visit(path + '/')
        else if (FS.isFile(info.mode) && writable(path)) {
          pending.delete(path)
          const next = FS.readFile(prefix + path)
          const old = saves.get(path)
          if (old?.length === next.length && old.every((v,i) => v === next[i])) continue
          host.write(path, next)
          saves.set(path, next)
        }
      }
    }
    visit('')
    for (const path of pending) {
      host.remove(path)
      saves.delete(path)
    }
  }
  return openPortableSession({...host, asyncText:false}, {
    userFiles, audio:true, periodic:false, flush: userFiles.length ? flush : undefined,
  })
}
