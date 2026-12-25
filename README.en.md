# Plisur — secure file transfer, post-quantum by default

*The main README and the design documents are in French ([README.md](README.md)). This page is a short English
overview.*

Plisur is a file-exchange server for small organisations and their partners. It takes the opposite approach to the
managed-file-transfer products whose web front ends were breached one after another (MOVEit, GoAnywhere, Cleo,
CrushFTP): **the only thing exposed to the network is OpenSSH** (10.0 or newer, from the distribution), and Plisur's
own code runs only after authentication, confined by Landlock and seccomp.

- **Post-quantum only by default**: key exchange `mlkem768x25519-sha256` or `sntrup761x25519-sha512`.
- **Encrypted at rest for the recipient**: each file is encrypted, as it arrives, to the recipient's post-quantum `age`
  key (mode A), or already encrypted on the sender's computer (mode B); the server never holds a key that decrypts.
- **A separate courier** (`plisur-facteur`, its own UID, no network) moves deposits to recipients, writes a hash-chained
  journal and returns a signed receipt to the sender.
- **Local administration and self-check**: `plisur-admin` writes the whole OpenSSH configuration, and `verifier`
  re-reads the effective configuration every hour and closes the service if it becomes unsafe.
- Works with ordinary SFTP clients that support post-quantum key exchange (measured: OpenSSH 10, WinSCP 6.7, lftp,
  rclone 1.76, Microsoft's Win32-OpenSSH 10.4).

Website: <https://guillaume-piron-dev.github.io/plisur/en/index.html>

**Status**: stable version [0.9.1](../../releases/tag/v0.9.1), published on 2026-12-25, not externally audited. Plisur is led by a single person and written with an AI
assistant (Claude, by Anthropic); no outside human has reviewed it yet. Do not use it to protect real documents before the first audited release.
In plain deposit mode (A), an attacker already in control of the server during an upload can read that upload (threat
model, doc 03 § 4).

Server: Linux only (`.deb` for Debian 13 and Ubuntu 26.04, `.rpm` for Fedora 43, a container image for every other Linux). Clients for
Windows, Linux and macOS: Windows and Linux tried end to end (the Windows installer on a fresh Windows 11, not yet
signed), macOS built and tested by the CI on a real Mac on 2026-12-22, but nobody here has a Mac to try the application itself:
macOS fixes go to the `macos` branch and reach `main` once someone has tried them on a Mac.

**License**: AGPL-3.0-or-later. No commercial edition.

**Contributing**: see [CONTRIBUTING.md](CONTRIBUTING.md) — one command, `cargo xtask verifier`, checks everything on
Windows, Linux and macOS.
