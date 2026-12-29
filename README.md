# EdgeForager

[![CI on main](https://github.com/weijianzhg/edgeforager/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/weijianzhg/edgeforager/actions/workflows/ci.yml?query=branch%3Amain)
[![Installer checks](https://github.com/weijianzhg/edgeforager/actions/workflows/release.yml/badge.svg)](https://github.com/weijianzhg/edgeforager/actions/workflows/release.yml)
[![Latest release](https://custom-icon-badges.demolab.com/github/v/release/weijianzhg/edgeforager?cacheSeconds=3600)](https://github.com/weijianzhg/edgeforager/releases/latest)
[![OpenSSF Baseline Level 1](https://www.bestpractices.dev/projects/18868/baseline)](https://www.bestpractices.dev/en/projects/18868/baseline-1)

**Run your own open-source market research desk.** Watch markets, investigate a move and check the evidence on your computer. EdgeForager never places trades.

[Built for the OpenClaw Challenge, Round 2](SUBMISSION-DRAFT.md)

[Try the offline demo](#try-the-offline-demo) · [Install](#install-and-get-started) · [Contribute](#contribute) · [Docs](docs/getting-started.md) · [Reports](docs/reports/README.md) · [Website](https://tunedtensor.com/edgeforager)

[![Simulated market readings flow into verified EdgeForager alerts for 22 instruments](docs/screenshots/offline-demo.png)](#try-the-offline-demo)

## Try the offline demo

Watch 22 simulated markets. Follow the lines from each price move, volume spike or changing correlation to the alert it triggered.

```bash
edgeforager demo
```

Open [the dashboard](http://127.0.0.1:18896/). After eight seconds, gold and silver jump together. Choose **Why & evidence** to see the underlying readings, the three overlapping price windows and a recorded AI explanation. The replay works without a profile, model, gateway or internet connection. Press Ctrl+C to stop.

Every launch starts on **Simulated**. With Market Insights enabled, select **Live** to view your own scans. Choose **Start research** under **Findings** in `edgeforager dashboard` to begin collecting real quotes. [How the two modes work](market-alerts/README.md)

**Trying this checkout?** Run `cargo run --locked -- demo` on Linux or Apple silicon with [Rust installed](docs/rust-install.md#ubuntu-build-tools). The first build can download dependencies.

## Install and get started

**Windows 11.** Download `edgeforager-windows.cmd` from the [latest release](https://github.com/weijianzhg/edgeforager/releases/latest) and double-click it. To build from source, extract the source ZIP and double-click `Install.cmd` in its root folder. The [experimental WSL 2 installer](docs/wsl.md) sets up Ubuntu, Docker Engine and OpenShell. Start with the model-free watch or [try Inkling 2 Mini on an RTX Spark](docs/wsl.md#try-inkling-2-mini).

Use Bash or zsh on **Linux x64, Linux ARM64 or Apple silicon**. [Check platform requirements](#native-support). If you’re upgrading from the older quote monitor, [stop it first](docs/desktop.md#upgrading-from-the-older-quote-only-dashboard).

Install the stable release in your account. The installer checks the download. Run each line separately and repeat the PATH line in new terminals.

```bash
curl -fsSL https://github.com/weijianzhg/edgeforager/releases/latest/download/install.sh | bash
export PATH="$HOME/.local/share/edgeforager:$PATH"
edgeforager setup
```

- **Use both starter watches.** Press Enter twice on a fresh profile. Market Insights checks 22 Yahoo Finance symbols every five minutes. Polymarket and Kalshi checks prediction markets every ten minutes and includes Google News. Scans can make hundreds of public requests. Both watches work without a model. Under **Mandates**, pause or enable either built-in. Choose **Make a copy** to customize one.
- **Investigate a question.** Answer `n` at the watch prompt. Pick your markets and [choose a model](docs/desktop.md#run-setup). Try asking “Did CoreWeave fall further than QQQ today?”

Live scans need a working OpenShell gateway on [Linux](docs/getting-started.md#prepare-for-analyst-scans) or [Mac](docs/macos.md#prepare-for-local-scans). On Apple silicon, install `coreutils` with Homebrew. [Check that the gateway can start a sandbox](docs/getting-started.md#check-your-setup) before your first scan.

```bash
edgeforager dashboard
```

Open [Findings](http://127.0.0.1:18895/) and select **Start research**. Keep the terminal open. The first watch records a baseline. Check **Activity → Latest checks** for progress and **Profile settings → Alerts** for later moves.

Looking for [Homebrew or Debian packages](docs/packages.md)? Use them only with releases that list those assets.

### Upgrade or uninstall

If research is running, select **Stop** in **Findings** and wait for cleanup. Press Ctrl+C in the dashboard terminal.

- **Upgrade** with `edgeforager upgrade`. If your installation doesn't recognize the command, rerun the [installer](#install-and-get-started) to install the latest stable release.
- **Uninstall** with `edgeforager uninstall`.

Both commands preserve your profile, research and models. For a package installation, use [your package manager](docs/packages.md) instead.

### Build from source

Clone this repository and enter the checkout. On [Apple silicon](docs/macos.md#install-the-analyst-from-source), prepare the worker build tools first. On [Linux](docs/rust-install.md#ubuntu-build-tools), install the Rust build tools. Run `./install.sh`, then follow the PATH, setup and dashboard instructions above.

<a id="explore-more-market-data"></a>

## What can I use it for?

- **Monitor** stock prices, prediction markets, commodities and crypto. [See how alerts work](#what-would-trigger-an-alert).
- **Investigate** a change using saved quotes, news and [34 public data sources](docs/sources.md). Open the evidence behind each finding and see what would change the conclusion.
- **Test** an idea on observations set aside for [independent checks](docs/validation.md).

**Did prediction markets forecast silver prices better than the morning trend?** In our first 28 days the market got 18 right and the trend got 17. On the 12 days we reserved for testing, both got five right. [Read the study](docs/reports/2026-12-21-muse-vs-inkling.md#what-we-tested).

**Privacy.** With a local model, private research instructions stay on your machine. Data providers can see public requests such as ticker symbols and search terms. Hosted models receive the prompts and evidence you send them. [What leaves your machine](docs/faq.md#who-sees-my-research-question)

<a id="get-involved"></a>

## Contribute

See [what changed](CHANGELOG.md), [what’s next](ROADMAP.md) and [how decisions are made](GOVERNANCE.md). You can also [share a research mandate](docs/mandates.md) with a reproducible example.

**[Pick a good first issue](https://github.com/weijianzhg/edgeforager/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22good%20first%20issue%22)** or [browse issues that need help](https://github.com/weijianzhg/edgeforager/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22help%20wanted%22). The [contributor guide](CONTRIBUTING.md) covers where to find the code, how to run tests and what to include in a pull request.

- [Report a bug or suggest a feature](https://github.com/weijianzhg/edgeforager/issues/new/choose) or [test a model or operating system](docs/compatibility-testing.md).
- [Share your setup](https://github.com/weijianzhg/edgeforager/discussions/categories/show-and-tell) or [ask a question](https://github.com/weijianzhg/edgeforager/discussions/categories/q-a). Keep private data out of public posts and [report security concerns privately](SECURITY.md).
- [Explore the project vision](VISION.md) or [meet Mo](docs/mascot.md), the scout on the dashboard.

## Watch Polymarket and Kalshi

The starter watch checks politics, elections, AI and economic contracts every ten minutes without calling a model. Review price moves, liquidity and related headlines in [Alerts](docs/operations.md#prediction-market-price-alerts). You can also receive [Telegram notifications](docs/telegram.md).

## What would trigger an alert?

Suppose a contract on a June rate cut goes from **40¢ to 47¢** on Polymarket. That’s a **17.5% relative rise**. EdgeForager compares each contract with its previous price on the same venue, then checks for at least $100 available at both the best YES ask and the best NO ask.

![Illustrative alert for a simulated June rate cut contract showing the price move, liquidity and venue rules](docs/screenshots/prediction-example.jpg)

The first scan records a baseline. [Later scans](docs/operations.md#prediction-market-price-alerts) flag moves strictly over 15% with both prices from 10¢ to below 90¢. A related story gives background. It cannot establish why the price changed.

<details>
<summary>See a stock research card and its Telegram alert</summary>

At 16:51 UTC on 22 December 2026, EdgeForager recorded CoreWeave (CRWV) at **$52.015**, down **5.19%** from the previous close. The analyst flagged the move for review. The original card shows how a momentum assumption and 10 basis points of modeled costs affected the ranking. The score measures review priority. It does not predict returns.

[![Findings flags CRWV for review at 16:51:03 UTC with a score of 89.3 out of 100 and a cost estimate of 10 basis points.](docs/screenshots/findings.png)](docs/screenshots/findings.png)

Four minutes later, the analyst sent the [Telegram alert](docs/telegram.md) below. It compares CRWV with QQQ and suggests what to check if the price drops below the **$51.70** session low. Beside it, the [dashboard](docs/desktop.md) shows the same saved quote with an example summary.

<table>
  <tr>
    <th width="38%">Live dashboard</th>
    <th width="62%">Alert received in Telegram</th>
  </tr>
  <tr>
    <td valign="top"><a href="docs/screenshots/quote.png"><img src="docs/screenshots/quote.png" alt="Live dashboard showing CRWV at $52.015, down 5.19% from the $54.86 previous close at 16:51 UTC."></a></td>
    <td valign="top"><a href="docs/screenshots/telegram-alert.jpg"><img src="docs/screenshots/telegram-alert.jpg" alt="EdgeForager alert in Telegram showing CRWV down 5.19%, 3.52 percentage points behind QQQ, and suggesting a check near the $51.70 session low."></a></td>
  </tr>
</table>

</details>

<details>
<summary>See how to limit research scans and Telegram alerts to working hours</summary>

[![Profile settings → Working hours lets you set a daily start and end time for research and automatic alerts.](docs/screenshots/working-hours.png)](docs/screenshots/working-hours.png)

</details>

## Native support

**One installation includes the private analyst, browser dashboard, OpenShell worker, offline tools and Telegram alerts.** The table describes the complete package.

| Operating system | Processor | Full package | Host requirements |
|---|---|---|---|
| Linux (Ubuntu 24.04) | Intel or AMD x64 | Supported | [Linux gateway](docs/getting-started.md#prepare-for-analyst-scans) |
| Linux (Ubuntu 24.04) | ARM64, including DGX Spark | Supported | [Linux gateway](docs/getting-started.md#prepare-for-analyst-scans) |
| macOS | Apple silicon (ARM64) | Supported | [Local Mac gateway and coreutils](docs/macos.md) |
| macOS | Intel x64 | Unsupported | No installer |
| Windows 11 via WSL 2 | ARM64 tested, x64 unverified | Experimental | [Windows installer](docs/wsl.md) |

- **Works offline** with the bundled replay data, planning tools and saved research. [34 public data sources](docs/sources.md) need network access.
- **Live scans** need a connected OpenShell gateway. Apple silicon runs the sandboxes locally without a separate Linux computer. Model-backed research also needs a [configured model](docs/private-model.md). The starter price watch needs no model.
- **Telegram** requires [pairing a bot](docs/telegram.md). Sending a test contacts Telegram. Local notifications work without a bot.
- **Background scans** run while the computer is awake and the watcher is running. The optional systemd timers and automatic spare-capacity studies require Linux.

## Commands

[Check your build](docs/getting-started.md#check-your-setup) with `edgeforager --help`. The commands below describe this checkout.

| Command | What it does |
|---|---|
| `edgeforager demo` | Explore the interactive market dashboard offline |
| `edgeforager doctor` | Check the installation and see suggested fixes |
| `edgeforager status --json` | Inspect watch activity and saved checks |
| `edgeforager why --last-scan` | [Explain the latest watch check](docs/history.md) |
| `edgeforager history CRWV` | List saved CoreWeave decisions |
| `edgeforager diff CRWV` | Compare two [research snapshots](docs/history.md) |
| `edgeforager mandates search` | Find [research templates](docs/mandates.md) to preview and install paused |
| `edgeforager backup` | [Save or recover a profile](docs/recovery.md) |
| `edgeforager watch --dry-run` | Preview enabled watches before contacting market providers |
| `edgeforager setup` | Create or edit your private profile |
| `edgeforager dashboard` | Serve the local research dashboard at [127.0.0.1:18895](http://127.0.0.1:18895/) |
| `edgeforager run` | Analyze one snapshot |
| `edgeforager watch --cycles 1` | Check all enabled mandates once |
| `edgeforager watch` | Repeat scans on the saved schedule |
| `edgeforager alerts pair --qr` | [Pair a private Telegram chat](https://tunedtensor.com/edgeforager/docs#telegram) |
| `edgeforager alerts test` | Send one test to the paired chat |

## How a market scan works

For research cards, scheduled scans and Telegram alerts, see the [private analyst guide](docs/getting-started.md#from-live-quotes-to-a-research-card). OpenClaw investigates your question using saved quotes and news. NVIDIA OpenShell separates collection, analysis and verification so the analyst cannot change the original evidence or grade its own answer.

[![The Rust host saves public data from the collector, gives OpenClaw a copy with private instructions, repeats the verifier’s checks and sends results to the local dashboard and optional Telegram alerts.](docs/market-scan.jpg)](docs/market-scan.jpg)

[Installation by environment](docs/getting-started.md) · [Features and dashboard](docs/features.md) · [Architecture](ARCHITECTURE.md) · [Example reports](docs/reports/README.md) · [Contributing](CONTRIBUTING.md) · [Apache 2.0](LICENSE) · [Third-party terms](CONTRIBUTING.md#third-party-terms)
