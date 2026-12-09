// ログインの判断は Rust（crates/auth）を WebAssembly にしたものがする。
// ここは文字列の受け渡しだけ（wasm-bindgen を使わない小さな口）。

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/**
 * WebAssembly.Module から、要求（オブジェクト）→ 答え（オブジェクト）の関数を作る
 * @param {WebAssembly.Module} module
 * @returns {(input: object) => {kind: "next", headers: [string, string][]} | {kind: "respond", status: number, headers: [string, string][], body: string | null, delayMs: number}}
 */
export function makeDecide(module) {
  let ex;
  return (input) => {
    ex ??= new WebAssembly.Instance(module, {}).exports;
    const bytes = encoder.encode(JSON.stringify(input));
    const ptr = ex.auth_alloc(bytes.length);
    new Uint8Array(ex.memory.buffer, ptr, bytes.length).set(bytes);
    const r = BigInt.asUintN(64, ex.auth_decide(ptr, bytes.length));
    const outPtr = Number(r >> 32n);
    const outLen = Number(r & 0xffffffffn);
    const out = decoder.decode(
      new Uint8Array(ex.memory.buffer, outPtr, outLen),
    );
    ex.auth_free(outPtr, outLen);
    return JSON.parse(out);
  };
}
