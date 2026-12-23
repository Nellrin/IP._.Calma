# Security

## Reporting a vulnerability

In the repository, open the Security tab and choose "Report a vulnerability". Whoever publishes the repository has to turn this option on under Settings, then Code security. Please do not open a public issue. Only the latest version receives fixes.

## What the app does

- It opens no network connections, and on Android it asks for no permissions.
- The data file and the exports are created with access for their owner only (`0600` on Linux and macOS), and the data file is written atomically.
- Imported files are treated as untrusted, with limits of 10 MB and 10 000 tasks. "Add only" (the default) truncates texts that are too long and never changes or deletes what you already have. "Replace all" swaps your tasks for those in the file. It asks for confirmation, saves a copy of your data first and changes nothing if any task in the file is unusable.

## What the app does not do

- It does not encrypt data on disk.
- The published binaries carry no publisher signature, so Windows (SmartScreen) and macOS (Gatekeeper) may show a warning. The APK is signed with your own key.
- The installers verify the SHA-256 checksum, which comes from the same place as the file. It therefore catches a damaged download and gives no protection against a compromised repository. Public repositories also provide a proof of origin, checked with `gh attestation verify <file> --repo Nellrin/calma`.

## Dependencies

`cargo audit` runs on GitHub on pushes to `main`, on pull requests and once a week, and Dependabot proposes updates. On 2026-12-23 there were no known vulnerabilities and 8 "unmaintained" warnings, including those for `chrono` and `chrono-tz` (used for dates).

The Android key (`calma.keystore`) and the `CALMA_KEYSTORE` secret must never be placed in the repository.
