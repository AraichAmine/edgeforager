// The watcher supplies only two validated public snapshots. No prompts,
// model text, contact information, mocked prices or network calls.
import { evaluate, newAlert, ruleVersion, sourceSymbol, session } from "./rules.ts";
import { describe, markets, clock } from "./ui/monitor.ts";

function evaluateScan(scan) {
  if (scan.version !== ruleVersion) throw Error("Unknown scan version");
  const rows = scan.universe.map((symbol) => {
    const market = markets.find((m) => sourceSymbol(m) === symbol);
    if (!market) throw Error("Unsupported watch symbol");
    const bars = (scan.rows.find((r) => r.id === market.id)?.bars ?? []).filter(
      (b) =>
        b.t > scan.end - 288 &&
        b.t <= scan.end &&
        ["Open", "24/7"].includes(session(market.group, b.t - 1).state),
    );
    return { id: market.id, bars };
  });
  return evaluate(rows, scan.end);
}

export function changes(before, scan) {
  const previous = evaluateScan(before);
  const current = evaluateScan(scan);
  const seen = new Set(previous.reviews.map((r) => r.key));
  const oldCloses = new Map(before.rows.map((r) => [r.id, r.bars.at(-1)?.t]));
  const fresh = current.alerts.filter((s) => {
    if (!newAlert([s], seen, scan.end)) return false;
    // Treat newly restored instruments as baselines. A moving 24h cutoff
    // or a correction to a past close must not generate a new notification.
    return (s.windows ?? [s]).some((w) =>
      [w.id, w.pair].some((id) => oldCloses.has(id) && oldCloses.get(id) < w.t),
    );
  });
  return {
    total: current.alerts.length,
    items: fresh.map((s) => {
      const [title, body] = describe(s);
      return { key: s.key, t: s.t, line: clock(s.t) + " UTC · " + title + "\n" + body.trim() };
    }),
  };
}
