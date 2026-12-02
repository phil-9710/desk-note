#!/usr/bin/env python3
"""Build DeskList request bodies. This process must not print DESKLIST_BOT_KEY."""

from __future__ import annotations

import hashlib
import json
import os
import sys
from datetime import datetime, timezone


def norm(value: str) -> str:
    return " ".join(value.strip().lower().split())


def idempotency_key(bot: str, title: str, asked: str, day: str | None = None) -> str:
    if not day:
        day = datetime.now(timezone.utc).strftime("%Y-%m-%d")
    raw = f"{bot}|{day}|{norm(title)}|{norm(asked)}"
    return hashlib.sha256(raw.encode("utf-8")).hexdigest()


def env(name: str) -> str:
    return os.environ.get(name, "")


def add_body() -> dict:
    title = env("DESKLIST_TITLE").strip()
    asked = env("DESKLIST_ASKED").strip()
    bot = env("DESKLIST_BOT_NAME").strip()
    if not title:
        die("title is required")
    if not asked:
        die("asked_in_chat is required")
    if not bot:
        die("DESKLIST_BOT_NAME is required")
    body: dict = {
        "title": title,
        "asked_in_chat": asked,
        "requested_by": "Bro",
        "idempotency_key": env("DESKLIST_IDEMP").strip()
        or idempotency_key(bot, title, asked, env("DESKLIST_DAY").strip() or None),
    }
    notes = env("DESKLIST_NOTES").strip()
    due = env("DESKLIST_DUE").strip()
    remind = env("DESKLIST_REMIND").strip()
    priority = env("DESKLIST_PRIORITY").strip()
    if notes:
        body["notes"] = notes
    if due:
        body["due_at"] = due
    if remind:
        body["remind_at"] = remind
    if priority:
        body["priority"] = priority
    return body


def batch_body(path: str) -> dict:
    bot = env("DESKLIST_BOT_NAME").strip()
    if not bot:
        die("DESKLIST_BOT_NAME is required")
    with open(path, encoding="utf-8") as handle:
        data = json.load(handle)
    items = data["items"] if isinstance(data, dict) else data
    if not isinstance(items, list) or not items:
        die("batch file needs a non-empty items array")
    day = env("DESKLIST_DAY").strip() or None
    cleaned = []
    for index, item in enumerate(items, start=1):
        if not isinstance(item, dict):
            die(f"item {index} is not an object")
        title = str(item.get("title", "")).strip()
        asked = str(item.get("asked_in_chat", "")).strip()
        if not title:
            die(f"item {index} is missing title")
        if not asked:
            die(f"item {index} is missing asked_in_chat; refusing to call the API")
        row = {
            "title": title,
            "asked_in_chat": asked,
            "requested_by": "Bro",
            "idempotency_key": str(item.get("idempotency_key") or "").strip()
            or idempotency_key(bot, title, asked, day),
        }
        for field in ("notes", "due_at", "remind_at", "priority"):
            value = item.get(field)
            if isinstance(value, str) and value.strip():
                row[field] = value.strip()
        cleaned.append(row)
    return {"items": cleaned}


def format_create(payload: dict) -> str:
    item = payload.get("item") or {}
    state = "duplicate" if payload.get("duplicate") else "created"
    ident = item.get("id", "?")
    title = item.get("title", "")
    return f"{state} {ident} {title}"


def format_batch(payload: dict) -> str:
    lines = []
    created = duplicate = errors = 0
    for row in payload.get("results") or []:
        status = row.get("status")
        item = row.get("item") or {}
        if status == "created":
            created += 1
            lines.append(f"created {item.get('id', '?')} {item.get('title', '')}")
        elif status == "duplicate":
            duplicate += 1
            lines.append(f"duplicate {item.get('id', '?')} {item.get('title', '')}")
        else:
            errors += 1
            lines.append(f"error {row.get('message') or row.get('error') or 'failed'}")
    lines.append(f"Added {created}, duplicates {duplicate}, errors {errors}")
    return "\n".join(lines)


def die(message: str) -> None:
    print(f"add-to-widget: {message}", file=sys.stderr)
    raise SystemExit(2)


def main() -> None:
    if len(sys.argv) < 2:
        raise SystemExit("usage: desklist_json.py add|batch|format-create|format-batch")
    command = sys.argv[1]
    if command == "add":
        json.dump(add_body(), sys.stdout)
        sys.stdout.write("\n")
    elif command == "batch":
        json.dump(batch_body(sys.argv[2]), sys.stdout)
        sys.stdout.write("\n")
    elif command == "format-create":
        sys.stdout.write(format_create(json.load(sys.stdin)) + "\n")
    elif command == "format-batch":
        sys.stdout.write(format_batch(json.load(sys.stdin)) + "\n")
    elif command == "idemp":
        sys.stdout.write(idempotency_key(sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5]) + "\n")
    else:
        raise SystemExit(f"unknown command {command}")


if __name__ == "__main__":
    main()
