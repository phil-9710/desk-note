import type { Env, Principal } from "./types";

const SLUG = /^[a-z][a-z0-9_]{0,31}$/;

export interface KeyEntry {
  secret: string;
  principal: Principal;
}

export function loadKeys(env: Env): { keys: KeyEntry[]; misconfigured: string | null } {
  const keys: KeyEntry[] = [];
  const widget = stringBinding(env, "WIDGET_KEY");
  if (widget) keys.push({ secret: widget, principal: { kind: "widget" } });

  for (const [name, value] of Object.entries(env)) {
    if (!name.startsWith("BOT_KEY_")) continue;
    if (typeof value !== "string" || value.length === 0) continue;
    const slug = name.slice("BOT_KEY_".length).toLowerCase();
    if (slug === "manual") {
      return { keys: [], misconfigured: "BOT_KEY_MANUAL is reserved" };
    }
    if (!SLUG.test(slug)) {
      return { keys: [], misconfigured: "bot key name is not a valid slug" };
    }
    keys.push({ secret: value, principal: { kind: "bot", sourceBot: slug } });
  }

  const seen = new Set<string>();
  for (const entry of keys) {
    if (seen.has(entry.secret)) {
      return { keys: [], misconfigured: "two principals share one secret" };
    }
    seen.add(entry.secret);
  }
  if (keys.length === 0) {
    return { keys: [], misconfigured: "no keys configured" };
  }
  return { keys, misconfigured: null };
}

export function authenticate(token: string, keys: KeyEntry[]): Principal | null {
  let match: Principal | null = null;
  for (const entry of keys) {
    if (timingSafeEqual(token, entry.secret)) match = entry.principal;
  }
  return match;
}

export function bearerToken(request: Request): string | null {
  const header = request.headers.get("Authorization") ?? request.headers.get("authorization");
  if (!header) return null;
  const match = /^Bearer\s+(\S+)\s*$/i.exec(header);
  if (!match) return null;
  return match[1] ?? null;
}

export function timingSafeEqual(a: string, b: string): boolean {
  const enc = new TextEncoder();
  const ba = enc.encode(a);
  const bb = enc.encode(b);
  const len = Math.max(ba.length, bb.length);
  let diff = ba.length ^ bb.length;
  for (let i = 0; i < len; i++) {
    diff |= (ba[i] ?? 0) ^ (bb[i] ?? 0);
  }
  return diff === 0;
}

function stringBinding(env: Env, name: string): string | null {
  const value = env[name];
  return typeof value === "string" && value.length > 0 ? value : null;
}

export async function tokenHash(token: string): Promise<string> {
  const buf = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(token));
  return [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, "0")).join("");
}
