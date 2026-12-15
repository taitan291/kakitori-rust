// 本番と同じように brotli で返す、確かめる用の小さなサーバー（scripts/perf/firstload.mjs が使う）
//   node scripts/perf/serve.mjs <dist> <port>
import { createServer } from "node:http";
import { readFileSync, statSync } from "node:fs";
import { extname, join, normalize } from "node:path";
import { brotliCompressSync, constants } from "node:zlib";

const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript",
  ".mjs": "text/javascript",
  ".css": "text/css",
  ".wasm": "application/wasm",
  ".json": "application/json",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".woff2": "font/woff2",
  ".webmanifest": "application/manifest+json",
};
const COMPRESS = new Set([".html", ".js", ".mjs", ".css", ".wasm", ".json", ".svg", ".webmanifest"]);

export function serve(dir, port) {
  const cache = new Map();
  const server = createServer((req, res) => {
    let path = decodeURIComponent(new URL(req.url, "http://x").pathname);
    if (path.endsWith("/")) path += "index.html";
    let file = normalize(join(dir, path));
    if (!file.startsWith(normalize(dir))) return res.writeHead(403).end();
    try {
      if (!statSync(file).isFile()) throw new Error();
    } catch {
      file = join(dir, "index.html");
    }
    const ext = extname(file);
    let body = cache.get(file);
    if (!body) {
      const raw = readFileSync(file);
      body = COMPRESS.has(ext)
        ? { data: brotliCompressSync(raw, { params: { [constants.BROTLI_PARAM_QUALITY]: 11 } }), br: true }
        : { data: raw, br: false };
      cache.set(file, body);
    }
    const headers = { "content-type": TYPES[ext] ?? "application/octet-stream", "cache-control": "no-cache" };
    if (body.br) headers["content-encoding"] = "br";
    res.writeHead(200, headers).end(body.data);
  });
  return new Promise((ok) => server.listen(port, "127.0.0.1", () => ok(server)));
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const [dir, port] = process.argv.slice(2);
  await serve(dir, Number(port));
  console.log(`http://127.0.0.1:${port}/ … ${dir}`);
}
