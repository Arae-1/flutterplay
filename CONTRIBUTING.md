<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Contributing to flutterplay

Thank you for contributing to `flutterplay`. Read this guide before you open an issue or submit a pull request.

## Report Bugs and Request Features

- Search existing issues before opening a new one.
- Use the bug report or feature request template in `.github/ISSUE_TEMPLATE/`.
- Include your target platform (Linux desktop, Android, `flutterplayd`, or web remote), OS/distribution version, and reproduction steps.

## Development Workflow

1. Fork the repository and create a branch from `main`.
2. Make focused, clean changes. Keep each commit scoped to one logical change.
3. Follow the existing formatting and license header conventions (`SPDX-License-Identifier: GPL-3.0-or-later`).
4. Do not commit secrets, tokens, keystores, or personal data.

## Required Verification Before Opening a Pull Request

Run the checks that apply to your changes:

- **Rust workspace**:
  ```sh
  cd rust
  cargo test --workspace
  cargo clippy --workspace --all-targets
  cargo fmt --all -- --check
  ```
- **Core/mobile boundary check** (when touching `rust/crates/`):
  ```sh
  ./tools/mobile/check-core-boundary.sh
  ```
- **Linux desktop**:
  ```sh
  cmake -S . -B build -G Ninja
  cmake --build build
  ctest --test-dir build --output-on-failure
  ```
- **Android**:
  ```sh
  cd android
  ./gradlew assembleDebug
  ./gradlew testDebugUnitTest
  ```

See [BUILDING.md](BUILDING.md) for full environment setup instructions.

## License

By contributing, you agree that your contributions are licensed under the **GPL-3.0-or-later** license. See [LICENSE](LICENSE).
