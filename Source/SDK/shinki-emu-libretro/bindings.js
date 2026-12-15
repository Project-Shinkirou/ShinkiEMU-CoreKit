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
export function renderAudio(chunk){
 if(!runtime?.audioRate)return
 const p=runtime._malloc(chunk.byteLength)
 runtime._pullAudio(p,chunk.length/2,runtime.audioRate)
 chunk.set(new Float32Array(runtime.HEAPU8.buffer,p,chunk.length))
 runtime._free(p)
}
