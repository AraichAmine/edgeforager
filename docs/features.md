# Features and dashboard

[README](../README.md) · [Installation](getting-started.md) · [FAQ](faq.md)

The [starter mandate](operations.md#prediction-market-price-alerts) tracks Polymarket and Kalshi. Choose **Start research** and look under **Alerts** for the baseline and subsequent price changes. To customize it, select the watch in **Mandates → Instructions** or **Mandates → Data feeds**.

For a separate research question, suppose you want to know whether a move in AMD is part of a wider shift in technology stocks. Give the analyst that question privately, choose AMD and a benchmark for the public scan, then open the saved comparison to check whether the quotes were close enough in time.

Run `./edgeforager dashboard` if the dashboard is not already running. Open [the local dashboard](http://127.0.0.1:18895/) or [forward it over SSH](getting-started.md#ec2-over-ssh).

[![A saved finding with the analyst’s reasoning and evidence on the local dashboard](dashboard.png)](dashboard.png)

[Mobile view](dashboard-mobile.png) · [Collection settings](collection.png) · [Public market data](sources.md) · [Example reports](reports/README.md)

## Choose what to collect

Open **Mandates** and select a research mandate or choose **+ New mandate**. Each mandate has three tabs.

| Tab | What you control |
| --- | --- |
| [Instructions](screenshots/mandate-instructions.png) | Name the mandate and describe what the analyst should investigate. Review [suggested feeds](operations.md#plan-from-a-private-question) before saving any public terms. |
| [Data feeds](collection.png) | Search the catalog, browse by topic or filter to **Data providers**. Open **Selected** to review your choices. Check the public request preview, then select **Save feeds**. |
| Scan schedule | Switching mandates highlights the saved preset, such as [10 minutes](screenshots/mandate-schedule.png) or [15 minutes](screenshots/mandate-schedule-15.png). You can also enter exact intervals in seconds. **Save schedule** leaves pending feed edits untouched. |

For the AMD example, choose **Stocks & ETFs**, enter `AMD` and add **Market benchmark**. Select QQQ, SPY, DIA or IWM. To include economic data, open **FRED** and [configure an action](screenshots/mandate-provider.png). Providers see public inputs, IP address and timing.

For prediction markets, **Event prices** tracks Polymarket events alongside other feeds. **Price alerts** uses a dedicated Polymarket and Kalshi mandate. Open **How alerts work** to see the fixed thresholds. **Switch feeds** lets you edit a regular watch. Use **Reset** before saving to undo the switch.

New mandates start paused. You can [choose data providers](sources.md#schedule-a-provider) during creation. Check the schedule and feeds before choosing **Enable mandate**. Pausing or deleting a mandate preserves its saved findings.

**Profile settings** contains working hours, alerts and [provider access](sources.md#choose-data-providers). These apply across mandates, as do the portfolio, model and history retention.

## Run a live scan

With a local model configured, select **Start research** in **Findings**. Open **Activity** to check progress and see the latest result for each enabled mandate. **Pause research** lets the current task finish. **Stop** requests cancellation. [Restart research](getting-started.md#research-controls) starts a new scan with the saved settings.

Public collection can continue while the model works. Mandates with identical public requests share a snapshot and receive separate analyses. The local model reviews them in turn. Check the [collection schedule](operations.md#collection-during-analysis) if new quotes arrive faster than research cards.

For command-line use, run these from the checkout after [local setup](getting-started.md#local-inference). For hosted scans, follow the [Bedrock instructions](getting-started.md#amazon-bedrock) for model selection, region and charges. Hosted prompts and tool results can contain private data.

| Command | Result |
|---|---|
| `./edgeforager collect --dry-run` | Inspect the public request plan without contacting providers |
| `./edgeforager collect` | Save one public snapshot without running the analyst |
| `./edgeforager run --live` | Collect and analyze one snapshot |
| `./edgeforager run --asset-class crypto --live` | Run a dedicated Base scan |
| `./edgeforager watch --dry-run` | Preview public plans for enabled mandates without contacting providers |
| `./edgeforager watch --cycles 5` | Monitor enabled mandates for five cycles |
| `./edgeforager dashboard --terminal` | Read ranked findings over SSH |

The single-plan commands `collection`, `collect` and `run` start from the first mandate. So does `watch` with an explicit `--asset-class`. See [collection controls](getting-started.md#collection-controls) for filters and overrides.

## Check research activity

**Activity → Agent map** shows which collectors, research agents and market checks are working. Open a branch for details or choose **Working only** to hide idle roles. The map refreshes about every two seconds while the dashboard is visible. A short task can finish between updates. If the connection drops, the map hides until a fresh update arrives.

![Simulated activity showing Agent 2 working while the collector fetches quotes and the analyst checks a separate mandate](agent-map.png)

In a [multi-agent study](research-vault.md#start-a-study), agents take turns within each round. **Done** means the agent posted its contribution for this round. The reviewer takes a separate turn after the last round when time allows. Helper numbers identify local model requests within a lead’s turn. The map shows no prompts or responses. Completed studies appear under **Findings → Saved reports**.

**Activity → Latest checks** lists each enabled mandate once, most recent check first. The scan interval is the configured frequency. Collection, model availability and working hours can affect when the next check finishes. Check and collection times use your browser’s local time. Working hours follow the research host’s clock.

- **View decision** opens the report for that check. The row explains alert delivery when a matching record is available.
- **Waiting for market** means fresh quotes are needed. **Previous decision** opens the last saved decision with fresh quotes when available.
- For missing prices or failed checks, look for affected symbols, repeated failures and any retry time. Check **Mandates → Data feeds** if a source keeps failing.
- Expand **Technical details** for watch cycles, automatic research, host resources, the selected model and the model catalog.

## Read the evidence

- **Findings → Ranked findings** shows the latest decision for each enabled mandate at its current revision. When no current decisions are available, **All mandates** shows the [latest saved review](screenshots/latest-saved-review.png) separately, if one exists. It may come from an earlier configuration or a replay. Filter by **Research mandate** to see more decisions. Open **View decision report** for the saved snapshot, the analyst’s reasoning, independent checks and any later paper outcome.
- **Findings → For review** keeps every `REVIEW` decision, newest first, including historical replays. The same market can appear more than once. **Observed** dates the quote and **Decision** dates the review, when recorded. **Review priority** rounds the ranking to a whole number. Expand **Evidence and checks** for its original value and scoring method. The ranking does not predict returns.
- **Findings → Saved reports** lists saved decisions and completed studies. Each report stays tied to the original observation. Expand the timeline to inspect the evidence and any gaps. Reports can contain private research text.

For the AMD example, [check the timestamps](operations.md#reading-recorded-comparisons). A tech benchmark comparison requires USD returns from the same UTC day, recorded no more than five minutes apart. A missing comparison can mean the observations did not line up.

## Test a finding against historical data

On a Base WETH/USDC finding, select **Test this finding against historical data**. The same button appears in its decision report and beside replay rules in saved studies. Review the proposed test and dates, then select **Run historical test**. Close the window to return to the finding. Reopen it and expand **Validation history** to see previous results.

The test uses saved Uniswap and PancakeSwap quotes. For example, did price gaps at the recorded size still cover costs one minute later? You can select **Use a question instead** to ask about a different rule. See [validation examples and limits](validation.md).

Run `./edgeforager swarm --register` to inspect [research history and coverage](research-vault.md#research-register-and-experiment-selection). Automatic studies wait until an eligible question has enough evidence.

## Get alerts

On Linux, [Polymarket and Kalshi movement alerts](operations.md#prediction-market-price-alerts) track changes between consecutive YES trade price observations. View qualifying moves with venue details in the dashboard. The starter enables **Include related news** for a dated headline and article link when a match is available.

[Pair a Telegram bot](telegram.md) to receive qualifying findings in a private chat. In **Profile settings → Alerts**, choose immediate delivery, a daily digest or muted alerts. Choose **Send a private reminder only** to omit market details and counts. The dashboard works without Telegram.
