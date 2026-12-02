export interface Item {
  id: string;
  title: string;
  notes: string | null;
  due_at: string | null;
  remind_at: string | null;
  priority: "high" | "normal" | "low" | string;
  source_bot: string;
  requested_by: string;
  asked_in_chat: string;
  status: string;
  created_at: string;
  updated_at: string;
  done_at: string | null;
  idempotency_key: string | null;
  pending?: boolean;
  pending_error?: string | null;
}

export interface Settings {
  api_url: string;
  poll_interval_secs: number;
  edge: "left" | "right";
  width_logical: number;
  collapsed: boolean;
  monitor_id: string | null;
  autostart: boolean;
  tomorrow_hour: number;
  force_overlay: boolean;
  toasts_paused: boolean;
}

export interface DockOutcome {
  mode: "reserved" | "overlay";
  edge: string;
  width_logical: number;
  collapsed: boolean;
  monitor_id: string;
  monitor_label: string;
  message: string | null;
}

export interface MonitorChoice {
  id: string;
  label: string;
  primary: boolean;
}

export interface ViewState {
  settings: Settings;
  key_hint: string | null;
  items: Item[];
  online: boolean;
  sync_error: string | null;
  last_sync_at: string | null;
  dock: DockOutcome;
  badge: number;
  monitors: MonitorChoice[];
}

export type GroupName = "overdue" | "today" | "upcoming" | "none";
