//! Bounded source checks for UI conventions (see AGENTS.md, "UI lint policy").
//! These are pattern checks over the Rust sources, not a parser or a rendered
//! colour test; native interaction tests and visual review remain required.

use std::path::PathBuf;

use regex::Regex;

fn source(file: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The document workspace module with the render parts it keeps in sibling
/// `document_workspace_*.rs` files, the main file first.
fn workspace_source() -> String {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut parts: Vec<_> = std::fs::read_dir(&directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("document_workspace_") && name.ends_with(".rs"))
        .collect();
    parts.sort();
    let mut text = source("document_workspace.rs");
    for part in parts {
        text.push('\n');
        text.push_str(&source(&part));
    }
    text
}

fn between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let from = source
        .find(start)
        .unwrap_or_else(|| panic!("missing {start}"));
    let to = from
        + source[from..]
            .find(end)
            .unwrap_or_else(|| panic!("missing {end}"));
    &source[from..to]
}

fn matches(pattern: &str, text: &str) -> bool {
    Regex::new(pattern).unwrap().is_match(text)
}

fn count(pattern: &str, text: &str) -> usize {
    Regex::new(pattern).unwrap().find_iter(text).count()
}

/// Direct numeric `rgb`/`rgba`/`hsla` constructor calls. Domain colour
/// conversions stay valid; literals belong in a reviewed token layer.
fn literal_colour_calls(source: &str) -> Vec<String> {
    Regex::new(r"\b(?:rgb|rgba|hsla)\s*\(\s*(?:0x[\da-fA-F]+|\d+(?:\.\d*)?)")
        .unwrap()
        .find_iter(source)
        .map(|found| found.as_str().to_string())
        .collect()
}

fn embedded_measurement_sections(appearance: &str, measurement: &str) -> bool {
    appearance.contains("let content_only = self.embedded;")
        && appearance.contains(".content_only(content_only)")
        && measurement.contains(".content_only(self.embedded)")
}

#[test]
fn colour_check_detects_literal_constructors_but_allows_tokens_and_document_colours() {
    assert_eq!(
        literal_colour_calls("div().bg(gpui::rgb(0x000000))").len(),
        1
    );
    assert_eq!(
        literal_colour_calls("div().border_color(rgba(0xff0000ff))").len(),
        1
    );
    assert_eq!(
        literal_colour_calls("div().bg(hsla(0., 0., 0., 1.))").len(),
        1
    );
    assert!(
        literal_colour_calls(
            "div().bg(cx.theme().background); gpui::Rgba::from(annotation_colour); rgb(document_colour)"
        )
        .is_empty()
    );
}

#[test]
fn inspectors_panels_viewer_toolbar_and_system_theme_use_tokens_or_domain_colours() {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let pattern = Regex::new(r"(?:inspector|panel|toolbar_strip|system_theme)\.rs$").unwrap();
    let files: Vec<String> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| pattern.is_match(name))
        .collect();
    assert!(
        files
            .iter()
            .any(|file| file == "dimension_property_inspector.rs")
    );
    assert!(files.iter().any(|file| file == "viewer_toolbar_strip.rs"));
    for file in files {
        assert_eq!(
            literal_colour_calls(&source(&file)),
            Vec::<String>::new(),
            "{file}: use semantic theme tokens for control chrome; keep annotation colours as domain values"
        );
    }
}

#[test]
fn shared_interaction_chrome_is_the_single_authored_canvas_colour_source() {
    // The canvas chrome colours follow the paper (Dark pages): one
    // light-paper and one dark-paper set in paper_chrome.rs. The painter
    // authors no colour of its own.
    assert_eq!(
        literal_colour_calls(&source("interaction_chrome.rs")),
        Vec::<String>::new()
    );
    let paper = source("paper_chrome.rs");
    assert_eq!(literal_colour_calls(&paper), Vec::<String>::new());
    // Each interaction colour owns one semantic role in each set; the light
    // set keeps the colours from before Dark pages.
    let light =
        &paper[paper.find("pub const LIGHT").unwrap()..paper.find("pub const DARK").unwrap()];
    for role in [
        "selection: 0x2563eb",
        "halo: 0xffffff",
        "locked: 0x94a3b8",
        "hover: 0x93c5fd",
        "focus: 0x1d4ed8",
        "draft: 0x0f766e",
        "crossing: 0x22c55e",
    ] {
        let field = format!("\n        {role},");
        assert_eq!(light.matches(&field).count(), 1, "{role}");
    }
    for role in [
        "selection:",
        "halo:",
        "locked:",
        "hover:",
        "focus:",
        "draft:",
        "crossing:",
    ] {
        assert_eq!(
            paper.matches(&format!("\n        {role} 0x")).count(),
            2,
            "{role} has a light and a dark value"
        );
    }
}

#[test]
fn embedded_appearance_and_measurement_sections_retain_one_scroll_owner() {
    let appearance = source("dimension_property_inspector.rs");
    let measurement = source("measurement_property_inspector.rs");
    assert!(
        embedded_measurement_sections(&appearance, &measurement),
        "embedded measurement sections must contribute content to the outer inspector"
    );
    let detached = appearance.replace(
        "let content_only = self.embedded;",
        "let content_only = false;",
    );
    assert!(!embedded_measurement_sections(&detached, &measurement));
    let detached = measurement.replace(".content_only(self.embedded)", ".content_only(false)");
    assert!(!embedded_measurement_sections(&appearance, &detached));
}

#[test]
fn quit_transaction_replaces_the_stock_footer_rather_than_adding_another_ok() {
    let source = source("application_close_workspace.rs");
    let dialog = between(
        &source,
        "pub fn open_dialog(",
        "fn reconcile_dialog_window(",
    );
    // The transaction's actions fill the stock footer slot. An empty footer
    // plus actions in the content left a dead band below the buttons.
    assert!(dialog.contains("for action in dialog.actions"));
    assert!(dialog.contains(".footer(div().id(APPLICATION_CLOSE_DIALOG_ID).child(footer))"));
    assert!(!dialog.contains("gpui::Empty"));
    // Enter still follows the safe Save All transaction.
    assert!(matches(
        r"\.on_ok\((?s:.)*?ApplicationCloseAction::SaveAll",
        dialog
    ));
}

#[test]
fn quit_recovery_sheet_sits_opaque_below_the_title_bar() {
    let source = source("application_close_workspace.rs");
    let sheet = between(
        &source,
        ".id(APPLICATION_CLOSE_RECOVERY_ID)",
        ".id(APPLICATION_CLOSE_RECOVERY_ALERT_ID)",
    );
    assert!(sheet.contains(".top(TITLE_BAR_HEIGHT)"));
    assert!(sheet.contains(".bg(cx.theme().background)"));
    assert!(!sheet.contains(".top_0()"));
}

#[test]
fn quit_shortcuts_remain_platform_correct() {
    let source = source("application_shell.rs");
    let bindings = between(
        &source,
        "pub fn init_application_shell_actions(",
        "#[cfg(test)]",
    );
    assert!(matches(
        r#"#\[cfg\(target_os = "macos"\)\](?s:.)*?KeyBinding::new\(\s*"cmd-q",\s*crate::application_close_workspace::RequestApplicationQuit"#,
        bindings
    ));
    // Windows and Linux close the app with its last window, not a shortcut.
    assert!(!bindings.contains("\"ctrl-q\""));
}

#[test]
fn active_workspace_has_zoom_and_page_modes_without_cad_activation() {
    let source = workspace_source();
    assert!(source.contains("ViewerToolbarStrip::new_with_zoom("));
    assert!(!matches(
        r"ViewerToolbarStrip::new_with_cad_view\(|CadViewControl::|handle_cad_view_control_event",
        &source
    ));
}

#[test]
fn both_workspace_tab_paths_use_stock_segmented_tabs_without_visual_overrides() {
    let source = workspace_source();
    let bars: Vec<String> = Regex::new(
        r#"TabBar::new\("document-workspace-session-tabs-component"\)((?s:.)*?)\.children\("#,
    )
    .unwrap()
    .captures_iter(&source)
    .map(|capture| capture[1].to_string())
    .collect();
    assert_eq!(
        bars.len(),
        2,
        "cover loaded and empty/loading workspace paths"
    );
    // The stock segmented tabs, without the stock selection: its indicator
    // is a raised white tab with a shadow. The selected tab shows through
    // `session_tab_frame` instead.
    for style in bars {
        assert!(
            !style.contains(".selected_index("),
            "the selected tab has no stock indicator"
        );
        assert!(style.contains(".segmented()"));
        assert!(
            style.contains(".menu(false)"),
            "keep the measured external overflow control"
        );
        assert!(
            matches(
                r"\.max_width\((px\(190\.\)|crate::layout_metrics::scaled_px\(190\.,)",
                &style
            ),
            "retain document label truncation"
        );
        assert!(!matches(r"\.(pill|outline|underline|bg|p_0)\(", &style));
        assert!(
            !source.contains(".button_states("),
            "tabs keep the stock segmented states"
        );
    }
}

/// A tab is drawn by the same stock outline button as the row's documents
/// menu and New Tab buttons and the toolbar's Fit Width and Fit Page
/// toggles, so it resolves their colours in every state and theme: at rest,
/// hovered, pressed and selected (as a selected toggle). Nothing overrides
/// the button's fill or border, and nothing adds a shadow. Its label takes
/// the buttons' text colour.
#[test]
fn a_tab_is_drawn_by_the_row_buttons_stock_outline_button() {
    let source = workspace_source();
    let frame = between(
        &source,
        "pub(super) fn session_tab_frame(",
        "/// Where a tab's keyboard focus ring",
    );
    let button = between(frame, "Button::new(", ".when(focus_ring");
    assert!(button.contains(".outline()"));
    assert!(button.contains(".selected(selected)"));
    assert!(button.contains(".tab_stop(false)"));
    assert!(button.contains("RoleOverride::Presentational"));
    for override_ in [
        ".bg(",
        ".border_color(",
        ".ghost()",
        ".primary()",
        "shadow",
        ".text_color(",
    ] {
        assert!(
            !button.contains(override_),
            "the tab's button overrides {override_}"
        );
    }
    assert!(!frame.contains("tab_bar_segmented") && !frame.contains("secondary_active"));
    // The references: plain outline buttons on the row, an outline group in
    // the toolbar.
    for id in ["DOCUMENT_TABS_MENU_ID", "DOCUMENT_TAB_OPEN_ID"] {
        let reference = between(&source, &format!("Button::new({id})"), ";");
        assert!(reference.contains(".outline()"), "{id}");
        assert!(!reference.contains(".bg("), "{id}");
    }
    let toolbar = crate::source("viewer_toolbar_strip.rs");
    let fit = between(
        &toolbar,
        "ButtonGroup::new(FIT_BUTTON_GROUP_ID)",
        ".into_any_element()",
    );
    assert!(fit.contains(".outline()"));
    assert!(!fit.contains(".bg("));
    let label = between(
        &source,
        "fn session_tab_overlay_label",
        "const SESSION_TAB_CLOSE_SIZE",
    );
    assert!(label.contains(".text_color(cx.theme().button_foreground)"));
}

#[test]
fn close_controls_overlay_naturally_sized_labels_without_a_reserved_suffix() {
    let source = workspace_source();
    // The document strip, the blank workspace's strip and its New Tab.
    assert_eq!(count(r"\.child\(\s*session_tab_close_lane\(\)", &source), 3);
    assert_eq!(count(r"\.child\(session_tab_overlay_label\(", &source), 3);
    let label = between(
        &source,
        "fn session_tab_overlay_label",
        "const SESSION_TAB_CLOSE_SIZE",
    );
    assert!(matches(r"\.opacity\(0\.\)", label));
    // Revealing the close button keeps the label's leading anchor and
    // truncates against the close lane instead of re-centring.
    assert!(matches(
        r"\.when\(revealed,\s*\|this\|\s*\{?\s*this\.pr\(crate::layout_metrics::scaled\(SESSION_TAB_CLOSE_LANE\)\)",
        label
    ));
    assert!(!label.contains(".text_center()"));
    assert!(label.contains("IconName::Asterisk"));
    assert!(label.contains(".rounded_full()"));
    assert!(!label.contains(".group_hover("));
}

#[test]
fn close_affordances_reveal_on_tab_hover_and_keyboard_focus_without_removing_layout() {
    let source = workspace_source();
    assert_eq!(
        count(
            r"\.opacity\(if reveal_close \{ 1\. \} else \{ 0\. \}\)\s*\.focus\(\|style\| style\.opacity\(1\.\)\)",
            &source
        ),
        // Document tabs in both strips, and the New Tab.
        3
    );
}

#[test]
fn tab_close_buttons_are_stock_ghost_icon_buttons() {
    let source = workspace_source();
    let closes: Vec<String> =
        Regex::new(r"Button::new\(close_id\)((?s:.)*?)\.icon\(IconName::Close\)")
            .unwrap()
            .captures_iter(&source)
            .map(|capture| capture[1].to_string())
            .collect();
    assert_eq!(
        closes.len(),
        2,
        "cover loaded and empty/loading workspace paths"
    );
    for style in closes {
        assert!(style.contains(".ghost()"));
        // The stock extra-small size fits the segmented tab's raised area.
        assert!(style.contains(".xsmall()"));
        assert!(!matches(r"\.(custom|bg|border_color)\(", &style));
    }
}

#[test]
fn panel_popover_and_dialog_closes_share_the_standard_x() {
    // Tab closes follow the stock tab contract above; every other X dismisses
    // a panel, popover or dialog through `close_icon_button`, so they share
    // one size, variant, tooltip and accessible name.
    let tab_closes = [
        "document_tab_bar.rs",
        "document_workspace_tabs.rs",
        "document_workspace_empty.rs",
    ];
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut stray = Vec::new();
    let mut pending = vec![directory.clone()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let name = path.strip_prefix(&directory).unwrap().to_string_lossy();
            if name == "accessible_button.rs" || tab_closes.contains(&name.as_ref()) {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            if text.contains("IconName::Close") {
                stray.push(name.into_owned());
            }
        }
    }
    assert!(
        stray.is_empty(),
        "build top-right X buttons with close_icon_button: {stray:?}"
    );
    let helper = source("accessible_button.rs");
    let helper = between(&helper, "pub(crate) fn close_icon_button(", "\n}\n");
    assert!(helper.contains(".ghost()") && helper.contains(".small()"));
}

/// Every ordinary dialog the application opens is checked by a test that
/// runs `support/dialog_contract.rs` against it: Escape, its Cancel or X and
/// a press outside it close it. A new `open_dialog` call fails this check
/// until its file is listed with the test that covers it. Alert prompts
/// (`open_alert_dialog`) decide, so a press outside them stays inert by
/// design and they are not listed.
#[test]
fn every_dialog_has_a_dismissal_contract_test() {
    // Source file, its `open_dialog` calls, and the test that keeps the
    // contract for each.
    let covered: &[(&str, usize, &[&str])] = &[
        (
            "document_workspace_merge.rs",
            1,
            &["merge_documents_keeps_the_dialog_dismissal_contract"],
        ),
        (
            "document_workspace_sign.rs",
            1,
            &["the_signing_dialog_keeps_the_dialog_dismissal_contract"],
        ),
        (
            "document_workspace_signatures.rs",
            1,
            &["the_signatures_dialog_keeps_the_dialog_dismissal_contract"],
        ),
        (
            "document_workspace_source_place.rs",
            1,
            &["the_prompt_keeps_the_dialog_dismissal_contract"],
        ),
        (
            "document_workspace_word.rs",
            1,
            &["the_word_dialog_keeps_the_dialog_dismissal_contract"],
        ),
        (
            "template_manager.rs",
            1,
            &["the_template_dialog_keeps_the_dialog_dismissal_contract"],
        ),
        (
            "application_settings.rs",
            1,
            &["the_about_dialog_keeps_the_dialog_dismissal_contract"],
        ),
        (
            "default_pdf_app_guide.rs",
            1,
            &["the_default_pdf_app_guide_keeps_the_dialog_dismissal_contract"],
        ),
    ];
    let call = Regex::new(r"window\s*\.\s*open_dialog\s*\(").unwrap();
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    let mut stack = vec![src.clone()];
    while let Some(directory) = stack.pop() {
        for entry in std::fs::read_dir(&directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                let calls = call.find_iter(&text).count();
                if calls > 0 {
                    let name = path
                        .strip_prefix(&src)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned();
                    found.push((name, calls));
                }
            }
        }
    }
    found.sort();
    let mut expected: Vec<_> = covered
        .iter()
        .map(|(file, calls, _)| ((*file).to_owned(), *calls))
        .collect();
    expected.sort();
    assert_eq!(
        found, expected,
        "each open_dialog call needs a test running support/dialog_contract.rs, listed here"
    );
    let tests = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let all_tests: String = std::fs::read_dir(&tests)
        .unwrap()
        .filter_map(|entry| {
            let path = entry.unwrap().path();
            (path.extension().is_some_and(|extension| extension == "rs"))
                .then(|| std::fs::read_to_string(path).unwrap())
        })
        .collect();
    for (file, _, names) in covered {
        for name in *names {
            let at = all_tests
                .find(&format!("fn {name}("))
                .unwrap_or_else(|| panic!("{file}: missing test {name}"));
            assert!(
                all_tests[at..]
                    .split("\n}\n")
                    .next()
                    .is_some_and(|body| body.contains("assert_dialog_dismissal")),
                "{name} runs the dialog contract"
            );
        }
    }
}

/// The cloud bump size is "Bump size" wherever it shows (the Cloud and Cloud+
/// properties, the engineering visual inspector and the tool defaults); the
/// PDF's own name for it, `/BE /I` "intensity", stays in storage and code.
#[test]
fn the_cloud_bump_size_is_never_labelled_intensity() {
    let intensity_text = Regex::new("\"[^\"]*[Ii]ntensity[^\"]*\"").unwrap();
    for file in [
        "caption_property_inspector.rs",
        "engineering_visual_property_inspector.rs",
        "tool_defaults_panel.rs",
        "tool_properties.rs",
    ] {
        for line in source(file)
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
        {
            for literal in intensity_text.find_iter(line) {
                // Element ids keep the word: they are not shown.
                assert!(
                    literal.as_str().contains("-intensity"),
                    "{file} shows an Intensity label: {}",
                    literal.as_str()
                );
            }
        }
    }
    assert!(source("caption_property_inspector.rs").contains("\"Bump size\""));
    assert!(source("engineering_visual_property_inspector.rs").contains("\"Bump size\""));
    assert!(source("tool_defaults_panel.rs").contains("\"Bump size\""));
}

/// Every source file of the app, with its name.
fn all_sources() -> Vec<(String, String)> {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    let mut pending = vec![directory.clone()];
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                files.push((path.display().to_string(), text));
            }
        }
    }
    files
}

/// Every tooltip is shown by the window's tooltip overlay, as a stock
/// button's is (`managed_tooltip` on an element, a button's own tooltip
/// calls), never by GPUI's own element tooltip. The overlay hides a tooltip
/// when the pointer leaves the window, and holds one that a new layout
/// puts under a still pointer, after a resize or a window snap, until the
/// pointer moves; GPUI's own tooltip shows it.
#[test]
fn every_tooltip_goes_through_the_tooltip_overlay() {
    let gpui_tooltip = Regex::new(
        r"(?s)(?:\.tooltip\(\s*(?:move\s*)?\||interactivity\(\)\s*\.tooltip\(|hoverable_tooltip\()",
    )
    .unwrap();
    let faults = all_sources()
        .into_iter()
        .flat_map(|(file, text)| {
            gpui_tooltip
                .find_iter(&text)
                .map(|found| format!("{file}: {}", found.as_str()))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    assert!(
        faults.is_empty(),
        "GPUI's own element tooltip (use managed_tooltip):\n{}",
        faults.join("\n")
    );
}

/// A tooltip is a name with no period; an extra action goes on a second
/// line in secondary text (ui-policy.md). This checks the literal text
/// given to the tooltip calls and the second lines kept in `*_HINT`
/// constants: none ends with a period or holds a second sentence.
#[test]
fn tooltips_have_no_period_and_one_sentence_a_line() {
    let call = Regex::new(
        r#"(?s)(?:\.tooltip|tooltip_with_description|tooltip_with_action|tooltip_with_key_binding|tooltip_builder|Tooltip::new)\(\s*(?:format!\(\s*)?"((?:[^"\\]|\\.)*)""#,
    )
    .unwrap();
    let second_line = Regex::new(
        r#"(?s)tooltip_with_description\(\s*(?:format!\(\s*)?"(?:[^"\\]|\\.)*"\)?,\s*"((?:[^"\\]|\\.)*)""#,
    )
    .unwrap();
    let hint = Regex::new(r#"const [A-Z_]*HINT: &str = "((?:[^"\\]|\\.)*)""#).unwrap();
    let mut checked = 0;
    let mut faults = Vec::new();
    for (file, text) in all_sources() {
        for pattern in [&call, &second_line, &hint] {
            for captures in pattern.captures_iter(&text) {
                let tooltip = &captures[1];
                checked += 1;
                // "…" ends a command that opens a dialog or panel: allowed.
                if tooltip.trim_end().ends_with('.') || tooltip.contains(". ") {
                    faults.push(format!("{file}: {tooltip:?}"));
                }
            }
        }
    }
    assert!(checked > 30, "the check finds the tooltips: {checked}");
    assert!(
        faults.is_empty(),
        "tooltips with a period:\n{}",
        faults.join("\n")
    );
}

/// A tooltip is a name; what the control does goes on a second line
/// (`tooltip_with_description`), not after a colon on one line
/// (ui-policy.md).
#[test]
fn tooltips_put_a_description_on_a_second_line_not_after_a_colon() {
    let one_line =
        Regex::new(r#"\.tooltip(?:_with_description)?\(\s*(?:format!\(\s*)?"[A-Z][^"]*: [^"]*""#)
            .unwrap();
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    let mut stack = vec![src.clone()];
    while let Some(directory) = stack.pop() {
        for entry in std::fs::read_dir(&directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                for tooltip in one_line.find_iter(&text) {
                    found.push(format!(
                        "{}: {}",
                        path.strip_prefix(&src).unwrap().display(),
                        tooltip.as_str()
                    ));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "one-line \"name: description\" tooltips: {found:#?}"
    );
}
