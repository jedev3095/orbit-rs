<!-- the car is undriveable mate -->

# Slint Accounts experiment results

Measured on 1 November 2026 on the local Windows PC. These are UI-only release-build measurements, not a prediction for a fully migrated application.

## Final build

| UI | Sample accounts | Median private committed MiB | Median summed working set MiB | Processes |
|---|---:|---:|---:|---:|
| slint | 18 | 9.02 | 27.61 | 1 |
| webview | 18 | 221.29 | 367.72 | 7 |
| slint | 1,000 | 9.65 | 28.20 | 1 |
| webview | 1,000 | 229.03 | 375.27 | 7 |

Three runs per renderer and dataset. Each run waits for a rendered window, settles for five seconds, then takes five samples of the entire process tree. The table is the median of the per-run medians. Both windows use 1080 × 720 logical pixels and the same fictional account fixture.

The final private-commit reduction was about 96% for both datasets. That is evidence that replacing the main WebView UI is worthwhile to investigate. It is not evidence that the complete application, with authentication windows and its other services, would use 9 MiB.

WebView measurements varied between runs. An earlier pass measured median private commits of 170.34 and 181.68 MiB, versus 8.84 and 9.55 MiB for Slint. The final pass above used the exact delivered executables after a button-width correction. Both passes show the same large difference; the precise WebView number should not be treated as a constant.

## Measurement limits

- Private bytes measure committed private memory, not resident physical RAM.
- Summed working sets can double-count shared pages. GPU allocations were not measured.
- The native list virtualises visible rows. The browser table uses pages of at most 25 rows. The dataset and available account operations match, but the widget implementations differ.
- Neither UI loads the real vault, account thumbnails, password manager, local API, or Roblox sign-in pages. Browser-based authentication would still add browser memory in a hybrid application.
- This is a steady idle measurement. Startup peaks, active typing/scrolling CPU, power consumption and long-duration growth have not been benchmarked.
- Accessibility support is compiled into Slint, but a complete native screen-reader, DPI and keyboard audit has not been performed.

## Verification

- Five pure-model unit tests passed: filter/selection independence, known-zero sorting, reversible removal, launch validation/cancellation and large-list filtering.
- Native event-loop smoke checks passed for selection, search, undo, validation, themes and simulated queue cancellation.
- Native snapshots were captured and visually checked. A separate 5,000-account render/snapshot check passed.
- The native application had no child processes in the measured runs. The WebView baseline had seven processes including its descendants.
- Main-app source, executable and user data were not migrated or replaced.

Raw samples are in the ignored `verification/memory.json`; the first pass is retained as `verification/memory-first-pass.json`. Native screenshots are in the same folder.

## Executable hashes

- `Accounts-Slint.exe`: `498d63be727cee14bd1bcc21cf9df70eba051cb35dc9261b4046987c488fdb85`
- `Accounts-WebView-Baseline.exe`: `341602807f24d49209f7fd10fb7988ce93f1ff1416af6aa610a9a367ff868263`
