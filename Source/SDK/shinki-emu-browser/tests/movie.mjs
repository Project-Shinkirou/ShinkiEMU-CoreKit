import {installMovie, AudioResampler} from './movie-bundle.mjs'
export async function testMovie(m) {
  const file = await (await fetch('./movie.mp4')).blob()
  const silent = await (await fetch('./silent.mp4')).blob()
  const converted = await Promise.all(['44100.mp4', '32000.mp4'].map(async name =>
    (await fetch('./' + name)).blob()))
  let reads = 0, short = false
  const reader = new FileReaderSync()
  installMovie(m, {
    paths:['movie.mp4', 'silent.mp4', '44100.mp4', '32000.mp4'], files:[file, silent, ...converted],
    readAt(id, start, dst) {
      if (id > 3 || !dst.length || dst.length > 65536) throw Error('Bad range')
      ++reads
      dst.set(new Uint8Array(reader.readAsArrayBuffer(this.files[id].slice(start, start + dst.length))))
      return short ? 0 : dst.length
    },
  }, AudioResampler)
  const cancelled = m._startMovie(0)
  if (!cancelled || m._startMovie(0)) throw Error('Bad movie handle')
  m._stopMovie(cancelled)
  async function run(small, expected) {
    const id = m._startMovie(small)
    if (!id || id === cancelled || m._pullMovie(cancelled) !== 5) throw Error('Stale movie')
    let status
    do {
      status = m._pullMovie(id)
      if (status === 10) await new Promise(r => setTimeout(r, 1))
    } while (status === 10 || status === 100)
    m._stopMovie(id)
    if (status !== expected) throw Error('Unexpected movie result ' + status)
  }
  short = true
  await run(0, 6)
  short = false
  await run(1, 6)
  await run(0, 0)
  await run(2, 0)
  await run(3, 0)
  const pending = m._startMovie(4)
  while (m._pullMovie(pending) === 10) await new Promise(r => setTimeout(r, 1))
  m._stopMovie(pending)
  if (m._pullMovie(pending) !== 5) throw Error('Converted stream still active')
  await run(4, 0)
  if (!reads) throw Error('No movie reads')
  console.log('Movie range, limits, cancel, PTS and drain PASS')
}
