# UI source policy

Read this before changing native controls, theme styling or the UI source gate.
The core conventions are in [AGENTS.md](../../AGENTS.md); native verification
follows [native-review.md](native-review.md) and
[the UX checklist](../planning/ux-review.md).

A properties panel never adds or removes content when a setting changes. It
shows every row and disables the rows that a setting turns off. An optional
group is a collapsible section whose heading holds its checkbox. A setting that
depends on another sits indented under it and stays disabled while that setting
is off. [The property-control guide](property-controls.md#optional-settings)
has the full rule.

Follow Apple's Human Interface Guidelines for capitalisation (owner decision,
[decisions.md](../planning/decisions.md)). Use British spelling ("colour").

- Use title case for every menu item and menu heading: the native menu bar, the
  in-window menus, the toolbar dropdown menus, the narrow View menu with its
  submenus, and context menus. Use title case for buttons.
- Capitalise every word except articles (a, an, the), coordinating
  conjunctions (and, but, or, nor, for, so, yet) and prepositions of four
  letters or fewer (with, from, into, onto, over, upon, as, at, by, in, of,
  on, to, up, via). Always capitalise the first and the last word, and a word
  that is part of a phrasal verb. Examples: "Cover Page Alone", "Auto Fit to Text".
- Use sentence case for checkbox labels, radio labels, field labels, tooltip
  sentences, status bar hints, dialog titles and other descriptive text.
- Tooltip: a name with no period; an extra action goes on a second line in
  secondary text. Use the stock two-line tooltip
  (`Button::tooltip_with_description`, or `Tooltip::description` for an
  element), for example "Fit Width" with "Double-click to scroll
  continuously" below it. Give the button the same second line as its
  accessible description (`accessible_described_icon_button`). Longer help
  text that wraps, such as the status bar's help, is not a tooltip name.
- Keep the form of product names and acronyms (PDF, Edit PDF, Cloud+).
- Give one command one name. A menu bar item and an in-window menu item for
  the same command use the same text.

`crates/butter-paper/tests/ui_source_policy.rs` runs with `cargo test`. It checks
stock-tab/close/menu contracts, token usage in inspector/panel/viewer-toolbar/
system-theme modules, and embedded measurement scroll ownership.

The colour rule catches direct numeric `rgb`/`rgba`/`hsla` constructors. This is
a bounded source check, not a Rust parser or complete style analysis. It does
not inspect document raster colours, infer semantic roles or certify rendered
geometry and gestures. PDF canvas roles keep paper-relative colours independent
of the shell theme: they follow the dark pages setting (`PaperChrome`), not the
app theme. Dynamic annotation colours are document data.

Extend the gate with regressions for concrete failures. When the user approves
a changed UI contract, update its precise assertion and verify the new behaviour.
Do not blanket-disable rules or broaden unrelated allowances merely to make a
failure pass. Native compiled interaction tests and visual review remain
required for UI changes.

## Status messages and toasts

A status message names its severity when it is set
(`DocumentWorkspace::set_status`). Only a notice (a refusal with its reason, a
result that the user cannot see otherwise) or an error (a failure) shows as a
toast. Routine confirmations of what the user did and can see, hints and
progress are info: the status bar only. Do not add a toast for a deleted,
moved, copied, pasted, rotated, locked or applied result. See
[the interaction contract](../planning/interactions.md) for the list.
