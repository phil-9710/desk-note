<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { call, listen } from "./bridge";
import { GROUP_ORDER, groupOf } from "./group";
import { formatMyt, mytInputToUtc, utcToMytInput } from "./time";
import type { Item, Settings, ViewState } from "./types";

const state = ref<ViewState | null>(null);
const panel = ref<"list" | "edit" | "settings">("list");
const editing = ref<Item | null>(null);
const bot = ref("all");
const menuFor = ref<string | null>(null);
const draft = ref(blankDraft());
const keyDraft = ref("");
const error = ref("");
let stop = () => {};

const settings = computed(() => state.value?.settings);
const collapsed = computed(() => Boolean(settings.value?.collapsed));
const bots = computed(() => {
  const names = new Set((state.value?.items ?? []).map((item) => item.source_bot));
  return ["all", ...names];
});
const visible = computed(() => {
  const items = state.value?.items ?? [];
  return bot.value === "all" ? items : items.filter((item) => item.source_bot === bot.value);
});
const groups = computed(() => {
  const now = new Date();
  return GROUP_ORDER.map((group) => ({
    ...group,
    items: visible.value.filter((item) => groupOf(item, now) === group.id),
  })).filter((group) => group.items.length > 0);
});

onMounted(async () => {
  stop = await listen(
    (next) => {
      state.value = next;
    },
    () => openAdd(),
  );
  state.value = await call<ViewState>("bootstrap");
});
onUnmounted(() => stop());

function blankDraft() {
  return { id: "", title: "", notes: "", due: "", remind: "", priority: "normal", asked: "", source: "" };
}

function openAdd() {
  editing.value = null;
  draft.value = blankDraft();
  panel.value = "edit";
  error.value = "";
}

function openEdit(item: Item) {
  editing.value = item;
  draft.value = {
    id: item.id,
    title: item.title,
    notes: item.notes ?? "",
    due: item.due_at ? utcToMytInput(item.due_at) : "",
    remind: item.remind_at ? utcToMytInput(item.remind_at) : "",
    priority: item.priority,
    asked: item.asked_in_chat,
    source: item.source_bot,
  };
  panel.value = "edit";
  menuFor.value = null;
  error.value = "";
}

async function saveDraft() {
  error.value = "";
  const due_at = draft.value.due ? mytInputToUtc(draft.value.due) : null;
  const remind_at = draft.value.remind ? mytInputToUtc(draft.value.remind) : null;
  if (draft.value.due && !due_at) {
    error.value = "Due time is not a real Malaysia date.";
    return;
  }
  if (draft.value.remind && !remind_at) {
    error.value = "Remind time is not a real Malaysia date.";
    return;
  }
  const payload = {
    title: draft.value.title,
    notes: draft.value.notes,
    due_at,
    remind_at,
    priority: draft.value.priority,
  };
  const next = editing.value
    ? await call<ViewState>("update_item", { id: editing.value.id, ...payload })
    : await call<ViewState>("add_item", payload);
  state.value = next;
  panel.value = "list";
}

async function act(command: string, args: Record<string, unknown> = {}) {
  menuFor.value = null;
  try {
    state.value = await call<ViewState>(command, args);
    error.value = "";
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err);
  }
}

async function saveSettings(event: Event) {
  event.preventDefault();
  if (!settings.value) return;
  const form = new FormData(event.target as HTMLFormElement);
  const next: Settings = {
    ...settings.value,
    api_url: String(form.get("api_url") ?? ""),
    poll_interval_secs: Number(form.get("poll_interval_secs") ?? 60),
    edge: form.get("edge") === "left" ? "left" : "right",
    monitor_id: String(form.get("monitor_id") ?? "") || null,
    autostart: form.get("autostart") === "on",
    tomorrow_hour: Number(form.get("tomorrow_hour") ?? 9),
    force_overlay: form.get("force_overlay") === "on",
    toasts_paused: form.get("toasts_paused") === "on",
  };
  try {
    state.value = await call<ViewState>("save_settings", { settings: next });
    if (keyDraft.value.trim()) {
      state.value = await call<ViewState>("save_widget_key", { key: keyDraft.value.trim() });
      keyDraft.value = "";
    }
    error.value = "";
    panel.value = "list";
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err);
  }
}

function onResizeDown(event: PointerEvent) {
  if (!settings.value || settings.value.collapsed) return;
  const startX = event.clientX;
  const start = settings.value.width_logical;
  const edge = settings.value.edge;
  const move = (ev: PointerEvent) => {
    const delta = edge === "right" ? startX - ev.clientX : ev.clientX - startX;
    const width = Math.round(Math.min(400, Math.max(240, start + delta)));
    void call<ViewState>("set_width", { width }).then((next) => {
      state.value = next;
    });
  };
  const up = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
}

function statusText() {
  const dock = state.value?.dock;
  if (!dock) return "";
  return dock.mode === "reserved" ? "Docked (work area reserved)" : "Overlay (windows may go underneath)";
}
</script>

<template>
  <div v-if="collapsed" class="strip">
    <button type="button" aria-label="Expand DeskList" @click="act('set_collapsed', { collapsed: false })">DeskList</button>
    <span v-if="state && state.badge > 0" class="badge">{{ state.badge }}</span>
  </div>
  <div v-else class="app">
    <div
      class="handle"
      :class="settings?.edge === 'left' ? 'edge-left' : 'edge-right'"
      aria-hidden="true"
      @pointerdown="onResizeDown"
    />
    <header class="header">
      <span class="word">DeskList</span>
      <button class="text-btn" type="button" @click="act('set_edge', { edge: settings?.edge === 'left' ? 'right' : 'left' })">
        {{ settings?.edge === "left" ? "Left" : "Right" }}
      </button>
      <button class="icon-btn" type="button" aria-label="Refresh" @click="act('refresh')">↻</button>
      <button class="icon-btn" type="button" aria-label="Add" @click="openAdd">+</button>
      <button class="icon-btn" type="button" aria-label="Settings" @click="panel = panel === 'settings' ? 'list' : 'settings'">⚙</button>
      <button class="icon-btn" type="button" aria-label="Collapse" @click="act('set_collapsed', { collapsed: true })">›</button>
    </header>

    <p v-if="error" class="banner">{{ error }}</p>
    <p v-if="state?.sync_error" class="banner">{{ state.sync_error }}</p>

    <form v-if="panel === 'settings' && settings" class="panel" @submit="saveSettings">
      <h2>Settings</h2>
      <p class="status-line">{{ statusText() }}</p>
      <p v-if="state?.dock.message" class="hint">{{ state.dock.message }}</p>
      <label>Mailbox URL
        <input name="api_url" :value="settings.api_url" placeholder="https://desklist.example.workers.dev" autocomplete="off" />
      </label>
      <label>Widget key
        <input v-model="keyDraft" type="password" autocomplete="off" placeholder="Paste key — stored in the OS credential store" />
      </label>
      <p class="hint" v-if="state?.key_hint">Saved · ••••{{ state.key_hint }}</p>
      <button v-if="state?.key_hint" class="ghost" type="button" @click="act('clear_widget_key')">Clear key</button>
      <label>Poll every (seconds)
        <input name="poll_interval_secs" type="number" min="15" max="3600" :value="settings.poll_interval_secs" />
      </label>
      <div class="row">
        <label>Edge
          <select name="edge">
            <option value="right" :selected="settings.edge === 'right'">Right</option>
            <option value="left" :selected="settings.edge === 'left'">Left</option>
          </select>
        </label>
        <label>Tomorrow snooze (MYT)
          <input name="tomorrow_hour" type="number" min="0" max="23" :value="settings.tomorrow_hour" />
        </label>
      </div>
      <label>Display
        <select name="monitor_id">
          <option value="">Primary</option>
          <option v-for="monitor in state?.monitors ?? []" :key="monitor.id" :value="monitor.id" :selected="settings.monitor_id === monitor.id">
            {{ monitor.label }}{{ monitor.primary ? " (primary)" : "" }}
          </option>
        </select>
      </label>
      <label><span><input name="autostart" type="checkbox" :checked="settings.autostart" /> Start with Windows</span></label>
      <label><span><input name="toasts_paused" type="checkbox" :checked="settings.toasts_paused" /> Pause toasts</span></label>
      <label><span><input name="force_overlay" type="checkbox" :checked="settings.force_overlay" /> Force overlay (do not reserve the work area)</span></label>
      <div class="actions">
        <button class="primary" type="submit">Save</button>
        <button class="ghost" type="button" @click="panel = 'list'">Close</button>
      </div>
    </form>

    <form v-else-if="panel === 'edit'" class="panel" @submit.prevent="saveDraft">
      <h2>{{ editing ? "Edit" : "Add" }}</h2>
      <label>Title
        <input v-model="draft.title" required />
      </label>
      <label>Notes
        <textarea v-model="draft.notes" />
      </label>
      <div class="row">
        <label>Due (MYT)
          <input v-model="draft.due" type="datetime-local" />
        </label>
        <label>Remind (MYT)
          <input v-model="draft.remind" type="datetime-local" />
        </label>
      </div>
      <label>Priority
        <select v-model="draft.priority">
          <option value="high">High</option>
          <option value="normal">Normal</option>
          <option value="low">Low</option>
        </select>
      </label>
      <div v-if="editing" class="readonly">
        <div>{{ draft.source }}</div>
        <div>“{{ draft.asked }}”</div>
      </div>
      <p v-if="error" class="banner">{{ error }}</p>
      <div class="actions">
        <button class="primary" type="submit">Save</button>
        <button class="ghost" type="button" @click="panel = 'list'">Cancel</button>
      </div>
    </form>

    <template v-else>
      <div v-if="bots.length > 2" class="filters">
        <button v-for="name in bots" :key="name" type="button" class="chip" :class="{ on: bot === name }" @click="bot = name">
          {{ name }}
        </button>
      </div>
      <div v-if="groups.length === 0" class="empty">
        <strong>Nothing in the list.</strong>
        Ask Yello to compile, or add one here.
      </div>
      <div v-else class="list">
        <section v-for="group in groups" :key="group.id" class="group" :class="group.id">
          <h2>{{ group.label }}</h2>
          <article v-for="item in group.items" :key="item.id" class="item" :class="item.priority">
            <button class="check" type="button" :aria-label="`Mark ${item.title} done`" @click="act('complete_item', { id: item.id })" />
            <div class="title">{{ item.title }}</div>
            <button class="menu" type="button" :aria-label="`Actions for ${item.title}`" @click="menuFor = menuFor === item.id ? null : item.id">⋯</button>
            <div class="meta">
              <span class="bot">{{ item.source_bot }}</span>
              <span v-if="item.due_at"> · due {{ formatMyt(item.due_at) }}</span>
              <span v-else-if="item.remind_at"> · remind {{ formatMyt(item.remind_at) }}</span>
            </div>
            <div class="ask">“{{ item.asked_in_chat }}”</div>
            <div v-if="item.pending" class="pending">Not synced yet</div>
            <div v-if="item.pending_error" class="pending">{{ item.pending_error }}</div>
            <div v-if="menuFor === item.id" class="popover">
              <button type="button" @click="act('snooze_item', { id: item.id, preset: '15m' })">Snooze 15m</button>
              <button type="button" @click="act('snooze_item', { id: item.id, preset: '1h' })">Snooze 1h</button>
              <button type="button" @click="act('snooze_item', { id: item.id, preset: 'tomorrow' })">
                Tomorrow {{ String(settings?.tomorrow_hour ?? 9).padStart(2, "0") }}:00 MYT
              </button>
              <button type="button" @click="openEdit(item)">Edit</button>
              <button type="button" @click="act('cancel_item', { id: item.id })">Remove</button>
            </div>
          </article>
        </section>
      </div>
    </template>

    <footer class="footer">
      <span :class="state?.online ? 'ok' : 'bad'">{{ state?.online ? "Mailbox connected" : "Offline" }}</span>
      <span v-if="state?.last_sync_at">Synced {{ formatMyt(state.last_sync_at) }}</span>
    </footer>
  </div>
</template>
