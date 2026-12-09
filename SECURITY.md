<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Security Policy

## Reporting a Vulnerability

Do not open a public GitHub issue for security vulnerabilities.

Instead, use GitHub's private vulnerability reporting ("Report a vulnerability" in the repository **Security** tab) or contact the maintainer directly.

Please include:

- A clear description of the vulnerability and affected component (Linux desktop, Android, `flutterplayd`, or `remote/`)
- Steps to reproduce or a proof of concept
- Potential impact and any suggested remediation

## Scope

Security-sensitive areas in `flutterplay` include:

- Credential storage (`QtKeychain` / `oo7` on Linux, Android keystore/preferences, `flutterplayd` secret file handling)
- The HTTP and WebSocket control API (`flutterplay-http`, `flutterplayd`, and `remote/`)
- Group listening cryptography and peer sync (`flutterplay_group_crypto`, `flutterplay_group_wire`, `flutterplay_group_sync`)
- TLS certificate verification (`rustls` / `rustls-platform-verifier`)

We will acknowledge your report as soon as possible and coordinate a fix before public disclosure.
