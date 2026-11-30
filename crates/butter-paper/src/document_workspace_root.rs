//! The workspace root element and its window-level key, focus and pointer
//! handling, including the canvas pointer bridge that follows a drag outside
//! the viewport.

use super::*;
use gpui::Canvas;

impl DocumentWorkspace {
    pub(super) fn render_workspace_root(
        &self,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        v_flex()
            .id(DOCUMENT_WORKSPACE_ID)
            .debug_selector(|| DOCUMENT_WORKSPACE_ID.into())
            .size_full()
            .min_h_0()
            .track_focus(&self.workspace_focus)
            .key_context(self.size_entry_key_context(cx))
            // Ctrl or Cmd turns the pointer into a selection box's.
            .on_modifiers_changed(cx.listener(|_, _, _, cx| cx.notify()))
            .on_key_down(cx.listener(|workspace, event: &KeyDownEvent, window, cx| {
                if !window.has_focused_input(cx) && workspace.handle_size_entry_key(event, cx) {
                    cx.stop_propagation();
                    return;
                }
                workspace.handle_space_pan_down(event, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &SizeEntryNextField, _, cx| {
                if !workspace.size_entry_tab(false, cx) {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|workspace, _: &SizeEntryPreviousField, _, cx| {
                if !workspace.size_entry_tab(true, cx) {
                    cx.propagate();
                }
            }))
            .children(self.render_size_entry(cx))
            .on_key_up(cx.listener(|workspace, event: &KeyUpEvent, window, cx| {
                // Letting go of an arrow ends a move by arrow keys.
                if matches!(
                    event.keystroke.key.as_str(),
                    "up" | "down" | "left" | "right"
                ) {
                    workspace.settle_content_nudge(cx);
                }
                workspace.handle_space_pan_up(event, window, cx);
            }))
            .on_action(cx.listener(Self::open_pdf_from_action))
            .on_action(cx.listener(|workspace, _: &FindInDocument, window, cx| {
                workspace.open_find_bar(window, cx)
            }))
            .on_action(cx.listener(|workspace, _: &FindInDocuments, window, cx| {
                workspace.open_search_panel(window, cx)
            }))
            .on_action(cx.listener(|workspace, _: &FindNext, _, cx| workspace.step_find(true, cx)))
            .on_action(
                cx.listener(|workspace, _: &FindPrevious, _, cx| workspace.step_find(false, cx)),
            )
            .on_action(cx.listener(|workspace, _: &NewFromTemplate, _, cx| {
                workspace.template_manage_requests =
                    workspace.template_manage_requests.saturating_add(1);
                cx.emit(DocumentWorkspaceTemplateCommand::Manage);
                cx.notify();
            }))
            .on_action(cx.listener(|workspace, _: &SaveDocumentAsTemplate, _, cx| {
                workspace.handle_template_split_event(
                    TemplateSplitEvent::SaveDocumentAsTemplateRequested,
                    cx,
                );
            }))
            .on_action(cx.listener(Self::save_from_action))
            .on_action(cx.listener(Self::save_as_from_action))
            .on_action(cx.listener(|workspace, _: &NavigateHome, window, cx| {
                workspace.apply_document_navigation(DocumentNavigationAction::Home, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &NavigateEnd, window, cx| {
                workspace.apply_document_navigation(DocumentNavigationAction::End, window, cx);
            }))
            .on_action(
                cx.listener(|workspace, _: &NavigatePreviousPage, window, cx| {
                    workspace.apply_document_navigation(
                        DocumentNavigationAction::PreviousPage,
                        window,
                        cx,
                    );
                }),
            )
            .on_action(cx.listener(|workspace, _: &NavigateNextPage, window, cx| {
                workspace.apply_document_navigation(DocumentNavigationAction::NextPage, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &NavigateUp, window, cx| {
                // Arrow keys move content selected in Edit PDF mode.
                if workspace.nudge_content_selection((0., 1.), false, cx) {
                    return;
                }
                workspace.apply_document_navigation(DocumentNavigationAction::ArrowUp, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &NavigateDown, window, cx| {
                // Arrow keys move content selected in Edit PDF mode.
                if workspace.nudge_content_selection((0., -1.), false, cx) {
                    return;
                }
                workspace.apply_document_navigation(
                    DocumentNavigationAction::ArrowDown,
                    window,
                    cx,
                );
            }))
            .on_action(cx.listener(|workspace, _: &NavigateLeft, window, cx| {
                // Arrow keys move content selected in Edit PDF mode.
                if workspace.nudge_content_selection((-1., 0.), false, cx) {
                    return;
                }
                workspace.apply_document_navigation(
                    DocumentNavigationAction::ArrowLeft,
                    window,
                    cx,
                );
            }))
            .on_action(cx.listener(|workspace, _: &NavigateRight, window, cx| {
                // Arrow keys move content selected in Edit PDF mode.
                if workspace.nudge_content_selection((1., 0.), false, cx) {
                    return;
                }
                workspace.apply_document_navigation(
                    DocumentNavigationAction::ArrowRight,
                    window,
                    cx,
                );
            }))
            .on_action(cx.listener(|workspace, _: &NudgeUpFar, _, cx| {
                workspace.nudge_content_selection((0., 1.), true, cx);
            }))
            .on_action(cx.listener(|workspace, _: &NudgeDownFar, _, cx| {
                workspace.nudge_content_selection((0., -1.), true, cx);
            }))
            .on_action(cx.listener(|workspace, _: &NudgeLeftFar, _, cx| {
                workspace.nudge_content_selection((-1., 0.), true, cx);
            }))
            .on_action(cx.listener(|workspace, _: &NudgeRightFar, _, cx| {
                workspace.nudge_content_selection((1., 0.), true, cx);
            }))
            .on_action(cx.listener(|workspace, _: &NavigatePageUp, window, cx| {
                workspace.apply_document_navigation(DocumentNavigationAction::PageUp, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &NavigatePageDown, window, cx| {
                workspace.apply_document_navigation(DocumentNavigationAction::PageDown, window, cx);
            }))
            .on_action(cx.listener(Self::close_active_document_from_action))
            .on_action(cx.listener(|workspace, _: &RotatePageLeft, _, cx| {
                workspace.rotate_active_page_from_action(PageRotationDirection::Left, cx);
            }))
            .on_action(cx.listener(|workspace, _: &RotatePageRight, _, cx| {
                workspace.rotate_active_page_from_action(PageRotationDirection::Right, cx);
            }))
            .on_action(cx.listener(|workspace, _: &RotateAllPagesLeft, _, cx| {
                workspace.rotate_all_pages_from_action(PageRotationDirection::Left, cx);
            }))
            .on_action(cx.listener(|workspace, _: &RotateAllPagesRight, _, cx| {
                workspace.rotate_all_pages_from_action(PageRotationDirection::Right, cx);
            }))
            .on_action(cx.listener(|workspace, _: &ZoomIn, _, cx| {
                workspace.zoom_active_document(true, cx);
            }))
            .on_action(cx.listener(|workspace, _: &ZoomOut, _, cx| {
                workspace.zoom_active_document(false, cx);
            }))
            .on_action(cx.listener(|workspace, _: &ActualSize, _, cx| {
                workspace.set_active_manual_zoom(DEFAULT_VIEWER_ZOOM, cx);
            }))
            .on_action(cx.listener(|workspace, _: &FitWidth, _, cx| {
                workspace.set_active_fit_preset(ViewerFitPreset::Width, cx);
            }))
            .on_action(cx.listener(|workspace, _: &FitPage, _, cx| {
                workspace.set_active_fit_preset(ViewerFitPreset::Page, cx);
            }))
            .on_action(cx.listener(|workspace, _: &ContinuousView, _, cx| {
                workspace.set_active_page_view_mode(PageViewMode::Continuous, cx);
            }))
            .on_action(cx.listener(|workspace, _: &SinglePageView, _, cx| {
                workspace.set_active_page_view_mode(PageViewMode::SinglePage, cx);
            }))
            .on_action(cx.listener(|workspace, _: &TwoPagesContinuousView, _, cx| {
                workspace.set_active_page_view_mode(PageViewMode::TwoPagesContinuous, cx);
            }))
            .on_action(cx.listener(|workspace, _: &TwoPagesView, _, cx| {
                workspace.set_active_page_view_mode(PageViewMode::TwoPages, cx);
            }))
            .on_action(cx.listener(|workspace, _: &ToggleCoverPageAlone, _, cx| {
                workspace.toggle_active_cover_alone(cx);
            }))
            .on_action(cx.listener(|workspace, _: &ToggleSplitView, _, cx| {
                workspace.toggle_active_split_view(cx);
            }))
            .on_action(cx.listener(|workspace, _: &NavigateBack, _, cx| {
                workspace.navigate_active_history(false, cx);
            }))
            .on_action(cx.listener(|workspace, _: &NavigateForward, _, cx| {
                workspace.navigate_active_history(true, cx);
            }))
            // The mouse's Back and Forward buttons, anywhere in the window.
            .on_mouse_down(
                MouseButton::Navigate(gpui::NavigationDirection::Back),
                cx.listener(|workspace, _: &MouseDownEvent, window, cx| {
                    if crate::overlay_state::press_owned_by_overlay(window, cx) {
                        return;
                    }
                    workspace.navigate_active_history(false, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Navigate(gpui::NavigationDirection::Forward),
                cx.listener(|workspace, _: &MouseDownEvent, window, cx| {
                    if crate::overlay_state::press_owned_by_overlay(window, cx) {
                        return;
                    }
                    workspace.navigate_active_history(true, cx);
                    cx.stop_propagation();
                }),
            )
            .on_action(cx.listener(|workspace, _: &SelectTool, window, cx| {
                workspace.select_available_annotation_tool(AnnotationTool::Select, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &PanTool, window, cx| {
                if window.has_focused_input(cx) {
                    return;
                }
                workspace.select_available_annotation_tool(AnnotationTool::Select, window, cx);
                if workspace.active_document_id.is_some() {
                    workspace.pan_tool_active = true;
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|workspace, _: &SetPageScale, window, cx| {
                // Shift+Alt+S or the page's menu: as a tool shortcut, never
                // while text is being typed, a document closes or saves.
                let Some(document_id) = workspace.tool_shortcut_document(window, cx) else {
                    return;
                };
                let current_page = workspace
                    .session(document_id, cx)
                    .map(|session| session.read(cx).current_page)
                    .unwrap_or_default();
                // Already open for that page: keep what is typed in it.
                if workspace
                    .page_scale_control
                    .as_ref()
                    .is_some_and(|control| {
                        let control = control.read(cx);
                        control.is_open() && control.target() == Some((document_id, current_page))
                    })
                {
                    return;
                }
                workspace.open_page_scale_dialog(document_id, current_page, window, cx);
            }))
            .on_action(cx.listener(Self::select_text_box_tool_from_action))
            .on_action(cx.listener(Self::select_rectangle_tool_from_action))
            .on_action(cx.listener(Self::select_ellipse_tool_from_action))
            .on_action(cx.listener(Self::select_pen_tool_from_action))
            .on_action(cx.listener(Self::select_cloud_tool_from_action))
            .on_action(cx.listener(Self::select_callout_tool_from_action))
            .on_action(cx.listener(Self::select_line_tool_from_action))
            .on_action(cx.listener(Self::select_arc_tool_from_action))
            .on_action(cx.listener(Self::select_arrow_tool_from_action))
            .on_action(cx.listener(Self::select_polyline_tool_from_action))
            .on_action(cx.listener(Self::select_polygon_tool_from_action))
            .on_action(cx.listener(Self::select_polylength_tool_from_action))
            .on_action(cx.listener(Self::select_area_tool_from_action))
            .on_action(cx.listener(Self::select_cloud_plus_tool_from_action))
            .on_action(cx.listener(Self::select_dimension_tool_from_action))
            .on_action(cx.listener(Self::finish_vertex_path_from_action))
            .on_action(cx.listener(Self::select_highlight_tool_from_action))
            .on_action(cx.listener(Self::select_image_tool_from_action))
            .on_action(cx.listener(Self::select_snapshot_tool_from_action))
            .on_action(cx.listener(Self::toggle_edit_pdf_from_action))
            .on_action(cx.listener(Self::select_length_tool_from_action))
            .on_action(cx.listener(Self::select_all_annotations_from_action))
            .on_action(cx.listener(Self::select_all_markups_from_action))
            .on_action(cx.listener(Self::insert_page_before_from_action))
            .on_action(cx.listener(Self::insert_page_after_from_action))
            .on_action(cx.listener(Self::insert_page_at_end_from_action))
            .on_action(cx.listener(Self::duplicate_pages_from_action))
            .on_action(cx.listener(Self::delete_pages_from_action))
            .on_action(cx.listener(Self::insert_table_row_above_from_action))
            .on_action(cx.listener(Self::insert_table_row_below_from_action))
            .on_action(cx.listener(Self::delete_table_row_from_action))
            .on_action(cx.listener(Self::explode_block_from_action))
            .on_action(cx.listener(Self::copy_pages_from_action))
            .on_action(cx.listener(Self::cut_pages_from_action))
            .on_action(cx.listener(Self::paste_pages_from_action))
            .on_action(cx.listener(Self::select_all_pages_from_action))
            .on_action(cx.listener(Self::clear_page_selection_from_action))
            .on_action(cx.listener(Self::rotate_pages_left_from_action))
            .on_action(cx.listener(Self::rotate_pages_right_from_action))
            .on_action(cx.listener(Self::merge_documents_from_action))
            .on_action(cx.listener(Self::copy_annotations_from_action))
            .on_action(cx.listener(Self::cut_annotations_from_action))
            .on_action(cx.listener(Self::paste_annotations_from_action))
            .on_action(cx.listener(Self::paste_here_from_action))
            .on_action(cx.listener(Self::delete_annotations_from_action))
            // A panel control that leaves the typing (the lock) gives the
            // keyboard to the page, so Delete and the other page keys act.
            .on_action(cx.listener(|workspace, _: &FocusPage, window, cx| {
                workspace.release_search_query_focus();
                workspace.workspace_focus.focus(window, cx);
            }))
            .on_action(cx.listener(Self::undo_annotations_from_action))
            .on_action(cx.listener(Self::redo_annotations_from_action))
            .on_action(cx.listener(Self::undo_document_from_toolbar))
            .on_action(cx.listener(Self::redo_document_from_toolbar))
            .on_action(cx.listener(|workspace, _: &Escape, window, cx| {
                // Escape during a property slider's drag puts its value back.
                if workspace.cancel_property_slider_drag(window, cx) {
                    return;
                }
                let pending_editor_focused = workspace
                    .pending_text_box_focus(cx)
                    .is_some_and(|focus| focus.is_focused(window));
                if workspace.signature_popover_open
                    || window.has_active_dialog(cx)
                    || window.has_active_sheet(cx)
                    || (window.has_focused_input(cx) && !pending_editor_focused)
                {
                    cx.propagate();
                    return;
                }
                // Escape first clears a size typed for the markup being drawn.
                if workspace.size_entry_escape(cx) {
                    return;
                }
                // Escape ends a content selection in Edit PDF mode.
                if workspace.content_selection.is_some() {
                    workspace.clear_content_selection(cx);
                    return;
                }
                // Escape finishes the text being typed, keeping it, as a click
                // away does.
                if workspace.pending_text_box_editor.is_some() {
                    let new_text_box =
                        workspace
                            .pending_text_box_editor
                            .as_ref()
                            .is_some_and(|editor| {
                                matches!(editor.target, PendingTextEditorTarget::NewTextBox { .. })
                            });
                    // A Text Box keeps a draft it cannot save for recovery; a
                    // caption's (Callout, Cloud+, Dimension) is dropped.
                    let caption =
                        workspace
                            .pending_text_box_editor
                            .as_ref()
                            .is_some_and(|editor| {
                                !matches!(
                                    editor.target,
                                    PendingTextEditorTarget::NewTextBox { .. }
                                        | PendingTextEditorTarget::ExistingTextBox { .. }
                                )
                            });
                    match workspace.commit_pending_text_box(cx) {
                        Ok(_) => {
                            if new_text_box {
                                workspace.text_box_return_focus.focus(window, cx);
                            } else {
                                workspace.workspace_focus.focus(window, cx);
                            }
                        }
                        // Text that cannot be kept (a Dimension's non-ASCII
                        // caption) is dropped, leaving the markup as it was,
                        // and the status bar says why.
                        Err(error) if caption => {
                            if let Some(editor) = workspace.pending_text_box_editor.take() {
                                workspace.set_status(
                                    editor.document_id,
                                    error,
                                    StatusSeverity::Error,
                                );
                            }
                            workspace.pending_text_box_subscriptions.clear();
                            workspace.text_box_commit_error = None;
                            workspace.workspace_focus.focus(window, cx);
                            cx.notify();
                        }
                        Err(error) => {
                            workspace.text_box_commit_error = Some(error);
                            cx.notify();
                        }
                    }
                    return;
                }
                if workspace.cancel_calibration_pick(window, cx) {
                    return;
                }
                let Some(document_id) = workspace.active_document_id else {
                    cx.propagate();
                    return;
                };
                // Escape clears what the page shows first: a selection, a
                // drawing, a tool. Only when nothing is left does it close
                // the find bar, then the highlights of a search result.
                if !workspace.escape_has_page_state(document_id, cx) {
                    if workspace.find_bar_open() {
                        workspace.close_find_bar(window, cx);
                        return;
                    }
                    if workspace.search_marks.take().is_some() {
                        cx.notify();
                        return;
                    }
                }
                workspace.pan_tool_active = false;
                workspace.pan_drag = None;
                workspace.text_selection = None;
                workspace.space_pan_hold.clear_stash();
                workspace.active_annotation_pointer = None;
                workspace.text_box_placement = None;
                workspace.placement_press = None;
                if let Some(session) = workspace.session(document_id, cx).cloned() {
                    session.update(cx, |session, cx| {
                        let _ = session.annotations.cancel(PointerCancelReason::ToolChanged);
                        let _ = session.annotations.set_tool(AnnotationTool::Select);
                        session.annotations.clear_selection(document_id.value());
                        cx.notify();
                    });
                }
                workspace.annotation_statuses.remove(&document_id);
                cx.notify();
            }))
            .size_full()
            .min_h(crate::layout_metrics::scaled(360.))
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
    }

    pub(super) fn canvas_pointer_event_bridge(&self, cx: &mut Context<Self>) -> Canvas<()> {
        let down_control = cx.entity().downgrade();
        let move_control = cx.entity().downgrade();
        let up_control = cx.entity().downgrade();
        let exit_control = cx.entity().downgrade();
        canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                window.on_mouse_event({
                    let middle_down_control = down_control.clone();
                    move |event: &MouseDownEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture
                            || event.button != MouseButton::Middle
                            || crate::overlay_state::press_owned_by_overlay(window, cx)
                            || middle_down_control
                                .read_with(cx, |workspace, _| {
                                    workspace.viewport_press_occluded(event.position, window)
                                })
                                .unwrap_or(true)
                        {
                            return;
                        }
                        let started = middle_down_control
                            .update(cx, |workspace, cx| {
                                workspace.begin_middle_button_pan(event.position, cx)
                            })
                            .unwrap_or(false);
                        if started {
                            window.prevent_default();
                        }
                    }
                });
                window.on_mouse_event({
                    let middle_up_control = up_control.clone();
                    move |event: &MouseUpEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture || event.button != MouseButton::Middle {
                            return;
                        }
                        let ended = middle_up_control
                            .update(cx, |workspace, cx| {
                                workspace.end_middle_button_pan(event.position, cx)
                            })
                            .unwrap_or(false);
                        if ended {
                            window.prevent_default();
                        }
                    }
                });
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
                        return;
                    }
                    // A press while a popover, menu or dialog is open only
                    // dismisses it (or acts inside it); it never also starts a
                    // canvas selection or edit, and a double click that began
                    // with it counts from the click after it.
                    if crate::overlay_state::press_owned_by_overlay(window, cx) {
                        let _ = down_control.update(cx, |workspace, _| {
                            workspace.note_overlay_press(event.click_count)
                        });
                        return;
                    }
                    // A press on anything drawn over the page (the in-window
                    // menu bar's menus, notifications) belongs to that layer:
                    // it must not click through to the document beneath.
                    if down_control
                        .read_with(cx, |workspace, _| {
                            workspace.viewport_press_occluded(event.position, window)
                        })
                        .unwrap_or(true)
                    {
                        return;
                    }
                    let started = down_control
                        .update(cx, |workspace, cx| {
                            workspace.begin_annotation_pointer(
                                event.position,
                                event.modifiers,
                                event.click_count,
                                // The press that activates an inactive window
                                // only activates it on macOS, as AppKit
                                // documents do; elsewhere it acts.
                                cfg!(target_os = "macos") && event.first_mouse,
                                window,
                                cx,
                            )
                        })
                        .unwrap_or(false);
                    if started {
                        window.prevent_default();
                    }
                });
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let middle_panning = event.pressed_button == Some(MouseButton::Middle)
                        && move_control
                            .read_with(cx, |workspace, _| workspace.pan_drag.is_some())
                            .unwrap_or(false);
                    if event.pressed_button != Some(MouseButton::Left) && !middle_panning {
                        let handled = move_control
                            .update(cx, |workspace, cx| {
                                if workspace
                                    .active_annotation_pointer
                                    .is_some_and(|active| active.placement_pending)
                                {
                                    workspace.update_annotation_pointer(
                                        event.position,
                                        event.modifiers,
                                        cx,
                                    )
                                } else if workspace.cancel_active_annotation_pointer(cx) {
                                    true
                                } else {
                                    workspace.update_annotation_hover(
                                        event.position,
                                        event.modifiers,
                                        cx,
                                    )
                                }
                            })
                            .unwrap_or(false);
                        if handled {
                            window.prevent_default();
                        }
                        return;
                    }
                    let updated = move_control
                        .update(cx, |workspace, cx| {
                            workspace.update_annotation_pointer(event.position, event.modifiers, cx)
                        })
                        .unwrap_or(false);
                    if updated {
                        window.prevent_default();
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
                        return;
                    }
                    let finished = up_control
                        .update(cx, |workspace, cx| {
                            let finished = workspace.finish_annotation_pointer(
                                event.position,
                                event.modifiers,
                                window,
                                cx,
                            );
                            // The cursor reflects what is under the pointer
                            // now, without waiting for the next move.
                            if finished {
                                workspace.update_annotation_hover(
                                    event.position,
                                    event.modifiers,
                                    cx,
                                );
                            }
                            finished
                        })
                        .unwrap_or(false);
                    if finished {
                        window.prevent_default();
                    }
                });
                window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let cancelled = exit_control
                        .update(cx, |workspace, cx| {
                            let hover_cleared = workspace.clear_hover_candidate(cx);
                            if workspace
                                .active_annotation_pointer
                                .is_some_and(|active| active.placement_pending)
                            {
                                hover_cleared
                            } else {
                                workspace.cancel_active_annotation_pointer(cx) || hover_cleared
                            }
                        })
                        .unwrap_or(false);
                    if cancelled {
                        window.prevent_default();
                    }
                });
            },
        )
        .absolute()
        .left_0()
        .bottom_0()
        .size(px(1.))
    }
}
