# Security policy

## Reporting a security concern

Please [report a vulnerability privately on GitHub](https://github.com/weijianzhg/edgeforager/security/advisories/new). Keep sensitive details out of public issues, discussions and social posts.

Include the EdgeForager version, operating system, local or hosted model configuration, expected behaviour, observed behaviour and potential impact. Use a synthetic example. Remove tokens, dashboard URLs, holdings, private instructions and identifying data from logs or screenshots.

Our target is to acknowledge reports within five working days. We will coordinate with you on next steps, disclosure timing and any credit you would like to receive.

## Reporting ordinary bugs

For a defect with no security or privacy impact, search [existing issues](https://github.com/weijianzhg/edgeforager/issues) first. If you find no match, [open an issue](https://github.com/weijianzhg/edgeforager/issues/new) with the version, operating system, minimal steps using sample data, expected result and actual result. Leave out raw logs and private data. If you are unsure whether a bug affects security, use the private channel above.

## Supported releases

We prioritise security fixes for the latest stable release. If you see a concern in an older version, please tell us which version you used. We will assess whether the current release is affected.

## What leaves your machine

Public feeds can see symbols, search terms, IP addresses and request timing. Keep confidential context in private instructions. Your chosen model receives your research question. Hosted providers may also receive holdings, instructions and other evidence. Telegram receives alerts you enable. Protect your local research history and backups.

See the [privacy FAQ](https://github.com/weijianzhg/edgeforager/blob/v0.4.0/docs/faq.md#who-sees-my-research-question) for the v0.4.0 data flow.

## Evidence and limits

The [December 2026 isolation benchmark](https://github.com/weijianzhg/edgeforager/blob/v0.4.0/docs/isolated-privacy.md) describes a historical Python implementation under a special launcher. Its results do not establish privacy for the Rust release. No independent audit report accompanies v0.4.0.
