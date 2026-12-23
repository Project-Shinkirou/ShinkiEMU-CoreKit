// Optional producer-local Worker adapter. Bundle with the producer's adapter,
// never fetch code at runtime or transfer a guest pointer across an await.
import {Input, MP4, CustomSource, VideoSampleSink, AudioSampleSink} from 'mediabunny'

const OK = 0, CAPACITY = 4, CANCELLED = 5, ERROR = 6, PENDING = 10
const decoder = new TextDecoder('utf-8', {fatal:true})
const us = seconds => Math.round(seconds * 1e6)

function check(condition, reason) {
  if (!condition) throw Error(reason)
}

function sourceFor(host, id, size, slot) {
  return new CustomSource({
    getSize: () => size,
    maxCacheSize: 2 << 20,
    async read(start, end) {
      check(end - start <= 16 << 20, 'Oversized MP4 range')
      const bytes = new Uint8Array(end - start)
      for (let offset = 0; offset < bytes.length; offset += 65536) {
        if (offset && offset % (1 << 20) === 0) await new Promise(r => setTimeout(r, 0))
        check(!slot.closed, 'Movie cancelled')
        const part = bytes.subarray(offset, offset + 65536)
        check(host.readAt(id, start + offset, part) === part.length, 'Short MP4 read')
      }
      return bytes
    },
  })
}

// Keep one resampler across AAC packets. The pinned Mediabunny implementation
// interpolates across sample boundaries and timestamps its own partial tail.
async function* stereo(track, Resampler, limit) {
  const ready = []
  let converter, rate, channels, end
  try {
    for await (const sample of new AudioSampleSink(track).samples()) {
      if (sample.sampleRate === 48000 && !converter) {
        yield sample
        continue
      }
      try {
        const n = sample.numberOfFrames
        check(Resampler && [32000, 44100].includes(sample.sampleRate) &&
          [1, 2].includes(sample.numberOfChannels) && n > 0 && n <= 8192 &&
          Number.isFinite(sample.timestamp), 'Unsupported movie audio')
        if (!converter) {
          rate = sample.sampleRate
          channels = sample.numberOfChannels
          converter = new Resampler({
            targetNumberOfChannels:2, targetSampleRate:48000,
            onSample: async output => { ready.push(output) },
          })
          // Configure before the first add, which allocates the working buffer.
          converter.bufferSizeInFrames = Math.min(1024, Math.floor(limit / 4))
          check(converter.bufferSizeInFrames >= 128, 'Insufficient PCM budget')
          converter.bufferSizeInSamples = converter.bufferSizeInFrames * 2
        }
        check(rate === sample.sampleRate && channels === sample.numberOfChannels &&
          (end == null || Math.abs(sample.timestamp - end) * rate <= 1),
          'Discontinuous movie audio')
        end = sample.timestamp + n / rate
        await converter.add(sample)
      } finally { sample.close() }
      while (ready.length) yield ready.shift()
    }
    await converter?.finalize()
    while (ready.length) yield ready.shift()
  } finally {
    for (const sample of ready) sample.close()
  }
}

async function* packets(slot, input, videoLimit, audioLimit, Resampler) {
  const video = await input.getPrimaryVideoTrack()
  const audio = await input.getPrimaryAudioTrack()
  check(video && await video.canDecode(), 'Unsupported MP4 video')
  const w = await video.getCodedWidth(), h = await video.getCodedHeight()
  check(w > 0 && h > 0 && w * h * 4 <= videoLimit, 'Oversized video')
  if (audio) {
    check(await audio.canDecode() && [32000, 44100, 48000].includes(await audio.getSampleRate()) &&
      [1, 2].includes(await audio.getNumberOfChannels()), 'Unsupported movie audio')
  }
  const tracks = [new VideoSampleSink(video).samples()]
  if (audio) tracks.push(stereo(audio, Resampler, audioLimit))
  const heads = []
  let canvas, previous = -1
  try {
    while (!slot.closed) {
      for (const [i, track] of tracks.entries()) {
        if (heads[i] === undefined) heads[i] = (await track.next()).value ?? null
      }
      if (slot.closed || !heads.some(Boolean)) return
      const i = !heads[0] || (heads[1] && heads[1].timestamp < heads[0].timestamp) ? 1 : 0
      const sample = heads[i]
      heads[i] = undefined
      let packet
      try {
        // MP4 edit lists can leave a negative AAC priming packet.
        const trim = i ? Math.max(0, Math.round(-sample.timestamp * 48000)) : 0
        if (i && trim >= sample.numberOfFrames) continue
        if (!i && sample.timestamp + sample.duration <= 0) continue
        const pts = Math.max(0, us(sample.timestamp))
        check(Number.isSafeInteger(pts) && pts >= 0 && pts >= previous, 'Invalid movie PTS')
        previous = pts
        if (i === 0) {
          const width = sample.displayWidth, height = sample.displayHeight
          const duration = us(sample.duration + Math.min(0, sample.timestamp))
          check(width && height && width * height * 4 <= videoLimit &&
            Number.isSafeInteger(duration) && duration > 0, 'Invalid video frame')
          if (canvas?.width !== width || canvas.height !== height)
            canvas = new OffscreenCanvas(width, height)
          const ctx = canvas.getContext('2d', {willReadFrequently:true})
          sample.draw(ctx, 0, 0, width, height)
          const data = ctx.getImageData(0, 0, width, height).data
          for (let j = 0; j < data.length; j += 4) {
            const red = data[j]
            data[j] = data[j+2]
            data[j+2] = red
          }
          packet = {kind:1, width, height, pts, duration, data}
        } else {
          const n = sample.numberOfFrames, channels = sample.numberOfChannels
          check(sample.sampleRate === 48000 && [1, 2].includes(channels) &&
            n > 0 && n * 4 <= audioLimit, 'Invalid movie PCM')
          const pcm = new Int16Array(n * 2)
          sample.copyTo(pcm.subarray(0, n * channels), {planeIndex:0, format:'s16'})
          if (channels === 1) {
            for (let j = n - 1; j >= 0; --j) pcm[j*2] = pcm[j*2+1] = pcm[j]
          }
          packet = {kind:2, width:0, height:0, pts, duration:us((n-trim)/48000),
            data:new Uint8Array(pcm.buffer, trim * 4)}
        }
      } finally { sample.close() }
      yield packet
    }
  } finally {
    for (const sample of heads) sample?.close()
    for (const track of tracks) await track.return()
  }
}

export function installMovie(m, host, Resampler) {
  let active
  function close(id) {
    if (!active || active.id !== id) return
    const slot = active
    active = undefined
    slot.closed = true
    slot.input.dispose()
    slot.iterator.return().catch(() => {})
  }
  // Fill a small FIFO between ticks. One packet per animation frame
  // cannot sustain 30 fps video plus 48 kHz AAC.
  async function fill(slot) {
    if (slot.busy || slot.closed || slot.eof || slot.error) return
    slot.busy = true
    try {
      while (!slot.closed && slot.queue.length < 4 && slot.resident < slot.budget) {
        const result = await slot.iterator.next()
        if (slot.closed) return
        if (result.done) {
          slot.eof = true
          return
        }
        slot.queue.push(result.value)
        slot.resident += result.value.data.length
      }
    } catch (error) {
      if (!slot.closed) {
        slot.error = true
        console.warn('Movie decode failed', error.name)
      }
    } finally { slot.busy = false }
  }
  m.shinkiMovie?.dispose()
  m.shinkiMovieGeneration ??= 0
  m.shinkiMovie = {
    open(heap, ptr, len, maxBytes, videoLimit, audioLimit) {
      if (active || !videoLimit || m.shinkiMovieGeneration >= 0x7fffffff || !ptr || !len || len > 4096 || ptr + len > heap.length) return 0
      try {
        // TextDecoder rejects shared Wasm views. Snapshot only the bounded path.
        const path = decoder.decode(heap.slice(ptr, ptr + len))
        if (/[\\:\0]/.test(path) || path.split('/').some(s => !s || s === '.' || s === '..')) return 0
        const id = host.paths.indexOf(path)
        if (id < 0 || host.paths.lastIndexOf(path) !== id) return 0
        const size = host.files[id].size
        if (!Number.isSafeInteger(size) || size <= 0 || size > maxBytes) return 0
        const slot = {id:++m.shinkiMovieGeneration, closed:false, queue:[], resident:0,
          budget:Math.max(videoLimit, audioLimit)}
        slot.input = new Input({formats:[MP4], source:sourceFor(host, id, size, slot)})
        slot.iterator = packets(slot, slot.input, videoLimit, audioLimit, Resampler)
        active = slot
        fill(slot)
        return slot.id
      } catch { return 0 }
    },
    poll(heap, id, out, dst, capacity) {
      const slot = active
      if (!slot || slot.id !== id) return CANCELLED
      if (slot.error) return ERROR
      if (!slot.queue.length && !slot.eof) return PENDING
      if (!out || out + 32 > heap.length) return ERROR
      const meta = new DataView(heap.buffer, out, 32)
      if (!slot.queue.length) {
        meta.setUint32(0, 0, true)
        return OK
      }
      const {kind, data, width, height, pts, duration} = slot.queue[0]
      meta.setUint32(0, kind, true)
      meta.setUint32(4, data.length, true)
      meta.setUint32(8, width, true)
      meta.setUint32(12, height, true)
      meta.setBigUint64(16, BigInt(pts), true)
      meta.setBigUint64(24, BigInt(duration), true)
      if (!dst || capacity < data.length) return CAPACITY
      if (dst + data.length > heap.length) return ERROR
      heap.set(data, dst)
      slot.queue.shift()
      slot.resident -= data.length
      fill(slot)
      return OK
    },
    close,
    dispose() { if (active) close(active.id) },
  }
}
