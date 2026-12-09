// すべての要求の前に動く（Cloudflare Pages Functions）。ログインしていなければ、ページは /login へ、
// データなどは 401。/login・/logout もここで答える（設計計画書 4.2）。
// 判断は Rust（crates/auth）。ここは要求を読み、答えを返し、待つだけ。
// lib/kakitori_auth.wasm はビルドで作る（git には入れない）。

import authModule from "./lib/kakitori_auth.wasm";
import { makeDecide } from "./lib/auth.js";

const decide = makeDecide(authModule);

async function readLoginForm(request) {
  try {
    const form = await request.formData();
    // ファイルなど文字列以外は空として扱う
    const field = (name) => {
      const v = form.get(name);
      return typeof v === "string" ? v : "";
    };
    return { password: field("password"), next: field("next") };
  } catch {
    return { password: "", next: "" };
  }
}

export const onRequest = async (context) => {
  const { request, env } = context;
  const url = new URL(request.url);
  const d = decide({
    method: request.method,
    path: url.pathname,
    search: url.search,
    cookie: request.headers.get("Cookie"),
    accept: request.headers.get("Accept"),
    form:
      request.method === "POST" && url.pathname === "/login"
        ? await readLoginForm(request)
        : null,
    nowMs: Date.now(),
    password: env.AUTH_PASSWORD ?? null,
    secret: env.AUTH_SECRET ?? null,
  });

  if (d.kind === "next") {
    const response = await context.next();
    if (d.headers.length === 0) return response;
    const headers = new Headers(response.headers);
    for (const [k, v] of d.headers) headers.set(k, v);
    return new Response(response.body, {
      status: response.status,
      statusText: response.statusText,
      headers,
    });
  }
  // 総当たり対策の簡単なもの（パスワードが違ったとき）
  if (d.delayMs > 0) await new Promise((r) => setTimeout(r, d.delayMs));
  return new Response(d.body, { status: d.status, headers: d.headers });
};
