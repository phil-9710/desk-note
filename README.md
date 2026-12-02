# DeskList

DeskList is Chi's personal Windows sidebar for the to-dos he explicitly asks his bots to pin. Yello, Ned, Fin, Onni, Uz, Sip, Linq, Bob, and any later bot write to one Cloudflare mailbox. The PC app is a docked left/right bar that reserves the work area, so a maximised window leaves it visible. A tray icon is the secondary control. If AppBar registration fails, the same sidebar stays on screen as an always-on-top overlay and says so.

Times are stored as UTC and shown as **MYT** (Asia/Kuala_Lumpur). Snooze **tomorrow** means **09:00 MYT** the next calendar day, including when you snooze before 09:00. The sidebar setting can pick a different hour; that hour is used when the snooze is made from the sidebar. Bots using `tomorrow` always get 09:00 MYT.

Nothing in this repo is deployed. `npm run deploy` in `mailbox/` refuses to run. There is no analytics.

## Layout

| Path | What it is |
|---|---|
| `mailbox/` | Cloudflare Worker + D1. Local D1 via `wrangler dev`. |
| `skill/` | `add-to-widget` for the bots, plus the paste-in rule. |
| `desktop/` | Tauri 2 + Vue sidebar. |
| `TESTING.md` | Automated coverage, and the Windows checks to run on the PC. |

## Sidebar on Windows, in Cursor

Prerequisites:

- [Rust](https://rustup.rs) (the `stable` toolchain, including the MSVC or GNU Windows target you build with)
- Node.js 22 or newer
- The WebView2 runtime. Windows 11 already has it. The DeskList installer also includes the WebView2 bootstrapper. On an older PC, install the Evergreen runtime from Microsoft if the window stays blank.

```powershell
cd desktop
npm install
npm run tauri dev
```

First launch docks to the **right** edge. The list is empty until the mailbox has items: "Nothing in the list. Ask Yello to compile, or add one here."

In Settings:

- Mailbox URL, for local dev `http://127.0.0.1:8787`
- Widget key. It is written to **Windows Credential Manager** (service `DeskList`, account `widget-key`). The screen shows only the last 4 characters. The key is not written into `settings.json`.
- Edge, width (drag the inner edge; logical width stays between 240 and 400, default 280), display, start with Windows, tomorrow hour, and overlay fallback.

The tray icon shows the overdue + due-today count in its tooltip. Left-click expands or collapses. The menu can show, collapse, dock left or right, add, refresh, pause toasts, and quit. Quit calls `ABM_REMOVE` so the work area goes back to full width.

### Installer

This is Tauri's NSIS and MSI output. There is no zip target.

```powershell
cd desktop
npm run tauri build
```

Installers land in:

- `desktop/src-tauri/target/release/bundle/nsis/DeskList_*_x64-setup.exe`
- `desktop/src-tauri/target/release/bundle/msi/`

Install that exe on the PC (and on the laptop, if you want the bar there too). Each device keeps its own dock and monitor choice. They can share the same widget key. Do not copy `src-tauri/target` around.

`npm run tauri dev` and `npm run tauri build` have to run **on Windows**. This repository was type-checked for `x86_64-pc-windows-gnu` and the Vue app builds on Linux, but `SHAppBarMessage` only does something on a Windows desktop. See `TESTING.md`.

## Mailbox, on your machine

```bash
cd mailbox
npm install
cp .dev.vars.example .dev.vars
```

Edit `.dev.vars`. Generate each secret with:

```bash
node -e "console.log(require('crypto').randomBytes(32).toString('hex'))"
```

`BOT_KEY_YELLO` is the key for source bot `yello`. The Worker maps every `BOT_KEY_<SLUG>` to that slug in lowercase, so a new bot is a new secret and no code change. `manual` is reserved for the sidebar. `.dev.vars` is gitignored. Do not commit it. `.dev.vars.example` holds placeholders only.

```bash
npm test
npm run dev
```

`npm run dev` is `wrangler dev`. It uses a **local** D1 database under `mailbox/.wrangler/` and applies `migrations/`. The `database_id` in `wrangler.toml` is a placeholder. Wrangler does not create a remote database when you only run `wrangler dev`.

The API listens on `http://127.0.0.1:8787`.

- `GET /health` needs `Authorization: Bearer <key>`.
- A bot `POST /items` must include a non-empty `asked_in_chat`. `requested_by` is stored as `Bro`. `source_bot` is taken from the key, and a bot cannot name a different bot.
- The widget key can create items only as `source_bot=manual`. If `asked_in_chat` is omitted, it is stored as `added in widget`.
- `POST /items` accepts one object or `{ "items": [ ... ] }`. The same idempotency key with the same body returns the existing row. A different body returns 409 and does not write.
- `POST /items/:id/snooze` with `{ "for": "15m" | "1h" | "tomorrow" }` or `{ "until": "<datetime>" }`. Zone-less datetimes are read as MYT.
- `DELETE /items/:id` is the widget key only (soft cancel). Bots can `PATCH` `status` to `cancelled`.
- More than 60 requests per minute from one key returns 429. A batch counts as one request.
- `GET /items/changes?since=` rejects a cursor older than 7 days. The sidebar then reloads `status=all`.

There is no scheduled writer. Asking a bot a question does not create items unless that bot is told, in the chat, to put them on the widget, and the call includes `asked_in_chat`.

## Let the bots reach a local mailbox

This is a tunnel to your laptop, not a deploy.

1. Leave `wrangler dev` running.
2. Install [cloudflared](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/downloads/).
3. In another terminal:

```bash
cloudflared tunnel --url http://127.0.0.1:8787
```

4. Copy the `https://….trycloudflare.com` URL it prints.
5. On each bot, set `DESKLIST_API_URL` to that URL, `DESKLIST_BOT_KEY` to that bot's secret from `.dev.vars`, and `DESKLIST_BOT_NAME` to the slug (`yello`, `ned`, …).
6. Point the sidebar's mailbox URL at the same `https://` URL if the PC is not the machine running `wrangler dev`. If it is the same machine, `http://127.0.0.1:8787` is enough.

The quick tunnel is a public URL. The keys are what keep the mailbox private. Stop cloudflared when you are done. Do not put the URL or the keys in git or in chat.

## What to paste into the bots

The rule and the script usage are in `skill/DESKLIST_RULE.md`. The script is `skill/add-to-widget` (bash, needs `curl` and `python3`) and `skill/add-to-widget.ps1` (Windows PowerShell).

`add` and `add-batch` refuse to call the API when `asked_in_chat` is missing. The script sends `requested_by: Bro` and does not print the bearer token. If `--idemp` is omitted, the key is the SHA-256 of `bot | UTC date | normalised title | normalised asked note`, so a retry of the same compile that UTC day does not create a second row.

Yello's compile path: confirm the list in chat, then `add-batch` a file shaped like `skill/examples/compile-batch.json`.

## Deploy later

Do this only after you have said to deploy. It creates the Worker, the D1 database, and the secrets on your Cloudflare account.

1. `cd mailbox`
2. `npx wrangler login`
3. `npx wrangler d1 create desklist`
4. Replace `database_id` in `wrangler.toml` with the id that command prints. Leave the placeholder in place until then.
5. `npx wrangler d1 migrations apply desklist --remote`
6. Put each secret. Example:

```bash
npx wrangler secret put WIDGET_KEY
npx wrangler secret put BOT_KEY_YELLO
npx wrangler secret put BOT_KEY_NED
npx wrangler secret put BOT_KEY_FIN
npx wrangler secret put BOT_KEY_ONNI
npx wrangler secret put BOT_KEY_UZ
npx wrangler secret put BOT_KEY_SIP
npx wrangler secret put BOT_KEY_LINQ
npx wrangler secret put BOT_KEY_BOB
```

7. `npx wrangler deploy`
8. Note the `*.workers.dev` URL. Set `DESKLIST_API_URL` on the bots and the mailbox URL in the sidebar.
9. Paste `skill/DESKLIST_RULE.md` into each bot. Give each bot only its own key.

To revoke one bot, delete or replace that one secret (`npx wrangler secret delete BOT_KEY_NED`, or `secret put` a new value) and update that bot. The other keys stay valid.

Do not set `DESKLIST_ALLOW_TEST_CLOCK` on the deployed worker. It exists so tests can pin "now". It is off unless the variable is exactly `1`.

`npm run deploy` in `mailbox/` exits with an error on purpose, so a script cannot deploy this by accident.

## Security

- Keys live in Worker secrets and, on the PC, in the OS credential store. Settings shows the last 4 characters of the widget key.
- The Worker does not log `Authorization`.
- The sidebar calls the mailbox from Rust, not from the webview, so a random website cannot use the key.
- Do not put passwords, OTPs, or bank details in titles or notes.
- No analytics and no telemetry SDK.
