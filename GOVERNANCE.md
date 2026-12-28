# How EdgeForager is maintained

EdgeForager is a maintainer-led project. Anyone can [open an issue](https://github.com/weijianzhg/edgeforager/issues), review a change, share a reproducible study or submit a pull request. See [Contributing](CONTRIBUTING.md) for tests and licensing. Report privacy and security concerns through the [private reporting channel](SECURITY.md#reporting-a-security-concern).

## Decisions

For a small fix, describe the problem and show the result in the pull request. For a change to data access, model costs, saved formats or research methods, explain the trade-offs and how existing users can recover. An issue is a good place to discuss that design before writing code.

Maintainers review changes against the [vision](VISION.md), [roadmap](ROADMAP.md), test results and impact on existing profiles. Keep the rationale in the issue or pull request so future contributors can revisit it. When reviewers disagree, identify the smallest example that distinguishes their proposals. The repository owner has the final decision on unresolved questions. New evidence can reopen a decision.

## Responsibility and continuity

The [repository owner](https://github.com/weijianzhg) manages repository access and delegates review or release work. Contributors interested in maintaining an area can point to prior reviews, fixes or replications and describe the scope they can support. When handing off an area, document outstanding issues, tests and release responsibilities. Transfer access through GitHub and remove permissions no longer needed. Keep credentials private.

Maintainers select a tested commit, review the generated draft and publish through [GitHub Releases](CONTRIBUTING.md#release-the-private-analyst). Published fixes get a new version. The [changelog](CHANGELOG.md) records user-visible changes and migration steps.
