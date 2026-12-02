type Bucket = number[];

const buckets = new Map<string, Bucket>();

export function resetRateLimits(): void {
  buckets.clear();
}

/**
 * Sliding window of 60 seconds. `id` must already be a hash or other
 * non-secret identifier — never the raw bearer token.
 */
export function takeToken(
  id: string,
  limit: number,
  nowMs: number,
): { ok: true } | { ok: false; retryAfter: number } {
  const windowMs = 60_000;
  const fresh = (buckets.get(id) ?? []).filter((t) => nowMs - t < windowMs);
  if (fresh.length >= limit) {
    const oldest = fresh[0] ?? nowMs;
    const retryAfter = Math.max(1, Math.ceil((windowMs - (nowMs - oldest)) / 1000));
    buckets.set(id, fresh);
    return { ok: false, retryAfter };
  }
  fresh.push(nowMs);
  buckets.set(id, fresh);
  return { ok: true };
}
