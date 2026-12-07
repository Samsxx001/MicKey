MicKey 1.4.0 verification (2026-12-07)

PASS: cargo fmt --check.
PASS: 10 Rust unit tests (shortcut state machine, config migration/roundtrip, aggregate mute state, icons).
PASS: updater validation (17 checks).
PASS: updater install/restart and rollback integration tests.
PASS: GNU x86_64 Windows release build, offline/locked.
PASS: --tray-test on the real desktop (exit 0):
  - Enumerated and read mute status from 2 active capture endpoints.
  - All-device selection survives list refresh; cancel restores saved selection.
  - Missing explicit device returns an error instead of falling back.
  - Close-to-tray, tray registration failure/recovery, taskbar fallback.
  - Simulated display-change and unwanted restore stay hidden.
  - Explicit settings restore and close-to-tray still work.

Limits:
No microphone mute states were changed during these checks. Actual audio mute/unmute
and a physical display-scale change have not been manually tested for this build.
The 1.3.2 display-scale fix is retained.
Release assets must additionally pass the GitHub Windows build and digest checks.
