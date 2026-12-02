# DeskList testing

The API, the bot script, the sync/queue/time maths, and the Vue grouping are exercised on every `npm test` / `cargo test` below. The Windows AppBar cannot be exercised on the Linux machine that produced this tree. The second half of this file is the script to run on the PC.

## Automated

From `mailbox/`:

```bash
npm test
```

That run covers:

- `GET /health` with a valid key, and 401 for a missing or unknown key
- bot `POST` without `asked_in_chat` is 400 and writes nothing
- a bot cannot set `source_bot` to another bot; an omitted name becomes the key's bot
- `requested_by` is stored as `Bro`
- the widget key cannot create an item as `yello` (`source_bot` is `manual`, and a missing note becomes `added in widget`)
- `2026-12-03 18:00` and `2026-12-03T18:00:00+08:00` are stored as `2026-12-03T10:00:00.000Z`
- a batch of 3 creates 3 rows; the same idempotency keys create 0 new rows
- the same idempotency key with a different title is 409, and a conflicting batch writes nothing
- equivalent MYT and offset due times are the same body, so the retry is a duplicate
- `PATCH` done sets `done_at`; reopening clears it
- snooze `15m`, `1h`, and `tomorrow` from `2026-12-03T00:30:00Z` (08:30 MYT), from 09:00 MYT, and from just after MYT midnight
- `GET /items?status=open` hides done and cancelled; `changes?since=` includes the item that was just marked done
- a cursor older than 7 days is 400 `since_too_old`
- the 13th request on a key limited to 12/minute is 429, and another key still works
- bot `DELETE` is 403; widget `DELETE` cancels
- an unknown bearer (a revoked key) is 401 while `BOT_KEY_NED` still works

From `skill/`:

```bash
./test-add-to-widget.sh
```

That run covers: `add` without `--asked` never calls curl; the dry-run body is `requested_by: Bro` with a stable idempotency hash; a successful add prints `created <id> <title>`; curl stderr that contains the bearer token is rewritten to `[redacted]`; a failed curl prints `request failed` and not the token; a batch missing `asked_in_chat` is refused; a valid batch prints ids and the created/duplicate counts.

`skill/add-to-widget.ps1` is the PowerShell twin. It was not executed here (no PowerShell host). On Windows: `pwsh -File skill/add-to-widget.ps1 add --title "x"` with no `--asked` should exit without calling the API.

From `desktop/`:

```bash
npm test
cargo test -p desklist-core --manifest-path desktop/Cargo.toml
```

Those cover MYT display conversion (18:00 MYT ↔ 10:00Z), overdue/today/upcoming/no-date grouping, the badge (overdue + due today, `due_at` only), logical width clamp 240–400 and the 20px strip, DPI scaling (280 logical px is 280 at 96 DPI, 420 at 144, 560 at 192), tomorrow 09:00 MYT around midnight, offline done/edit/cancel coalescing, and “already notified” so a toast is not repeated for the same `remind_at`.

`cargo check -p desklist` was run for the host and for `x86_64-pc-windows-gnu`, so the `SHAppBarMessage` module type-checks. It was not linked into a running Windows process.

## Windows manual script

Install with `npm run tauri dev` or the NSIS/MSI installer from `npm run tauri build`. Sign in with the widget key and a mailbox you can reach (`wrangler dev` on the same PC, or the cloudflared URL). Put one open item on the list, due today, so the bar is obviously not empty.

Do these in order. Write down the display name and the Windows scale (Settings → System → Display) before you start.

### 1. Maximised browser does not cover the bar

1. Dock right (the default). Note the sidebar width.
2. Open Edge or Chrome on **that** monitor and maximise it.
3. Pass: the browser's right edge stops at the sidebar. The sidebar is fully visible, including its header. The Windows taskbar, usually on the bottom, still behaves.
4. Open File Explorer and maximise it. Same gap.

### 2. Left / right

1. Click **Right** in the header so it switches to **Left** (or use the tray: Dock left).
2. Maximise the browser again.
3. Pass: the gap is now on the left, the same width, and the taskbar is unchanged.
4. Switch back to the right. The gap follows.

### 3. Width and collapse

1. Drag the inner edge. Stay inside roughly 260–320 logical pixels (the app clamps 240–400).
2. Pass: the maximised browser's edge follows the new width. It never covers the bar, and it does not leave a second empty strip.
3. Collapse from the header chevron. The bar becomes a thin strip (about 20 logical pixels) with the word DeskList and, if something is overdue or due today, a count.
4. Pass: the maximised window still stops at the strip. Expand. The previous width returns.

### 4. Second monitor

1. Settings → Display → the primary monitor. Maximise a browser there. Pass if it shrinks.
2. If there is a second monitor, pick it in Settings and repeat the maximised-browser check **on that monitor**.
3. Record the result. Windows is reliable on the primary. On a secondary display the shell sometimes ignores the reservation. If the maximised window covers the bar, turn on **Force overlay** for that session. Pass for overlay: the bar stays on top, Settings says `Overlay (windows may go underneath)`, and the work area is **not** left indented (a maximised window on that monitor uses the full width underneath the bar).
4. Switch back to the primary and turn overlay off. The primary must reserve the work area again.

### 5. DPI

1. At 100% scale, look at the bar. It should be about 280 logical pixels, a narrow column, not a sliver and not half the screen.
2. Change that monitor to 150% (or move the bar to a monitor that is already at 150%) while DeskList is running.
3. Pass: the column is the same physical proportion as before (it gets more pixels, not a different logical width). Text is sharp. The maximised browser still stops at the bar.
4. Set the scale back.

### 6. Fullscreen hide

1. On the docked monitor, press F11 in the browser.
2. Pass: the sidebar hides, the browser is truly fullscreen (no reserved strip), and the work area is released.
3. Exit fullscreen. Pass: the bar returns and the maximised (restored) window stops at it again.
4. If you have a fullscreen video or game, repeat. The bar must not stay above the game.

### 7. Clean re-dock after a crash

1. Quit from the tray. Pass: the maximised browser immediately uses the full width. No leftover gap.
2. Start DeskList again. It docks, and the browser shrinks again.
3. Kill it the hard way: Task Manager → end the DeskList process, or `taskkill /F /IM desklist.exe`.
4. Look at a maximised window.
   - If the gap is already gone, start DeskList and confirm a single gap, not two.
   - If a gap remains with no bar, that is the known shell leak after a hard kill. First aid: start DeskList again (it registers a new bar; you should not end up with two gaps). If the old indent is still there, restart Explorer (Ctrl+Shift, right-click the taskbar, Exit Explorer, then run `explorer.exe`) and start DeskList once.
5. Pass: after that recovery there is exactly one bar, and Quit from the tray clears the gap again.

### 8. List, offline, toast, autostart, key

1. Empty list shows the Yello sentence. Refresh after a bot `add` and the item appears, with the bot name and the asked note, under Overdue / Today / Upcoming / No date. The tray tooltip counts overdue + due today only.
2. Tick done, snooze 15m / 1h / tomorrow, edit, add a manual item, remove one. `add-to-widget list` shows the done item as done. Tomorrow's `remind_at` is 09:00 MYT (or the hour in Settings, for a snooze made from the sidebar).
3. Set a `remind_at` one or two minutes ahead. A Windows toast fires once. Quit, start again before you change `remind_at`: no second toast.
4. Mark an item done **before** its `remind_at`. No toast.
5. Turn Wi-Fi off, quit, start DeskList. The last list is still there, with an offline line. Tick done. Turn Wi-Fi on. The mailbox shows that item done.
6. Enable Start with Windows, reboot, sign in. The bar is back and the work area is reserved. The key is still accepted and you did not re-paste it.
7. Settings never shows the full key, only `••••` and the last 4. `desktop` settings live in the app config directory as `settings.json` and that file has no key in it.

### 9. The rule

1. Ask Yello only "what should I work on?" and do not mention the widget. No new row.
2. Ask "put that in the widget". A row appears, with Yello and a note of what you said.
