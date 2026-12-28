# Installing with a package manager

Use this guide when a [published release](https://github.com/weijianzhg/edgeforager/releases) includes the files below. **The v0.5.0 release predates these packages.** For earlier versions use the [standalone installer](../README.md#install-and-get-started). The packages contain the same analyst binaries as the installer. They do not run setup, download models or start a service.

Choose one installation method. Stop active research before switching or upgrading. Run `type -a edgeforager` to check which command your shell will use. An older installer in your PATH can take precedence.

## Debian packages on Linux

Download `SHA256SUMS` and the matching `.deb` into a new directory. Check your architecture with `dpkg --print-architecture`. Use `amd64` for x64 and `arm64` for ARM64. The packages are built on Ubuntu 24.04. APT checks library requirements and may reject an older distribution.

Run from the download directory. Proceed only if the package is listed and passes verification.

```bash
sha256sum --check --ignore-missing SHA256SUMS
sudo apt install ./edgeforager_*_"$(dpkg --print-architecture)".deb
```

To upgrade, repeat with a newer release in a fresh directory. To remove the executable, run `sudo apt remove edgeforager`. This method doesn't add an APT repository.

## Homebrew on Apple silicon

Download `edgeforager.rb` and `SHA256SUMS` from the same release into a new directory. The formula is executable Ruby. Verify it against that release before adding it to a [local Homebrew tap](https://docs.brew.sh/Manpage#tap-new-options-userrepo).

```bash
grep '  edgeforager\.rb$' SHA256SUMS | shasum -a 256 -c -
```

After a successful check, create the tap once, then install.

```bash
brew tap-new local/edgeforager --no-git
tap="$(brew --repository local/edgeforager)"
mkdir -p "$tap/Formula"
cp edgeforager.rb "$tap/Formula/edgeforager.rb"
brew install local/edgeforager/edgeforager
brew test local/edgeforager/edgeforager
```

The formula pins the Apple silicon binary and license notices by version and checksum. To upgrade, verify the new formula, copy it over the old one and run `brew upgrade local/edgeforager/edgeforager`. To remove the executable, run `brew uninstall local/edgeforager/edgeforager`.

## First run

As your normal user, try `edgeforager demo` or follow [setup](../README.md#install-and-get-started). Live scans still require OpenShell. Use the package manager for upgrades and removal. Both methods leave your private profile in place. [Back it up](recovery.md) before moving to another machine.
