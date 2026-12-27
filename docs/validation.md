# Independent validation

[Before and after a mandate scan](../ARCHITECTURE.md#from-mandate-to-finding) · [Current diagram](architecture.svg) · [Trust boundaries](../ARCHITECTURE.md)

## One verification team across markets

Every model-backed production scan runs the rules worker and read-only OpenClaw agents in C, including the default question, manual archive runs and negative answers. Each agent compares the original mandate, any frozen questions and the analyst’s answer with a host-prepared selection of saved observations and scores. No new market requests are made. Each evidence section over 8,000 bytes is omitted and named in the report. Agents cannot inspect the full private profile, change collection or place orders.

| Individual opinion | Effect on an otherwise eligible proposal for review |
|---|---|
| Supported | Existing checks still apply. A supported rejection remains a rejection. |
| Contradicted | Reject the proposal. For example, the answer reverses the relative returns of two stocks. |
| Insufficient evidence | Withhold review. For example, a current probability cannot establish an hourly change without an earlier observation. Invalid replies also withhold review. |

The host combines the rules and the agents’ opinions into a single verification result. One agent covers a simple mandate, including a purely numerical one. Multiple free-form questions are divided among up to three sequential agents. Every required reviewer must support the answer for an otherwise eligible review to proceed. One contradiction or failed rule is enough to block it. Missing support cannot be outvoted. The team can support a correct rejection, so its result and the host’s final decision are shown separately.

A model can misinterpret a claim or share the analyst’s biases. Check the reason and cited evidence section under **Findings → View decision report**. A research card records an assessment of the captured evidence, without guaranteeing a forecast or a trade.

## Warehouse evidence

For local live research, the host recognizes direct `agent-worker tools warehouse` calls. It parses the arguments and repeats the read-only lookup on the original point-in-time slice before disposing of B’s inputs. It never runs a shell command from the analyst or queries the current database as a fallback. C receives the cutoff and the results as historical evidence. The saved tool trace records the operation and hashes, excluding the search terms and raw results.

The host replays up to three direct calls per scan, each up to 1,024 bytes. Keep queries small, for example `series --instrument equities-public:NVDA --limit 10`. A recognized query that cannot be replayed, a warehouse section over 8,000 bytes, or an explicit missing-data action prevents an otherwise supported review. The planner can ask an open question about history before it knows which records exist. This check covers direct warehouse queries, not arbitrary shell scripts or every possible use of past data.

For Base, `series --instrument base-dex:WETH-USDC --limit 5` shows the midpoint, block and quoted net USDC after modeled gas for each size and route. Older observations with an empty midpoint can recover the price from the saved calculation without changing the original record. These are historical quotes, not fills.

## Automatic mandate checks

A custom research question triggers an independent OpenClaw planning session in C before the analyst in B starts. This applies to scheduled model-backed research and manual production scans, including archive runs. The planner reads the question and proposes up to 12 checks. It can ask a plain-language question for any topic, use a numerical rule below when it fits, or flag a requirement as unsupported. The team assesses free-form questions directly. They never count as passing calculations. If the proposed price, divergence or net-edge minimum is a positive number missing from the mandate, the host turns that check into a question for an agent. The host freezes the rules, closes that session and gives B its own workspace. After B responds, a fresh C worker and the host independently score the same saved observations.

For example, write “Compare NVDA to the SPY benchmark. Require at least 1.5 percentage points of divergence and two distinct news sources.” Open **Findings → View decision report** to inspect the frozen rules, measured values, planner session and final decision. A 2% move against 0.5% clears the divergence test. One qualifying feed leaves the source requirement unresolved.

| Check | Evidence required |
|---|---|
| Price move | A positive price no more than an hour old and an absolute percentage move meeting the minimum. |
| Benchmark difference | Fresh USD returns for the named stock and SPY, QQQ, DIA or IWM on the same UTC day, at most five minutes apart. The threshold is in absolute percentage points. |
| News coverage | Direct feed hosts with distinct screened headlines naming the stock, published on the quote’s UTC day by quote time and seen by capture. Shared titles, aggregators and undated items cannot supply extra confirmations. |
| Base net edge | Recompute the best WETH/USDC route at the selected size from the raw quotes. Require positive net basis points after modeled costs and the specified minimum. |
| Polymarket books | Match the event ID and require fresh two-sided books for both outcomes of each captured market. |

A failed measured threshold vetoes a proposed `REVIEW`. Missing observations, unsupported conditions and invalid plans block a review with `INSUFFICIENT_EVIDENCE`. An infrastructure failure stops the scan. The planner cannot promote a rejection, waive existing checks, fetch extra data, change a schedule or send an alert. A dedicated live Base review still needs the historical test below.

Different feeds may repeat one story. When the mandate asks for independent reporting, the team records that headline metadata cannot prove it. The host also checks for explicit independence language and common source counts for a single stock. Other natural-language conditions can be missed or misinterpreted. Check the recorded rules before relying on the result. A pass applies only to those tests. It does not establish causation or verify every sentence in B’s explanation.

The extra session uses the same selected model route as B and can increase runtime and hosted usage. The local card records the plan hash, session metadata, structured rules and measurements. The public collector receives no new private fields. The default general question, diagnostics and price-only or provider-only jobs do not start this planner.

## Ask a question or reuse a proposal

[![Validation of a recorded Base hypothesis with the local validator and a separate worker](validation.png)](validation.png)

Open [Findings](http://127.0.0.1:18895/#/findings) and select **Test this finding against historical data** on a Base WETH/USDC card or its decision report. If the finding has a saved test, the form reuses its rule and dates. Otherwise it checks positive gaps at the recorded size after 60 seconds, using the 30 days before the observation. The test compares each historical opportunity with a later quote on its own route.

In **Findings → Saved reports**, the same button beside a study replay reuses the study rule and its reserved dates. If the study had no reserved period, the test starts at the end of the study. A study with a reserved period also submits proposals automatically.

Review the rule and UTC dates. To change the criteria for this run, expand **Validation mandate**. **Save mandate** also changes the defaults for future studies and live Base reviews. Select **Run historical test** to start. Open **Validation history** in the same window to review results.

To ask a different question, select **Use a question instead**. A local OpenClaw agent in OpenShell C turns your question into a test and explains what could make the result misleading. Inspect the frozen rule to check that it captures your intent. Saved rules and the recorded example bypass model interpretation. A fresh OpenShell C scores the test.

```bash
./edgeforager validate \
  --question 'Do positive 0.07 WETH gaps on Base stay positive after 60 seconds without a news filter?' \
  --holdout-from 2026-11-20T13:00:00Z --as-of 2026-12-18T13:01:00Z
```

To reproduce the single bundled observation without a model or gateway, run the explicit host-only diagnostic.

```bash
./edgeforager validate --offline --idea config/ideas/small-gap.json \
  --holdout-from 2026-12-05T00:45:00Z --as-of 2026-12-05T00:47:00Z
```

The bundled sample has no prior baseline. Inspect `report.diagnostics.last_match` for the recorded follow-up. The status is `INSUFFICIENT_EVIDENCE`. An adjacent complete dex-lab archive supplies additional baseline quotes. Omit `--offline` for the sandbox check. A numeric `--probability` from 0 to 1 is optional with `--idea`. Use `--mandate` with a complete [example JSON](../config/validation-example.json) to override the private defaults for one command.

## What passes

The only historical market verifier is Base WETH/USDC across Uniswap and PancakeSwap. It asks whether the same quote opportunity would still clear costs at a later observation. There are no fills, perps, carry estimates, or historical depth books. Hyperliquid and Polymarket mandates, a positive daily volume floor, a size below the required quoted size or a horizon outside the selected range block qualification. The minimum quoted size is a liquidity proxy. It cannot establish daily volume.

1. **Freeze the test.** Fix the venue, size, minimum initial spread, optional literal news terms, horizon, forecast, mandate and window before loading outcomes. Windows include the start and exclude the end. News uses the last eligible revision already seen and published. A follow-up never initiates a signal.
2. **Identify dislocations.** Calculate the best net spread at the proposed size. A zero minimum requires a strictly positive spread. Use at least 30 earlier scheduled observations already visible within the trailing 30 or 90 days. Require absolute sample Z of at least 2. A constant or missing baseline cannot qualify. Skip overlapping measurement windows.
3. **Measure the base rate.** Match the first later block at or after the horizon and after the signal was seen. Allow up to 10% lateness capped at 15 seconds. Keep the original pools and size. Default to at least ten outcomes and require every qualifying signal to have a follow-up. A missing observation has no return. A hit requires net bps strictly above the invalidation floor. Balanced and high-hit mandates require 50% and 65% hits respectively. Asymmetric requires both wins and losses and a mean positive payoff at least five times the absolute mean loss.
4. **Charge friction once.** The two pool quotes already include fees and size impact. Subtract [estimated two-leg gas](base-calibration.md#calibration-and-limits) and an adjustable extra slippage allowance, initially 1 bp of buy notional. Require positive mean net and mean spread before gas and slippage of at least 2–3 times those incremental costs. A live Base candidate must also clear the current dislocation and net floor, using the configured initial edge minimum and a 60-second test over the preceding 30 days. A failed or unavailable check blocks a review.
5. **Interpret cautiously.** The mean is a sample estimate of net USDC per later quote. Drawdown uses cumulative USDC from zero, and the unannualized Sharpe uses mean net bps divided by sample deviation with a zero benchmark. Undefined metrics remain null. A Brier score requires an explicit probability of exceeding the floor and an observed outcome. It is the average squared probability error for that event.

A historical pass is exploratory. A person may already have inspected the selected period or tried other hypotheses on it. Repeated selection can overfit a holdout, as discussed by [Bailey and colleagues](https://www.davidhbailey.com/dhbpapers/backtest-prob.pdf). Only observations after registration contribute to forward results.

## What the recorded data showed

The four-week archive used for [Base calibration](base-calibration.md) contained 2,689 scheduled quotes from 20 November 2026 at 13:00 UTC through 18 December at 13:00 UTC. It had already been examined. A local validator session proposed the 0.07 WETH, positive initial spread, 60-second rule above. The clean worker and host agreed on the following results with the default mandate.

| Initial filter | Initial matches | Passed dislocation | Positive after 60s | Mean after extra slippage |
|---|---:|---:|---:|---:|
| 0.07 WETH, positive | 14 | 9 | 0 of 9 | −0.1014 USDC |
| 0.07 WETH, ≥0.5 bps | 6 | 6 | 0 of 6 | −0.1257 USDC |
| 0.70 WETH, positive | 0 | 0 | Unknown | Unknown |

All three fall below ten outcomes. No forecast probability was supplied for these runs. The six-observation subset overlaps the first test.

| UTC | Block | Buy → sell | Z | Initial net | Same route at 60s | After extra 1 bp at 60s |
|---|---:|---|---:|---:|---:|---:|
| 27 Nov 18:00 | 63,060,125 | PancakeSwap → Uniswap | 7.10 | +0.012585 | −0.036912 | −0.048597 |
| 3 Dec 12:15 | 65,548,625 | Uniswap → PancakeSwap | 9.56 | +0.024859 | −0.290551 | −0.300665 |
| 5 Dec 00:45 | 66,205,625 | PancakeSwap → Uniswap | 5.08 | +0.058577 | −0.120816 | −0.130591 |

All amounts are USDC. The 5 December quote scored 89.5 in the earlier calibration. The new test shows the poor base rate alongside that initial score. Setting a one-day minimum instead would return `OUTSIDE_MANDATE` for every one-minute rule.

## Storage and follow-up

The local dashboard uses authenticated same-origin POSTs to `/api/validation` and `/api/validation/mandate`. GET `/api/validation` returns defaults and up to 50 recently updated records. Explicit validation jobs run independently of scheduled research. They use saved observations without starting a watcher or requesting quotes. Questions use the configured local model only. A trusted operator endpoint may itself log or forward prompts.

The private defaults are in `validation.json`. Records under `state/validations` include questions, normalized tests, hashes, checks and up to 30 example signals. These persist separately from public snapshot retention. On subsequent dedicated Base collections, the host checks for due 24-hour, 7-day and 30-day windows for sandboxed tests. It measures all new matching signals since registration at the original horizon. Each checkpoint uses retained evidence before that deadline and is written once. Short retention, paused collection and sparse sampling can leave gaps. Keep enough history for the baseline plus the forward window. No automatic trading, rule promotion or model training occurs.
