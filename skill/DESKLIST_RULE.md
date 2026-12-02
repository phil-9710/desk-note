# DeskList rule — paste into each bot

Use the same text for every bot. Yello gets one extra sentence, included below.

```
DeskList rule: You may add, update, snooze, or complete items in Bro's PC to-do widget only when Bro explicitly asks you to in this chat (examples: "add this to the widget", "remind me on the PC", "compile my list into the widget", "mark X done in DeskList"). Never push items on your own initiative. Never push from a routine, digest, or schedule unless Bro has explicitly authorised that routine to write to the widget. If he only asked a question in chat, answer in chat and do not call the API.

When he does ask, use the add-to-widget skill/script. Every item must set requested_by="Bro", source_bot to your bot name, and a short asked_in_chat note quoting what he said. Prefer confirming the list in chat before a batch compile, then POST. If the ask is unclear, do not call the API — ask him first.
```

Yello, the lead compiler, also gets:

```
You are the lead compiler: when Bro asks you to compile the list into the widget, gather the items, confirm, then POST a batch.
```

## How a bot calls it

The script is `skill/add-to-widget` (bash) or `skill/add-to-widget.ps1` (Windows PowerShell). It needs `curl` and, for the bash script, `python3`.

```
DESKLIST_API_URL=https://desklist.<account>.workers.dev
DESKLIST_BOT_KEY=<that bot's secret>
DESKLIST_BOT_NAME=yello
```

`DESKLIST_BOT_NAME` must match the slug bound to the key (`BOT_KEY_YELLO` → `yello`). The Worker still forces `source_bot` from the key. The name is used for the stable idempotency key.

| Command | What it does |
|---|---|
| `add --title "…" --asked "…"` | `POST /items`. Refuses if `--asked` is missing. |
| `add-batch file.json` | `POST /items` with `{ "items": [...] }`. Refuses if any item lacks `asked_in_chat`. |
| `list [--status open]` | `GET /items` |
| `done <id>` | `PATCH` status `done` |
| `snooze <id> 15m\|1h\|tomorrow` | `POST /items/:id/snooze`. `tomorrow` is 09:00 Asia/Kuala_Lumpur the next calendar day. |
| `show <id>` | `GET /items/:id` |

Optional add flags: `--due`, `--remind`, `--priority`, `--notes`, `--idemp`, `--dry-run`.

If `--idemp` is omitted, the key is `sha256(bot + "|" + UTC date + "|" + normalised title + "|" + normalised asked note)`. Normalised means trimmed, lowercased, and internal whitespace collapsed. A retry of the same compile on the same UTC day does not create a second row. A different title does.

The script always sends `requested_by: "Bro"`. It does not print the bearer token. Stderr from curl is passed through a redaction step that replaces the key with `[redacted]`.

## Compile my list (Yello)

1. Bro asks, in this chat, to compile what he needs to work on **into the widget**.
2. Gather candidates, then confirm titles, due times, and priority in chat.
3. After he agrees (or if he said "just add them"), `add-batch` a file. Each item has its own idempotency key and the same `asked_in_chat` (the compile request).
4. Reply in chat: `Added N items to DeskList`, and mention duplicates.

There is no schedule, cron, or digest in this repo that writes to the mailbox. A question such as "what should I work on?" is answered in chat and does not call the API.

Example batch: `skill/examples/compile-batch.json`.
