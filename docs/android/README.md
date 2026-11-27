<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Android documents

Files:

| File | Content |
|---|---|
| [ANDROID_DESIGN.md](ANDROID_DESIGN.md) | Product and UX design: scope of version 1, navigation, every screen, colours, numbers in dp. Start here |
| [ANDROID_ARCHITECTURE.md](ANDROID_ARCHITECTURE.md) | Technical decisions, verified versions, Compose component names, build, service, security, and the milestone list |
| [../../MOBILE_TESTING.md](../../MOBILE_TESTING.md) | Test tools, the emulator, the fake server, and wireless debugging on a Pixel |
| `images/` | PNG renders of the screens in light mode. `images/dark/` has the dark mode renders |
| `mockup/flutterplay-android-mockup.html` | The mockup as one HTML file. Open it in a browser. The page needs no network except for the font Roboto Flex |

Where to start:

1. Read `ANDROID_DESIGN.md`. Compare it with the images.
2. Read `ANDROID_ARCHITECTURE.md`, sections 1 to 3 and section 12 (the milestones).
3. Read `RUST_PLAN.md` (sections 4.2, 4.3, 8, 9) and `STATE.md` at the root of the repository.
4. Do milestone A0 of `ANDROID_ARCHITECTURE.md`.

Rule: build only on the remote builder. See `ANDROID_ARCHITECTURE.md`, section 10.
