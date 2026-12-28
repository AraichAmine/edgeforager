# Roadmap

The [project vision](VISION.md#levels-of-research-autonomy) describes six levels of research autonomy. EdgeForager is at L2. It can keep watch and open an investigation. Reliable independent follow-up is the next milestone. These priorities can change as contributors report results.

## Current work

| Question | How to check progress |
| --- | --- |
| Why did the desk stay quiet? | Use [status and history](docs/history.md) to trace the last scan and distinguish missing evidence from a recorded decision. |
| Can two researchers repeat the same study? | [Preview a template](docs/mandates.md), inspect the public requests and compare saved decisions on two snapshots. |
| Can I move my work between machines? | [Restore a snapshot](docs/recovery.md) into a fresh profile and check saved findings before configuring credentials. |
| Can I install a tested build without compiling Rust? | Check the [package guide](docs/packages.md) and the files attached to each release. |

See the [changelog](CHANGELOG.md) to distinguish work in this checkout from published releases.

## Next milestone · Independent follow-up

- Record the competing explanations and the observation that would separate them. Keep disagreements visible when a reviewer withholds a finding.
- Schedule a follow-up at the next useful observation. Compare the outcome with the original forecast using only information available at the time.
- Test that process on cases with sparse data, conflicting timestamps and failed feeds. Report unresolved cases alongside successful ones.

A useful test is to repeat the [silver study](docs/reports/2026-12-21-muse-vs-inkling.md) with fresh observations and check how often the two forecasts actually disagree.

## Longer term

Compare priorities across mandates under one time and cost budget. Check for shared assumptions across studies and make changes in method reversible. The researcher keeps control of access, spending and when work stops. Trade execution remains outside the scope of EdgeForager.

[Propose a case](https://github.com/weijianzhg/edgeforager/issues/new) with a public or synthetic example, the expected result and a way to reproduce it. See [how decisions are made](GOVERNANCE.md).
