# Optiswagic — почтовый сервер кода подтверждения

Мини-сервер на Node.js 18+ **без зависимостей**: принимает почту, генерирует 6-значный код, сам отправляет письмо на Gmail и проверяет код. Сайт на GitHub Pages — статический, письма отправлять не умеет; этот сервер закрывает эту часть.

## Как работает

| Адрес | Что делает |
|---|---|
| `GET /api/health` | проверка: `{"ok":true,"mail":"smtp"}` (или `"brevo"`, `"none"`) |
| `POST /api/send-code` `{"email":"user@gmail.com"}` | генерирует код и отправляет письмо |
| `POST /api/verify-code` `{"email":"...","code":"123456"}` | проверяет код |

Защита встроена: только `@gmail.com` / `@googlemail.com`, повтор не чаще раза в 45 сек, не больше 5 кодов на почту в час и 30 с одного IP в час, 5 неверных попыток, код живёт 10 минут, в памяти хранится только хеш кода.

## Настройка (.env)

Скопируйте `.env.example` в `.env` и выберите один вариант отправки.

**Gmail SMTP (рекомендуется):**
1. В аккаунте Google включите 2-этапную аутентификацию.
2. Создайте пароль приложения: https://myaccount.google.com/apppasswords
3. Впишите в `.env`: `SMTP_USER=ваша.почта@gmail.com`, `SMTP_PASS=16_букв_без_пробелов`, `MAIL_FROM=ваша.почта@gmail.com`, `ALLOWED_ORIGINS=https://swag1c.github.io`.

**Brevo API (без SMTP):** `BREVO_API_KEY=...`, `MAIL_FROM=...` (отправитель должен быть подтверждён в Brevo).

## Запуск локально

```
node server.cjs
```

Сервер ответит: `Optiswagic mail server запущен: http://localhost:8787`. Проверка: `http://localhost:8787/api/health` → `"mail":"smtp"`.

Чтобы открыть сам сайт с того же адреса (удобно для проверки), добавьте в `.env`:
`STATIC_DIR=C:\Users\Swag1c\Documents\MultiTool\HomeChats\Chat-10` и откройте `http://localhost:8787/optiswagic.html`.

## Размещение на Render (бесплатно, через GitHub)

В корне репозитория лежит `render.yaml`. Нажмите [Deploy to Render](https://render.com/deploy?repo=https://github.com/Swag1c/optiswagic-app) → войдите через GitHub → впишите `SMTP_USER`, `SMTP_PASS`, `MAIL_FROM` → Apply. Render выдаст адрес вида `https://optiswagic-mail.onrender.com` — его нужно прописать в `optiswagic.html` в `EMAIL_CONFIG.serverUrl`.

Важно: бесплатный план Render «засыпает» после 15 минут без запросов — первое письмо после простоя может идти до минуты.

## Другие варианты хостинга

- Свой ПК или VPS: `node server.cjs` (на VPS — systemd-юнит или pm2, HTTPS через Caddy/nginx);
- Docker: `docker build -t optiswagic-mail mail-server` → `docker run -p 8787:8787 --env-file mail-server/.env optiswagic-mail`;
- Railway.app / Fly.io — обычное Node-приложение, переменные окружения те же.

GitHub Pages сам по себе сервер не запускает (только статические файлы), а GitHub Actions не подходят для постоянного HTTP-сервера — поэтому сервер размещается на хостинге Node.js, а код и конфигурация для деплоя живут в этом репозитории.

## Тесты

```
node test.cjs
```

Тест поднимает мок-SMTP с самоподписанным сертификатом (`cert.pem`, `key.pem` рядом; на Linux: `openssl req -x509 -newkey rsa:2048 -keyout key.pem -out cert.pem -days 2 -nodes -subj "/CN=localhost"`) и проверяет 23 сценария. В GitHub Actions он запускается автоматически при изменении `mail-server/`.
