<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
## Summary

Describe the changes in this pull request and why they are needed.

## Affected Components

- [ ] Linux Desktop (`src/`, `rust/`)
- [ ] Android App (`android/`, `rust/`)
- [ ] Headless Server / Web Remote (`flutterplayd`, `remote/`)
- [ ] Documentation / Packaging

## Verification

Check the items you ran locally after your final edit:

- [ ] `cargo test --workspace` (in `rust/`)
- [ ] `./tools/mobile/check-core-boundary.sh`
- [ ] `cmake --build build && ctest --test-dir build --output-on-failure`
- [ ] `./gradlew assembleDebug` (in `android/`)

## Checklist

- [ ] Changes follow the project code style and include `SPDX-License-Identifier: GPL-3.0-or-later` on new files
- [ ] No secrets, keystores, or personal data are included
- [ ] Documentation is updated if behavior or build steps changed
