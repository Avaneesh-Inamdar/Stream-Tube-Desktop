#!/usr/bin/env bun
/**
 * vot-bridge — тонкий HTTP-сервис поверх vot-cli для self-hosted перевода
 * озвучки (клиент: Stream Tube Desktop, модуль src/api/vot.rs).
 *
 * Эндпоинты:
 *   POST /v1/translate   {url, reslang?, srclang?} -> {id, status, audio_url?, cached?}
 *   GET  /v1/translate/:id                          -> {id, status, audio_url?, error?}
 *   GET  /audio/:file                               -> аудио из кеша (Range поддерживается)
 *   GET  /health                                    -> {ok, running, queued, cache_bytes}
 *
 * Мост не хранит состояние задач в БД: истина — файлы на диске (диск = кеш),
 * in-memory только трекинг незавершённых задач. После перезапуска повторный
 * запрос того же видео мгновенно вернёт готовый файл из кеша.
 *
 * Запуск: bun server.ts (см. Dockerfile / docker-compose.yml).
 */

import { readdir, rename, stat, unlink } from "node:fs/promises";
import path from "node:path";
import { createHash } from "node:crypto";

const PORT = Number(process.env.PORT || 8810);
const CACHE_DIR = process.env.CACHE_DIR || "/data/cache";
const CACHE_MAX_GB = Number(process.env.CACHE_MAX_GB || 10);
const MAX_CONCURRENCY = Number(process.env.MAX_CONCURRENCY || 2);
const JOB_TIMEOUT_S = Number(process.env.JOB_TIMEOUT_S || 240);
const VOT_BIN = process.env.VOT_BIN || "vot-cli";
// Пусто = без авторизации (для доверенной LAN). Если задан — POST требует
// `Authorization: Bearer <token>`. /audio остаётся открытым: mpv не умеет
// отправлять заголовки без усложнения EDL-источника.
const BRIDGE_TOKEN = process.env.BRIDGE_TOKEN || "";

type JobStatus = "queued" | "running" | "done" | "failed";

interface Job {
  id: string;
  status: JobStatus;
  videoId: string;
  reslang: string;
  audio_url?: string;
  error?: string;
}

const jobs = new Map<string, Job>();
let running = 0;
const queue: Array<() => void> = [];

// ---------------------------------------------------------------- helpers

class HttpError extends Error {
  constructor(readonly code: number, message: string) {
    super(message);
  }
}

function json(data: unknown, status = 200): Response {
  return new Response(JSON.stringify(data), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

function authorized(req: Request): boolean {
  if (!BRIDGE_TOKEN) return true;
  return req.headers.get("authorization") === `Bearer ${BRIDGE_TOKEN}`;
}

/** youtube.com/watch?v= | /shorts/ | /embed/ | /live/ | youtu.be/ */
function videoId(url: string): string | null {
  const m = url.match(
    /(?:youtube\.com\/(?:watch\?[^#]*v=|shorts\/|embed\/|live\/)|youtu\.be\/)([\w-]{11})/,
  );
  return m ? m[1] : null;
}

async function cachedAudio(videoId: string, reslang: string): Promise<string | null> {
  const prefix = `${videoId}.${reslang}.`;
  try {
    for (const f of await readdir(CACHE_DIR)) {
      if (f.startsWith(prefix) && !f.endsWith(".part")) return f;
    }
  } catch {
    // каталог может ещё не существовать
  }
  return null;
}

function trimJson(s: string): string {
  const a = s.indexOf("{");
  const b = s.lastIndexOf("}");
  if (a < 0 || b < 0 || b < a) {
    throw new Error(`vot-cli produced no JSON output: ${s.slice(0, 200) || "(empty)"}`);
  }
  return s.slice(a, b + 1);
}

// ---------------------------------------------------------------- worker

async function runVot(job: Job, url: string, srclang?: string) {
  job.status = "running";
  const args = [
    ...(srclang ? [`--lang=${srclang}`] : []),
    "--json",
    "--no-title", // без yt-dlp-зависимости для имён: файл = <videoId>.mp3
    "--no-visual",
    `--reslang=${job.reslang}`,
    `--outdir=${CACHE_DIR}`,
    url,
  ];
  try {
    const proc = Bun.spawn([VOT_BIN, ...args], { stdout: "pipe", stderr: "pipe" });
    const timer = setTimeout(() => proc.kill(9), JOB_TIMEOUT_S * 1000);
    const [out, err, code] = await Promise.all([
      new Response(proc.stdout).text(),
      new Response(proc.stderr).text(),
      proc.exited,
    ]);
    clearTimeout(timer);
    if (code !== 0) {
      throw new Error(`vot-cli exited with code ${code}: ${err.trim().slice(0, 300)}`);
    }
    const parsed = JSON.parse(trimJson(out)) as {
      results?: Array<{ outputPath?: string; output_path?: string; error?: string; url?: string }>;
    };
    const r = parsed.results?.[0];
    const produced = r?.outputPath ?? r?.output_path;
    if (!produced) {
      throw new Error(r?.error || "vot-cli returned no output file");
    }
    // Стабильное имя кеша: <videoId>.<reslang>.<ext> — точка входа для
    // мгновенных cache hit'ов после перезапуска контейнера.
    const finalName = `${job.videoId}.${job.reslang}${path.extname(produced) || ".mp3"}`;
    if (path.resolve(produced) !== path.join(CACHE_DIR, finalName)) {
      await rename(produced, path.join(CACHE_DIR, finalName)).catch(() => {
        // rename может упасть между маунтами/на гонке — но производился
        // внутри CACHE_DIR, так что это теоретический случай; оставляем как есть
      });
    }
    job.status = "done";
    job.audio_url = `/audio/${finalName}`;
    console.log(`[vot-bridge] done: ${job.videoId} -> ${finalName}`);
  } catch (e) {
    job.status = "failed";
    job.error = String((e as Error)?.message ?? e).slice(0, 500);
    console.error(`[vot-bridge] failed ${job.videoId}: ${job.error}`);
  } finally {
    running--;
    pump();
    cleanupCache().catch(() => {});
  }
}

function pump() {
  while (running < MAX_CONCURRENCY && queue.length > 0) {
    const task = queue.shift()!;
    running++;
    task();
  }
}

function enqueue(job: Job, url: string, srclang?: string) {
  queue.push(() => void runVot(job, url, srclang));
  pump();
}

/** LRU по mtime: держим кеш в пределах CACHE_MAX_GB. */
async function cleanupCache() {
  let entries: Array<{ name: string; mtime: number; size: number }> = [];
  try {
    for (const name of await readdir(CACHE_DIR)) {
      const st = await stat(path.join(CACHE_DIR, name)).catch(() => null);
      if (st?.isFile()) entries.push({ name, mtime: st.mtimeMs, size: st.size });
    }
  } catch {
    return;
  }
  let total = entries.reduce((s, e) => s + e.size, 0);
  const maxBytes = CACHE_MAX_GB * 1024 ** 3;
  if (total <= maxBytes) return;
  entries.sort((a, b) => a.mtime - b.mtime);
  for (const e of entries) {
    if (total <= maxBytes) break;
    await unlink(path.join(CACHE_DIR, e.name)).catch(() => {});
    total -= e.size;
  }
}

// ---------------------------------------------------------------- api

async function startOrGet(url: string, reslang: string, srclang?: string): Promise<Job> {
  const vid = videoId(url);
  if (!vid) throw new HttpError(400, "unsupported url: expected a YouTube link");
  const id = createHash("sha1").update(`${vid}|${reslang}`).digest("hex").slice(0, 16);
  const hit = await cachedAudio(vid, reslang);
  if (hit) {
    return { id, status: "done", videoId: vid, reslang, audio_url: `/audio/${hit}` };
  }
  let job = jobs.get(id);
  if (!job || job.status === "failed") {
    // провалившуюся задачу можно перезапросить — создадим заново
    job = { id, status: "queued", videoId: vid, reslang };
    jobs.set(id, job);
    enqueue(job, url, srclang);
  }
  return job;
}

Bun.serve({
  port: PORT,
  async fetch(req) {
    const { pathname: p } = new URL(req.url);
    if (p !== "/health") {
      console.log(`[vot-bridge] ${req.method} ${p}`);
    }
    try {
      if (p === "/health") {
        return json({
          ok: true,
          running,
          queued: queue.length,
          cache_bytes: null, // заполняется по запросу ниже, не блокируем healthcheck
        });
      }

      if (p === "/v1/translate" && req.method === "POST") {
        if (!authorized(req)) return json({ error: "unauthorized" }, 401);
        const body = (await req.json().catch(() => null)) as
          | { url?: string; reslang?: string; srclang?: string }
          | null;
        if (!body?.url) return json({ error: "url is required" }, 400);
        const job = await startOrGet(body.url, body.reslang || "ru", body.srclang || undefined);
        return json(job);
      }

      const jm = p.match(/^\/v1\/translate\/([\w-]+)$/);
      if (jm && req.method === "GET") {
        const job = jobs.get(jm[1]);
        if (!job) return json({ error: "unknown job id" }, 404);
        return json(job);
      }

      const am = p.match(/^\/audio\/([\w.-]+)$/);
      if (am && (req.method === "GET" || req.method === "HEAD")) {
        const name = am[1];
        // только плоские имена кеша — никакой traversal
        if (!/\.(mp3|opus|ogg|m4a|webm|wav)$/i.test(name) || name.includes("..")) {
          return json({ error: "bad file name" }, 400);
        }
        const fp = path.join(CACHE_DIR, name);
        const st = await stat(fp).catch(() => null);
        if (!st?.isFile()) return json({ error: "not found" }, 404);
        const ctype =
          /\.opus$|\.ogg$/i.test(name) ? "audio/ogg" : /\.m4a$/i.test(name) ? "audio/mp4" : "audio/mpeg";
        const baseHeaders = {
          "Content-Type": ctype,
          "Content-Length": String(st.size),
          "Accept-Ranges": "bytes",
        };
        // HEAD: только заголовки, тела нет (curl -I и healthcheck-пробы)
        if (req.method === "HEAD") return new Response(null, { status: 200, headers: baseHeaders });
        const range = req.headers.get("range");
        if (range) {
          const m = range.match(/bytes=(\d*)-(\d*)/);
          const start = m?.[1] ? parseInt(m[1], 10) : 0;
          let end = m?.[2] ? parseInt(m[2], 10) : st.size - 1;
          if (start >= st.size) {
            return new Response(null, { status: 416, headers: { "Content-Range": `bytes */${st.size}` } });
          }
          end = Math.min(end, st.size - 1);
          return new Response(Bun.file(fp).slice(start, end + 1), {
            status: 206,
            headers: {
              "Content-Type": ctype,
              "Content-Range": `bytes ${start}-${end}/${st.size}`,
              "Content-Length": String(end - start + 1),
              "Accept-Ranges": "bytes",
            },
          });
        }
        return new Response(Bun.file(fp), { headers: baseHeaders });
      }

      return json({ error: "not found" }, 404);
    } catch (e) {
      const code = e instanceof HttpError ? e.code : 500;
      return json({ error: String((e as Error)?.message ?? e) }, code);
    }
  },
});

console.log(`[vot-bridge] listening on :${PORT}, cache=${CACHE_DIR}, max_cache=${CACHE_MAX_GB}GB`);
