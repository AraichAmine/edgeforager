import { evidenceLength, session, sourceSymbol } from "./rules.ts";

export const step = 300000;

// Yahoo timestamps name the start of a bar. Wait for the provider's last trade
// to reach its end as well as the wall clock. Keep close times in the dashboard.
export function completedBars(m, data, end) {
  if (data.symbol !== sourceSymbol(m) || !Number.isInteger(data.market_time))
    throw Error("Missing or mismatched symbol or provider time");
  const cutoff = Math.min(end, Math.floor(data.market_time / 300));
  const bars = [];
  for (const [time, p] of Object.entries(data.prices)) {
    const t = Date.parse(time) / step + 1;
    if (!Number.isInteger(t) || t <= end - 288 || t > cutoff || !Number.isFinite(p) || p <= 0) continue;
    if (!["Open", "24/7"].includes(session(m.group, t - 1).state)) continue;
    // Yahoo crypto volume has many zeroes and large aggregated changes. Do
    // not mix those figures with per-interval exchange contract/share counts.
    const size = data.volumes?.[time];
    const volume = m.group !== "Crypto" && Number.isSafeInteger(size) && size >= 0 ? size : undefined;
    bars.push({ t, p, volume });
  }
  return bars.sort((a, b) => a.t - b.t);
}

export function evidenceFor(s, rows) {
  const ids = s.pair ? [s.id, s.pair] : [s.id];
  return ids.map((id) => {
    const count = evidenceLength(s, id);
    const bars = rows
      .find((m) => m.id === id)
      .bars.filter((b) => b.t <= s.t)
      .slice(-count);
    if (bars.length !== count || bars.some((b, i) => b.t !== s.t - count + 1 + i))
      throw Error("Incomplete evidence");
    return {
      id,
      firstUTC: new Date(bars[0].t * step).toISOString(),
      lastUTC: new Date(s.t * step).toISOString(),
      prices: bars.map((b) => b.p),
      volumes: s.volume && id === s.id ? bars.map((b) => b.volume) : undefined,
      spreads: s.spread && id === s.id ? bars.map((b) => b.spread) : undefined,
    };
  });
}
