use std::{cell::RefCell, rc::Rc};

use gpui::{
    Anchor, ClickEvent, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Window, prelude::FluentBuilder as _,
};
use gpui_component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    h_flex,
    menu::{PopupMenu, PopupMenuItem},
    popover::Popover,
};

use crate::accessible_button::accessible_icon_button;
use crate::viewer_icons::{zoom_in_icon, zoom_out_icon};

pub const ZOOM_GROUP_ID: &str = "viewer-zoom-controls";
pub const ZOOM_OUT_ID: &str = "viewer-zoom-out";
pub const ZOOM_IN_ID: &str = "viewer-zoom-in";
pub const ZOOM_MENU_ID: &str = "viewer-zoom-menu";
/// The second line of the zoom menu's tooltip: what a double-click does.
pub const ZOOM_RESET_HINT: &str = "Double-click to reset to 100%";

pub const MIN_VIEWER_ZOOM: f64 = 0.0625;
pub const MAX_VIEWER_ZOOM: f64 = 64.;
pub const DEFAULT_VIEWER_ZOOM: f64 = 1.;
/// Zoom In and Zoom Out step to the next whole step of this much zoom.
pub const ZOOM_STEP: f64 = 0.25;
/// The zoom percentage button's fixed width, in rems: "6400%" and its caret.
pub const ZOOM_PERCENTAGE_REMS: f32 = 5.5;
pub const ZOOM_PRESETS: [f64; 14] = [
    0.0625, 0.1, 0.25, 0.5, 0.75, 1., 1.25, 1.5, 2., 4., 8., 16., 32., 64.,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ZoomControlEvent {
    Changed(f64),
}

/// What a narrow viewer toolbar moves into the zoom menu: Zoom In and Zoom
/// Out, and the fit presets, as Acrobat's and Revu's zoom menus hold them.
#[derive(Clone, Default)]
pub struct ZoomMenuExtras {
    /// Zoom In and Zoom Out show in the menu, not as buttons.
    pub steps: bool,
    /// Fit Width and Fit Page show in the menu, with the one in use ticked.
    pub fit: Option<ZoomMenuFit>,
    /// The menu button shows a magnifier for the zoom; its tooltip, its
    /// accessible name and the menu's tick still give the zoom. Only the
    /// narrowest toolbar form needs it.
    pub icon_only: bool,
}

#[derive(Clone)]
pub struct ZoomMenuFit {
    pub selected: Option<crate::viewer_toolbar_strip::FitPreset>,
    pub on_fit: Rc<dyn Fn(crate::viewer_toolbar_strip::FitPreset, &mut gpui::App)>,
}

impl ZoomMenuExtras {
    /// What decides how the control and its menu look.
    fn shape(
        &self,
    ) -> (
        bool,
        Option<Option<crate::viewer_toolbar_strip::FitPreset>>,
        bool,
    ) {
        (
            self.steps,
            self.fit.as_ref().map(|fit| fit.selected),
            self.icon_only,
        )
    }
}

#[derive(Default)]
struct ZoomMenuCache {
    menu: RefCell<Option<Entity<PopupMenu>>>,
}

/// Retains application-owned zoom state while GPUI Component owns the three
/// buttons, popup lifecycle, and standard menu interaction.
pub struct ZoomControl {
    zoom: f64,
    disabled: bool,
    menu_open: bool,
    reset_activations: usize,
    focus_handle: Option<FocusHandle>,
    menu_extras: ZoomMenuExtras,
}

impl ZoomControl {
    pub fn new() -> Self {
        Self {
            zoom: DEFAULT_VIEWER_ZOOM,
            disabled: false,
            menu_open: false,
            reset_activations: 0,
            focus_handle: None,
            menu_extras: ZoomMenuExtras::default(),
        }
    }

    /// Moves Zoom In and Zoom Out, and the fit presets, into the menu or
    /// back out of it, as the toolbar's width allows.
    pub fn set_menu_extras(&mut self, extras: ZoomMenuExtras, cx: &mut Context<Self>) {
        let changed = self.menu_extras.shape() != extras.shape();
        self.menu_extras = extras;
        if changed {
            cx.notify();
        }
    }

    /// Whether Zoom In and Zoom Out show in the menu.
    pub fn steps_in_menu(&self) -> bool {
        self.menu_extras.steps
    }

    pub fn zoom(&self) -> f64 {
        self.zoom
    }

    pub fn is_disabled(&self) -> bool {
        self.disabled
    }

    pub fn is_menu_open(&self) -> bool {
        self.menu_open
    }

    /// Opens the zoom menu, as a press on the zoom does: for the toolbar
    /// label under the zoom.
    pub fn open_menu(&mut self, cx: &mut Context<Self>) {
        if self.disabled || self.menu_open {
            return;
        }
        self.menu_open = true;
        cx.notify();
    }

    pub fn reset_activations(&self) -> usize {
        self.reset_activations
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus_handle
            .clone()
            .expect("the zoom control must render before its focus handle is requested")
    }

    pub fn displayed_percentage(&self) -> String {
        format_zoom_percent(self.zoom)
    }

    pub fn selected_preset(&self) -> Option<f64> {
        ZOOM_PRESETS
            .iter()
            .copied()
            .find(|preset| (self.zoom - preset).abs() < 0.001)
    }

    pub fn set_zoom(&mut self, zoom: f64, cx: &mut Context<Self>) {
        let zoom = clamp_viewer_zoom(zoom);
        if (self.zoom - zoom).abs() < 0.000_001 {
            return;
        }
        self.zoom = zoom;
        cx.notify();
    }

    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled == disabled && (!disabled || !self.menu_open) {
            return;
        }
        self.disabled = disabled;
        if disabled {
            self.menu_open = false;
        }
        cx.notify();
    }

    pub fn zoom_out(&mut self, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        self.request_zoom(stepped_zoom(self.zoom, false), cx);
    }

    pub fn zoom_in(&mut self, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        self.request_zoom(stepped_zoom(self.zoom, true), cx);
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        let menu_was_open = self.menu_open;
        self.menu_open = false;
        self.reset_activations += 1;
        if menu_was_open && (self.zoom - DEFAULT_VIEWER_ZOOM).abs() < 0.000_001 {
            cx.notify();
        }
        self.request_zoom(DEFAULT_VIEWER_ZOOM, cx);
    }

    fn request_zoom(&mut self, zoom: f64, cx: &mut Context<Self>) {
        let previous = self.zoom;
        self.set_zoom(zoom, cx);
        if (self.zoom - previous).abs() >= 0.000_001 {
            cx.emit(ZoomControlEvent::Changed(self.zoom));
        }
    }
}

impl EventEmitter<ZoomControlEvent> for ZoomControl {}

impl Default for ZoomControl {
    fn default() -> Self {
        Self::new()
    }
}

/// The zoom Zoom In (`in_`) or Zoom Out goes to from `zoom`: the next
/// whole 25% up or down, so 136% goes to 150% or 125%, and 150% to 175% or
/// 125%. Callers clamp it to the zoom range, as they do every zoom.
pub fn stepped_zoom(zoom: f64, in_: bool) -> f64 {
    // To a thousandth of a step, so 150% is a whole step, not just short.
    let steps = ((zoom / ZOOM_STEP) * 1_000.).round() / 1_000.;
    let next = if in_ {
        steps.floor() + 1.
    } else {
        steps.ceil() - 1.
    };
    next * ZOOM_STEP
}

pub fn clamp_viewer_zoom(zoom: f64) -> f64 {
    if !zoom.is_finite() {
        return MIN_VIEWER_ZOOM;
    }

    let rounded = (zoom * 1_000.).round() / 1_000.;
    rounded.clamp(MIN_VIEWER_ZOOM, MAX_VIEWER_ZOOM)
}

pub fn format_zoom_percent(zoom: f64) -> String {
    if zoom < 0.1 {
        let value = format!("{:.2}", zoom * 100.);
        let value = value.trim_end_matches('0').trim_end_matches('.');
        format!("{value}%")
    } else {
        format!("{}%", (zoom * 100.).round() as i64)
    }
}

impl Render for ZoomControl {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::overlay_state::begin_overlay_render(cx);
        let disabled = self.disabled;
        let icon_color = if disabled {
            cx.theme().muted_foreground.opacity(0.5)
        } else {
            cx.theme().button_foreground
        };
        let current_zoom = self.zoom;
        let focus_handle = self
            .focus_handle
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        let displayed_percentage: SharedString = self.displayed_percentage().into();
        let menu_cache = window.use_keyed_state("viewer-zoom-menu-cache", cx, |_, _| {
            ZoomMenuCache::default()
        });
        let menu_extras = self.menu_extras.clone();
        let steps_in_menu = menu_extras.steps;
        let icon_only = menu_extras.icon_only;

        let zoom_out = accessible_icon_button(
            Button::new(ZOOM_OUT_ID)
                .ghost()
                .debug_selector(|| ZOOM_OUT_ID.into())
                .accessibility_id(ZOOM_OUT_ID)
                .child(zoom_out_icon(icon_color))
                .tooltip("Zoom Out")
                .disabled(disabled)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.zoom_out(cx))),
            "Zoom Out",
        );

        let zoom_in = accessible_icon_button(
            Button::new(ZOOM_IN_ID)
                .ghost()
                .debug_selector(|| ZOOM_IN_ID.into())
                .accessibility_id(ZOOM_IN_ID)
                .child(zoom_in_icon(icon_color))
                .tooltip("Zoom In")
                .disabled(disabled)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.zoom_in(cx))),
            "Zoom In",
        );

        let percentage = Button::new(ZOOM_MENU_ID)
            .ghost()
            .debug_selector(|| ZOOM_MENU_ID.into())
            .accessibility_id(ZOOM_MENU_ID)
            .map(|button| {
                if icon_only {
                    // A child, not the icon slot: an icon-only button is
                    // square, which would cut off the caret.
                    accessible_icon_button(
                        button
                            .compact()
                            .child(gpui_component::Icon::new(gpui_component::IconName::Search)),
                        format!("Zoom {displayed_percentage}"),
                    )
                } else {
                    button
                        // One width for every zoom, the widest ("6400%")
                        // included, so zooming never resizes the group or
                        // shifts the toolbar.
                        .w(gpui::rems(ZOOM_PERCENTAGE_REMS))
                        .label(displayed_percentage.clone())
                }
            })
            .dropdown_caret(true)
            .tooltip_with_description(
                if steps_in_menu {
                    format!("Zoom {displayed_percentage}: Zoom In, Zoom Out and fit")
                } else {
                    format!("Zoom {displayed_percentage}")
                },
                ZOOM_RESET_HINT,
                None,
            )
            .disabled(disabled)
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    this.reset(cx);
                    cx.stop_propagation();
                }
            }));

        let percentage = if disabled {
            percentage.into_any_element()
        } else {
            let control_for_open = cx.entity().downgrade();
            let control_for_menu = cx.entity().downgrade();
            Popover::new("viewer-zoom-menu-popover")
                .appearance(false)
                .overlay_closable(true)
                .anchor(Anchor::TopLeft)
                .open(crate::overlay_state::sync_overlay_open(
                    "zoom-menu",
                    self.menu_open,
                    cx,
                ))
                .on_open_change(move |open, _, cx| {
                    let _ = control_for_open.update(cx, |control, cx| {
                        control.menu_open = *open;
                        cx.notify();
                    });
                })
                .trigger(percentage)
                .content(move |_, window, cx| {
                    if let Some(menu) = menu_cache.read(cx).menu.borrow().clone() {
                        return menu;
                    }

                    let control_for_rows = control_for_menu.clone();
                    let extras = menu_extras.clone();
                    let menu = PopupMenu::build(window, cx, move |menu, _, _| {
                        let menu = if extras.steps {
                            let zoom_in = control_for_rows.clone();
                            let zoom_out = control_for_rows.clone();
                            menu.item(PopupMenuItem::new("Zoom In").on_click(move |_, _, cx| {
                                let _ = zoom_in.update(cx, |control, cx| control.zoom_in(cx));
                            }))
                            .item(PopupMenuItem::new("Zoom Out").on_click(move |_, _, cx| {
                                let _ = zoom_out.update(cx, |control, cx| control.zoom_out(cx));
                            }))
                            .separator()
                        } else {
                            menu
                        };
                        let menu = ZOOM_PRESETS.iter().copied().fold(menu, |menu, preset| {
                            let control = control_for_rows.clone();
                            menu.item(
                                PopupMenuItem::new(format_zoom_percent(preset))
                                    .checked((current_zoom - preset).abs() < 0.001)
                                    .on_click(move |_, _, cx| {
                                        let _ = control.update(cx, |control, cx| {
                                            control.request_zoom(preset, cx);
                                        });
                                    }),
                            )
                        });
                        match extras.fit.clone() {
                            Some(fit) => {
                                use crate::viewer_toolbar_strip::FitPreset;
                                [
                                    (FitPreset::Width, "Fit Width"),
                                    (FitPreset::Page, "Fit Page"),
                                ]
                                .into_iter()
                                .fold(
                                    menu.separator(),
                                    |menu, (preset, label)| {
                                        let on_fit = fit.on_fit.clone();
                                        menu.item(
                                            PopupMenuItem::new(label)
                                                .checked(fit.selected == Some(preset))
                                                .on_click(move |_, _, cx| on_fit(preset, cx)),
                                        )
                                    },
                                )
                            }
                            None => menu,
                        }
                    });
                    menu_cache.read(cx).menu.replace(Some(menu.clone()));
                    menu.focus_handle(cx).focus(window, cx);

                    let popover = cx.entity();
                    window
                        .subscribe(&menu, cx, {
                            let menu_cache = menu_cache.clone();
                            move |_, _: &DismissEvent, window, cx| {
                                popover.update(cx, |popover, cx| popover.dismiss(window, cx));
                                menu_cache.read(cx).menu.replace(None);
                            }
                        })
                        .detach();

                    menu
                })
                .into_any_element()
        };

        h_flex()
            .id(ZOOM_GROUP_ID)
            .debug_selector(|| ZOOM_GROUP_ID.into())
            .track_focus(&focus_handle)
            .tab_group()
            .flex_shrink_0()
            // Out, the percentage menu, then In, a divider between each, so
            // the minus and plus frame the value. Narrow, Out and In are in
            // the menu.
            .children(crate::toolbar_group::divided(
                ZOOM_GROUP_ID,
                if steps_in_menu {
                    vec![percentage]
                } else {
                    vec![
                        zoom_out.into_any_element(),
                        percentage,
                        zoom_in.into_any_element(),
                    ]
                },
                cx,
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_steps_go_to_the_next_whole_quarter() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        for (from, up, down) in [
            (1.36, 1.5, 1.25),
            (1.5, 1.75, 1.25),
            (1., 1.25, 0.75),
            (1.459, 1.5, 1.25),
            // A zoom read back through `f32` is still a whole step.
            (f64::from(150_f32) / 100., 1.75, 1.25),
        ] {
            assert!(close(stepped_zoom(from, true), up), "{from} up");
            assert!(close(stepped_zoom(from, false), down), "{from} down");
        }
        // Clamped, the ends hold.
        let clamped = |zoom, in_| clamp_viewer_zoom(stepped_zoom(zoom, in_));
        assert!(close(clamped(MIN_VIEWER_ZOOM, true), 0.25));
        assert!(close(clamped(0.25, false), MIN_VIEWER_ZOOM));
        assert!(close(clamped(MAX_VIEWER_ZOOM, true), MAX_VIEWER_ZOOM));
    }
}
