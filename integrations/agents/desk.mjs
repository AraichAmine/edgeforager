// Shared by the OpenClaw plugin and Pi extension. No model-supplied routes,
// executable names, profile paths, permissions or state-changing operations.
import { createHash } from "node:crypto";
import { spawn } from "node:child_process";
import { isAbsolute } from "node:path";

export function desk(binary, profile, host, session) {
  if (!isAbsolute(binary) || !isAbsolute(profile) || !session)
    throw Error(
      "Set absolute EdgeForager binary and profile paths and use a private session.",
    );
  const scope = createHash("sha256")
    .update(JSON.stringify([host, session]))
    .digest("hex");
  return (command) =>
    new Promise((resolve, reject) => {
      const proc = spawn(binary, ["mandates", "agent"], {
        env: {
          ...Object.fromEntries(
            [
              "PATH",
              "HOME",
              "USER",
              "LOGNAME",
              "LANG",
              "TMPDIR",
              "XDG_CONFIG_HOME",
              "XDG_RUNTIME_DIR",
              "XDG_DATA_HOME",
              "OPENSHELL_GATEWAY_ENDPOINT",
              "EDGEFORAGER_ROOT",
            ]
              .filter((k) => process.env[k])
              .map((k) => [k, process.env[k]]),
          ),
          EDGEFORAGER_HOME: profile,
        },
        timeout: command.action === "once" ? 180000 : 15000,
      });
      proc.stdout.setEncoding("utf8");
      proc.stderr.setEncoding("utf8");
      let out = "",
        error = "";
      proc.stdout.on("data", (b) => (out += b));
      proc.stderr.on("data", (b) => (error += b));
      proc.on("error", reject);
      proc.stdin.on("error", reject);
      proc.on("close", (code) => {
        if (code !== 0)
          return reject(
            Error(error.trim().slice(-500) || "EdgeForager did not complete."),
          );
        try {
          resolve(JSON.parse(out));
        } catch {
          reject(Error("Invalid EdgeForager response."));
        }
      });
      proc.stdin.end(JSON.stringify({ scope, command }));
    });
}

const text = { type: "string" };
const strings = { type: "array", items: text };
const result = (obj) => ({
  content: [{ type: "text", text: JSON.stringify(obj) }],
  details: obj,
});
export function tools(call) {
  return [
    {
      name: "edgeforager_preview",
      label: "Preview research mandate",
      description:
        "Draft an EdgeForager market watch, no activation. For a stock trailing an ETF by N percentage points use source yahoo, stocks [ticker], benchmark and trails_bps = N times 100. Show actual sources, cadence, threshold, limitations and the exact /ef command. Only the user can run that command.",
      parameters: {
        type: "object",
        additionalProperties: false,
        required: ["name", "source", "interval_seconds"],
        properties: {
          name: { type: "string", description: "Short unique mandate title" },
          interval_seconds: { type: "integer", minimum: 60, maximum: 86400 },
          source: {
            type: "string",
            enum: ["yahoo", "prediction_prices", "market_insights"],
          },
          stocks: strings,
          commodities: strings,
          benchmark: { type: "string", enum: ["QQQ", "SPY", "IWM", "DIA"] },
          trails_bps: {
            type: "integer",
            minimum: 1,
            maximum: 10000,
            description:
              "Exact relative underperformance, basis points. Only for one US stock vs benchmark.",
          },
          fred: strings,
          rss: strings,
          news: {
            type: "boolean",
            description: "Only for Polymarket and Kalshi",
          },
          question: text,
          method: text,
          invalidation: text,
        },
      },
      async execute(_id, input) {
        const {
          name,
          interval_seconds,
          source,
          stocks = [],
          commodities = [],
          benchmark,
          trails_bps,
          fred = [],
          rss = [],
          news,
        } = input;
        const prediction = source === "prediction_prices";
        if (
          prediction &&
          (stocks.length ||
            commodities.length ||
            benchmark ||
            fred.length ||
            rss.length ||
            trails_bps ||
            interval_seconds < 600)
        )
          throw Error(
            "Prediction prices use fixed rules for both venues, minimum 600 seconds.",
          );
        if (!["yahoo", "prediction_prices", "market_insights"].includes(source))
          throw Error("Unsupported source.");
        if (!prediction && news !== undefined)
          throw Error("Use RSS IDs for quotes.");
        const feeds = prediction
          ? { kind: "price_alerts", news: news ?? false }
          : {
              kind: "quotes",
              stocks,
              commodities,
              benchmark,
              fred,
              rss,
              market_insights: source === "market_insights",
            };
        const draft = { name, interval_seconds, feeds, trails_bps };
        if (trails_bps !== undefined) {
          draft.question = `Does ${stocks[0]} trail ${benchmark} by at least ${trails_bps / 100} percentage point${trails_bps === 100 ? "" : "s"}?`;
          draft.method =
            "Compare percentage returns since the previous regular close. Alert on entry and rearm after recovery.";
          draft.invalidation =
            "Withhold on closed markets, stale prices or mismatched quote times.";
        } else if (prediction) {
          draft.question =
            "Which Polymarket and Kalshi contracts passed the price and depth checks?";
          draft.method = "Use the built-in price movement and liquidity rules.";
          draft.invalidation = "Skip stale or thin books.";
        } else {
          for (const k of ["question", "method", "invalidation"]) {
            if (!input[k])
              throw Error(
                "Include a question, method and invalidation for analyst research.",
              );
            draft[k] = input[k];
          }
        }
        const p = await call({ action: "preview", draft });
        return result({
          state: "preview",
          draft: p.draft,
          notes: p.notes,
          review: "/ef review",
          start: "/ef start " + p.code,
          savePaused: "/ef save " + p.code,
          once: trails_bps ? "/ef once " + p.code : undefined,
          expires:
            "10 minutes. Uses existing profile hours and notification settings. Alerts return to this conversation.",
        });
      },
    },
    {
      name: "edgeforager_status",
      label: "Research status",
      description:
        "Read the current conversation watch, last check and evidence behind its last alert. EdgeForager delivers the alert on a qualifying scheduled check. Use last_alert for the original figures. To pause tell the user to type /ef pause.",
      parameters: {
        type: "object",
        properties: {},
        additionalProperties: false,
      },
      async execute() {
        return result(await call({ action: "status" }));
      },
    },
  ];
}

function duration(s) {
  if (s === 3600) return "hour";
  if (s === 60) return "minute";
  return s % 60 ? `${s} seconds` : `${s / 60} minutes`;
}
function iso(seconds) {
  return new Date(seconds * 1000).toISOString().replace(".000Z", "Z");
}
function reading(c) {
  return [
    `Yahoo Finance · change since the previous regular close`,
    `${c.stock} ${c.stock_pct}% at ${iso(c.stock_time)}`,
    `${c.benchmark} ${c.benchmark_pct}% at ${iso(c.benchmark_time)}`,
    `Gap ${c.gap_pp} percentage point${Math.abs(c.gap_pp) === 1 ? "" : "s"}. ${c.hit ? "Reached" : "Below"} the ${c.trails_bps / 100}-point underperformance threshold.`,
  ].join("\n");
}
export async function control(call, args = "") {
  const match = /^(status|review|pause|(?:once|start|save) [a-f0-9]{10})$/.exec(
    args.trim() || "status",
  );
  if (!match)
    return "Use /ef review, /ef once CODE, /ef start CODE, /ef save CODE, /ef status or /ef pause.";
  const [action, code] = match[1].split(" ");
  const value = await call({ action, code });
  if (value.draft) {
    const {
      name,
      question,
      method,
      invalidation,
      interval_seconds: seconds,
    } = value.draft;
    return [
      name,
      question,
      method,
      invalidation,
      `Check every ${duration(seconds)}. Send alerts here. Existing profile hours and notifications still apply.`,
      ...value.notes,
      `Type /ef start ${value.code} to enable or /ef save ${value.code} to save paused.`,
    ].join("\n");
  }
  if (value.comparison) return reading(value.comparison);
  if (value.state === "inactive")
    return "No active watch in this conversation.";
  if (value.state === "paused") return `${value.name} is paused.`;
  if (value.watcher) {
    const w = value.watcher;
    const state =
      w.mode !== "enabled"
        ? w.mode
        : w.hours.open === false
          ? "outside working hours"
          : w.watching
            ? "watching"
            : w.scheduled
              ? "scheduled"
              : "watcher stopped";
    return [
      `${value.name} · ${state} · every ${duration(value.interval_seconds)}`,
      value.last_check
        ? `Last check at ${iso(value.last_check)} · ${value.result}`
        : "Waiting for the first check.",
      value.latest ? reading(value.latest) : null,
      value.overflow
        ? "Inbox limit reached. Older alerts have been dropped."
        : null,
      "Type /ef pause to stop this watch.",
    ]
      .filter(Boolean)
      .join("\n");
  }
  return value.status || "No reading available.";
}

export function listen(call, deliver, error, interval = 5000) {
  let delivered;
  let stopped = false,
    busy = false;
  async function tick() {
    if (busy || stopped) return;
    busy = true;
    try {
      const { event } = await call({ action: "next" });
      if (event && !stopped) {
        const at = new Date(event.time * 1000).toISOString();
        if (delivered !== event.id)
          await deliver(
            `EdgeForager · ${at}\n${event.message}\nFinding ${event.id.slice(0, 12)} · /ef status`,
            event.id,
          );
        delivered = event.id;
        await call({ action: "ack", id: event.id });
      }
    } catch (e) {
      if (!stopped) error(e);
    } finally {
      busy = false;
    }
  }
  const handle = setInterval(tick, interval);
  handle.unref();
  void tick();
  return () => {
    stopped = true;
    clearInterval(handle);
  };
}
