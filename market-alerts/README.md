# Reproducible market alerts

## Open the dashboard

Run `edgeforager demo` and open the address it prints. The offline replay covers 22 simulated markets. Each eight seconds advances the clock by five minutes. Choose **Why & evidence** to pause on a group of alerts. The same code verifies and ranks both simulated and live readings. Offline explanations were generated locally and edited for accuracy. The replay requires no setup or external service.

For real quotes, use an analyst build with Node 24 or newer. Choose one command and press Ctrl+C to stop.

```sh
# Five-minute quotes with rule summaries
edgeforager demo --live

# Add a model already serving a local chat completions endpoint
edgeforager demo --live --model MODEL_NAME --url http://127.0.0.1:18291/v1/chat/completions

# Follow the enabled state and interval of a saved quotes mandate
edgeforager demo --live --installed "Market Insights · Five-minute cross-market watch"
```

Live mode requests market symbols from Yahoo Finance. Quotes may be delayed. Keep the results private and use the simulated replay for public demos. The local server keeps the latest 24-hour snapshot in memory. The model receives qualitative observations after the numerical checks. The dashboard shows rule summaries when no model is configured or a response fails validation. Use `--port 0` for a free loopback port.

## Run the scanner separately

Use Node 24 or later. The scanner runs independently of the website and uses no npm packages. For live quotes, use the matching EdgeForager build with five-minute Yahoo history and volume support. A live run requests public symbols from Yahoo through EdgeForager. Keep snapshots local.

## Start from a mandate

From the EdgeForager checkout, preview the public feeds and run one scan.

```sh
export EDGEFORAGER_BIN="$PWD/edgeforager"
"$EDGEFORAGER_BIN" mandates preview market-insights
node market-alerts/run.mjs --mandate market-insights --out alerts.json
```

For continuous monitoring, add `--watch`. To customize the symbols or frequency, copy `mandates/market-insights.json`, edit its quote feeds and `interval_seconds`, then pass the file path to `--mandate`. This runs the template directly, independently of installed mandates. To follow an installed mandate's enabled state, choose it explicitly in the profile containing its mandates.json file.

```sh
export EDGEFORAGER_HOME="$HOME/.edgeforager"
node market-alerts/run.mjs --installed "Market Insights · Five-minute cross-market watch" --watch --out alerts.json
```

A name or ID works. Multiple mandates may coexist. Run one scanner per selected mandate with its own output path. The scanner starts immediately, then reads the current plan on each requested interval, aligned to UTC plus 15 seconds. It skips missed slots during a long run. A paused mandate writes an empty snapshot. Stopping the scanner leaves its last file. The standard EdgeForager research watch is separate. Installing a template alone does not launch this scanner.

The interval controls polling from 60 to 86400 seconds. The observations are always completed five-minute bars. This scanner uses only the quote symbols and interval. Free text, news feeds and model instructions cannot change the rules. Supported instruments are US shares using the NYSE calendar, USD crypto pairs and the seven futures in the template. Use distinct base tickers. Session tables cover 2026–28. The eight related pairs are listed in rules.ts. Other shares receive single-market checks.

## Replay or compare models

```sh
node market-alerts/run.mjs --replay alerts.json --out verified.json
node market-alerts/run.mjs --replay alerts.json --model my-local-model \
  --url http://127.0.0.1:18291/v1/chat/completions --out explained.json
node --test market-alerts/*.test.mjs
```

Save a copy before the next scan if you need that precise window. A replay needs only the version, intervalSeconds, ordered universe, end and rows. It discards all previous decisions and notes. The cutoff and bar times are UTC close indices in units of 300,000 milliseconds. Compare `alertHash` for the exact ordered alert payload including windows, values and priorities. Replays use the same rule version and saved observations. Provider delays, revisions and gaps can change fresh scans. Missing symbols appear in `missing`.

A model is optional in every mode. With `--model`, the scanner sends qualitative observations to a loopback chat-completions server, with temperature zero and a fixed seed. It publishes the numerical result first. A text filter rejects long answers, figures and some unsupported claims or advice. A rejected sentence gets one shorter retry. It cannot guarantee the correctness of prose. Without a usable response the note contains a rule summary and has no model field. Model output never controls eligibility, ordering or identity. Archive the original file to retain the exact wording.

## What qualifies in market-alerts-v1

- Retain up to 288 closes per instrument. Wait for provider time and wall time. Gaps or scheduled breaks invalidate a window. Recompute each candidate independently from its required bars. This verifies arithmetic within one source.
- Check absolute changes over 5, 15 and 60 minutes. Require 1.5% alone or 1% with a matching paired move over the same horizon or a confirmed volume or spread spike at that close.
- Check volume against 3× the mean of 12 previous positive consecutive readings. Exclude crypto volume. The spread rule needs actual bid–ask observations at 2.5× their prior average. This Yahoo history feed supplies no spreads.
- For related markets compare two adjacent hours with 12 matched five-minute returns each. Require an absolute change of at least 0.65 in Pearson correlation and a transition into or out of absolute correlation of 0.85 or higher, or a reversal between strong signs. Suppress repeats of the same transition for that pair for an hour.
- Score the largest threshold multiple (absolute price change divided by 1%, volume ratio divided by 3, spread ratio divided by 2.5 or correlation change divided by 0.65). Multiply by 10, double for corroborated price moves, round and cap at 100. This is a ranking heuristic. Recent alerts within 15 minutes come first, then age in whole hours, score and latest time.
- Merge overlapping same-direction returns, pair simultaneous related volume spikes and group repeated spikes with overlapping baselines. A group keeps the earliest constituent key within the retained day, the newest readings and highest score. Its windows preserve the evidence. A rolling day can drop an old key as its first readings expire.
