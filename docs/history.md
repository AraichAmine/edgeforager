# Check a watch and review past decisions

Use these commands on the computer running EdgeForager. They read the selected profile and its saved records. They do not start a scan, contact providers or models, or send notifications. If you use several profiles, set `EDGEFORAGER_HOME` to the same directory as the watcher.

## Is the watch working?

```bash
edgeforager status
edgeforager status --json
```

Check whether the watcher is running or a timer is active, whether working hours are open and which mandates are enabled. A mandate can be enabled while the watcher is stopped. The latest check, last success, feed errors and receipt refer to the current mandate revision. After changing settings, wait for a new check. Older checks remain in the history.

- The next check time estimates the last capture plus the saved interval. Overrides, staggered starts, working hours and slow feeds can change it. An elapsed estimate alone does not establish that a watch stalled.
- The saved review count includes older decisions marked for review. It does not track what you have read.
- Model status reports whether a model is required and whether configured files are present. Use `edgeforager doctor` for connection checks.

## Why was an alert sent or withheld?

```bash
edgeforager why --last-scan
edgeforager history --scans --limit 5
edgeforager why CRWV
```

`--last-scan` explains the newest recorded mandate check, including failed checks. When several mandates share a snapshot, each has its own check. To revisit a particular snapshot, pass its ID from the watch history to `edgeforager why`. This returns the newest matching check.

For a price watch, read the number of comparable prices, large moves, thin or unavailable books and unverified trades. A first observation may only establish a baseline. Several contracts can share a delivery receipt. The totals cannot identify which individual contract a message covered. See [diagnosing missing alerts](reliability.md).

For an analyst decision, pass a symbol to inspect the newest matching card or use the exact card ID. The explanation includes recorded evidence, validation, the analyst's objection, the next check and any matching settlement. A review verdict alone does not establish delivery.

| Delivery state | What the record establishes |
| --- | --- |
| `sent` | The delivery service confirmed the send. This does not establish that someone read it. |
| `withheld` | A recorded setting or eligibility check blocked sending. |
| `queued` | An item entered a digest. Final delivery is unconfirmed. |
| `failed` | The service reported failure. |
| `unknown` | A receipt is missing, pending, inconsistent or inconclusive. Check the destination before resending. |

## What changed?

```bash
edgeforager history
edgeforager history CRWV --limit 5
edgeforager diff CRWV
```

History orders saved decisions by decision time, newest first. Repeated reviews of the same observation remain separate. The symbol filter matches the leading symbol or instrument exactly, ignoring case. Use `--mandate ID` with either history view to restrict results to one mandate from `status`. The default limit is 10 and the maximum is 100.

`edgeforager diff` starts with the latest decision. Give it a symbol or a card ID to choose the newer decision. It looks back for a different snapshot with the same instrument and matching recorded context, including mandate revision, strategy, source, venue and currency. To choose both decisions, run `edgeforager diff OLD_CARD_ID NEW_CARD_ID` with IDs copied from history. The result shows changes in evidence, estimates, verdict, analyst notes, delivery and later outcomes. A missing outcome on one side means no matching result was found. It is not a loss.

## Use the output locally

All four commands accept `--json`. History can return an empty list. A missing decision, a missing watch check or an incompatible comparison exits with an error. Unreadable or undated entries skipped in history are counted. Keep the output private. It can include mandate names, symbols and model-written research. Treat the latter as untrusted text.
