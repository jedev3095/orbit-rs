# Prototype verification

Checked in Microsoft Edge with Playwright on 31 October 2026. These checks concern the separate prototype, not native Orbit or live Roblox sessions.

- 49 functional, keyboard, layout and accessibility assertions passed.
- Five axe scans reported no WCAG A/AA violations in the add-error dialog, blue/violet/light account views and 320px layout.
- 75 foreground/background token pairs passed the specified contrast floor across the three themes. Normal text uses 4.5:1; meaningful control edges use 3:1.
- Keyboard checks cover the skip link, checkbox selection retaining focus, error-summary focus, native dialogs returning focus, and browser Back restoring the previous destination.
- List sizes 0, 1, 2, 50 and 5,000 were exercised. The table renders at most 25 rows per page.
- Reflow passed at 320 CSS pixels and with 200% text sizing. The data table has its own horizontal scroll container.
- The standalone HTML was opened from a file URL without a server; rendering and selection passed.
- Desktop, selected, narrow, empty, loading, expired, large-list, text-resize and greyscale screenshots were inspected or generated under `verification/`.

## Limits

This is not a claim of full WCAG conformance. A listening pass with an actual screen reader has not been performed. The 320px test covers the layout width corresponding to a 1280px viewport at 400% zoom; actual browser 400% zoom was not exercised separately.

axe leaves contrast review items for rows clipped outside the table's scroll viewport. Their shared foreground/background tokens are covered by the contrast calculations; the tool's incomplete results are retained in `verification/report.json` rather than suppressed.

No real account sign-in, vault operation, server connection or game launch was tested. The simulated queue uses brief demonstration steps rather than waiting the configured real-app launch interval.

## Reproduce

From the project root:

```powershell
npm --prefix ui-tests ci
npm --prefix ui-tests install --no-save --package-lock=false axe-core
node prototypes/design-guide/verify.mjs
```

The script uses the locally installed Microsoft Edge and writes screenshots, contrast ratios and scan results to the ignored `verification/` folder.
