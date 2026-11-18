# Accessibility and presentation

## What is implemented

| Need | Implementation |
|---|---|
| Readable text | 14 px body text, 15 px section titles; all sizes scale with the interface size |
| Larger interface | Settings → Interface size 80–200 % (also Ctrl+= / Ctrl+- / Ctrl+0); presentation mode adds 25 %. Scaling re-lays out the window (it does not crop). |
| Contrast | Light theme by default. Measured WCAG contrast ratios of the theme's text colours: secondary text 9.7:1 (light) / 9.8:1 (dark) on panels; tertiary text 6.1:1 / 6.3:1 on panels and 5.3:1 / 5.6:1 on sunken areas; error text 5.7:1 on its band; the red and blue difference colours 6.9:1 and 5.9:1 against white. All are above the 4.5:1 AA threshold. |
| Colour meaning never only by colour | every red/blue item has a text label (legend, "A brighter", "Δ > 0"); probes print the sign and class as words |
| Keyboard | Tab / Shift+Tab move between controls (standard Fluent widgets); navigation entries are focusable tabs (Space/Enter); global shortcuts for every main action (listed on the Settings screen) |
| Screen readers | navigation entries expose the tab role and selection; buttons have descriptive accessible labels ("Set centre to the image midpoint…"); metrics expose "label: value"; status lines are text with an "Error:" prefix for errors |
| No unexplained disabled controls | a disabled action is accompanied by text saying what is needed (status line, or a note such as "Available after a CDCH has been computed") |
| Clear state | every screen has a status line (spinner while working, red band for errors) |
| Recovery | invalid input is explained next to the field and never computed; damaged preferences fall back to defaults with a dismissible notice |
| Small windows | minimum 860 × 580; the navigation compacts automatically below 1000 px; control and result columns scroll independently |

## Presentation mode (video calls)

* Nothing interactive at the top edge of the window (meeting toolbars typically appear
  there); the screen title area holds only status text.
* Navigation becomes a compact rail of large numbered buttons centred vertically, with
  **Exit** always visible at its bottom.
* Navigation can be moved to the right side when the left edge is covered.
* Esc or Ctrl+Shift+P leaves; Settings → **Restore standard layout** undoes every layout
  change.
* Optional on Windows: "Move navigation away from overlapping windows (experimental)"
  checks every 2 seconds whether other windows cover the navigation edge and moves the
  navigation to the clearer side (ADR 0010). It reads only window positions.

## Verified

* Keyboard shortcuts, navigation by accessible role/label, theme switching, scaling and
  presentation mode are exercised by the automated interface tests (`app/tests`).
* Layouts were inspected in screenshots at 900 × 600, 1360 × 860, 1920 × 1080 at 130 %,
  presentation mode and dark theme (`docs/screenshots/`).

## Not verified / known limitations

* No test with an actual screen reader (VoiceOver, NVDA, Orca) was performed.
* Tab order and Space/Enter activation of the navigation entries are implemented but not
  covered by the automated tests (the tests use accessibility actions and shortcuts).
* Contrast ratios of the Fluent widget colours (buttons, inputs) are Slint's defaults and
  were not measured.
* Drag and drop of files is not available (the Slint version used has no file-drop API);
  use Open… or command-line arguments.
* Charts are drawn shapes; their values are available through the numeric table, the
  hover probes and the exports, not through the accessibility tree.
