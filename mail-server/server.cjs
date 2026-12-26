#!/usr/bin/env node
/*
 * Optiswagic mail server — отправка кода подтверждения на Gmail.
 * Node.js 18+, без сторонних зависимостей.
 *
 * Отправка письма: SMTP (Gmail с паролем приложения, Яндекс, Mail.ru, свой сервер)
 * или HTTP API Brevo (если задан только BREVO_API_KEY).
 *
 * Запуск:  node server.cjs
 * Настройки: файл .env рядом (см. .env.example) или переменные окружения.
 */
"use strict";

const http = require("node:http");
const net = require("node:net");
const tls = require("node:tls");
const fs = require("node:fs");
const path = require("node:path");
const crypto = require("node:crypto");

/* ------------------------------------------------------------------ .env */
function loadEnv() {
  const file = path.join(__dirname, ".env");
  if (!fs.existsSync(file)) return;
  for (const raw of fs.readFileSync(file, "utf8").split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const eq = line.indexOf("=");
    if (eq < 1) continue;
    const key = line.slice(0, eq).trim();
    let val = line.slice(eq + 1).trim();
    if ((val.startsWith('"') && val.endsWith('"')) || (val.startsWith("'") && val.endsWith("'"))) val = val.slice(1, -1);
    if (!(key in process.env)) process.env[key] = val;
  }
}
loadEnv();

/* -------------------------------------------------------------- настройки */
const PORT = Number(process.env.PORT || 8787);
const HOST = process.env.HOST || "0.0.0.0";
const SMTP = {
  host: process.env.SMTP_HOST || "",
  port: Number(process.env.SMTP_PORT || 465),
  secure: process.env.SMTP_SECURE ? String(process.env.SMTP_SECURE).toLowerCase() === "true" : null, // null = 465 → TLS
  user: process.env.SMTP_USER || "",
  pass: process.env.SMTP_PASS || "",
  insecureTls: String(process.env.SMTP_INSECURE_TLS || "").toLowerCase() === "true" // только для локального теста с самоподписанным сертификатом
};
const BREVO_API_KEY = process.env.BREVO_API_KEY || "";
const MAIL_FROM = process.env.MAIL_FROM || SMTP.user || "";
const MAIL_FROM_NAME = process.env.MAIL_FROM_NAME || "Optiswagic";
const ALLOWED_ORIGINS = (process.env.ALLOWED_ORIGINS || "*").split(",").map((s) => s.trim()).filter(Boolean);
const STATIC_DIR = process.env.STATIC_DIR ? path.resolve(process.env.STATIC_DIR) : "";
const CODE_TTL_MS = 10 * 60 * 1000;
const RESEND_COOLDOWN_MS = 45 * 1000;
const MAX_SENDS_PER_HOUR = 5;
const MAX_SENDS_PER_IP_HOUR = 30;
const MAX_VERIFY_ATTEMPTS = 5;
const CODE_SECRET = process.env.CODE_SECRET || crypto.randomBytes(24).toString("hex");

/* -------------------------------------------------------- хранилище кодов */
/** @type {Map<string, {hash:string, expires:number, attempts:number, sent:number[], lastSent:number}>} */
const codes = new Map();
/** @type {Map<string, number[]>} */
const ipHits = new Map();

setInterval(() => {
  const now = Date.now();
  for (const [email, rec] of codes) if (now > rec.expires + 60 * 60 * 1000) codes.delete(email);
  for (const [ip, arr] of ipHits) {
    const fresh = arr.filter((t) => now - t <= 60 * 60 * 1000);
    if (fresh.length) ipHits.set(ip, fresh);
    else ipHits.delete(ip);
  }
}, 5 * 60 * 1000).unref();

function hashCode(email, code) {
  return crypto.createHash("sha256").update(code + ":" + email + ":" + CODE_SECRET).digest("hex");
}
function pruneHour(arr, now) {
  const hourAgo = now - 60 * 60 * 1000;
  while (arr.length && arr[0] <= hourAgo) arr.shift();
  return arr;
}

/* ------------------------------------------------------------------ почта */
function mailerKind() {
  if (SMTP.host && SMTP.user && SMTP.pass) return "smtp";
  if (BREVO_API_KEY && MAIL_FROM) return "brevo";
  return "none";
}

function wrap76(b64) {
  return b64.replace(/.{1,76}/g, "$&\r\n").trimEnd();
}
function encodeHeader(text) {
  return "=?UTF-8?B?" + Buffer.from(String(text), "utf8").toString("base64") + "?=";
}

function buildMime({ to, subject, text, html }) {
  const boundary = "=_optiswagic_" + crypto.randomBytes(10).toString("hex");
  const from = `${encodeHeader(MAIL_FROM_NAME)} <${SMTP.from || MAIL_FROM}>`;
  return [
    "From: " + from,
    "To: <" + to + ">",
    "Subject: " + encodeHeader(subject),
    "Date: " + new Date().toUTCString().replace("GMT", "+0000"),
    "Message-ID: <" + crypto.randomBytes(12).toString("hex") + "@optiswagic>",
    "MIME-Version: 1.0",
    'Content-Type: multipart/alternative; boundary="' + boundary + '"',
    "",
    "--" + boundary,
    "Content-Type: text/plain; charset=UTF-8",
    "Content-Transfer-Encoding: base64",
    "",
    wrap76(Buffer.from(text, "utf8").toString("base64")),
    "",
    "--" + boundary,
    "Content-Type: text/html; charset=UTF-8",
    "Content-Transfer-Encoding: base64",
    "",
    wrap76(Buffer.from(html, "utf8").toString("base64")),
    "",
    "--" + boundary + "--"
  ].join("\r\n");
}

/* ------------------------------------------------------ минимальный SMTP */
function tlsOptions(host) {
  // SNI нельзя задавать IP-адресом — только доменным именем
  const opts = { rejectUnauthorized: !SMTP.insecureTls };
  if (!net.isIP(host)) opts.servername = host;
  return opts;
}

function connectSmtp(host, port, secure) {
  return new Promise((resolve, reject) => {
    const sock = secure
      ? tls.connect(Object.assign({ host, port }, tlsOptions(host)))
      : net.connect({ host, port });
    const okEvent = secure ? "secureConnect" : "connect";
    const onOk = () => { sock.off("error", onErr); sock.setTimeout(30000, () => sock.destroy(new Error("SMTP: истекло время ожидания"))); resolve(sock); };
    const onErr = (e) => { sock.destroy(); reject(e); };
    sock.once(okEvent, onOk);
    sock.once("error", onErr);
  });
}

function makeReader(sock) {
  let buf = "";
  const lines = [];
  let waiter = null;
  let failure = null;
  const onData = (chunk) => {
    buf += chunk.toString("utf8");
    let i;
    while ((i = buf.indexOf("\r\n")) !== -1) {
      const line = buf.slice(0, i);
      buf = buf.slice(i + 2);
      if (waiter) { const w = waiter; waiter = null; w.resolve(line); }
      else lines.push(line);
    }
  };
  const onFail = (err) => {
    if (!failure) failure = err instanceof Error ? err : new Error(String(err));
    if (waiter) { const w = waiter; waiter = null; w.reject(failure); }
  };
  sock.on("data", onData);
  sock.once("error", onFail);
  sock.once("close", () => onFail(new Error("SMTP: соединение закрыто")));

  function readLine() {
    if (lines.length) return Promise.resolve(lines.shift());
    if (failure) return Promise.reject(failure);
    return new Promise((resolve, reject) => { waiter = { resolve, reject }; });
  }
  async function readResponse() {
    const all = [];
    for (;;) {
      const line = await readLine();
      all.push(line);
      if (line.length >= 4 && line[3] === "-") continue;
      return { code: line.slice(0, 3), text: all.join("\n"), last: line };
    }
  }
  async function cmd(text, expect) {
    if (text !== null) sock.write(text + "\r\n");
    const res = await readResponse();
    if (expect && res.code !== expect) {
      const label = text ? text.split(" ")[0] : "приветствие";
      throw new Error("SMTP (" + label + "): " + res.last);
    }
    return res;
  }
  return { cmd };
}

async function smtpSend({ to, subject, text, html }) {
  const port = SMTP.port;
  const secure = SMTP.secure === null ? port === 465 : SMTP.secure;
  let sock = await connectSmtp(SMTP.host, port, secure);
  let conn = makeReader(sock);
  try {
    await conn.cmd(null, "220");
    let ehlo = await conn.cmd("EHLO optiswagic.local", "250");
    if (!secure) {
      if (!/STARTTLS/i.test(ehlo.text)) throw new Error("SMTP: сервер не поддерживает STARTTLS — используйте порт 465.");
      await conn.cmd("STARTTLS", "220");
      sock.removeAllListeners("data");
      sock.removeAllListeners("close");
      sock.removeAllListeners("error");
      sock.removeAllListeners("timeout");
      sock = await new Promise((resolve, reject) => {
        const t = tls.connect(Object.assign({ socket: sock }, tlsOptions(SMTP.host)));
        t.once("secureConnect", () => { t.setTimeout(30000, () => t.destroy(new Error("SMTP: истекло время ожидания"))); resolve(t); });
        t.once("error", reject);
      });
      conn = makeReader(sock);
      await conn.cmd("EHLO optiswagic.local", "250");
    }
    await conn.cmd("AUTH LOGIN", "334");
    await conn.cmd(Buffer.from(SMTP.user, "utf8").toString("base64"), "334");
    await conn.cmd(Buffer.from(SMTP.pass, "utf8").toString("base64"), "235");
    await conn.cmd("MAIL FROM:<" + (SMTP.from || MAIL_FROM) + ">", "250");
    const rcpt = await conn.cmd("RCPT TO:<" + to + ">");
    if (rcpt.code !== "250" && rcpt.code !== "251") throw new Error("SMTP (RCPT TO): " + rcpt.last);
    await conn.cmd("DATA", "354");
    sock.write(buildMime({ to, subject, text, html }) + "\r\n.\r\n");
    await conn.cmd(null, "250");
    try { await conn.cmd("QUIT", "221"); } catch (e) { /* письмо уже принято */ }
  } finally {
    sock.end();
    sock.destroy();
  }
}

async function brevoSend({ to, subject, text, html }) {
  const res = await fetch("https://api.brevo.com/v3/smtp/email", {
    method: "POST",
    headers: { "api-key": BREVO_API_KEY, "Content-Type": "application/json", Accept: "application/json" },
    body: JSON.stringify({
      sender: { name: MAIL_FROM_NAME, email: MAIL_FROM },
      to: [{ email: to }],
      subject,
      textContent: text,
      htmlContent: html
    })
  });
  if (!res.ok) {
    const body = await res.text().catch(() => "");
    throw new Error("Brevo API " + res.status + ": " + body.slice(0, 200));
  }
}

async function sendLetter(to, { subject, text, html }) {
  const kind = mailerKind();
  if (kind === "smtp") return smtpSend({ to, subject, text, html });
  if (kind === "brevo") return brevoSend({ to, subject, text, html });
  throw new Error("Почта не настроена: заполните SMTP_* или BREVO_API_KEY в .env");
}

/* ------------------------------------------------------ письмо с кодом */
function buildLetter(code, email) {
  const subject = "Optiswagic — код подтверждения";
  const text = [
    "Optiswagic — код подтверждения",
    "",
    "Ваш код: " + code,
    "",
    "Код действует 10 минут. Введите его в окне входа на сайте Optiswagic.",
    "Если вы не запрашивали код, просто проигнорируйте это письмо — без кода войти не получится.",
    "",
    "Почта получателя: " + email
  ].join("\n");
  const html = [
    '<!doctype html><html lang="ru"><body style="margin:0;padding:0;background:#0b0f14">',
    '<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="background:#0b0f14;padding:32px 12px"><tr><td align="center">',
    '<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="max-width:480px;background:#11161c;border:1px solid #23303c;border-radius:18px;font-family:\'Segoe UI\',Arial,sans-serif">',
    '<tr><td style="padding:26px 28px 4px"><div style="font-size:18px;font-weight:700;color:#e6edf3">&#9889; Opti<span style="color:#38bdf8">Swagic</span></div></td></tr>',
    '<tr><td style="padding:10px 28px 0">',
    '<div style="font-size:21px;font-weight:700;color:#e6edf3;margin:0 0 8px">Код подтверждения</div>',
    '<p style="margin:0 0 18px;font-size:14px;line-height:1.55;color:#9fb2c3">Кто-то регистрируется на сайте Optiswagic с этой почтой. Введите код в окне входа:</p>',
    '<div style="text-align:center;padding:14px 10px;background:#0d1319;border:1px solid #1f3a4d;border-radius:14px;font-family:Consolas,\'Courier New\',monospace;font-size:36px;font-weight:700;letter-spacing:.2em;color:#7dd3fc">' + code + "</div>",
    '<p style="margin:16px 0 0;font-size:12.5px;line-height:1.55;color:#7d8fa1">Код действует 10 минут. Если вы не запрашивали его, просто проигнорируйте письмо — без кода войти не получится.</p>',
    "</td></tr>",
    '<tr><td style="padding:22px 28px 24px"><div style="border-top:1px solid #1c2732;padding-top:12px;font-size:11.5px;color:#5f7183">Optiswagic · письмо отправлено автоматически, отвечать на него не нужно</div></td></tr>',
    "</table></td></tr></table></body></html>"
  ].join("");
  return { subject, text, html };
}

/* ------------------------------------------------------------- HTTP API */
function corsHeaders(req) {
  const origin = req.headers.origin || "";
  const h = {
    "Access-Control-Allow-Methods": "GET,POST,OPTIONS",
    "Access-Control-Allow-Headers": "Content-Type",
    "Access-Control-Max-Age": "86400",
    Vary: "Origin"
  };
  if (ALLOWED_ORIGINS.includes("*")) h["Access-Control-Allow-Origin"] = "*";
  else if (origin && ALLOWED_ORIGINS.includes(origin)) h["Access-Control-Allow-Origin"] = origin;
  return h;
}

function sendJson(res, req, status, data) {
  const headers = Object.assign({ "Content-Type": "application/json; charset=utf-8", "Cache-Control": "no-store" }, corsHeaders(req));
  res.writeHead(status, headers);
  res.end(JSON.stringify(data));
}

function readJson(req, limit = 16 * 1024) {
  return new Promise((resolve, reject) => {
    let size = 0;
    const chunks = [];
    req.on("data", (c) => {
      size += c.length;
      if (size > limit) { reject(new Error("Слишком большой запрос")); req.destroy(); return; }
      chunks.push(c);
    });
    req.on("end", () => {
      try {
        const text = Buffer.concat(chunks).toString("utf8");
        resolve(text ? JSON.parse(text) : {});
      } catch (e) { reject(new Error("Некорректный JSON")); }
    });
    req.on("error", reject);
  });
}

function clientIp(req) {
  const fwd = String(req.headers["x-forwarded-for"] || "").split(",")[0].trim();
  return fwd || (req.socket && req.socket.remoteAddress) || "unknown";
}

function normalizeEmail(v) { return String(v || "").trim().toLowerCase(); }
function isGmail(email) { return /^[a-z0-9._%+-]+@(gmail\.com|googlemail\.com)$/.test(email); }
function normalizeCode(v) { return String(v || "").replace(/\D/g, ""); }

async function handleSendCode(req, res, body) {
  const email = normalizeEmail(body.email);
  if (!isGmail(email)) return sendJson(res, req, 400, { ok: false, error: "Укажите почту Google (@gmail.com)." });
  if (mailerKind() === "none") {
    return sendJson(res, req, 503, { ok: false, error: "Почтовый сервер ещё не настроен: заполните SMTP_* или BREVO_API_KEY в .env и перезапустите сервер." });
  }

  const now = Date.now();
  const ip = clientIp(req);
  const hits = pruneHour(ipHits.get(ip) || [], now);
  if (hits.length >= MAX_SENDS_PER_IP_HOUR) {
    return sendJson(res, req, 429, { ok: false, error: "Слишком много запросов кодов. Попробуйте позже." });
  }

  const rec = codes.get(email) || { hash: "", expires: 0, attempts: 0, sent: [], lastSent: 0 };
  const prev = rec.sent ? pruneHour(rec.sent, now) : [];
  const wait = rec.lastSent ? RESEND_COOLDOWN_MS - (now - rec.lastSent) : 0;
  if (wait > 0) {
    return sendJson(res, req, 429, { ok: false, error: "Код уже отправлен. Повторить можно через " + Math.ceil(wait / 1000) + " сек." });
  }
  if (prev.length >= MAX_SENDS_PER_HOUR) {
    return sendJson(res, req, 429, { ok: false, error: "Слишком много кодов на эту почту — попробуйте через час." });
  }

  const code = String(crypto.randomInt(0, 1000000)).padStart(6, "0");
  const letter = buildLetter(code, email);
  try {
    await sendLetter(email, letter);
  } catch (err) {
    console.error("[send-code] ошибка отправки:", err && err.message ? err.message : err);
    return sendJson(res, req, 502, { ok: false, error: "Не удалось отправить письмо. Попробуйте ещё раз позже." });
  }

  prev.push(now);
  codes.set(email, { hash: hashCode(email, code), expires: now + CODE_TTL_MS, attempts: 0, sent: prev, lastSent: now });
  hits.push(now);
  ipHits.set(ip, hits);
  console.log("[send-code] код отправлен на " + email.replace(/^(.{2}).*(@.*)$/, "$1***$2"));
  sendJson(res, req, 200, { ok: true });
}

async function handleVerifyCode(req, res, body) {
  const email = normalizeEmail(body.email);
  const code = normalizeCode(body.code);
  const rec = codes.get(email);
  const now = Date.now();
  if (!rec || now > rec.expires) {
    if (rec) codes.delete(email);
    return sendJson(res, req, 400, { ok: false, error: "Код устарел или не запрашивался — получите новый." });
  }
  if (rec.attempts >= MAX_VERIFY_ATTEMPTS) {
    codes.delete(email);
    return sendJson(res, req, 429, { ok: false, error: "Слишком много неверных попыток — запросите новый код." });
  }
  rec.attempts++;
  if (code.length !== 6 || hashCode(email, code) !== rec.hash) {
    return sendJson(res, req, 400, { ok: false, error: "Неверный код. Проверьте цифры из письма." });
  }
  codes.delete(email);
  sendJson(res, req, 200, { ok: true });
}

/* ----------------------------------------------------- статика (по желанию) */
const MIME = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".svg": "image/svg+xml",
  ".ico": "image/x-icon",
  ".webp": "image/webp",
  ".woff2": "font/woff2"
};

function serveStatic(req, res, url) {
  if (!STATIC_DIR || (req.method !== "GET" && req.method !== "HEAD")) return false;
  let rel = decodeURIComponent(url.pathname);
  if (rel === "/") rel = "/index.html";
  const file = path.resolve(STATIC_DIR, "." + rel);
  if (file !== STATIC_DIR && !file.startsWith(STATIC_DIR + path.sep)) { res.writeHead(403); res.end(); return true; }
  let stat;
  try { stat = fs.statSync(file); } catch (e) { return false; }
  if (!stat.isFile()) return false;
  const ext = path.extname(file).toLowerCase();
  res.writeHead(200, {
    "Content-Type": MIME[ext] || "application/octet-stream",
    "Content-Length": stat.size,
    "Cache-Control": ext === ".html" ? "no-cache" : "public, max-age=300"
  });
  if (req.method === "HEAD") { res.end(); return true; }
  fs.createReadStream(file).pipe(res);
  return true;
}

/* ------------------------------------------------------------------ сервер */
const server = http.createServer(async (req, res) => {
  const url = new URL(req.url, "http://localhost");
  try {
    if (req.method === "OPTIONS") {
      res.writeHead(204, corsHeaders(req));
      res.end();
      return;
    }
    if (req.method === "GET" && url.pathname === "/api/health") {
      return sendJson(res, req, 200, { ok: true, mail: mailerKind(), codesStored: codes.size });
    }
    if (req.method === "POST" && url.pathname === "/api/send-code") {
      const body = await readJson(req);
      return await handleSendCode(req, res, body);
    }
    if (req.method === "POST" && url.pathname === "/api/verify-code") {
      const body = await readJson(req);
      return await handleVerifyCode(req, res, body);
    }
    if (url.pathname.startsWith("/api/")) {
      return sendJson(res, req, 404, { ok: false, error: "Неизвестный адрес API." });
    }
    if (serveStatic(req, res, url)) return;
    res.writeHead(404, { "Content-Type": "text/plain; charset=utf-8" });
    res.end("Optiswagic mail server. API: /api/health, /api/send-code, /api/verify-code");
  } catch (err) {
    console.error("[server] ошибка:", err && err.message ? err.message : err);
    try { sendJson(res, req, 500, { ok: false, error: "Внутренняя ошибка сервера." }); } catch (e) { /* заголовки уже отправлены */ }
  }
});

server.listen(PORT, HOST, () => {
  const kind = mailerKind();
  console.log("Optiswagic mail server запущен: http://localhost:" + PORT);
  console.log("Почта: " + (kind === "smtp" ? "SMTP " + SMTP.host + ":" + SMTP.port : kind === "brevo" ? "Brevo API" : "НЕ НАСТРОЕНА (заполните .env)"));
  if (STATIC_DIR) console.log("Статика: " + STATIC_DIR);
});
