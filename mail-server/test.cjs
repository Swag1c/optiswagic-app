/* Тест почтового сервера Optiswagic: мок SMTP (TLS) + HTTP-сценарии. */
"use strict";
const tls = require("node:tls");
const fs = require("node:fs");
const path = require("node:path");
const { spawn } = require("node:child_process");

const DIR = __dirname;
const SERVER = path.join(__dirname, "server.cjs");
const SMTP_PORT = 2465;
const HTTP_PORT = 8799;

const letters = [];

const smtpMock = tls.createServer({
  key: fs.readFileSync(path.join(DIR, "key.pem")),
  cert: fs.readFileSync(path.join(DIR, "cert.pem"))
}, (sock) => {
  sock.write("220 mock.smtp ESMTP\r\n");
  let buf = "";
  let inData = false;
  let authStage = 0;
  let current = { from: "", to: "", data: "" };
  sock.on("data", (chunk) => {
    buf += chunk.toString("utf8");
    let i;
    while ((i = buf.indexOf("\r\n")) !== -1) {
      const line = buf.slice(0, i);
      buf = buf.slice(i + 2);
      if (inData) {
        if (line === ".") {
          inData = false;
          letters.push(current);
          current = { from: "", to: "", data: "" };
          sock.write("250 OK queued\r\n");
        } else {
          current.data += line + "\r\n";
        }
        continue;
      }
      if (authStage === 1) { authStage = 2; sock.write("334 UGFzc3dvcmQ6\r\n"); continue; }
      if (authStage === 2) { authStage = 0; sock.write("235 Authentication successful\r\n"); continue; }
      const upper = line.toUpperCase();
      if (upper.startsWith("EHLO")) sock.write("250-mock.smtp\r\n250-AUTH LOGIN PLAIN\r\n250 OK\r\n");
      else if (upper.startsWith("AUTH LOGIN")) { authStage = 1; sock.write("334 VXNlcm5hbWU6\r\n"); }
      else if (upper.startsWith("MAIL FROM")) { current.from = line; sock.write("250 OK\r\n"); }
      else if (upper.startsWith("RCPT TO")) { current.to = line; sock.write("250 OK\r\n"); }
      else if (upper === "DATA") { inData = true; sock.write("354 End data with <CR><LF>.<CR><LF>\r\n"); }
      else if (upper === "QUIT") { sock.write("221 Bye\r\n"); sock.end(); }
      else sock.write("250 OK\r\n");
    }
  });
  sock.on("error", () => {});
});

function post(url, body) {
  return fetch(url, { method: "POST", headers: { "Content-Type": "application/json", Origin: "https://swag1c.github.io" }, body: JSON.stringify(body) })
    .then(async (r) => ({ status: r.status, headers: Object.fromEntries(r.headers), json: await r.json().catch(() => null) }));
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

(async () => {
  await new Promise((r) => smtpMock.listen(SMTP_PORT, "127.0.0.1", r));

  const child = spawn(process.execPath, [SERVER], {
    env: Object.assign({}, process.env, {
      PORT: String(HTTP_PORT),
      HOST: "127.0.0.1",
      SMTP_HOST: "127.0.0.1",
      SMTP_PORT: String(SMTP_PORT),
      SMTP_SECURE: "true",
      SMTP_USER: "demo.sender@gmail.com",
      SMTP_PASS: "app-password-test",
      SMTP_INSECURE_TLS: "true",
      MAIL_FROM: "demo.sender@gmail.com",
      ALLOWED_ORIGINS: "https://swag1c.github.io"
    }),
    stdio: ["ignore", "pipe", "pipe"]
  });
  let log = "";
  child.stdout.on("data", (d) => { log += d.toString(); });
  child.stderr.on("data", (d) => { log += d.toString(); });
  await sleep(700);

  const results = [];
  const ok = (name, cond, extra) => { results.push({ name, pass: !!cond, extra: extra || "" }); };

  try {
    const base = "http://127.0.0.1:" + HTTP_PORT;

    // health + CORS
    const h = await fetch(base + "/api/health", { headers: { Origin: "https://swag1c.github.io" } });
    const hj = await h.json();
    ok("health 200, mail=smtp", h.status === 200 && hj.mail === "smtp", JSON.stringify(hj));
    ok("CORS: разрешённый origin", h.headers.get("access-control-allow-origin") === "https://swag1c.github.io", String(h.headers.get("access-control-allow-origin")));
    const h2 = await fetch(base + "/api/health", { headers: { Origin: "https://evil.example" } });
    ok("CORS: чужой origin без заголовка", !h2.headers.get("access-control-allow-origin"), String(h2.headers.get("access-control-allow-origin")));
    const pre = await fetch(base + "/api/send-code", { method: "OPTIONS", headers: { Origin: "https://swag1c.github.io", "Access-Control-Request-Method": "POST" } });
    ok("OPTIONS preflight 204", pre.status === 204);

    // не gmail
    const r1 = await post(base + "/api/send-code", { email: "user@mail.ru" });
    ok("не gmail → 400", r1.status === 400 && r1.json && r1.json.ok === false, JSON.stringify(r1.json));

    // отправка кода
    const r2 = await post(base + "/api/send-code", { email: "Ivan.Petrov@gmail.com" });
    ok("send-code → 200 ok", r2.status === 200 && r2.json && r2.json.ok === true, JSON.stringify(r2.json));
    ok("письмо дошло до SMTP", letters.length === 1, "letters=" + letters.length);
    const letter = letters[0] || { data: "", to: "", from: "" };
    ok("RCPT TO = ivan.petrov@gmail.com", /RCPT TO:<ivan\.petrov@gmail\.com>/i.test(letter.to), letter.to);
    const b64parts = letter.data.split("Content-Transfer-Encoding: base64\r\n\r\n").slice(1);
    let html = "", text = "";
    if (b64parts[0]) text = Buffer.from(b64parts[0].split(/\r\n--=_/)[0].replace(/\r\n/g, ""), "base64").toString("utf8");
    if (b64parts[1]) html = Buffer.from(b64parts[1].split(/\r\n--=_/)[0].replace(/\r\n/g, ""), "base64").toString("utf8");
    const m = text.match(/Ваш код: (\d{6})/);
    const code = m ? m[1] : "";
    ok("в письме есть 6-значный код", !!code, text.slice(0, 80).replace(/\n/g, " | "));
    ok("HTML-письмо содержит код и бренд", html.includes(code) && html.includes("Opti") && html.includes("Код подтверждения"), "html len=" + html.length);
    ok("заголовок письма закодирован в UTF-8", /Subject: =\?UTF-8\?B\?/.test(letter.data));

    // повторная отправка в пределах cooldown
    const r3 = await post(base + "/api/send-code", { email: "ivan.petrov@gmail.com" });
    ok("повтор в cooldown → 429", r3.status === 429 && r3.json && /Повторить можно через/.test(r3.json.error || ""), JSON.stringify(r3.json));
    ok("второго письма нет", letters.length === 1);

    // неверный код
    const r4 = await post(base + "/api/verify-code", { email: "ivan.petrov@gmail.com", code: "000000" === code ? "111111" : "000000" });
    ok("неверный код → 400", r4.status === 400 && /Неверный код/.test((r4.json || {}).error || ""), JSON.stringify(r4.json));

    // код другого формата (мусор)
    const r4b = await post(base + "/api/verify-code", { email: "ivan.petrov@gmail.com", code: "12ab" });
    ok("неполный код → 400", r4b.status === 400, JSON.stringify(r4b.json));

    // верный код
    const r5 = await post(base + "/api/verify-code", { email: "IVAN.PETROV@googlemail.com", code: code });
    ok("чужой email (googlemail) не проходит", r5.status === 400, JSON.stringify(r5.json));
    const r6 = await post(base + "/api/verify-code", { email: "ivan.petrov@gmail.com", code: code });
    ok("верный код → 200 ok", r6.status === 200 && r6.json && r6.json.ok === true, JSON.stringify(r6.json));

    // код одноразовый
    const r7 = await post(base + "/api/verify-code", { email: "ivan.petrov@gmail.com", code: code });
    ok("повтор кода → 400 (удалён)", r7.status === 400, JSON.stringify(r7.json));

    // лимит неверных попыток: новый код
    const r8 = await post(base + "/api/send-code", { email: "second.user@gmail.com" });
    ok("второй пользователь: send-code 200", r8.status === 200, JSON.stringify(r8.json));
    const letter2 = letters[1] || { data: "" };
    const b64b = letter2.data.split("Content-Transfer-Encoding: base64\r\n\r\n").slice(1);
    const text2 = b64b[0] ? Buffer.from(b64b[0].split(/\r\n--=_/)[0].replace(/\r\n/g, ""), "base64").toString("utf8") : "";
    const code2 = (text2.match(/Ваш код: (\d{6})/) || [])[1] || "";
    const wrong = code2 === "000000" ? "111111" : "000000";
    for (let i = 0; i < 5; i++) await post(base + "/api/verify-code", { email: "second.user@gmail.com", code: wrong });
    const r9 = await post(base + "/api/verify-code", { email: "second.user@gmail.com", code: code2 });
    ok("после 5 неверных даже верный код → 429", r9.status === 429, JSON.stringify(r9.json));

    // неизвестный API
    const r10 = await fetch(base + "/api/nope");
    ok("неизвестный /api → 404 JSON", r10.status === 404);

    // валидация почты на пустой/битый email
    const r11 = await post(base + "/api/send-code", { email: "" });
    ok("пустой email → 400", r11.status === 400);
    const r12 = await post(base + "/api/send-code", {});
    ok("нет поля email → 400", r12.status === 400);
  } catch (e) {
    ok("исключение теста", false, String(e && e.stack || e));
  } finally {
    child.kill();
    smtpMock.close();
  }

  const failed = results.filter((r) => !r.pass);
  for (const r of results) console.log((r.pass ? "PASS " : "FAIL ") + r.name + (r.extra ? "  [" + r.extra + "]" : ""));
  console.log("---\n" + (results.length - failed.length) + "/" + results.length + " passed");
  if (failed.length) { console.log("server log:\n" + log.slice(-1500)); process.exitCode = 1; }
  setTimeout(() => process.exit(process.exitCode || 0), 100);
})();
