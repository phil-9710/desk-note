import type { Item, Settings, ViewState } from "./types";
import { badgeCount } from "./group";

type Listener = (state: ViewState) => void;

const listeners = new Set<Listener>();
let mock = seed();

export function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function call<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  if (inTauri()) {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>(command, args);
  }
  return mockCall(command, args) as T;
}

export async function listen(onState: (state: ViewState) => void, onAdd: () => void): Promise<() => void> {
  if (inTauri()) {
    const { listen: on } = await import("@tauri-apps/api/event");
    const stopState = await on<ViewState>("desklist-state", (event) => onState(event.payload));
    const stopAdd = await on("desklist-add", () => onAdd());
    return () => {
      stopState();
      stopAdd();
    };
  }
  listeners.add(onState);
  return () => listeners.delete(onState);
}

function emit() {
  for (const listener of listeners) listener(structuredClone(mock));
}

function mockCall(command: string, args: Record<string, unknown>): unknown {
  switch (command) {
    case "bootstrap":
    case "refresh":
      mock.online = Boolean(mock.settings.api_url && mock.key_hint);
      mock.sync_error = mock.online ? null : "Set the mailbox URL and widget key. This browser preview keeps the list on this page.";
      mock.badge = badgeCount(mock.items, new Date());
      return structuredClone(mock);
    case "save_settings": {
      mock.settings = { ...(args.settings as Settings) };
      mock.dock.edge = mock.settings.edge;
      mock.dock.width_logical = mock.settings.width_logical;
      mock.dock.collapsed = mock.settings.collapsed;
      mock.dock.mode = mock.settings.force_overlay ? "overlay" : mock.dock.mode;
      mock.dock.message = mock.settings.force_overlay
        ? "Overlay (windows may go underneath)."
        : "Docked (work area reserved).";
      emit();
      return structuredClone(mock);
    }
    case "save_widget_key": {
      const key = String(args.key ?? "");
      mock.key_hint = key.slice(-4);
      emit();
      return structuredClone(mock);
    }
    case "clear_widget_key":
      mock.key_hint = null;
      emit();
      return structuredClone(mock);
    case "set_edge":
      mock.settings.edge = args.edge === "left" ? "left" : "right";
      mock.dock.edge = mock.settings.edge;
      emit();
      return structuredClone(mock);
    case "set_width":
      mock.settings.width_logical = Number(args.width);
      mock.dock.width_logical = mock.settings.width_logical;
      emit();
      return structuredClone(mock);
    case "set_collapsed":
      mock.settings.collapsed = Boolean(args.collapsed);
      mock.dock.collapsed = mock.settings.collapsed;
      emit();
      return structuredClone(mock);
    case "set_monitor":
      mock.settings.monitor_id = String(args.monitor_id || "") || null;
      emit();
      return structuredClone(mock);
    case "set_force_overlay":
      mock.settings.force_overlay = Boolean(args.force_overlay);
      mock.dock.mode = mock.settings.force_overlay ? "overlay" : "reserved";
      mock.dock.message = mock.settings.force_overlay
        ? "Overlay (windows may go underneath)."
        : "Docked (work area reserved).";
      emit();
      return structuredClone(mock);
    case "set_toasts_paused":
      mock.settings.toasts_paused = Boolean(args.paused);
      emit();
      return structuredClone(mock);
    case "complete_item":
      mock.items = mock.items.filter((item) => item.id !== args.id);
      mock.badge = badgeCount(mock.items, new Date());
      emit();
      return structuredClone(mock);
    case "cancel_item":
      mock.items = mock.items.filter((item) => item.id !== args.id);
      mock.badge = badgeCount(mock.items, new Date());
      emit();
      return structuredClone(mock);
    case "snooze_item": {
      const item = mock.items.find((row) => row.id === args.id);
      if (item) {
        const hours = args.preset === "1h" ? 1 : args.preset === "tomorrow" ? 24 : 0.25;
        item.remind_at = new Date(Date.now() + hours * 3600 * 1000).toISOString();
        item.pending = true;
      }
      emit();
      return structuredClone(mock);
    }
    case "add_item":
    case "update_item": {
      const title = String(args.title ?? "").trim();
      const next: Item = {
        id: command === "update_item" ? String(args.id) : `local-${Date.now()}`,
        title,
        notes: (args.notes as string) || null,
        due_at: (args.due_at as string) || null,
        remind_at: (args.remind_at as string) || null,
        priority: String(args.priority || "normal"),
        source_bot: "manual",
        requested_by: "Bro",
        asked_in_chat: "added in widget",
        status: "open",
        created_at: new Date().toISOString(),
        updated_at: new Date().toISOString(),
        done_at: null,
        idempotency_key: null,
        pending: true,
      };
      const index = mock.items.findIndex((item) => item.id === next.id);
      if (index >= 0) mock.items[index] = { ...mock.items[index], ...next };
      else mock.items.unshift(next);
      mock.badge = badgeCount(mock.items, new Date());
      emit();
      return structuredClone(mock);
    }
    default:
      return structuredClone(mock);
  }
}

function seed(): ViewState {
  const now = Date.now();
  const iso = (offsetMin: number) => new Date(now + offsetMin * 60_000).toISOString();
  return {
    settings: {
      api_url: "",
      poll_interval_secs: 60,
      edge: "right",
      width_logical: 280,
      collapsed: false,
      monitor_id: null,
      autostart: false,
      tomorrow_hour: 9,
      force_overlay: false,
      toasts_paused: false,
    },
    key_hint: null,
    online: false,
    sync_error: null,
    last_sync_at: null,
    badge: 2,
    dock: {
      mode: "reserved",
      edge: "right",
      width_logical: 280,
      collapsed: false,
      monitor_id: "primary",
      monitor_label: "Primary",
      message: "Docked (work area reserved).",
    },
    monitors: [
      { id: "primary", label: "Primary", primary: true },
      { id: "second", label: "Second display", primary: false },
    ],
    items: [
      row("rent", "Pay the water bill", "yello", "compile my list into the widget", iso(-60 * 26), "high"),
      row("lease", "Reply to the tenant", "ned", "pin the lease on the PC", iso(180), "normal"),
      row("ship", "Ship the sidebar build", "onni", "add this to the widget", iso(60 * 30), "normal"),
      row("milk", "Buy milk", "manual", "added in widget", null, "low"),
    ],
  };
}

function row(id: string, title: string, bot: string, asked: string, due: string | null, priority: string): Item {
  return {
    id,
    title,
    notes: null,
    due_at: due,
    remind_at: due,
    priority,
    source_bot: bot,
    requested_by: "Bro",
    asked_in_chat: asked,
    status: "open",
    created_at: new Date().toISOString(),
    updated_at: new Date().toISOString(),
    done_at: null,
    idempotency_key: null,
    pending: false,
  };
}
