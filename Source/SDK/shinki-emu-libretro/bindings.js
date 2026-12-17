export function renderAudio(chunk){
 if(!runtime?.audioRate)return
 const p=runtime._malloc(chunk.byteLength)
 runtime._pullAudio(p,chunk.length/2,runtime.audioRate)
 chunk.set(new Float32Array(runtime.HEAPU8.buffer,p,chunk.length))
 runtime._free(p)
}
