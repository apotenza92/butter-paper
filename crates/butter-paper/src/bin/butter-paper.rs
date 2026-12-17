#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use butter_paper::application_close_workspace::{
    ApplicationCloseCancelled, ApplicationCloseCheckpointPublisher, ApplicationCloseShell,
    ApplicationCloseWorkspace, RequestApplicationClose, RequestApplicationQuit,
};
#[cfg(feature = "development-pdfium-override")]
use butter_paper::application_shell::application_data_directory;
use butter_paper::application_shell::{
    ApplicationShellPreferences, ApplicationShellPreferencesStore, LockImageProportions,
    MergeAllWindows, MinimiseWindow, MoveDocumentToNewWindow, NewWindow, OpenDocumentsIn,
    OpenDocumentsInNewTab, OpenDocumentsInNewWindow, OpenDocumentsInPreference, OpenReleasePage,
    PageAppearancePreference, PageTurningPreference, ReverseScrollZoom, SetAppAppearanceDark,
    SetAppAppearanceLight, SetAppAppearanceMatchSystem, SetAsDefaultPdfApp,
    SetPageAppearanceForceDark, SetPageAppearanceMatchApp, SetPageAppearanceOriginal,
    SetPageTurningBalanced, SetPageTurningDeliberate, SetPageTurningResponsive, SetZoomSpeedCoarse,
    SetZoomSpeedFine, SetZoomSpeedStandard, ToggleApplicationFullScreen, ToggleApplicationMenuBar,
    ToggleLockImageProportions, ToggleReverseScrollZoom, ZoomSpeedPreference, ZoomWindow,
    focus_initial_command_context, init_application_shell_actions,
};
use butter_paper::document_recovery_store::{DocumentRecoveryStore, RecoverySourceKind};
use butter_paper::document_tab_bar::TemplateCatalogItem;
use butter_paper::document_windows::{WindowCheckpointPublisher, WindowSessionCoordinator};
use butter_paper::document_workspace::{
    DeferredStartupOpen, DocumentId, DocumentOpenBatchRequest, DocumentOpenOrigin,
    DocumentTabTransferEvent, DocumentWorkspace, DocumentWorkspaceEvidenceSnapshot,
    DocumentWorkspaceTemplateCommand, PaintedPageEvidence, PdfDocumentSaver, PdfiumWorkerBackend,
    StartupRecoveryAvailability, StartupRecoveryItem, init_document_workspace_actions,
    register_document_workspace_actions_for,
};
use butter_paper::generated_document::GeneratedDocumentStore;
use butter_paper::macos_process_lifecycle::AppRootLifecycleReceipt;
use butter_paper::mouse_wheel::{PageTurning, ZoomSpeed};
use butter_paper::native_application::{
    ApplicationMenuShellState, NativeApplicationMenuState, NativeDocumentIngress,
    install_native_application_menus_with_shell, install_native_platform_menus,
};
use butter_paper::native_launch::{
    NativeLaunchAction, NativeLaunchConfig, NativeLaunchResolution, NativeLaunchSessionSource,
    NativeLaunchWarning,
};
#[cfg(all(not(feature = "development-pdfium-override"), target_os = "linux"))]
use butter_paper::native_platform_storage::linux_production_storage;
#[cfg(all(not(feature = "development-pdfium-override"), target_os = "windows"))]
use butter_paper::native_platform_storage::windows_production_storage;
#[cfg(all(not(feature = "development-pdfium-override"), target_os = "macos"))]
use butter_paper::native_release_identity::{
    attest_current_release, current_user_home_directory, display_fatal_launch_error,
};
use butter_paper::native_runtime_layout::{
    NativeRuntimeLayout, NativeRuntimeMode, require_explicit_development_authority,
};
#[cfg(all(not(feature = "development-pdfium-override"), target_os = "macos"))]
use butter_paper::native_storage_layout::NativeProductionStorage;
use butter_paper::native_storage_layout::NativeReleaseChannel;
use butter_paper::native_storage_layout::NativeStorageLayout;
use butter_paper::perf_capture_signal::{CaptureSignalError, CaptureSignalGuard};
use butter_paper::perf_protocol::{PerfProtocol, StdoutSink, fields};
use butter_paper::perf_scenario::{
    CaptureCleanupReason, CaptureOrchestrationCoordinator, LogicalBounds, LogicalSize,
    OpenPdfQualification, PageSizePoints, PerfRunConfig, PresentedCropEvidence,
    PresentedCropEvidenceInput, PresentedCropSignalDisposition, QualificationError,
    map_presented_crop_evidence, merge_presented_crop_open_events,
};
use butter_paper::recent_signature_store::{
    PlatformSignatureKeyStore, RECENT_SIGNATURES_FILE_NAME, RecentSignatureStore,
};
use butter_paper::session_manifest::{
    SessionManifestStore, SessionRecoverySnapshot, SessionRestorePlan,
};
use butter_paper::system_theme::follow_window_appearance_with_application_zoom;
use butter_paper::template_manager::{
    PersistentTemplateManager, TemplateManagerView, legacy_blank_request_from_json,
    route_workspace_template_command,
};
use butter_paper::window_title_bar::{
    APPLICATION_TITLE, format_window_title_for_application, title_bar_window_options,
};
#[cfg(not(target_os = "macos"))]
use butter_paper::window_title_bar::{uses_window_title_bar, window_title_bar};
#[cfg(not(target_os = "macos"))]
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyWindowHandle, App, AppContext as _, ClickEvent, Context, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, WindowBounds,
    WindowOptions, div, px, size,
};
use gpui_component::{ActiveTheme as _, Root, WindowExt as _, menu::AppMenuBar, v_flex};
use serde_json::json;
use std::{
    cell::Cell,
    ffi::{OsStr, OsString},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
struct PerfCleanupProbe {
    worker_pid: Option<u32>,
    deadline_ms: f64,
    reason: CaptureCleanupReason,
}

struct PerfStoryRuntime {
    config: PerfRunConfig,
    origin: Instant,
    protocol: PerfProtocol<StdoutSink>,
    document_id: Option<DocumentId>,
    worker_pid: Option<u32>,
    qualification: Option<OpenPdfQualification>,
    first_render_entered: bool,
    first_frame_observed: bool,
    launch_completed: bool,
    #[cfg(feature = "benchmark-evidence")]
    launch_input_samples_before: Option<u64>,
    presentation_pending: bool,
    presentation_callback_scheduled: bool,
    capture_signal: Option<CaptureSignalGuard>,
    capture: CaptureOrchestrationCoordinator,
    cleanup_probe: Option<PerfCleanupProbe>,
    failed: bool,
}

const DEVELOPMENT_SIGNATURE_KEYCHAIN_SERVICE: &str =
    "com.butterpaper.gpui-migration.recent-signatures";

struct ResolvedStorageContext {
    layout: NativeStorageLayout,
    preferences: ApplicationShellPreferences,
    /// Stable for development storage; the attested channel in production.
    release_channel: NativeReleaseChannel,
    signature_keychain_service: &'static str,
    application_title: &'static str,
}

fn exit_for_launch_failure(context: &str, error: &str) -> ! {
    let message = format!("{context}: {error}");
    eprintln!("{message}");
    #[cfg(all(not(feature = "development-pdfium-override"), target_os = "macos"))]
    display_fatal_launch_error(&message);
    #[cfg(target_os = "windows")]
    display_windows_fatal_launch_error(&message);
    std::process::exit(2);
}

#[cfg(target_os = "windows")]
fn display_windows_fatal_launch_error(detail: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MB_ICONERROR, MB_OK, MB_TASKMODAL, MessageBoxW,
    };

    let text = wide_null_terminated(detail);
    let title = wide_null_terminated("Butter Paper could not start");
    // A GUI-subsystem executable has no visible console for startup errors.
    // Keep this synchronous so the user can read the diagnostic before exit.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR | MB_TASKMODAL,
        );
    }
}

#[cfg(target_os = "windows")]
fn wide_null_terminated(value: &str) -> Vec<u16> {
    value
        .replace('\0', "�")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect()
}

impl PerfStoryRuntime {
    fn new(config: PerfRunConfig) -> Result<Self, CaptureSignalError> {
        let capture_signal = if config.requires_presented_crop_signal() {
            Some(CaptureSignalGuard::install()?)
        } else {
            None
        };
        let origin = Instant::now();
        let mut protocol =
            PerfProtocol::new(config.scenario.clone(), std::process::id(), StdoutSink);
        protocol
            .emit_at("process-start", 0., Default::default())
            .unwrap();
        protocol
            .emit_at("process-main-enter", 0., Default::default())
            .unwrap();
        protocol
            .emit_at("open-window-requested", 0., Default::default())
            .unwrap();
        Ok(Self {
            config,
            origin,
            protocol,
            document_id: None,
            worker_pid: None,
            qualification: None,
            first_render_entered: false,
            first_frame_observed: false,
            launch_completed: false,
            #[cfg(feature = "benchmark-evidence")]
            launch_input_samples_before: None,
            presentation_pending: false,
            presentation_callback_scheduled: false,
            capture_signal,
            capture: CaptureOrchestrationCoordinator::new(),
            cleanup_probe: None,
            failed: false,
        })
    }

    fn elapsed_ms(&self) -> f64 {
        self.origin.elapsed().as_secs_f64() * 1_000.
    }

    fn emit(&mut self, event: &str, details: serde_json::Map<String, serde_json::Value>) {
        self.protocol
            .emit_at(event, self.elapsed_ms(), details)
            .expect("performance events must preserve protocol-owned fields and time order");
    }

    fn fail(&mut self, error: impl Into<String>) {
        if self.failed {
            return;
        }
        self.failed = true;
        self.emit("scenario-failed", fields([("error", json!(error.into()))]));
    }
}

struct ComponentStory {
    document_workspace: Entity<DocumentWorkspace>,
    app_menu_bar: Entity<AppMenuBar>,
    app_menu_bar_focus: FocusHandle,
    window_handle: AnyWindowHandle,
    menu_bar_visible: bool,
    menu_bar_visibility_supported: bool,
    template_manager: Option<Entity<TemplateManagerView>>,
    session_store: Option<Arc<SessionManifestStore>>,
    last_observed_recovery_snapshot:
        Option<butter_paper::session_manifest::SessionRecoverySnapshot>,
    pending_recovery_snapshot: Option<butter_paper::session_manifest::SessionRecoverySnapshot>,
    recovery_marker_task: Option<Task<()>>,
    _document_workspace_subscription: Subscription,
    _template_command_subscription: Option<Subscription>,
    _app_menu_bar_focus_out_subscription: Subscription,
    _focus_lost_subscription: Subscription,
    _system_theme_subscription: Subscription,
    last_native_menu_state: Option<NativeApplicationMenuState>,
    last_in_window_menu_state: Option<NativeApplicationMenuState>,
    last_native_menu_shell_state: Option<ApplicationMenuShellState>,
    application_title: &'static str,
    window_title: String,
    has_focused_input: bool,
    perf: Option<PerfStoryRuntime>,
}

impl ComponentStory {
    fn new(
        document_workspace: Entity<DocumentWorkspace>,
        app_menu_bar: Entity<AppMenuBar>,
        menu_bar_visibility_supported: bool,
        template_manager: Option<Entity<TemplateManagerView>>,
        session_store: Option<Arc<SessionManifestStore>>,
        perf: Option<PerfStoryRuntime>,
        application_title: &'static str,
        system_theme_subscription: Subscription,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let document_workspace_subscription = cx.observe_in(
            &document_workspace,
            window,
            |story, workspace, window, cx| {
                // A drag notifies on every pointer move; menus, title and the
                // recovery marker settle on the notify that ends it.
                if workspace.read(cx).pointer_gesture_active() {
                    return;
                }
                story.sync_native_application_menu(cx);
                story.sync_template_operation_state(cx);
                story.sync_window_title(window, cx);
                story.schedule_recovery_marker_checkpoint(cx);
            },
        );
        if template_manager.is_some() {
            document_workspace.update(cx, |workspace, _| {
                workspace.use_external_template_authority(true);
            });
        }
        let template_command_subscription = template_manager.as_ref().map(|_| {
            cx.subscribe_in(
                &document_workspace,
                window,
                |story, _, event: &DocumentWorkspaceTemplateCommand, window, cx| {
                    let Some(manager) = story.template_manager.as_ref() else {
                        return;
                    };
                    route_workspace_template_command(manager, event, window, cx);
                },
            )
        });
        if let Some(manager) = template_manager.as_ref() {
            cx.observe(manager, |story, _, cx| story.sync_template_catalog(cx))
                .detach();
        }
        let app_menu_bar_focus = cx.focus_handle();
        let app_menu_bar_focus_out_subscription =
            cx.on_focus_out(&app_menu_bar_focus, window, |_story, _, window, cx| {
                let story = cx.entity().downgrade();
                window.on_next_frame(move |window, cx| {
                    let _ = story.update(cx, |story, cx| {
                        if !story.app_menu_bar_focus.contains_focused(window, cx)
                            && !gpui_component::GlobalState::is_in_deferred_context(cx)
                        {
                            story.sync_native_application_menu(cx);
                        }
                    });
                });
                window.refresh();
            });
        let focus_lost_subscription = cx.on_focus_lost(window, |story, window, cx| {
            let document = story.document_workspace.read(cx).focus_handle();
            butter_paper::application_shell::restore_lost_focus(&document, window, cx);
        });
        let menu_bar_visible = !menu_bar_visibility_supported
            || shared_application(cx).preferences.get().menu_bar_visible();
        cx.set_global(butter_paper::application_settings::InAppMenuBarShown(
            menu_bar_visible,
        ));
        // The active document window owns the application menus; refresh them
        // and any template changes made in another window when this one
        // becomes active.
        record_window_bounds(window, cx);
        cx.observe_window_bounds(window, |_, window, cx| record_window_bounds(window, cx))
            .detach();
        cx.observe_window_activation(window, |story, window, cx| {
            if !window.is_window_active() {
                return;
            }
            if cx.has_global::<DocumentWindows>() {
                cx.global_mut::<DocumentWindows>().last_active = Some(window.window_handle());
            }
            story.last_native_menu_state = None;
            story.last_in_window_menu_state = None;
            story.last_native_menu_shell_state = None;
            // Files may have moved or been deleted while the app was in the background.
            if cx.has_global::<DocumentWindows>() {
                shared_application(cx)
                    .recent_documents
                    .update(cx, |history, cx| history.refresh(cx));
            }
            if let Some(manager) = story.template_manager.clone()
                && !window.has_active_dialog(cx)
            {
                manager.update(cx, |manager, cx| manager.reload_from_shared(cx));
            }
            story.sync_native_application_menu(cx);
        })
        .detach();
        let mut story = Self {
            document_workspace,
            app_menu_bar,
            app_menu_bar_focus,
            window_handle: window.window_handle(),
            menu_bar_visible,
            menu_bar_visibility_supported,
            template_manager,
            session_store,
            last_observed_recovery_snapshot: None,
            pending_recovery_snapshot: None,
            recovery_marker_task: None,
            _document_workspace_subscription: document_workspace_subscription,
            _template_command_subscription: template_command_subscription,
            _app_menu_bar_focus_out_subscription: app_menu_bar_focus_out_subscription,
            _focus_lost_subscription: focus_lost_subscription,
            _system_theme_subscription: system_theme_subscription,
            last_native_menu_state: None,
            last_in_window_menu_state: None,
            last_native_menu_shell_state: None,
            application_title,
            window_title: String::new(),
            has_focused_input: false,
            perf,
        };
        story.sync_native_application_menu(cx);
        story.sync_template_catalog(cx);
        story.sync_window_title(window, cx);
        story
    }

    fn schedule_recovery_marker_checkpoint(&mut self, cx: &mut Context<Self>) {
        let Some(store) = self.session_store.clone() else {
            return;
        };
        // One marker covers every window, so a crash in any of them is flagged.
        let snapshot = {
            let workspaces = document_window_workspaces(cx);
            let workspaces = if workspaces.is_empty() {
                vec![self.document_workspace.clone()]
            } else {
                workspaces
            };
            if workspaces
                .iter()
                .any(|workspace| workspace.read(cx).active_document_open_batches() > 0)
            {
                return;
            }
            let snapshot = SessionRecoverySnapshot::merged(
                workspaces
                    .iter()
                    .map(|workspace| workspace.read(cx).session_recovery_snapshot(cx)),
            );
            if snapshot.is_empty()
                && workspaces
                    .iter()
                    .any(|workspace| workspace.read(cx).session_recovery_warning().is_some())
            {
                return;
            }
            snapshot
        };
        if self.last_observed_recovery_snapshot.as_ref() == Some(&snapshot) {
            return;
        }
        self.last_observed_recovery_snapshot = Some(snapshot.clone());
        self.pending_recovery_snapshot = Some(snapshot);
        let executor = cx.background_executor().clone();
        self.recovery_marker_task = Some(cx.spawn(async move |entity, cx| {
            executor.timer(Duration::from_millis(250)).await;
            let Ok(Some(snapshot)) =
                entity.update(cx, |story, _| story.pending_recovery_snapshot.take())
            else {
                return;
            };
            let result = executor
                .spawn(async move { store.replace_recovery_marker(&snapshot) })
                .await;
            if let Err(error) = result {
                eprintln!("unable to publish the dirty-session marker: {error:?}");
            }
        }));
    }

    fn sync_window_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (names, active_index) = {
            let workspace = self.document_workspace.read(cx);
            let active_document_id = workspace.active_document_id();
            let sessions = workspace.sessions();
            (
                sessions
                    .iter()
                    .map(|session| session.read(cx).title().to_owned())
                    .collect::<Vec<_>>(),
                sessions
                    .iter()
                    .position(|session| Some(session.read(cx).id()) == active_document_id),
            )
        };
        let names = names.iter().map(String::as_str).collect::<Vec<_>>();
        let title =
            format_window_title_for_application(&names, active_index, self.application_title);
        if self.window_title == title {
            return;
        }
        window.set_window_title(&title);
        self.window_title = title;
        cx.notify();
    }

    fn sync_template_catalog(&mut self, cx: &mut Context<Self>) {
        let Some(manager) = self.template_manager.as_ref() else {
            return;
        };
        let (templates, last_used_id, default_orientation, storage_busy) = {
            let manager = manager.read(cx);
            let model = manager.model();
            (
                model
                    .records()
                    .iter()
                    .map(|record| {
                        TemplateCatalogItem::new(record.id(), record.name())
                            .with_preview(record.preview())
                    })
                    .collect(),
                model.last_used_id().to_owned(),
                model.last_used_orientation(),
                manager.is_storage_busy(),
            )
        };
        self.document_workspace.update(cx, |workspace, cx| {
            workspace.apply_template_catalog(templates, last_used_id, default_orientation, cx);
            workspace.set_template_operation_state(storage_busy, cx);
        });
    }

    fn sync_template_operation_state(&mut self, cx: &mut Context<Self>) {
        let storage_busy = self
            .template_manager
            .as_ref()
            .is_some_and(|manager| manager.read(cx).is_storage_busy());
        self.document_workspace.update(cx, |workspace, cx| {
            workspace.set_template_operation_state(storage_busy, cx);
        });
    }

    fn update_application_preferences(
        &self,
        cx: &App,
        update: impl FnOnce(&mut ApplicationShellPreferences),
    ) {
        let shared = shared_application(cx);
        let mut preferences = shared.preferences.get();
        update(&mut preferences);
        shared.preferences.set(preferences);
        if let Err(error) = shared.preferences_store.save(preferences) {
            eprintln!("unable to save Butter Paper application preferences: {error}");
        }
    }

    fn toggle_menu_bar(
        &mut self,
        _: &ToggleApplicationMenuBar,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.menu_bar_visibility_supported {
            return;
        }
        let visible = !self.menu_bar_visible;
        self.update_application_preferences(cx, |preferences| {
            preferences.set_menu_bar_visible(visible)
        });

        // Let PopupMenu finish its own dismissal and focus restoration before
        // replacing the in-window projection, especially when hiding the bar.
        // The preference applies to every window.
        cx.defer(move |cx| {
            cx.set_global(butter_paper::application_settings::InAppMenuBarShown(
                visible,
            ));
            for story in document_window_stories(cx) {
                story.update(cx, |story, cx| {
                    story.menu_bar_visible = visible;
                    story.sync_native_application_menu(cx);
                    cx.notify();
                });
            }
        });
        cx.notify();
    }

    fn toggle_reverse_scroll_zoom(&mut self, cx: &mut Context<Self>) {
        let reverse = !shared_application(cx)
            .preferences
            .get()
            .reverse_scroll_zoom();
        self.update_application_preferences(cx, |preferences| {
            preferences.set_reverse_scroll_zoom(reverse)
        });
        cx.set_global(ReverseScrollZoom(reverse));
        let story = cx.entity().downgrade();
        cx.defer(move |cx| {
            let _ = story.update(cx, |story, cx| story.sync_native_application_menu(cx));
        });
        cx.notify();
    }

    fn toggle_full_screen(
        &mut self,
        _: &ToggleApplicationFullScreen,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        window.toggle_fullscreen();
        window.refresh();
    }

    fn open_release_page(&mut self, _: &OpenReleasePage, _: &mut Window, cx: &mut Context<Self>) {
        cx.open_url(butter_paper::application_shell::APPLICATION_RELEASES_URL);
    }

    fn begin_perf_open(&mut self, cx: &mut Context<Self>) {
        let Some(perf) = self.perf.as_ref() else {
            return;
        };
        if perf.document_id.is_some() || perf.failed {
            return;
        }
        let path = perf.config.pdfs[0].clone();
        let document_id = self
            .document_workspace
            .update(cx, |workspace, cx| workspace.open_path(path, cx));
        self.perf.as_mut().expect("runtime exists").document_id = Some(document_id);
        let Some(snapshot) = self
            .document_workspace
            .read(cx)
            .evidence_snapshot(document_id, cx)
        else {
            self.fail_perf_and_begin_cleanup(
                "the opened document did not create a stable session",
                cx,
            );
            return;
        };
        let perf = self.perf.as_mut().expect("runtime exists");
        perf.worker_pid = snapshot.worker_pid;
        perf.emit(
            "pdf-open-requested",
            fields([
                ("document_id", json!(document_id.value())),
                ("generation", json!(snapshot.request_generation)),
            ]),
        );
        perf.qualification = Some(OpenPdfQualification::new(
            document_id,
            snapshot.request_generation,
            perf.config.command_id.clone(),
        ));
    }

    fn restore_perf_capture_signal(&mut self) -> Option<String> {
        let signal = self
            .perf
            .as_mut()
            .and_then(|perf| perf.capture_signal.take());
        signal.and_then(|signal| {
            signal
                .restore()
                .err()
                .map(|error| format!("capture signal restoration failed: {error}"))
        })
    }

    fn fail_perf_and_begin_cleanup(&mut self, error: impl Into<String>, cx: &mut Context<Self>) {
        let error = error.into();
        let Some(perf) = self.perf.as_mut() else {
            return;
        };
        perf.fail(error);
        if perf.cleanup_probe.is_some() {
            return;
        }
        perf.capture.begin_failure_cleanup();
        let document_id = perf.document_id;
        let worker_pid = perf.worker_pid;
        let now_ms = perf.elapsed_ms();
        if let Some(restoration_error) = self.restore_perf_capture_signal() {
            self.perf.as_mut().expect("runtime exists").emit(
                "capture-signal-restoration-failed",
                fields([("error", json!(restoration_error))]),
            );
        }
        if let Some(document_id) = document_id {
            let _ = self.document_workspace.update(cx, |workspace, cx| {
                workspace.close_document(document_id, cx)
            });
        }
        let perf = self.perf.as_mut().expect("runtime exists");
        perf.emit(
            "failure-resource-cleanup-requested",
            fields([
                ("document_id", json!(document_id.map(DocumentId::value))),
                ("worker_pid", json!(worker_pid)),
            ]),
        );
        perf.cleanup_probe = Some(PerfCleanupProbe {
            worker_pid,
            deadline_ms: now_ms + 5_000.,
            reason: CaptureCleanupReason::Failure,
        });
    }

    #[cfg(feature = "benchmark-evidence")]
    fn complete_perf_launch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(perf) = self.perf.as_mut() else {
            return;
        };
        if perf.launch_completed || perf.failed {
            return;
        }
        let Some(input_latency_samples_before) = perf.launch_input_samples_before else {
            perf.fail("native launch input arrived before the GPUI latency baseline");
            return;
        };
        let snapshot = window.input_latency_snapshot();
        let input_latency_samples_after = snapshot.latency_histogram.len();
        if input_latency_samples_after <= input_latency_samples_before {
            perf.fail("the native input did not produce a GPUI input-to-draw sample");
            return;
        }
        perf.launch_completed = true;
        perf.emit(
            "viewer-native-launch-evidence",
            fields([
                ("command_id", json!("viewer:launch-cold")),
                ("native_input_observed", json!(true)),
                ("input_api", json!("XTEST-pointer")),
                ("input_latency_samples_before", json!(input_latency_samples_before)),
                ("input_latency_samples_after", json!(input_latency_samples_after)),
                (
                    "input_to_application_draw_ack_p50_ns",
                    json!(snapshot.latency_histogram.value_at_quantile(0.5)),
                ),
                (
                    "input_to_application_draw_ack_p95_ns",
                    json!(snapshot.latency_histogram.value_at_quantile(0.95)),
                ),
                (
                    "receipt_scope",
                    json!("gpui-input-latency-histogram-to-platform-draw-submission-not-physical-scanout"),
                ),
                ("gpui_platform_draw_submitted", json!(true)),
                ("interactive_shell", json!(true)),
                ("physical_scanout_observed", json!(false)),
                ("decision_timing_eligible", json!(false)),
            ]),
        );
        perf.emit(
            "comparison-command-complete",
            fields([("command_id", json!("small:launch-cold"))]),
        );
        self.begin_perf_open(cx);
        window.refresh();
        cx.notify();
    }

    fn complete_semantic_launch_diagnostic(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(perf) = self.perf.as_mut() else {
            return;
        };
        if perf.launch_completed || perf.failed {
            return;
        }
        perf.launch_completed = true;
        perf.emit(
            "viewer-semantic-launch-diagnostic",
            fields([
                ("command_id", json!("small:launch-cold")),
                ("decision_timing_eligible", json!(false)),
            ]),
        );
        perf.emit(
            "comparison-command-complete",
            fields([("command_id", json!("small:launch-cold"))]),
        );
        self.begin_perf_open(cx);
        window.refresh();
        cx.notify();
    }

    fn observe_perf_activation(
        &mut self,
        _: &ClickEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(perf) = self.perf.as_ref() else {
            return;
        };
        if perf.config.input_lane != "native-x11-xtest" || perf.launch_completed {
            return;
        }
        #[cfg(not(feature = "benchmark-evidence"))]
        {
            self.perf
                .as_mut()
                .expect("performance runtime exists")
                .fail("native X11 evidence requires the benchmark-evidence feature");
            cx.notify();
        }
        #[cfg(feature = "benchmark-evidence")]
        {
            let story = cx.entity().downgrade();
            _window.on_next_frame(move |window, _cx| {
                let story_after_present = story.clone();
                window.on_next_frame(move |window, cx| {
                    let _ = story_after_present.update(cx, |story, cx| {
                        story.complete_perf_launch(window, cx);
                    });
                });
                window.refresh();
            });
            _window.refresh();
            cx.notify();
        }
    }

    fn observe_perf_document(&mut self, cx: &mut Context<Self>) -> bool {
        if self.perf.is_none() {
            return true;
        }
        let cleanup_probe = self
            .perf
            .as_ref()
            .expect("runtime presence was checked")
            .cleanup_probe;
        if let Some(cleanup) = cleanup_probe {
            let worker_exited = cleanup
                .worker_pid
                .is_none_or(|pid| !process_is_running(pid));
            let storage = NativeStorageLayout::performance(
                &self
                    .perf
                    .as_ref()
                    .expect("runtime exists")
                    .config
                    .cache_directory,
            )
            .expect("performance storage was validated before launch");
            let surfaces_released = storage.surfaces_released();
            if worker_exited && surfaces_released {
                let perf = self.perf.as_mut().expect("runtime exists");
                let reason = perf
                    .capture
                    .complete_resource_cleanup()
                    .expect("a cleanup probe must have an authorized reason");
                debug_assert_eq!(reason, cleanup.reason);
                if reason == CaptureCleanupReason::QualifiedSuccess {
                    let events = perf
                        .qualification
                        .as_mut()
                        .expect("successful cleanup follows qualification")
                        .confirm_cleanup(true, true)
                        .expect("verified cleanup must complete qualification");
                    for event in events {
                        perf.emit(event.name, event.fields);
                    }
                } else {
                    perf.emit(
                        "failure-resource-cleanup-complete",
                        fields([
                            ("worker_exited", json!(true)),
                            ("mapped_surfaces_released", json!(true)),
                        ]),
                    );
                }
                cx.defer(|cx| cx.quit());
                return true;
            }
            if self.perf.as_ref().expect("runtime exists").elapsed_ms() >= cleanup.deadline_ms {
                let error = format!(
                    "resource cleanup timed out: worker_exited={worker_exited} surfaces_released={surfaces_released}"
                );
                let perf = self.perf.as_mut().expect("runtime exists");
                if perf.failed {
                    perf.emit(
                        "failure-resource-cleanup-timeout",
                        fields([("error", json!(error))]),
                    );
                } else {
                    perf.fail(error);
                }
                cx.defer(|cx| cx.quit());
                return true;
            }
            return false;
        }
        if self.perf.as_ref().expect("runtime exists").failed {
            cx.defer(|cx| cx.quit());
            return true;
        }
        let capture_signal_pending = self
            .perf
            .as_ref()
            .expect("runtime exists")
            .capture_signal
            .as_ref()
            .is_some_and(CaptureSignalGuard::consume);
        if capture_signal_pending {
            let disposition = self
                .perf
                .as_mut()
                .expect("runtime exists")
                .capture
                .observe_signal(true);
            match disposition {
                Ok(PresentedCropSignalDisposition::ScheduleNextFrame) => {
                    cx.notify();
                }
                Ok(PresentedCropSignalDisposition::NoSignal) => {
                    unreachable!("a consumed SIGUSR1 must request the post-capture frame")
                }
                Err(error) => {
                    let error = format!("capture signal protocol failed: {error:?}");
                    self.fail_perf_and_begin_cleanup(error, cx);
                    return false;
                }
            }
        }
        let (now_ms, document_id) = {
            let perf = self.perf.as_ref().expect("runtime exists");
            (perf.elapsed_ms(), perf.document_id)
        };
        let Some(document_id) = document_id else {
            return false;
        };
        if self
            .perf
            .as_ref()
            .expect("runtime exists")
            .qualification
            .is_none()
        {
            return false;
        }
        let Some(snapshot) = self
            .document_workspace
            .read(cx)
            .evidence_snapshot(document_id, cx)
        else {
            self.fail_perf_and_begin_cleanup("the performance document session disappeared", cx);
            return false;
        };
        {
            let perf = self.perf.as_mut().expect("runtime exists");
            perf.worker_pid = snapshot.worker_pid.or(perf.worker_pid);
        }
        if let Some(error) = snapshot.failure.clone() {
            self.fail_perf_and_begin_cleanup(error, cx);
            return false;
        }
        if !snapshot.ready {
            return false;
        }
        let events = match self
            .perf
            .as_mut()
            .expect("runtime exists")
            .qualification
            .as_mut()
            .expect("qualification presence was checked")
            .observe(now_ms, &snapshot)
        {
            Ok(events) => events,
            Err(QualificationError::DocumentNotReady) => return false,
            Err(error) => {
                let error = format!("open qualification failed: {error:?}");
                self.fail_perf_and_begin_cleanup(error, cx);
                return false;
            }
        };
        let settled = events
            .iter()
            .any(|event| event.name == "viewer-generation-settled");
        for event in events {
            self.perf
                .as_mut()
                .expect("runtime exists")
                .emit(event.name, event.fields);
        }
        if settled {
            self.perf
                .as_mut()
                .expect("runtime exists")
                .presentation_pending = true;
            cx.notify();
        }
        false
    }

    fn presented_crop_evidence(
        &self,
        snapshot: &DocumentWorkspaceEvidenceSnapshot,
        window: &Window,
        cx: &App,
    ) -> Result<PresentedCropEvidence, String> {
        let painted = self
            .document_workspace
            .read(cx)
            .painted_page_evidence(snapshot.document_id, snapshot.current_page, cx)
            .ok_or_else(|| "the settled page has no current native prepaint evidence".to_owned())?;
        if painted.document_id != snapshot.document_id
            || painted.page_index != snapshot.current_page
            || painted.request_generation != snapshot.request_generation
            || painted.viewer_generation != snapshot.viewer_generation
            || snapshot.rendered_device_pixel_ratio.is_none_or(|ratio| {
                !ratio.is_finite() || (ratio - painted.rendered_dpr).abs() >= 0.001
            })
        {
            return Err("native prepaint evidence drifted from the settled document".to_owned());
        }
        self.presented_crop_evidence_from_paint(painted, window)
    }

    fn presented_crop_evidence_from_paint(
        &self,
        painted: PaintedPageEvidence,
        window: &Window,
    ) -> Result<PresentedCropEvidence, String> {
        let perf = self
            .perf
            .as_ref()
            .ok_or_else(|| "the performance runtime disappeared".to_owned())?;
        let fixture_id = perf
            .config
            .fixture_ids
            .first()
            .cloned()
            .ok_or_else(|| "the performance fixture identity disappeared".to_owned())?;
        let bounds = painted.contained_bounds;
        let viewport = window.viewport_size();
        map_presented_crop_evidence(PresentedCropEvidenceInput {
            comparison_command_id: perf.config.command_id.clone(),
            fixture_id,
            page_index: painted.page_index,
            page_size_points: PageSizePoints {
                width: f64::from(painted.source_pdf_page_size_points.0),
                height: f64::from(painted.source_pdf_page_size_points.1),
            },
            painted_outer_page_bounds_window_logical: LogicalBounds {
                x: f64::from(f32::from(bounds.origin.x)),
                y: f64::from(f32::from(bounds.origin.y)),
                width: f64::from(f32::from(bounds.size.width)),
                height: f64::from(f32::from(bounds.size.height)),
            },
            window_logical_size: LogicalSize {
                width: f64::from(f32::from(viewport.width)),
                height: f64::from(f32::from(viewport.height)),
            },
            display_scale_factor: f64::from(window.scale_factor()),
            rendered_device_pixel_ratio: f64::from(painted.rendered_dpr),
            painted_request_generation: painted.request_generation,
            painted_resource_generation: painted.resource_generation,
            painted_render_generation: painted.viewer_generation,
            painted_state_sequence: painted.painted_state_sequence,
        })
        .map_err(|error| format!("invalid presented crop evidence: {error:?}"))
    }

    fn confirm_perf_presentation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document_id) = self.perf.as_ref().and_then(|perf| perf.document_id) else {
            return;
        };
        let Some(snapshot) = self
            .document_workspace
            .read(cx)
            .evidence_snapshot(document_id, cx)
        else {
            self.fail_perf_and_begin_cleanup(
                "document disappeared before the post-paint callback",
                cx,
            );
            return;
        };
        let wait_for_capture = self
            .perf
            .as_ref()
            .is_some_and(|perf| perf.capture_signal.is_some());
        let crop_evidence = if wait_for_capture {
            match self.presented_crop_evidence(&snapshot, window, cx) {
                Ok(evidence) => Some(evidence),
                Err(error) => {
                    self.fail_perf_and_begin_cleanup(error, cx);
                    return;
                }
            }
        } else {
            None
        };
        let now_ms = self.perf.as_ref().expect("runtime exists").elapsed_ms();
        let result = {
            let perf = self.perf.as_mut().expect("runtime exists");
            let qualified = perf
                .qualification
                .as_mut()
                .expect("qualification exists")
                .confirm_presented(now_ms, &snapshot);
            match (qualified, crop_evidence) {
                (Ok(qualified), Some(evidence)) => perf
                    .capture
                    .arm(evidence)
                    .map_err(|error| format!("capture arm failed: {error:?}"))
                    .and_then(|crop| {
                        merge_presented_crop_open_events(qualified, crop)
                            .map_err(|error| format!("capture open merge failed: {error:?}"))
                    }),
                (Ok(qualified), None) => Ok(qualified),
                (Err(error), _) => Err(format!("presentation qualification failed: {error:?}")),
            }
        };
        let events = match result {
            Ok(events) => events,
            Err(error) => {
                self.fail_perf_and_begin_cleanup(error, cx);
                return;
            }
        };
        let perf = self.perf.as_mut().expect("runtime exists");
        perf.presentation_pending = false;
        perf.presentation_callback_scheduled = false;
        for event in events {
            perf.emit(event.name, event.fields);
        }
        let worker_pid = snapshot
            .worker_pid
            .expect("qualified snapshot owns a worker");
        if wait_for_capture {
            return;
        }
        if let Err(error) = self
            .perf
            .as_mut()
            .expect("runtime exists")
            .capture
            .authorize_uncaptured_success_cleanup()
        {
            self.fail_perf_and_begin_cleanup(
                format!("uncaptured cleanup authorization failed: {error:?}"),
                cx,
            );
            return;
        }
        self.begin_perf_cleanup(document_id, worker_pid, now_ms, cx);
    }

    fn confirm_perf_post_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document_id) = self.perf.as_ref().and_then(|perf| perf.document_id) else {
            return;
        };
        let Some(snapshot) = self
            .document_workspace
            .read(cx)
            .evidence_snapshot(document_id, cx)
        else {
            self.fail_perf_and_begin_cleanup(
                "document disappeared before post-capture confirmation",
                cx,
            );
            return;
        };
        let evidence = match self.presented_crop_evidence(&snapshot, window, cx) {
            Ok(evidence) => evidence,
            Err(error) => {
                self.fail_perf_and_begin_cleanup(error, cx);
                return;
            }
        };
        let now_ms = self.perf.as_ref().expect("runtime exists").elapsed_ms();
        let confirmation = {
            let perf = self.perf.as_mut().expect("runtime exists");
            perf.capture
                .confirm_next_frame(&evidence)
                .map_err(|error| format!("post-capture presentation failed: {error:?}"))
                .and_then(|event| {
                    perf.capture
                        .authorize_success_cleanup()
                        .map_err(|error| {
                            format!("post-capture cleanup authorization failed: {error:?}")
                        })
                        .map(|()| event)
                })
        };
        let event = match confirmation {
            Ok(event) => event,
            Err(error) => {
                self.fail_perf_and_begin_cleanup(error, cx);
                return;
            }
        };
        self.perf
            .as_mut()
            .expect("runtime exists")
            .emit(event.name, event.fields);
        let Some(worker_pid) = snapshot.worker_pid else {
            self.fail_perf_and_begin_cleanup(
                "the PDF worker disappeared before post-capture cleanup",
                cx,
            );
            return;
        };
        self.begin_perf_cleanup(document_id, worker_pid, now_ms, cx);
    }

    fn begin_perf_cleanup(
        &mut self,
        document_id: DocumentId,
        worker_pid: u32,
        now_ms: f64,
        cx: &mut Context<Self>,
    ) {
        if let Some(restoration_error) = self.restore_perf_capture_signal() {
            self.fail_perf_and_begin_cleanup(restoration_error, cx);
            return;
        }
        if !self.document_workspace.update(cx, |workspace, cx| {
            workspace.close_document(document_id, cx)
        }) {
            self.fail_perf_and_begin_cleanup(
                "the qualified document could not be closed for cleanup proof",
                cx,
            );
            return;
        }
        let perf = self.perf.as_mut().expect("runtime exists");
        perf.emit(
            "resource-cleanup-requested",
            fields([
                ("document_id", json!(document_id.value())),
                ("worker_pid", json!(worker_pid)),
            ]),
        );
        perf.cleanup_probe = Some(PerfCleanupProbe {
            worker_pid: Some(worker_pid),
            deadline_ms: now_ms + 5_000.,
            reason: CaptureCleanupReason::QualifiedSuccess,
        });
    }

    fn observe_first_perf_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(perf) = self.perf.as_mut() else {
            return;
        };
        if perf.first_frame_observed {
            return;
        }
        perf.first_frame_observed = true;
        #[cfg(feature = "benchmark-evidence")]
        {
            perf.launch_input_samples_before =
                Some(window.input_latency_snapshot().latency_histogram.len());
        }
        let gpu = window.gpu_specs();
        perf.emit(
            "gpu-adapter-selected",
            fields([
                ("available", json!(gpu.is_some())),
                (
                    "is_software_emulated",
                    gpu.as_ref().map_or(serde_json::Value::Null, |gpu| {
                        json!(gpu.is_software_emulated)
                    }),
                ),
                (
                    "device_name",
                    gpu.as_ref()
                        .map_or(serde_json::Value::Null, |gpu| json!(gpu.device_name)),
                ),
                (
                    "driver_name",
                    gpu.as_ref()
                        .map_or(serde_json::Value::Null, |gpu| json!(gpu.driver_name)),
                ),
            ]),
        );
        perf.emit("first-frame-callback-fired", Default::default());
        perf.emit("first-frame", Default::default());
        perf.emit("shell-ready", Default::default());
        let viewport = window.viewport_size();
        perf.emit(
            "native-viewer-shell-ready",
            fields([
                ("command_id", json!("viewer:launch-cold")),
                (
                    "control",
                    json!({
                        "window_logical_size": {
                            "width": f32::from(viewport.width),
                            "height": f32::from(viewport.height),
                        },
                        "point": {
                            "x": 16.,
                            "y": 16.,
                        }
                    }),
                ),
            ]),
        );
        if perf.config.input_lane == "semantic-diagnostic" {
            self.complete_semantic_launch_diagnostic(window, cx);
        }
    }

    fn sync_native_application_menu(&mut self, cx: &mut Context<Self>) {
        if !owns_application_menus(self.window_handle, cx) {
            return;
        }
        let state = self.native_application_menu_state(cx);
        let shell = self.application_menu_shell_state(cx);
        if self.last_native_menu_state == Some(state)
            && self.last_in_window_menu_state == Some(state)
            && self.last_native_menu_shell_state == Some(shell)
        {
            return;
        }
        self.last_native_menu_state = Some(state);
        self.last_in_window_menu_state = Some(state);
        self.last_native_menu_shell_state = Some(shell);
        install_native_application_menus_with_shell(state, shell, &self.app_menu_bar, cx);
    }

    fn sync_native_platform_menu(&mut self, cx: &mut Context<Self>) {
        if !owns_application_menus(self.window_handle, cx) {
            return;
        }
        let state = self.native_application_menu_state(cx);
        if self.last_native_menu_state == Some(state) {
            return;
        }
        self.last_native_menu_state = Some(state);
        install_native_platform_menus(state, self.application_menu_shell_state(cx), cx);
    }

    fn native_application_menu_state(&self, cx: &Context<Self>) -> NativeApplicationMenuState {
        {
            let workspace = self.document_workspace.read(cx);
            let active_document = workspace.active_document_id();
            let edit = workspace.document_edit_capabilities(cx);
            let commands = workspace.document_command_state(cx);
            NativeApplicationMenuState {
                has_active_document: active_document.is_some(),
                save_busy: commands.save_busy,
                has_focused_input: self.has_focused_input,
                can_undo: edit.can_undo,
                can_redo: edit.can_redo,
                can_cut: edit.can_cut,
                can_copy: edit.can_copy,
                can_paste: edit.can_paste,
                can_select_all: edit.can_select_all,
                can_select_all_markups: edit.can_select_all_markups,
                can_delete: edit.can_delete,
                can_explode_block: edit.can_explode_block,
                can_close_document: commands.can_close_document,
                document_ready: commands.document_ready,
                can_previous_page: commands.can_previous_page,
                can_next_page: commands.can_next_page,
                rotation_busy: commands.rotation_busy,
                can_zoom_out: commands.can_zoom_out,
                can_zoom_in: commands.can_zoom_in,
                actual_size_checked: commands.actual_size_checked,
                fit_width_checked: commands.fit_width_checked,
                fit_page_checked: commands.fit_page_checked,
                continuous_view_checked: commands.continuous_view_checked,
                single_page_view_checked: commands.single_page_view_checked,
                two_pages_continuous_view_checked: commands.two_pages_continuous_view_checked,
                two_pages_view_checked: commands.two_pages_view_checked,
                cover_page_alone_checked: commands.cover_page_alone_checked,
                split_view_checked: commands.split_view_checked,
                can_navigate_back: commands.can_navigate_back,
                can_navigate_forward: commands.can_navigate_forward,
                can_move_document_to_new_window: shared_application(cx).multi_window
                    && workspace.session_count() > 1
                    && active_document.is_some_and(|document_id| {
                        workspace.can_transfer_document(document_id, cx)
                    }),
                can_merge_all_windows: shared_application(cx).multi_window
                    && document_window_entries(cx).len() > 1,
            }
        }
    }

    fn application_menu_shell_state(&self, cx: &App) -> ApplicationMenuShellState {
        ApplicationMenuShellState {
            menu_bar_visible: self.menu_bar_visible,
            menu_bar_visibility_supported: self.menu_bar_visibility_supported,
            reverse_scroll_zoom: shared_application(cx)
                .preferences
                .get()
                .reverse_scroll_zoom(),
            app_appearance: shared_application(cx).preferences.get().app_appearance(),
            page_appearance: shared_application(cx).preferences.get().page_appearance(),
            updates: updates::menu_state(cx),
        }
    }

    fn observe_root_focus(
        &mut self,
        root: &Entity<Root>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // `open_window` has not installed the returned Root entity on the
        // Window until this callback returns. Querying WindowExt here would
        // therefore ask GPUI Component to read a non-Root window root.
        self.has_focused_input = false;
        cx.observe_in(root, window, |story, _, window, cx| {
            let has_focused_input = window.has_focused_input(cx);
            if story.has_focused_input == has_focused_input {
                return;
            }
            story.has_focused_input = has_focused_input;
            if story.app_menu_bar_focus.contains_focused(window, cx) {
                story.sync_native_platform_menu(cx);
            } else {
                let story = cx.entity().downgrade();
                window.on_next_frame(move |window, cx| {
                    let _ = story.update(cx, |story, cx| {
                        if !story.app_menu_bar_focus.contains_focused(window, cx) {
                            story.sync_native_application_menu(cx);
                        }
                    });
                });
                window.refresh();
            }
        })
        .detach();
        self.sync_native_application_menu(cx);
    }
}

/// Runs `update` on the active document window's story, after the action that
/// triggered it has finished dispatching.
fn defer_to_active_story(
    cx: &mut App,
    update: impl FnOnce(&mut ComponentStory, &mut Window, &mut Context<ComponentStory>) + 'static,
) {
    let Some(entry) = active_document_window(cx) else {
        return;
    };
    cx.defer(move |cx| {
        let Some(story) = entry.story.upgrade() else {
            return;
        };
        let _ = entry.handle.update(cx, |_, window, cx| {
            story.update(cx, |story, cx| update(story, window, cx));
        });
    });
}

/// Registers an application-level command that acts on windows. A menu item
/// or shortcut is dispatched while GPUI is updating the active window, where
/// updating that window again fails, so the command runs once the dispatch
/// has finished.
fn on_window_action<A: gpui::Action>(cx: &mut App, handler: fn(&mut App)) {
    cx.on_action(move |_: &A, cx| cx.defer(handler));
}

/// Application-level shell commands, registered once and routed to the active
/// document window.
fn register_application_shell_actions(cx: &mut App) {
    cx.on_action(
        |_: &butter_paper::application_shell::AboutButterPaper, cx| {
            defer_to_active_story(cx, |_, window, cx| {
                butter_paper::application_settings::open_about(window, cx)
            });
        },
    );
    cx.on_action(
        |_: &butter_paper::application_shell::OpenUpdateSettings, cx| {
            defer_to_active_story(cx, |_, window, cx| {
                butter_paper::application_settings::open_update_settings(window, cx)
            });
        },
    );
    cx.on_action(|_: &butter_paper::application_shell::OpenSettings, cx| {
        defer_to_active_story(cx, |_, window, cx| {
            butter_paper::application_settings::open_settings(window, cx)
        });
    });
    cx.on_action(|_: &ToggleApplicationMenuBar, cx| {
        defer_to_active_story(cx, |story, window, cx| {
            story.toggle_menu_bar(&ToggleApplicationMenuBar, window, cx)
        });
    });

    cx.on_action(|_: &SetAsDefaultPdfApp, cx| {
        defer_to_active_story(cx, |_, window, cx| {
            use butter_paper::default_pdf_app_guide::{DefaultPdfAppFlow, set_as_default_pdf_app};
            set_as_default_pdf_app(DefaultPdfAppFlow::current(), window, cx)
        });
    });

    // From Settings, with or without a document window: every window's new
    // images follow it.
    cx.on_action(|_: &ToggleLockImageProportions, cx| {
        let shared = shared_application(cx);
        let mut preferences = shared.preferences.get();
        let locked = !preferences.lock_image_proportions();
        preferences.set_lock_image_proportions(locked);
        shared.preferences.set(preferences);
        if let Err(error) = shared.preferences_store.save(preferences) {
            eprintln!("unable to save Butter Paper application preferences: {error}");
        }
        cx.set_global(LockImageProportions(locked));
        cx.refresh_windows();
    });
    // From Settings: where PDFs opened from outside the app go.
    let set_open_documents_in = |setting: OpenDocumentsIn, cx: &mut App| {
        let shared = shared_application(cx);
        let mut preferences = shared.preferences.get();
        preferences.set_open_documents_in(setting);
        shared.preferences.set(preferences);
        if let Err(error) = shared.preferences_store.save(preferences) {
            eprintln!("unable to save Butter Paper application preferences: {error}");
        }
        cx.set_global(OpenDocumentsInPreference(setting));
        cx.refresh_windows();
    };
    cx.on_action(move |_: &OpenDocumentsInNewTab, cx| {
        set_open_documents_in(OpenDocumentsIn::NewTab, cx)
    });
    cx.on_action(move |_: &OpenDocumentsInNewWindow, cx| {
        set_open_documents_in(OpenDocumentsIn::NewWindow, cx)
    });
    cx.on_action(|_: &ToggleReverseScrollZoom, cx| {
        if active_document_window(cx).is_some() {
            defer_to_active_story(cx, |story, _, cx| story.toggle_reverse_scroll_zoom(cx));
            return;
        }
        // From Settings with no document window open.
        let shared = shared_application(cx);
        let mut preferences = shared.preferences.get();
        let reverse = !preferences.reverse_scroll_zoom();
        preferences.set_reverse_scroll_zoom(reverse);
        shared.preferences.set(preferences);
        if let Err(error) = shared.preferences_store.save(preferences) {
            eprintln!("unable to save Butter Paper application preferences: {error}");
        }
        cx.set_global(ReverseScrollZoom(reverse));
        cx.refresh_windows();
    });
    // From Settings ▸ Mouse wheel: how far a notch zooms, and how the wheel
    // turns pages in Single Page view, in every window.
    let update_wheel_preferences =
        |cx: &mut App, change: &dyn Fn(&mut ApplicationShellPreferences)| {
            let shared = shared_application(cx);
            let mut preferences = shared.preferences.get();
            change(&mut preferences);
            shared.preferences.set(preferences);
            if let Err(error) = shared.preferences_store.save(preferences) {
                eprintln!("unable to save Butter Paper application preferences: {error}");
            }
            cx.set_global(ZoomSpeedPreference(preferences.zoom_speed()));
            cx.set_global(PageTurningPreference(preferences.page_turning()));
            cx.refresh_windows();
        };
    let set_zoom_speed = move |speed: ZoomSpeed, cx: &mut App| {
        update_wheel_preferences(cx, &|preferences| preferences.set_zoom_speed(speed));
    };
    let set_page_turning = move |turning: PageTurning, cx: &mut App| {
        update_wheel_preferences(cx, &|preferences| preferences.set_page_turning(turning));
    };
    cx.on_action(move |_: &SetZoomSpeedFine, cx| set_zoom_speed(ZoomSpeed::Fine, cx));
    cx.on_action(move |_: &SetZoomSpeedStandard, cx| set_zoom_speed(ZoomSpeed::Standard, cx));
    cx.on_action(move |_: &SetZoomSpeedCoarse, cx| set_zoom_speed(ZoomSpeed::Coarse, cx));
    cx.on_action(move |_: &SetPageTurningDeliberate, cx| {
        set_page_turning(PageTurning::Deliberate, cx)
    });
    cx.on_action(move |_: &SetPageTurningBalanced, cx| set_page_turning(PageTurning::Balanced, cx));
    cx.on_action(move |_: &SetPageTurningResponsive, cx| {
        set_page_turning(PageTurning::Responsive, cx)
    });
    // View ▸ App Appearance and Settings ▸ Appearance: the application
    // theme, in every window.
    cx.on_action(|_: &SetAppAppearanceLight, cx| {
        set_app_appearance(butter_paper::app_appearance::AppAppearance::Light, cx)
    });
    cx.on_action(|_: &SetAppAppearanceDark, cx| {
        set_app_appearance(butter_paper::app_appearance::AppAppearance::Dark, cx)
    });
    cx.on_action(|_: &SetAppAppearanceMatchSystem, cx| {
        set_app_appearance(butter_paper::app_appearance::AppAppearance::MatchSystem, cx)
    });
    // View ▸ Page Appearance and Settings ▸ Appearance: Dark pages, in every
    // window. There is no shortcut.
    cx.on_action(|_: &SetPageAppearanceOriginal, cx| {
        set_page_appearance(butter_paper::paper_appearance::PageAppearance::Original, cx)
    });
    cx.on_action(|_: &SetPageAppearanceForceDark, cx| {
        set_page_appearance(
            butter_paper::paper_appearance::PageAppearance::ForceDark,
            cx,
        )
    });
    cx.on_action(|_: &SetPageAppearanceMatchApp, cx| {
        set_page_appearance(butter_paper::paper_appearance::PageAppearance::MatchApp, cx)
    });
    cx.on_action(|_: &ToggleApplicationFullScreen, cx| {
        defer_to_active_story(cx, |story, window, cx| {
            story.toggle_full_screen(&ToggleApplicationFullScreen, window, cx)
        });
    });
    cx.on_action(|_: &OpenReleasePage, cx| {
        defer_to_active_story(cx, |story, window, cx| {
            story.open_release_page(&OpenReleasePage, window, cx)
        });
    });
    on_window_action::<MinimiseWindow>(cx, |cx| {
        if let Some(entry) = active_document_window(cx) {
            let _ = entry
                .handle
                .update(cx, |_, window, _| window.minimize_window());
        }
    });
    on_window_action::<ZoomWindow>(cx, |cx| {
        if let Some(entry) = active_document_window(cx) {
            let _ = entry.handle.update(cx, |_, window, _| window.zoom_window());
        }
    });
    on_window_action::<MoveDocumentToNewWindow>(cx, |cx| {
        #[cfg(feature = "review-driver")]
        review_driver::trace("MoveDocumentToNewWindow handler");
        let Some(entry) = active_document_window(cx) else {
            return;
        };
        let Some(document_id) = entry
            .workspace
            .upgrade()
            .and_then(|workspace| workspace.read(cx).active_document_id())
        else {
            return;
        };
        let Some(screen) = entry
            .handle
            .update(cx, |_, window, _| {
                let frame = window.bounds();
                frame.origin + gpui::point(px(148.), px(48.))
            })
            .ok()
        else {
            return;
        };
        cx.defer(move |cx| {
            move_document_between_windows(entry.handle, document_id, None, screen, cx)
        });
    });
    on_window_action::<MergeAllWindows>(cx, |cx| {
        #[cfg(feature = "review-driver")]
        review_driver::trace("MergeAllWindows handler");
        merge_all_windows(cx);
    });
    on_window_action::<NewWindow>(cx, |cx| {
        if shared_application(cx).multi_window {
            open_document_window(cx, None);
        }
    });
    // Quit closes every window through its own unsaved-changes transaction.
    // Never route this through gpui::Quit.
    on_window_action::<RequestApplicationQuit>(cx, |cx| {
        #[cfg(feature = "review-driver")]
        review_driver::trace("RequestApplicationQuit handler");
        let mut windows = document_window_entries(cx);
        if windows.is_empty() {
            cx.quit();
            return;
        }
        // The front window closes first, so its active document is the
        // session's active document and its window restores in front.
        if let Some(active) = active_document_window(cx) {
            windows.sort_by_key(|entry| entry.handle != active.handle);
        }
        shared_application(cx).coordinator.begin_quit();
        for entry in windows {
            request_window_close(&entry, cx);
        }
    });
    on_window_action::<RequestApplicationClose>(cx, |cx| {
        if let Some(entry) = active_document_window(cx) {
            request_window_close(&entry, cx);
        }
    });
}

/// Merge All Windows: the active document window takes every other window's
/// documents, in window order and tab order, after its own tabs. A window
/// left without tabs closes; it has nothing to save, so it asks nothing.
fn merge_all_windows(cx: &mut App) {
    let Some(target) = active_document_window(cx) else {
        return;
    };
    let Some(target_workspace) = target.workspace.upgrade() else {
        return;
    };
    let sources = document_window_entries(cx)
        .into_iter()
        .filter(|entry| entry.handle != target.handle)
        .filter_map(|entry| {
            let workspace = entry.workspace.upgrade()?;
            Some((entry, workspace))
        })
        .collect::<Vec<_>>();
    if sources.is_empty() {
        return;
    }
    let workspaces = sources
        .iter()
        .map(|(_, workspace)| workspace.clone())
        .collect::<Vec<_>>();
    let emptied = butter_paper::document_workspace::merge_document_workspaces(
        &target_workspace,
        &workspaces,
        cx,
    );
    for ((entry, _), emptied) in sources.iter().zip(emptied) {
        if emptied {
            request_window_close(entry, cx);
        }
    }
    let _ = target
        .handle
        .update(cx, |_, window, _| window.activate_window());
    refresh_application_menus(cx);
}

/// Rebuilds the application menus from the window that owns them, after a
/// change they show that belongs to no one window, such as the window count.
/// Deferred, so that no window is mid-update when its story updates.
fn refresh_application_menus(cx: &mut App) {
    cx.defer(|cx| {
        for story in document_window_stories(cx) {
            story.update(cx, |story, cx| story.sync_native_application_menu(cx));
        }
    });
}

fn request_window_close(entry: &DocumentWindowEntry, cx: &mut App) {
    let Some(close) = entry.close.upgrade() else {
        return;
    };
    let _ = entry.handle.update(cx, |_, window, cx| {
        let _ = close.update(cx, |close, cx| close.request_close(cx));
        if close.read(cx).dialog().is_some() && !window.has_active_dialog(cx) {
            ApplicationCloseWorkspace::open_dialog(&close, window, cx);
        }
    });
}

impl Render for ComponentStory {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let first_perf_render = self.perf.as_mut().is_some_and(|perf| {
            if perf.first_render_entered {
                false
            } else {
                perf.first_render_entered = true;
                perf.emit("first-render-enter", Default::default());
                true
            }
        });
        if first_perf_render {
            let story = cx.entity().downgrade();
            window.on_next_frame(move |window, cx| {
                let _ = story.update(cx, |story, cx| {
                    story.observe_first_perf_frame(window, cx);
                });
            });
            window.refresh();
        }
        let schedule_presentation = self.perf.as_mut().is_some_and(|perf| {
            if perf.presentation_pending && !perf.presentation_callback_scheduled {
                perf.presentation_callback_scheduled = true;
                true
            } else {
                false
            }
        });
        if schedule_presentation {
            let story = cx.entity().downgrade();
            window.on_next_frame(move |window, cx| {
                let _ = story.update(cx, |story, cx| story.confirm_perf_presentation(window, cx));
            });
            window.refresh();
        }
        let schedule_post_capture = self
            .perf
            .as_mut()
            .is_some_and(|perf| perf.capture.take_next_frame_request());
        if schedule_post_capture {
            let story = cx.entity().downgrade();
            window.on_next_frame(move |window, cx| {
                let _ = story.update(cx, |story, cx| story.confirm_perf_post_capture(window, cx));
            });
            window.refresh();
        }
        let root = v_flex()
            .id("compat-perf-native-target")
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground);
        #[cfg(not(target_os = "macos"))]
        let root = root.when(uses_window_title_bar(window), |root| {
            root.child(window_title_bar(
                self.window_title.clone(),
                window.viewport_size().width,
                cx.theme().background,
            ))
        });
        #[cfg(target_os = "macos")]
        let root = if self.menu_bar_visible {
            root.child(
                div()
                    .id("app-menu-bar-region")
                    .w_full()
                    .h_8()
                    .pl_1()
                    .flex_shrink_0()
                    .track_focus(&self.app_menu_bar_focus)
                    // A press on the bar opens a menu but never takes focus itself:
                    // the menu then returns focus to the document, which keeps its
                    // single-key shortcuts and receives menu commands.
                    .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                        window.prevent_default()
                    })
                    .bg(cx.theme().background)
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .flex()
                    .items_center()
                    .child(div().flex_1().min_w_0().child(self.app_menu_bar.clone()))
                    .children(butter_paper::application_settings::menu_bar_update_status(
                        cx,
                    )),
            )
        } else {
            root
        };
        #[cfg(not(target_os = "macos"))]
        let root = root.child(
            div()
                .id("app-menu-bar-region")
                .w_full()
                .h_8()
                .pl_1()
                .flex_shrink_0()
                .track_focus(&self.app_menu_bar_focus)
                .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                    window.prevent_default()
                })
                .bg(cx.theme().background)
                .border_b_1()
                .border_color(cx.theme().border)
                .flex()
                .items_center()
                .child(div().flex_1().min_w_0().child(self.app_menu_bar.clone()))
                .children(butter_paper::application_settings::menu_bar_update_status(
                    cx,
                )),
        );
        root.child(
            div()
                .w_full()
                .flex_1()
                .min_h_0()
                .child(self.document_workspace.clone()),
        )
        .on_click(cx.listener(Self::observe_perf_activation))
    }
}

#[cfg(unix)]
fn process_is_running(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return true;
    };
    if pid <= 0 {
        return true;
    }
    // Signal 0 probes existence without signalling the owned worker. Permission
    // denial (and unexpected errors) cannot prove termination: fail closed.
    let result = unsafe { libc::kill(pid, 0) };
    result == 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

#[cfg(not(unix))]
fn process_is_running(_: u32) -> bool {
    true
}

#[cfg(all(test, unix))]
mod process_cleanup_tests {
    #[test]
    fn owned_child_is_alive_until_terminated_and_reaped() {
        let mut child = std::process::Command::new("/bin/sh")
            .args(["-c", "read ignored"])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let pid = child.id();
        let running = super::process_is_running(pid);
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(running, "the blocked owned child must be reported alive");
        assert!(
            !super::process_is_running(pid),
            "a reaped child must not block cleanup"
        );
    }
}

fn native_runtime_mode(
    development: Option<&OsStr>,
    pdfium_library: Option<OsString>,
) -> Result<NativeRuntimeMode, String> {
    #[cfg(not(feature = "development-pdfium-override"))]
    {
        if development.is_some() || pdfium_library.is_some() {
            return Err(
                "external rendering-library inputs are not compiled into this production build"
                    .to_owned(),
            );
        }
        Ok(NativeRuntimeMode::Bundled)
    }
    #[cfg(feature = "development-pdfium-override")]
    match development {
        None if pdfium_library.is_none() => Ok(NativeRuntimeMode::Bundled),
        None => Err("BP_PDFIUM_LIBRARY is allowed only when BP_NATIVE_DEVELOPMENT=1".to_owned()),
        Some(value) if value == "1" => {
            let pdfium_library = pdfium_library
                .ok_or_else(|| "BP_NATIVE_DEVELOPMENT=1 requires BP_PDFIUM_LIBRARY".to_owned())?;
            Ok(NativeRuntimeMode::Development {
                pdfium_library: pdfium_library.into(),
            })
        }
        Some(_) => Err("BP_NATIVE_DEVELOPMENT must be exactly 1 when set".to_owned()),
    }
}

fn native_runtime_mode_from_environment() -> Result<NativeRuntimeMode, String> {
    let development = std::env::var_os("BP_NATIVE_DEVELOPMENT");
    native_runtime_mode(
        development.as_deref(),
        std::env::var_os("BP_PDFIUM_LIBRARY"),
    )
}

#[cfg(test)]
mod native_runtime_mode_tests {
    use super::*;

    #[test]
    fn bundled_runtime_requires_no_external_override() {
        assert!(matches!(
            native_runtime_mode(None, None).unwrap(),
            NativeRuntimeMode::Bundled
        ));
    }

    #[cfg(feature = "development-pdfium-override")]
    #[test]
    fn development_build_requires_explicit_paired_authority() {
        assert!(matches!(
            native_runtime_mode(
                Some(OsStr::new("1")),
                Some(OsString::from("/owned/libpdfium.dylib")),
            )
            .unwrap(),
            NativeRuntimeMode::Development { .. }
        ));
        assert!(native_runtime_mode(None, Some(OsString::from("/tmp/libpdfium.dylib"))).is_err());
        assert!(native_runtime_mode(Some(OsStr::new("1")), None).is_err());
    }

    #[cfg(not(feature = "development-pdfium-override"))]
    #[test]
    fn production_build_rejects_development_override_variables() {
        let error = native_runtime_mode(
            Some(OsStr::new("1")),
            Some(OsString::from("/tmp/libpdfium.dylib")),
        )
        .unwrap_err();
        assert_eq!(
            error,
            "external rendering-library inputs are not compiled into this production build"
        );
        assert!(native_runtime_mode(None, Some(OsString::from("/tmp/libpdfium.dylib"))).is_err());
    }
}

fn authorized_perf_run_config_from_process() -> Result<Option<PerfRunConfig>, String> {
    if std::env::var_os("BP_GPUI_PERF_SCENARIO").is_none() {
        return Ok(None);
    }
    require_explicit_development_authority(std::env::var_os("BP_NATIVE_DEVELOPMENT").as_deref())
        .map_err(|error| error.to_string())?;
    PerfRunConfig::from_process().map_err(|error| format!("{error:?}"))
}

fn apply_launch_action(
    workspace: &mut DocumentWorkspace,
    action: NativeLaunchAction,
    cx: &mut Context<DocumentWorkspace>,
) {
    match action {
        NativeLaunchAction::None => {}
        NativeLaunchAction::OpenExplicit(request) => {
            workspace.open_documents(request, cx);
        }
        NativeLaunchAction::Restore(plan) => restore_session_windows(workspace, plan, cx),
    }
}

/// Restores the first saved window into `workspace` and each other saved
/// window into a new window, keeping the first window in front.
fn restore_session_windows(
    workspace: &mut DocumentWorkspace,
    plan: SessionRestorePlan,
    cx: &mut Context<DocumentWorkspace>,
) {
    if !shared_application(cx).multi_window {
        workspace.restore_session(plan, cx);
        return;
    }
    let mut plans = plan.split_windows().into_iter();
    workspace.restore_session(plans.next().unwrap_or_default(), cx);
    let others = plans.collect::<Vec<_>>();
    if others.is_empty() {
        return;
    }
    let first = cx.entity().downgrade();
    cx.defer(move |cx| {
        for plan in others {
            // Saved windows come back where they were (or cascaded when that
            // display is gone).
            let (bounds, display_id) = plan
                .window_bounds()
                .and_then(|bounds| restored_window_placement(bounds, cx))
                .unwrap_or_else(|| (next_window_bounds(cx), None));
            let saved_origin = plan
                .window_bounds()
                .map(|bounds| gpui::point(px(bounds.x), px(bounds.y)));
            let handle = open_document_window_placed(cx, None, Some(bounds), display_id);
            if let (Some(handle), Some(origin)) = (handle, saved_origin) {
                settle_restored_origin(handle, origin, cx);
            }
            let Some(workspace) = handle
                .and_then(|handle| window_entry(handle, cx))
                .and_then(|entry| entry.workspace.upgrade())
            else {
                continue;
            };
            workspace.update(cx, |workspace, cx| workspace.restore_session(plan, cx));
        }
        if let Some(entry) = document_window_entries(cx)
            .into_iter()
            .find(|entry| entry.workspace == first)
        {
            let _ = entry
                .handle
                .update(cx, |_, window, _| window.activate_window());
        }
    });
}

fn deferred_startup_open(action: NativeLaunchAction) -> DeferredStartupOpen {
    match action {
        NativeLaunchAction::None => DeferredStartupOpen::None,
        NativeLaunchAction::OpenExplicit(request) => DeferredStartupOpen::Explicit(request),
        NativeLaunchAction::Restore(plan) => DeferredStartupOpen::Restore(plan),
    }
}

fn apply_deferred_startup_open(
    workspace: &mut DocumentWorkspace,
    action: DeferredStartupOpen,
    cx: &mut Context<DocumentWorkspace>,
) {
    match action {
        DeferredStartupOpen::None => {}
        DeferredStartupOpen::Explicit(request) => {
            workspace.open_documents(request, cx);
        }
        DeferredStartupOpen::Restore(plan) => restore_session_windows(workspace, plan, cx),
    }
}

fn resolve_storage_context(
    perf: Option<&PerfStoryRuntime>,
) -> Result<ResolvedStorageContext, String> {
    if let Some(perf) = perf {
        return NativeStorageLayout::performance(&perf.config.cache_directory)
            .and_then(|layout| {
                let preferences = ApplicationShellPreferencesStore::new(layout.preferences_root())
                    .load()
                    .map_err(|_| "the application preferences are unreadable or invalid")?;
                Ok(ResolvedStorageContext {
                    layout,
                    preferences,
                    release_channel: NativeReleaseChannel::Stable,
                    signature_keychain_service: DEVELOPMENT_SIGNATURE_KEYCHAIN_SERVICE,
                    application_title: APPLICATION_TITLE,
                })
            })
            .map_err(str::to_owned);
    }

    #[cfg(feature = "development-pdfium-override")]
    {
        let run_id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| "the system clock must follow the Unix epoch".to_owned())?
            .as_nanos();
        NativeStorageLayout::development(
            application_data_directory(),
            std::env::temp_dir().join(format!(
                "butter-paper-gpui-surfaces-{}-{run_id}",
                std::process::id(),
            )),
        )
        .and_then(|layout| {
            let preferences = ApplicationShellPreferencesStore::new(layout.preferences_root())
                .load()
                .map_err(|_| "the application preferences are unreadable or invalid")?;
            Ok(ResolvedStorageContext {
                layout,
                preferences,
                release_channel: NativeReleaseChannel::Stable,
                signature_keychain_service: DEVELOPMENT_SIGNATURE_KEYCHAIN_SERVICE,
                application_title: APPLICATION_TITLE,
            })
        })
        .map_err(str::to_owned)
    }

    #[cfg(not(feature = "development-pdfium-override"))]
    {
        if std::env::var_os("BP_GPUI_DATA_DIR").is_some() {
            return Err("BP_GPUI_DATA_DIR is not permitted in a production build".to_owned());
        }
        #[cfg(target_os = "macos")]
        let (storage, channel) = {
            let identity = attest_current_release().map_err(|error| error.to_string())?;
            let home = current_user_home_directory().map_err(|error| error.to_string())?;
            let channel = identity.channel();
            (
                NativeProductionStorage::macos(&home, channel).map_err(str::to_owned)?,
                channel,
            )
        };
        #[cfg(target_os = "windows")]
        let (storage, channel) = {
            // The first Windows native package is stable-only. Authenticity is
            // enforced by the Authenticode/package verification release gate,
            // not by accepting a user-controlled runtime channel override.
            let channel = NativeReleaseChannel::Stable;
            (
                windows_production_storage(
                    std::env::var_os("APPDATA").as_deref(),
                    std::env::var_os("LOCALAPPDATA").as_deref(),
                    channel,
                )
                .map_err(str::to_owned)?,
                channel,
            )
        };
        #[cfg(target_os = "linux")]
        let (storage, channel) = {
            // The first Linux native package is stable-only. Package
            // provenance is verified by the release pipeline; runtime storage
            // never accepts a channel from the environment.
            let channel = NativeReleaseChannel::Stable;
            (
                linux_production_storage(
                    std::env::var_os("HOME").as_deref(),
                    std::env::var_os("XDG_DATA_HOME").as_deref(),
                    std::env::var_os("XDG_CACHE_HOME").as_deref(),
                    std::env::var_os("XDG_CONFIG_HOME").as_deref(),
                    channel,
                )
                .map_err(str::to_owned)?,
                channel,
            )
        };
        storage.check_durable_root()?;
        let preferences =
            ApplicationShellPreferencesStore::new(storage.layout().preferences_root())
                .load()
                .map_err(|error| {
                    format!("the native application preferences are invalid: {error}")
                })?;
        Ok(ResolvedStorageContext {
            layout: storage.layout().clone(),
            preferences,
            release_channel: channel,
            signature_keychain_service: channel.signature_keychain_service(),
            application_title: channel.product_name(),
        })
    }
}

fn main() {
    let perf = match authorized_perf_run_config_from_process() {
        Ok(Some(config)) => match PerfStoryRuntime::new(config) {
            Ok(perf) => Some(perf),
            Err(error) => {
                eprintln!("failed to install GPUI capture signal: {error}");
                std::process::exit(2);
            }
        },
        Ok(None) => None,
        Err(error) => {
            eprintln!("invalid GPUI performance configuration: {error}");
            std::process::exit(2);
        }
    };
    let native_launch = if perf.is_none() {
        match NativeLaunchConfig::parse(std::env::args_os().skip(1)) {
            Ok(config) => config,
            Err(error) => {
                eprintln!("invalid Butter Paper launch: {error}");
                std::process::exit(2);
            }
        }
    } else {
        NativeLaunchConfig::default()
    };
    let app_lifecycle = if perf.is_some() {
        AppRootLifecycleReceipt::begin_from_authorized_performance_environment().unwrap_or_else(
            |error| {
                eprintln!("invalid GPUI application lifecycle configuration: {error}");
                std::process::exit(2);
            },
        )
    } else {
        None
    };
    if let Some(app_lifecycle) = app_lifecycle {
        app_lifecycle
            .install_normal_exit_publisher()
            .unwrap_or_else(|error| {
                eprintln!("invalid GPUI application lifecycle configuration: {error}");
                std::process::exit(2);
            });
    }
    let native_runtime_layout = if perf.is_none() {
        let mode = native_runtime_mode_from_environment().unwrap_or_else(|error| {
            exit_for_launch_failure("invalid Butter Paper native runtime mode", &error)
        });
        Some(NativeRuntimeLayout::discover(mode).unwrap_or_else(|error| {
            exit_for_launch_failure(
                "invalid Butter Paper native runtime layout",
                &error.to_string(),
            )
        }))
    } else {
        None
    };
    let storage_context = resolve_storage_context(perf.as_ref()).unwrap_or_else(|error| {
        exit_for_launch_failure("invalid Butter Paper storage or migration", &error)
    });
    let storage_layout = storage_context.layout;
    let startup_preferences = storage_context.preferences;
    let signature_keychain_service = storage_context.signature_keychain_service;
    let application_title = storage_context.application_title;
    let update_settings_root = storage_layout.preferences_root().to_path_buf();
    let release_channel = storage_context.release_channel;
    let session_source = NativeLaunchSessionSource::new(perf.is_some(), &native_launch);
    // A launch with PDFs first offers them to a Butter Paper of the same
    // profile that is already running (Windows and Linux start a process
    // for each file the file manager opens), and exits once it takes them.
    let instance_listener = if perf.is_none() {
        match butter_paper::single_instance::claim(
            &storage_layout.session_state_root(),
            native_launch.open_paths(),
        ) {
            butter_paper::single_instance::InstanceRole::Forwarded => std::process::exit(0),
            butter_paper::single_instance::InstanceRole::Primary(listener) => listener,
        }
    } else {
        None
    };
    let native_ingress = NativeDocumentIngress::default();
    let application = gpui_platform::application()
        .with_assets(butter_paper::application_assets::ApplicationAssets);
    application.on_open_urls({
        let native_ingress = native_ingress.clone();
        move |urls| {
            native_ingress.enqueue_file_urls(urls);
        }
    });
    // macOS: clicking the Dock icon with no window open opens one.
    application.on_reopen(|cx| {
        if cx.has_global::<DocumentWindows>()
            && shared_application(cx).multi_window
            && document_window_entries(cx).is_empty()
        {
            open_document_window(cx, None);
        }
    });
    application.run(move |cx: &mut App| {
        gpui_component::init(cx);
        butter_paper::reduce_motion::follow_system(cx);
        init_application_shell_actions(cx);
        init_document_workspace_actions(cx);

        let preferences = startup_preferences;
        cx.set_global(ReverseScrollZoom(preferences.reverse_scroll_zoom()));
        cx.set_global(LockImageProportions(preferences.lock_image_proportions()));
        cx.set_global(OpenDocumentsInPreference(preferences.open_documents_in()));
        cx.set_global(ZoomSpeedPreference(preferences.zoom_speed()));
        cx.set_global(PageTurningPreference(preferences.page_turning()));
        cx.set_global(PageAppearancePreference(preferences.page_appearance()));
        butter_paper::app_appearance::AppAppearancePreference::set(
            preferences.app_appearance(),
            cx,
        );
        let worker_executable = perf.as_ref().map_or_else(
            || {
                native_runtime_layout
                    .as_ref()
                    .expect("normal launch resolved the native runtime layout")
                    .worker_executable()
                    .to_owned()
            },
            |perf| perf.config.worker_executable.clone(),
        );
        let pdfium_library = perf.as_ref().map_or_else(
            || {
                native_runtime_layout
                    .as_ref()
                    .expect("normal launch resolved the native runtime layout")
                    .pdfium_library()
                    .to_owned()
            },
            |perf| perf.config.pdfium_library.clone(),
        );
        let generated_store =
            GeneratedDocumentStore::new(storage_layout.generated_documents_root())
                .expect("the experiment-owned generated-document store must initialize");
        let session_state_root = storage_layout.session_state_root();
        let (session_store, launch_resolution, recovery_marker) = if session_source.requires_store()
        {
            let opened = std::fs::create_dir_all(&session_state_root)
                .map_err(|error| error.to_string())
                .and_then(|()| {
                    SessionManifestStore::open(session_state_root.clone())
                        .map_err(|error| format!("{error:?}"))
                });
            match opened {
                Ok(store) => {
                    let store = std::sync::Arc::new(store);
                    let loaded = if session_source.requires_manifest_load() {
                        store.load().map(Some).map_err(|error| format!("{error:?}"))
                    } else {
                        Ok(None)
                    };
                    let recovery_marker = store
                        .load_recovery_marker()
                        .map_err(|error| format!("{error:?}"));
                    (
                        Some(store),
                        session_source.clone().resolve(loaded),
                        recovery_marker,
                    )
                }
                Err(error) => (
                    None,
                    session_source.clone().resolve(Err(error.clone())),
                    Err(error),
                ),
            }
        } else {
            (None, session_source.clone().resolve(Ok(None)), Ok(None))
        };
        let document_recovery_store = if perf.is_none() {
            Some(
                std::fs::create_dir_all(&session_state_root)
                    .map_err(|error| error.to_string())
                    .and_then(|()| {
                        DocumentRecoveryStore::open(&session_state_root)
                            .map(std::sync::Arc::new)
                            .map_err(|error| error.to_string())
                    }),
            )
        } else {
            None
        };
        if let Some(NativeLaunchWarning::SessionStateUnavailable(message)) =
            launch_resolution.warning.as_ref()
        {
            eprintln!("Butter Paper session state is unavailable: {message}");
        }
        let opener = std::sync::Arc::new(PdfiumWorkerBackend::new(
            worker_executable,
            pdfium_library,
            storage_layout.surface_root().to_owned(),
        ));
        let saver = std::sync::Arc::new(PdfDocumentSaver::new(opener.clone()));
        // Construction performs no credential or filesystem IO on the UI thread.
        // Production binds this service to the authenticated stable/beta channel.
        // Settings ▸ Signatures; kept only for this run in performance runs.
        cx.set_global(if perf.is_none() {
            butter_paper::signature_settings::SignatureSettings::load(
                storage_layout
                    .preferences_root()
                    .join(butter_paper::signature_settings::SIGNATURE_SETTINGS_FILE_NAME),
            )
        } else {
            Default::default()
        });
        let recent_signature_store = perf.is_none().then(|| {
            std::sync::Arc::new(RecentSignatureStore::new(
                storage_layout
                    .preferences_root()
                    .join(RECENT_SIGNATURES_FILE_NAME),
                std::sync::Arc::new(PlatformSignatureKeyStore::new(
                    signature_keychain_service,
                    "encryption-key-v1",
                )),
            ))
        });
        let recent_documents = cx.new(|_| {
            if perf.is_some() {
                return Default::default();
            }
            butter_paper::recent_documents::RecentDocuments::open(
                storage_layout.preferences_root().join("recent-documents"),
            )
            .unwrap_or_else(|error| {
                eprintln!("Recent PDFs could not be loaded: {error}");
                Default::default()
            })
        });
        recent_documents.update(cx, |history, cx| history.refresh(cx));
        let page_memory = cx.new(|_| {
            if perf.is_some() {
                return Default::default();
            }
            butter_paper::page_memory::PageMemory::open(
                storage_layout.preferences_root().join("page-memory"),
            )
            .unwrap_or_else(|error| {
                eprintln!("Page memory could not be loaded: {error}");
                Default::default()
            })
        });
        let multi_window = perf.is_none();
        cx.set_global(DocumentWindows {
            shared: Rc::new(SharedApplication {
                application_title,
                preferences_store: ApplicationShellPreferencesStore::new(
                    storage_layout.preferences_root(),
                ),
                preferences: Cell::new(preferences),
                ui_zoom_level: Rc::new(Cell::new(preferences.ui_zoom_level())),
                ui_zoom_base_font_size: Rc::new(Cell::new(cx.theme().font_size)),
                opener,
                saver,
                generated_store,
                session_store,
                checkpoint_enabled: launch_resolution.checkpoint_enabled,
                document_recovery_store,
                recent_signature_store,
                signature_trust_store: perf.is_none().then(|| {
                    Arc::new(butter_paper::signature_trust::TrustStore::new(
                        storage_layout.preferences_root().join("trust-lists"),
                    ))
                }),
                recent_documents,
                page_memory,
                template_manager_root: storage_layout.template_library_root(),
                template_authority: std::cell::RefCell::new(None),
                coordinator: Arc::new(WindowSessionCoordinator::default()),
                document_ids: Arc::new(std::sync::atomic::AtomicU64::new(1)),
                multi_window,
            }),
            windows: Vec::new(),
            last_active: None,
        });

        cx.set_global(preferences.reading);
        cx.observe_global::<butter_paper::application_shell::ReadingPreferences>(|cx| {
            let shared = shared_application(cx);
            let mut prefs = shared.preferences.get();
            prefs.reading = butter_paper::application_shell::ReadingPreferences::current(cx);
            shared.preferences.set(prefs);
            if let Err(error) = shared.preferences_store.save(prefs) {
                eprintln!("Could not save reading preferences: {error}");
            }
        })
        .detach();
        cx.on_app_quit(|cx| {
            let shared = shared_application(cx);
            if let Err(error) = shared.preferences_store.save(shared.preferences.get()) {
                eprintln!("Could not save window size: {error}");
            }
            // Every open tab keeps its pages before the memory's last write.
            let workspaces = cx
                .global::<DocumentWindows>()
                .windows
                .iter()
                .filter_map(|entry| entry.workspace.upgrade())
                .collect::<Vec<_>>();
            for workspace in workspaces {
                workspace.update(cx, |workspace, cx| workspace.keep_all_page_memory(cx));
            }
            let history = shared_application(cx).recent_documents.clone();
            let pending = history.update(cx, |history, _| history.take_pending_publication());
            let memory = shared_application(cx).page_memory.clone();
            let pending_memory = memory.update(cx, |memory, _| memory.take_pending_publication());
            async move {
                if let Some(pending) = pending {
                    pending.await;
                }
                if let Some(pending) = pending_memory {
                    pending.await;
                }
            }
        })
        .detach();

        cx.on_window_closed(|cx, window_id| {
            let shared = shared_application(cx);
            let windows = &mut cx.global_mut::<DocumentWindows>().windows;
            windows.retain(|entry| entry.handle.window_id() != window_id);
            let remaining = shared.coordinator.window_closed(window_id.as_u64());
            // The closed window's documents were saved or discarded; refresh
            // the shared dirty-session marker from the windows that remain.
            for story in document_window_stories(cx) {
                story.update(cx, |story, cx| {
                    story.last_observed_recovery_snapshot = None;
                    story.schedule_recovery_marker_checkpoint(cx);
                });
            }
            // Merge All Windows needs two windows.
            refresh_application_menus(cx);
            // macOS apps keep running without windows; elsewhere, and on Quit,
            // the last window ends the process.
            if !remaining
                && (shared.coordinator.is_quitting()
                    || !cfg!(target_os = "macos")
                    || !shared.multi_window)
            {
                cx.quit();
            }
        })
        .detach();

        register_document_workspace_actions_for(
            |may_open_window, cx| {
                if let Some(entry) = active_document_window(cx) {
                    return entry.workspace.upgrade();
                }
                if may_open_window && shared_application(cx).multi_window {
                    return open_document_window(cx, None)
                        .and_then(|handle| window_entry(handle, cx))
                        .and_then(|entry| entry.workspace.upgrade());
                }
                None
            },
            cx,
        );
        // The search panel searches the documents of every window.
        butter_paper::search_scope::set_workspace_directory(
            |cx| {
                document_window_entries(cx)
                    .into_iter()
                    .map(|entry| (entry.handle, entry.workspace))
                    .collect()
            },
            cx,
        );
        register_application_shell_actions(cx);
        updates::init(cx, update_settings_root.clone(), release_channel);
        #[cfg(feature = "review-driver")]
        review_driver::start(cx);

        // Later launches' PDFs join the files opened from outside.
        if let Some(listener) = instance_listener {
            let ingress = native_ingress.clone();
            let mut cleanup = listener.serve(move |paths| {
                ingress.enqueue_request(DocumentOpenBatchRequest::new(
                    DocumentOpenOrigin::System,
                    paths,
                ));
            });
            cx.on_app_quit(move |_| {
                cleanup.remove();
                async {}
            })
            .detach();
        }
        let native_ingress = native_ingress.clone();
        cx.spawn(async move |cx| {
            cx.update(|cx| {
                open_document_window(
                    cx,
                    Some(StartupWindow {
                        bounds: match &launch_resolution.action {
                            NativeLaunchAction::Restore(plan) => plan.first_window_bounds(),
                            _ => None,
                        },
                        launch_resolution,
                        recovery_marker,
                        perf,
                    }),
                )
            });
            if !multi_window {
                return;
            }
            // Files opened from Finder or Explorer, the Dock or taskbar, the
            // shell or a second launch go where Open Documents In says: a new
            // tab in the most recently active window, or a window of their
            // own. That window comes to the front.
            while let Some(request) = native_ingress.next_request().await {
                cx.update(|cx| route_outside_open(request, cx));
            }
        })
        .detach();
    });
}

/// Opens PDFs that came from outside the app as the Open Documents In
/// setting says, and brings their window to the front.
fn route_outside_open(request: DocumentOpenBatchRequest, cx: &mut App) {
    use butter_paper::application_shell::{OutsideOpenTarget, outside_open_target};
    let recent = active_document_window(cx);
    let recent_is_empty = recent
        .as_ref()
        .and_then(|entry| entry.workspace.upgrade())
        .is_some_and(|workspace| workspace.read(cx).session_count() == 0);
    let entry = match outside_open_target(
        OpenDocumentsInPreference::current(cx),
        recent,
        recent_is_empty,
    ) {
        OutsideOpenTarget::Window(entry) => Some(entry),
        OutsideOpenTarget::NewWindow => {
            open_document_window(cx, None).and_then(|handle| window_entry(handle, cx))
        }
    };
    if let Some(entry) = entry {
        if let Some(workspace) = entry.workspace.upgrade() {
            workspace.update(cx, |workspace, cx| {
                workspace.open_documents(request, cx);
            });
        }
        let _ = entry
            .handle
            .update(cx, |_, window, _| window.activate_window());
    }
    cx.activate(true);
}

/// State shared by every document window.
struct SharedApplication {
    application_title: &'static str,
    preferences_store: ApplicationShellPreferencesStore,
    preferences: Cell<ApplicationShellPreferences>,
    ui_zoom_level: Rc<Cell<i8>>,
    ui_zoom_base_font_size: Rc<Cell<gpui::Pixels>>,
    opener: Arc<PdfiumWorkerBackend>,
    saver: Arc<PdfDocumentSaver>,
    generated_store: GeneratedDocumentStore,
    session_store: Option<Arc<SessionManifestStore>>,
    checkpoint_enabled: bool,
    document_recovery_store: Option<Result<Arc<DocumentRecoveryStore>, String>>,
    recent_signature_store: Option<Arc<RecentSignatureStore>>,
    /// Adobe's trust lists kept for checking digital signatures.
    signature_trust_store: Option<Arc<butter_paper::signature_trust::TrustStore>>,
    recent_documents: Entity<butter_paper::recent_documents::RecentDocuments>,
    page_memory: Entity<butter_paper::page_memory::PageMemory>,
    template_manager_root: std::path::PathBuf,
    /// One template library authority for every window, created with the first.
    template_authority:
        std::cell::RefCell<Option<Arc<std::sync::Mutex<PersistentTemplateManager>>>>,
    coordinator: Arc<WindowSessionCoordinator>,
    /// Document ids are unique across windows so a tab can move between them.
    document_ids: Arc<std::sync::atomic::AtomicU64>,
    /// Performance runs keep the original single window.
    multi_window: bool,
}

#[derive(Clone)]
struct DocumentWindowEntry {
    handle: AnyWindowHandle,
    story: gpui::WeakEntity<ComponentStory>,
    workspace: gpui::WeakEntity<DocumentWorkspace>,
    close: gpui::WeakEntity<ApplicationCloseWorkspace>,
}

struct DocumentWindows {
    shared: Rc<SharedApplication>,
    windows: Vec<DocumentWindowEntry>,
    /// The document window most recently made active. Asking the platform
    /// for its window order is a synchronous WindowServer round trip on
    /// macOS, too slow for paths that run on every document change.
    last_active: Option<AnyWindowHandle>,
}

impl gpui::Global for DocumentWindows {}

struct StartupWindow {
    launch_resolution: NativeLaunchResolution,
    recovery_marker:
        Result<Option<butter_paper::session_manifest::SessionRecoverySnapshot>, String>,
    perf: Option<PerfStoryRuntime>,
    /// Where the restored session's first window was.
    bounds: Option<butter_paper::session_manifest::SessionWindowBounds>,
}

fn shared_application(cx: &App) -> Rc<SharedApplication> {
    cx.global::<DocumentWindows>().shared.clone()
}

/// Chooses how pages draw: keeps the choice across launches, shows it in
/// every window and in the menus.
fn set_page_appearance(appearance: butter_paper::paper_appearance::PageAppearance, cx: &mut App) {
    let shared = shared_application(cx);
    let mut preferences = shared.preferences.get();
    preferences.set_page_appearance(appearance);
    shared.preferences.set(preferences);
    if let Err(error) = shared.preferences_store.save(preferences) {
        eprintln!("unable to save Butter Paper application preferences: {error}");
    }
    cx.set_global(PageAppearancePreference(appearance));
    apply_page_appearance(cx);
    sync_appearance_menus(cx);
    cx.refresh_windows();
}

/// Chooses the application theme: keeps the choice across launches and
/// shows it now in every window and in the menus. Light and Dark ignore the
/// system. Match System follows it. Match App pages follow the new theme.
fn set_app_appearance(appearance: butter_paper::app_appearance::AppAppearance, cx: &mut App) {
    let shared = shared_application(cx);
    let mut preferences = shared.preferences.get();
    preferences.set_app_appearance(appearance);
    shared.preferences.set(preferences);
    if let Err(error) = shared.preferences_store.save(preferences) {
        eprintln!("unable to save Butter Paper application preferences: {error}");
    }
    butter_paper::app_appearance::AppAppearancePreference::set(appearance, cx);
    // The theme is global, so one call changes every window.
    butter_paper::system_theme::apply_window_appearance_with_zoom_base(
        cx.window_appearance(),
        None,
        cx,
        shared.ui_zoom_level.get(),
        &shared.ui_zoom_base_font_size,
    );
    apply_page_appearance(cx);
    sync_appearance_menus(cx);
    cx.refresh_windows();
}

/// Lets a menu finish its own dismissal before its projection changes.
fn sync_appearance_menus(cx: &mut App) {
    cx.defer(|cx| {
        for story in document_window_stories(cx) {
            story.update(cx, |story, cx| story.sync_native_application_menu(cx));
        }
    });
}

/// Gives every document window the paper its settings resolve to now (Match
/// App follows the app theme, which Match System takes from the system).
fn apply_page_appearance(cx: &mut App) {
    let system = cx.window_appearance();
    for entry in document_window_entries(cx) {
        butter_paper::system_theme::apply_paper_for_system(&entry.workspace, system, cx);
    }
}

fn document_window_entries(cx: &App) -> Vec<DocumentWindowEntry> {
    cx.try_global::<DocumentWindows>()
        .map(|windows| windows.windows.clone())
        .unwrap_or_default()
}

fn window_entry(handle: AnyWindowHandle, cx: &App) -> Option<DocumentWindowEntry> {
    document_window_entries(cx)
        .into_iter()
        .find(|entry| entry.handle == handle)
}

fn document_window_stories(cx: &App) -> Vec<Entity<ComponentStory>> {
    document_window_entries(cx)
        .iter()
        .filter_map(|entry| entry.story.upgrade())
        .collect()
}

fn document_window_workspaces(cx: &App) -> Vec<Entity<DocumentWorkspace>> {
    document_window_entries(cx)
        .iter()
        .filter_map(|entry| entry.workspace.upgrade())
        .collect()
}

/// The key document window, else the frontmost one, else the newest.
fn active_document_window(cx: &App) -> Option<DocumentWindowEntry> {
    let entries = document_window_entries(cx);
    let find =
        |handle: AnyWindowHandle| entries.iter().find(|entry| entry.handle == handle).cloned();
    cx.active_window()
        .and_then(find)
        .or_else(|| {
            cx.try_global::<DocumentWindows>()
                .and_then(|windows| windows.last_active)
                .and_then(find)
        })
        .or_else(|| {
            cx.window_stack()
                .unwrap_or_default()
                .into_iter()
                .find_map(find)
        })
        .or_else(|| entries.last().cloned())
}

fn owns_application_menus(handle: AnyWindowHandle, cx: &App) -> bool {
    active_document_window(cx).is_none_or(|entry| entry.handle == handle)
}

/// Keeps the session coordinator's record of where `window` is, so the
/// restart manifest reopens it in the same place.
fn record_window_bounds(window: &Window, cx: &App) {
    let bounds = (!window.is_fullscreen()).then(|| {
        let shared = shared_application(cx);
        let mut prefs = shared.preferences.get();
        let size = window.viewport_size();
        let (width, height) = if window.is_maximized() {
            prefs
                .window_size
                .map(|(w, h, _)| (w, h))
                .unwrap_or((1200, 800))
        } else {
            (
                f32::from(size.width).round() as u32,
                f32::from(size.height).round() as u32,
            )
        };
        if width >= 100 && height >= 100 {
            prefs.window_size = Some((width, height, window.is_maximized()));
            shared.preferences.set(prefs);
        }
        let frame = window.bounds();
        let content = window.viewport_size();
        butter_paper::session_manifest::SessionWindowBounds {
            x: f32::from(frame.origin.x),
            y: f32::from(frame.origin.y),
            width: f32::from(content.width),
            height: f32::from(content.height),
            display: window
                .display(cx)
                .and_then(|display| display.uuid().ok())
                .map(|uuid| uuid.to_string()),
        }
    });
    shared_application(cx)
        .coordinator
        .set_window_bounds(window.window_handle().window_id().as_u64(), bounds);
}

/// Platforms place a new window's frame by slightly different conventions
/// than they report it (Windows reports the client area; X11 window managers
/// place new windows themselves). Once the window is shown, nudge it so the
/// reported origin and content size match the saved ones, and positions do
/// not drift across relaunches.
fn settle_restored_origin(
    handle: AnyWindowHandle,
    origin: gpui::Point<gpui::Pixels>,
    cx: &mut App,
) {
    let content = handle
        .update(cx, |_, window, _| window.viewport_size())
        .ok();
    cx.spawn(async move |cx| {
        // What was last asked for; any constant offset between that and the
        // reported origin (decoration insets) is compensated next time.
        let mut requested = origin;
        for _ in 0..4 {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let settled = cx
                .update(|cx| {
                    handle.update(cx, |_, window, _| {
                        if !window.can_set_origin() {
                            return true;
                        }
                        let mut settled = true;
                        if let Some(content) = content
                            && window.viewport_size() != content
                        {
                            window.resize(content);
                            settled = false;
                        }
                        let actual = window.bounds().origin;
                        if actual != origin {
                            requested = origin - (actual - requested);
                            window.set_origin(requested);
                            settled = false;
                        }
                        settled
                    })
                })
                .unwrap_or(true);
            if settled {
                break;
            }
        }
    })
    .detach();
}

/// Window placement for a restored window, if its display is still present.
fn restored_window_placement(
    bounds: &butter_paper::session_manifest::SessionWindowBounds,
    cx: &App,
) -> Option<(WindowBounds, Option<gpui::DisplayId>)> {
    let display = match &bounds.display {
        Some(saved) => Some(
            cx.displays()
                .into_iter()
                .find(|display| display.uuid().is_ok_and(|uuid| uuid.to_string() == *saved))?,
        ),
        None => None,
    };
    Some((
        WindowBounds::Windowed(gpui::Bounds {
            origin: gpui::point(px(bounds.x), px(bounds.y)),
            size: butter_paper::window_title_bar::at_least(
                size(px(bounds.width), px(bounds.height)),
                butter_paper::window_title_bar::DOCUMENT_WINDOW_MIN_SIZE,
            ),
        }),
        display.map(|display| display.id()),
    ))
}

/// New windows cascade from the active one, as macOS document apps do.
fn next_window_bounds(cx: &mut App) -> WindowBounds {
    let active = active_document_window(cx).and_then(|entry| {
        entry
            .handle
            .update(cx, |_, window, _| {
                (window.bounds().origin, window.viewport_size())
            })
            .ok()
    });
    match active {
        // Window sizes are content sizes; the frame adds the title bar.
        Some((origin, content)) => WindowBounds::Windowed(gpui::Bounds {
            origin: origin + gpui::point(px(28.), px(28.)),
            size: butter_paper::window_title_bar::at_least(
                content,
                butter_paper::window_title_bar::DOCUMENT_WINDOW_MIN_SIZE,
            ),
        }),
        None => {
            let (w, h, maximized) = shared_application(cx)
                .preferences
                .get()
                .window_size
                .unwrap_or((1200, 800, false));
            let bounds = butter_paper::window_title_bar::centered_window_bounds(
                size(px(w as f32), px(h as f32)),
                cx,
            );
            if maximized {
                WindowBounds::Maximized(bounds)
            } else {
                WindowBounds::Windowed(bounds)
            }
        }
    }
}

/// Opens a document window. The startup window restores the session and
/// inspects recovery; later windows start empty and share every store.
fn open_document_window(cx: &mut App, startup: Option<StartupWindow>) -> Option<AnyWindowHandle> {
    let placement = startup
        .as_ref()
        .and_then(|startup| startup.bounds.as_ref())
        .and_then(|bounds| restored_window_placement(bounds, cx));
    match placement {
        Some((bounds, display_id))
            if shared_application(cx)
                .preferences
                .get()
                .window_size
                .is_some_and(|(_, _, max)| max) =>
        {
            let restore = next_window_bounds(cx).get_bounds();
            open_document_window_placed(
                cx,
                startup,
                Some(WindowBounds::Maximized(gpui::Bounds {
                    origin: bounds.get_bounds().origin,
                    size: restore.size,
                })),
                display_id,
            )
        }
        Some((bounds, display_id)) => {
            let origin = bounds.get_bounds().origin;
            let handle = open_document_window_placed(cx, startup, Some(bounds), display_id);
            if let Some(handle) = handle {
                settle_restored_origin(handle, origin, cx);
            }
            handle
        }
        None => open_document_window_placed(cx, startup, None, None),
    }
}

fn open_document_window_with_bounds(
    cx: &mut App,
    startup: Option<StartupWindow>,
    bounds: Option<WindowBounds>,
) -> Option<AnyWindowHandle> {
    open_document_window_placed(cx, startup, bounds, None)
}

fn open_document_window_placed(
    cx: &mut App,
    startup: Option<StartupWindow>,
    bounds: Option<WindowBounds>,
    display_id: Option<gpui::DisplayId>,
) -> Option<AnyWindowHandle> {
    let shared = shared_application(cx);
    let is_startup = startup.is_some();
    if !is_startup && document_window_entries(cx).is_empty() {
        // The last window's clean close stopped live marker writes.
        if let Some(store) = shared.session_store.as_ref() {
            store.resume_live_writes();
        }
    }
    // No tabbing identifier: Butter Paper draws no macOS window tab bar, so
    // native window tabs would hide every window but one. Documents share a
    // window through its own tab strip (Merge All Windows, tab drags).
    let window_options = WindowOptions {
        window_bounds: Some(bounds.unwrap_or_else(|| next_window_bounds(cx))),
        tabbing_identifier: None,
        display_id,
        window_min_size: Some(butter_paper::window_title_bar::DOCUMENT_WINDOW_MIN_SIZE),
        ..title_bar_window_options()
    };
    let handle = cx
        .open_window(window_options, |window, cx| {
            build_document_window(shared.clone(), startup, window, cx)
        })
        .map_err(|error| eprintln!("Butter Paper could not open a window: {error}"))
        .ok()?;
    // Merge All Windows needs two windows.
    refresh_application_menus(cx);
    Some(handle.into())
}

fn build_document_window(
    shared: Rc<SharedApplication>,
    startup: Option<StartupWindow>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Root> {
    let window_handle = window.window_handle();
    let window_id = window_handle.window_id().as_u64();
    window.set_window_title(shared.application_title);
    let system_theme_subscription = follow_window_appearance_with_application_zoom(
        window,
        cx,
        shared.ui_zoom_level.clone(),
        shared.ui_zoom_base_font_size.clone(),
    );
    let app_menu_bar = AppMenuBar::new(cx);
    let (launch_resolution, recovery_marker, perf) = match startup {
        Some(startup) => (
            Some(startup.launch_resolution),
            Some(startup.recovery_marker),
            startup.perf,
        ),
        None => (None, None, None),
    };
    let document_workspace = cx.new(|cx| {
        let mut workspace = DocumentWorkspace::with_opener_and_generated_store(
            shared.opener.clone(),
            shared.generated_store.clone(),
            cx,
        );
        if let Some(store) = &shared.document_recovery_store {
            match store {
                Ok(store) => workspace.bind_document_recovery_store(store.clone()),
                Err(error) => workspace.bind_document_recovery_store_error(error.clone()),
            }
        }
        workspace.bind_recent_documents(shared.recent_documents.clone(), cx);
        workspace.bind_page_memory(shared.page_memory.clone(), cx);
        workspace
            .set_thumbnail_scroll_settle(butter_paper::document_workspace::THUMBNAIL_SCROLL_SETTLE);
        if let Some(store) = &shared.recent_signature_store {
            workspace.bind_recent_signature_store(store.clone());
        }
        if let Some(store) = &shared.signature_trust_store {
            workspace.set_signature_trust_store(store.clone());
        }
        #[cfg(feature = "review-driver")]
        if std::env::var_os("BP_REVIEW_IDENTITY_P12").is_some() {
            workspace.set_system_identity_source(review_identities);
        }
        if shared.multi_window {
            workspace.set_other_window_document_focus(focus_document_in_other_window);
            workspace.share_document_ids(shared.document_ids.clone());
        }
        workspace
    });
    if let Some(recovery_marker) = &recovery_marker {
        document_workspace.update(cx, |workspace, cx| match recovery_marker {
            Ok(Some(snapshot)) => workspace.show_session_recovery_warning(snapshot, cx),
            Ok(None) => {}
            Err(error) => workspace.show_session_recovery_warning_message(
                format!(
                    "Butter Paper could not inspect the previous unsaved-change marker. Verify your documents before continuing. Details: {error}"
                ),
                cx,
            ),
        });
    }
    if let Some(launch_resolution) = &launch_resolution {
        begin_startup_launch(
            &document_workspace,
            launch_resolution,
            &shared.document_recovery_store,
            cx,
        );
    }
    let application_close = cx.new(|_| match shared.session_store.clone() {
        Some(store) if shared.checkpoint_enabled => {
            let checkpoint_publisher: Arc<dyn ApplicationCloseCheckpointPublisher> = Arc::new(
                WindowCheckpointPublisher::new(window_id, shared.coordinator.clone(), store),
            );
            ApplicationCloseWorkspace::with_checkpoint_publisher(
                document_workspace.clone(),
                shared.saver.clone(),
                checkpoint_publisher,
            )
        }
        _ => ApplicationCloseWorkspace::new(document_workspace.clone(), shared.saver.clone()),
    });
    let template_manager = shared.multi_window.then(|| {
        cx.new(|cx| {
            let existing = shared.template_authority.borrow().clone();
            let mut manager = match existing {
                Some(authority) => TemplateManagerView::open_shared(authority, window, cx),
                None => {
                    let legacy_request = std::env::var("BP_LEGACY_BLANK_SETTINGS_JSON")
                        .ok()
                        .and_then(|json| legacy_blank_request_from_json(&json).ok());
                    TemplateManagerView::open_persistent_with_legacy(
                        shared.template_manager_root.clone(),
                        legacy_request,
                        window,
                        cx,
                    )
                }
            }
            .expect("the experiment-owned template library must initialize");
            if shared.template_authority.borrow().is_none() {
                *shared.template_authority.borrow_mut() = manager.shared_persistent();
            }
            manager.bind_document_workspace(
                document_workspace.downgrade(),
                shared.generated_store.clone(),
            );
            manager.bind_preview_renderer(shared.opener.clone(), cx);
            manager
        })
    });
    // Dark pages: this window's pages follow the setting, and Match App
    // follows the app theme as the system's appearance changes.
    butter_paper::system_theme::follow_window_paper(document_workspace.downgrade(), window, cx);
    let story = cx.new(|cx| {
        ComponentStory::new(
            document_workspace.clone(),
            app_menu_bar,
            cfg!(target_os = "macos"),
            template_manager,
            shared.session_store.clone(),
            perf,
            shared.application_title,
            system_theme_subscription,
            window,
            cx,
        )
    });
    shared.coordinator.window_opened(window_id);
    if shared.multi_window {
        cx.subscribe(
            &document_workspace,
            move |_, event: &DocumentTabTransferEvent, cx| {
                handle_tab_transfer(window_handle, *event, cx);
            },
        )
        .detach();
    }
    cx.subscribe(
        &application_close,
        |_, _: &ApplicationCloseCancelled, cx| {
            shared_application(cx).coordinator.cancel_quit();
            updates::cancel_restart(cx);
        },
    )
    .detach();
    cx.global_mut::<DocumentWindows>()
        .windows
        .push(DocumentWindowEntry {
            handle: window_handle,
            story: story.downgrade(),
            workspace: document_workspace.downgrade(),
            close: application_close.downgrade(),
        });
    if story.read(cx).perf.is_some() {
        story.update(cx, |story, _| {
            if let Some(perf) = story.perf.as_mut() {
                perf.emit("window-created", Default::default());
            }
        });
        let executor = cx.background_executor().clone();
        let story_for_monitor = story.downgrade();
        cx.spawn(async move |cx| {
            loop {
                executor.timer(Duration::from_millis(25)).await;
                let Ok(done) =
                    story_for_monitor.update(cx, |story, cx| story.observe_perf_document(cx))
                else {
                    break;
                };
                if done {
                    break;
                }
            }
        })
        .detach();
    }
    let story_view = gpui::AnyView::from(story.clone());
    let shell = cx.new(|cx| {
        ApplicationCloseShell::new_for_native_window_with_content(
            application_close,
            story_view,
            window,
            cx,
        )
    });
    let root = cx.new(|cx| Root::new(shell, window, cx));
    story.update(cx, |story, cx| {
        story.observe_root_focus(&root, window, cx);
    });
    if story.read(cx).perf.is_none() {
        focus_initial_command_context(&document_workspace.read(cx).focus_handle(), window);
    }
    root
}

/// A window-local point in screen space. Every document window has the same
/// frame chrome, so frame origin plus local point compares across windows.
fn window_screen_point(
    handle: AnyWindowHandle,
    local: gpui::Point<gpui::Pixels>,
    cx: &mut App,
) -> Option<gpui::Point<gpui::Pixels>> {
    handle
        .update(cx, |_, window, _| {
            // Window coordinates start below the title bar.
            let frame = window.bounds();
            let title_bar = frame.size.height - window.viewport_size().height;
            frame.origin + gpui::point(px(0.), title_bar) + local
        })
        .ok()
}

/// The floating copy of a dragged tab: a small borderless window that follows
/// the pointer beyond the source window, as browsers show a dragged tab.
struct TabDragChip {
    text: gpui::SharedString,
}

/// The chip's text: the tab's name, or what a drop there will do.
fn tab_drag_chip_text(label: &str, opens_new_window: bool) -> String {
    if opens_new_window {
        format!("Open {label} in New window")
    } else {
        label.to_owned()
    }
}

/// Wide enough for the text at the interface font size, within limits.
fn tab_drag_chip_size(text: &str) -> gpui::Size<gpui::Pixels> {
    let width = (text.chars().count() as f32 * 7.5 + 32.).clamp(96., 420.);
    gpui::size(px(width), px(32.))
}

impl Render for TabDragChip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .text_sm()
            .text_color(cx.theme().foreground)
            .whitespace_nowrap()
            .text_ellipsis()
            .child(self.text.clone())
    }
}

struct TabDragPreview {
    handle: gpui::WindowHandle<TabDragChip>,
    chip: Entity<TabDragChip>,
}

impl gpui::Global for TabDragPreview {}

/// Shows or moves the floating tab under the pointer at `screen`.
fn show_tab_drag_chip(
    source: AnyWindowHandle,
    text: String,
    screen: gpui::Point<gpui::Pixels>,
    cx: &mut App,
) {
    // Where windows cannot be positioned (Wayland), keep the in-window copy.
    let movable = source
        .update(cx, |_, window, _| window.can_set_origin())
        .unwrap_or(false);
    if !movable {
        return;
    }
    let origin = screen - gpui::point(px(24.), px(16.));
    let chip_size = tab_drag_chip_size(&text);
    if let Some(preview) = cx.try_global::<TabDragPreview>() {
        let (handle, chip) = (preview.handle, preview.chip.clone());
        let changed = chip.read(cx).text.as_ref() != text;
        chip.update(cx, |chip, cx| {
            chip.text = text.into();
            cx.notify();
        });
        let _ = handle.update(cx, |_, window, _| {
            if changed {
                window.resize(chip_size);
            }
            window.set_origin(origin);
        });
        return;
    }
    let slot = Rc::new(std::cell::RefCell::new(None));
    let opened = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(gpui::Bounds {
                origin,
                size: chip_size,
            })),
            titlebar: None,
            focus: false,
            show: true,
            kind: gpui::WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: gpui::WindowBackgroundAppearance::Transparent,
            ..Default::default()
        },
        {
            let slot = slot.clone();
            move |_, cx| {
                let chip = cx.new(|_| TabDragChip { text: text.into() });
                slot.replace(Some(chip.clone()));
                chip
            }
        },
    );
    if let (Ok(handle), Some(chip)) = (opened, slot.borrow_mut().take()) {
        cx.set_global(TabDragPreview { handle, chip });
        set_external_tab_drag_preview(true, cx);
    }
}

fn hide_tab_drag_chip(cx: &mut App) {
    set_external_tab_drag_preview(false, cx);
    if cx.has_global::<TabDragPreview>() {
        let preview = cx.remove_global::<TabDragPreview>();
        let _ = preview
            .handle
            .update(cx, |_, window, _| window.remove_window());
    }
}

fn set_external_tab_drag_preview(active: bool, cx: &mut App) {
    for workspace in document_window_workspaces(cx) {
        workspace.update(cx, |workspace, cx| {
            workspace.set_external_tab_drag_preview(active, cx)
        });
    }
}

/// The frontmost other document window whose tab strip is under `screen`,
/// and the tab index there.
fn tab_drop_target(
    source: AnyWindowHandle,
    screen: gpui::Point<gpui::Pixels>,
    cx: &mut App,
) -> Option<(DocumentWindowEntry, usize)> {
    // Without global window positions (Wayland) another window's strip cannot
    // be located, so a drop beyond the strip only tears the tab off.
    if !source
        .update(cx, |_, window, _| window.can_set_origin())
        .unwrap_or(false)
    {
        return None;
    }
    let entries = document_window_entries(cx);
    let order = cx.window_stack().unwrap_or_default();
    let mut candidates = entries
        .into_iter()
        .filter(|entry| entry.handle != source)
        .collect::<Vec<_>>();
    candidates.sort_by_key(|entry| {
        order
            .iter()
            .position(|handle| *handle == entry.handle)
            .unwrap_or(usize::MAX)
    });
    for entry in candidates {
        let Some(workspace) = entry.workspace.upgrade() else {
            continue;
        };
        let Ok((frame, content_origin)) = entry.handle.update(cx, |_, window, _| {
            let frame = window.bounds();
            let title_bar = frame.size.height - window.viewport_size().height;
            (frame, frame.origin + gpui::point(px(0.), title_bar))
        }) else {
            continue;
        };
        if !frame.contains(&screen) {
            continue;
        }
        // Window coordinates start below the title bar, as in `window_screen_point`.
        let local = screen - content_origin;
        // The frontmost window under the pointer takes the drop, even when
        // the pointer is not over its tab strip.
        return workspace
            .read(cx)
            .tab_insertion_index(local, cx)
            .map(|index| (entry, index));
    }
    None
}

fn clear_incoming_tab_drops(cx: &mut App) {
    for workspace in document_window_workspaces(cx) {
        workspace.update(cx, |workspace, cx| {
            workspace.set_incoming_tab_drop(None, cx)
        });
    }
}

/// Browser-style tab moves: drop on another window's tab strip to move the
/// tab there; drop elsewhere to open it in a new window (when the source has
/// other tabs). A window left without tabs closes.
fn handle_tab_transfer(source: AnyWindowHandle, event: DocumentTabTransferEvent, cx: &mut App) {
    match event {
        DocumentTabTransferEvent::Dragging {
            document_id,
            position,
            outside_strip,
        } => {
            let screen = window_screen_point(source, position, cx);
            let target = if outside_strip {
                screen.and_then(|screen| tab_drop_target(source, screen, cx))
            } else {
                None
            };
            let source_workspace =
                window_entry(source, cx).and_then(|entry| entry.workspace.upgrade());
            match (outside_strip, screen, source_workspace) {
                (true, Some(screen), Some(workspace)) => {
                    let (label, tabs) = {
                        let workspace = workspace.read(cx);
                        let label = workspace
                            .document_title(document_id, cx)
                            .map(|title| {
                                butter_paper::document_tab_bar::format_document_tab_label(&title)
                                    .to_owned()
                            })
                            .unwrap_or_default();
                        (label, workspace.session_count())
                    };
                    let text = tab_drag_chip_text(&label, target.is_none() && tabs > 1);
                    show_tab_drag_chip(source, text, screen, cx);
                }
                _ => hide_tab_drag_chip(cx),
            }
            for entry in document_window_entries(cx) {
                let index = target
                    .as_ref()
                    .filter(|(target, _)| target.handle == entry.handle)
                    .map(|(_, index)| *index);
                if let Some(workspace) = entry.workspace.upgrade() {
                    workspace.update(cx, |workspace, cx| {
                        workspace.set_incoming_tab_drop(index, cx)
                    });
                }
            }
        }
        DocumentTabTransferEvent::Ended => {
            hide_tab_drag_chip(cx);
            clear_incoming_tab_drops(cx);
        }
        DocumentTabTransferEvent::Dropped {
            document_id,
            position,
        } => {
            hide_tab_drag_chip(cx);
            clear_incoming_tab_drops(cx);
            let Some(screen) = window_screen_point(source, position, cx) else {
                return;
            };
            let target = tab_drop_target(source, screen, cx);
            cx.defer(move |cx| {
                move_document_between_windows(source, document_id, target, screen, cx)
            });
        }
    }
}

fn move_document_between_windows(
    source: AnyWindowHandle,
    document_id: DocumentId,
    target: Option<(DocumentWindowEntry, usize)>,
    screen: gpui::Point<gpui::Pixels>,
    cx: &mut App,
) {
    let Some(source_entry) = window_entry(source, cx) else {
        return;
    };
    let Some(source_workspace) = source_entry.workspace.upgrade() else {
        return;
    };
    let source_tabs = source_workspace.read(cx).session_count();
    if !source_workspace
        .read(cx)
        .can_transfer_document(document_id, cx)
    {
        return;
    }
    let (target_workspace, index) = match target {
        Some((entry, index)) => {
            let Some(workspace) = entry.workspace.upgrade() else {
                return;
            };
            let _ = entry
                .handle
                .update(cx, |_, window, _| window.activate_window());
            (workspace, index)
        }
        // Only a window with other tabs can give one up to a new window.
        None if source_tabs > 1 => {
            // Window sizes are content sizes; the frame adds the title bar.
            let Ok(content) = source.update(cx, |_, window, _| window.viewport_size()) else {
                return;
            };
            // Put the new window's tab strip under the pointer.
            let origin = screen - gpui::point(px(120.), px(20.));
            let bounds = WindowBounds::Windowed(gpui::Bounds {
                origin,
                size: content,
            });
            let Some(entry) = open_document_window_with_bounds(cx, None, Some(bounds))
                .and_then(|handle| window_entry(handle, cx))
            else {
                return;
            };
            let Some(workspace) = entry.workspace.upgrade() else {
                return;
            };
            (workspace, 0)
        }
        None => return,
    };
    let detached = source_workspace.update(cx, |workspace, cx| {
        workspace.detach_document(document_id, cx)
    });
    match detached {
        Ok(document) => {
            target_workspace.update(cx, |workspace, cx| {
                workspace.attach_document(document, index, cx);
            });
        }
        Err(error) => {
            eprintln!("Butter Paper could not move the document: {error}");
            return;
        }
    }
    if source_workspace.read(cx).session_count() == 0 {
        request_window_close(&source_entry, cx);
    }
}

/// Brings forward the window and tab already showing `path`, if another
/// window has it open, instead of opening a second copy.
fn focus_document_in_other_window(
    own: gpui::EntityId,
    path: &std::path::Path,
    cx: &mut App,
) -> bool {
    for entry in document_window_entries(cx) {
        let Some(workspace) = entry.workspace.upgrade() else {
            continue;
        };
        if workspace.entity_id() == own {
            continue;
        }
        let Some(document_id) = workspace.read(cx).document_id_for_path(path, cx) else {
            continue;
        };
        workspace.update(cx, |workspace, cx| {
            workspace.activate_document(document_id, cx)
        });
        let _ = entry
            .handle
            .update(cx, |_, window, _| window.activate_window());
        return true;
    }
    false
}

/// The startup window's session restore, deferred behind recovery inspection
/// when a recovery store is available.
fn begin_startup_launch(
    document_workspace: &Entity<DocumentWorkspace>,
    launch_resolution: &NativeLaunchResolution,
    document_recovery_store: &Option<Result<Arc<DocumentRecoveryStore>, String>>,
    cx: &mut App,
) {
    let launch_action = launch_resolution.action.clone();
    match document_recovery_store.as_ref() {
        Some(Ok(store)) => {
            document_workspace.update(cx, |workspace, cx| {
                workspace.defer_startup_open(deferred_startup_open(launch_action.clone()));
                workspace.begin_startup_recovery_inspection(cx);
            });
            let store = store.clone();
            let workspace = document_workspace.downgrade();
            let task = cx.background_executor().spawn(async move {
                let ids = store.active_document_ids().map_err(|error| error.to_string())?;
                let mut items = Vec::new();
                for id in ids {
                    match store.load(id) {
                        Ok(Some(recovered))
                            if recovered.current_revision == recovered.saved_revision
                                && !recovered.requires_save_as =>
                        {
                            if let Err(error) =
                                store.clear_authority(&recovered.authority)
                            {
                                items.push(StartupRecoveryItem {
                                    id,
                                    authority: Some(recovered.authority),
                                    source_path: Some(recovered.source_path),
                                    current_revision: Some(recovered.current_revision),
                                    saved_revision: Some(recovered.saved_revision),
                                    availability: StartupRecoveryAvailability::Unavailable(
                                        format!(
                                            "the clean checkpoint could not be retired safely: {error}"
                                        ),
                                    ),
                                });
                            }
                        }
                        Ok(Some(recovered)) => items.push(StartupRecoveryItem {
                            id,
                            authority: Some(recovered.authority),
                            source_path: Some(recovered.source_path),
                            current_revision: Some(recovered.current_revision),
                            saved_revision: Some(recovered.saved_revision),
                            availability: match recovered.source_kind {
                                RecoverySourceKind::Opened => {
                                    StartupRecoveryAvailability::OpenedSourceNeedsVerification
                                }
                                RecoverySourceKind::Generated => {
                                    StartupRecoveryAvailability::GeneratedCopyRequired
                                }
                            },
                        }),
                        Ok(None) => {}
                        Err(error) => items.push(StartupRecoveryItem {
                            id,
                            authority: None,
                            source_path: None,
                            current_revision: None,
                            saved_revision: None,
                            availability: StartupRecoveryAvailability::Unavailable(
                                error.to_string(),
                            ),
                        }),
                    }
                }
                Ok::<_, String>(items)
            });
            cx.spawn(async move |cx| {
                match task.await {
                    Ok(items) => {
                        let should_launch = items.is_empty();
                        let _ = workspace.update(cx, |workspace, cx| {
                            workspace.finish_startup_recovery_inspection(items, cx);
                            if should_launch
                                && let Some(open) =
                                    workspace.take_deferred_startup_open()
                                {
                                    apply_deferred_startup_open(workspace, open, cx);
                                }
                            workspace.release_opens_awaiting_recovery(cx);
                        });
                    }
                    Err(error) => {
                        // Checkpoints it cannot read stay where they are;
                        // opening documents never replaces them.
                        let _ = workspace.update(cx, |workspace, cx| {
                            workspace.finish_startup_recovery_inspection(Vec::new(), cx);
                            workspace.show_session_recovery_warning_message(
                                format!(
                                    "Butter Paper could not check for unsaved changes to reopen. Details: {error}"
                                ),
                                cx,
                            );
                            if let Some(open) = workspace.take_deferred_startup_open() {
                                apply_deferred_startup_open(workspace, open, cx);
                            }
                            workspace.release_opens_awaiting_recovery(cx);
                        });
                    }
                }
            })
            .detach();
        }
        _ => {
            document_workspace.update(cx, |workspace, cx| {
                apply_launch_action(workspace, launch_action, cx);
            });
        }
    }
}

/// Development-only review driver. With `BP_REVIEW_SCRIPT`, the app drives
/// its own windows with scripted input and saves frames of its own rendering
/// to `BP_REVIEW_OUT`, for frame-by-frame review. It sends no OS-level input
/// and captures nothing outside this process.
///
/// Script lines (window numbers follow opening order; points are in the
/// source window's coordinates unless noted):
///   wait MS
///   shot NAME                      every window, plus a state log line
///   new-window | quit | close W | move-to-new-window
///   drag-tab W TAB off DX DY NAME  drag tab TAB by (DX, DY) from its centre
///   drag-tab W TAB into W2 INDEX NAME
///                                  drag onto window W2's strip before INDEX
/// Self-update: scheduled and manual checks, background download and
/// preparation, and the handover that installs the update when the app quits.
mod updates {
    use std::{path::PathBuf, time::Duration};

    use butter_paper::{
        application_close_workspace::RequestApplicationQuit,
        application_shell::{
            CheckForUpdates, RestartToUpdate, SetUpdateFrequencyAtStartup, SetUpdateFrequencyDaily,
            SetUpdateFrequencyEverySixHours, SetUpdateFrequencyEveryTwelveHours,
            SetUpdateFrequencyHourly, SetUpdateFrequencyMonthly, SetUpdateFrequencyNever,
            SetUpdateFrequencyWeekly,
        },
        native_application::{UpdateMenuState, UpdateMenuStatus},
        native_storage_layout::NativeReleaseChannel,
        native_update_policy::{
            UpdateFrequency, UpdateSettings, UpdateSettingsStore, format_canonical_utc_timestamp,
        },
        native_updater::{
            AvailableUpdate, Installation, PreparedUpdate, RELEASE_FEED_URL, ReleaseVersion,
            UpdateChannel, UpdateError, UpdateTarget, current_installation, download_update,
            fetch_releases, prepare_update, retire_older_windows_installs, select_update,
        },
    };
    use gpui::{App, Global};

    enum Status {
        Idle,
        Checking,
        Downloading,
        Available(AvailableUpdate),
        Ready(PreparedUpdate),
    }

    struct UpdateService {
        channel: UpdateChannel,
        current: ReleaseVersion,
        /// `None` for development builds and copies run outside an install.
        installation: Option<Installation>,
        /// Microsoft Store copies, which the Store updates.
        microsoft_store: bool,
        feed_url: String,
        store: UpdateSettingsStore,
        settings: UpdateSettings,
        status: Status,
        relaunch_after_quit: bool,
        message: String,
        notes: String,
        /// While downloading: the bytes received so far and the package size.
        download_progress: Option<(std::sync::Arc<std::sync::atomic::AtomicU64>, u64)>,
    }

    impl Global for UpdateService {}

    pub(super) fn init(cx: &mut App, settings_root: PathBuf, channel: NativeReleaseChannel) {
        let current = ReleaseVersion::parse(env!("CARGO_PKG_VERSION"))
            .expect("the package version is major.minor.patch");
        let store = UpdateSettingsStore::new(settings_root, channel);
        let settings = store
            .load()
            .unwrap_or_else(|_| UpdateSettings::defaults(channel));
        // Production builds only: development builds never replace themselves.
        let installation = (!cfg!(feature = "development-pdfium-override"))
            .then(|| std::env::current_exe().ok())
            .flatten()
            .and_then(|executable| std::fs::canonicalize(executable).ok())
            .and_then(|executable| current_installation(&executable, current));
        cx.set_global(UpdateService {
            channel: match channel {
                NativeReleaseChannel::Stable => UpdateChannel::Stable,
                NativeReleaseChannel::Beta => UpdateChannel::Beta,
            },
            current,
            installation,
            microsoft_store: butter_paper::store_package::family_name().is_some(),
            feed_url: RELEASE_FEED_URL.to_owned(),
            store,
            settings,
            status: Status::Idle,
            relaunch_after_quit: false,
            message: String::new(),
            notes: String::new(),
            download_progress: None,
        });

        cx.on_action(|_: &CheckForUpdates, cx| {
            let service = cx.global::<UpdateService>();
            // An installed copy checks itself: Settings shows the progress.
            let installed = !service.microsoft_store && service.installation.is_some();
            check(cx, true);
            if installed {
                cx.dispatch_action(&butter_paper::application_shell::OpenUpdateSettings);
            }
        });
        refresh_menus(cx);
        cx.on_action(|_: &butter_paper::application_shell::DownloadUpdate, cx| {
            let service = cx.global_mut::<UpdateService>();
            if let Status::Available(update) = &service.status {
                let update = update.clone();
                service.status = Status::Downloading;
                service.message.clear();
                refresh_menus(cx);
                download(cx, update);
            }
        });
        cx.on_action(|_: &RestartToUpdate, cx| {
            if !matches!(cx.global::<UpdateService>().status, Status::Ready(_)) {
                return;
            }
            restart_after_quit(cx);
        });
        set_frequency_on::<SetUpdateFrequencyNever>(cx, UpdateFrequency::Never);
        set_frequency_on::<SetUpdateFrequencyAtStartup>(cx, UpdateFrequency::Startup);
        set_frequency_on::<SetUpdateFrequencyHourly>(cx, UpdateFrequency::Hourly);
        set_frequency_on::<SetUpdateFrequencyEverySixHours>(cx, UpdateFrequency::SixHours);
        set_frequency_on::<SetUpdateFrequencyEveryTwelveHours>(cx, UpdateFrequency::TwelveHours);
        set_frequency_on::<SetUpdateFrequencyDaily>(cx, UpdateFrequency::Daily);
        set_frequency_on::<SetUpdateFrequencyWeekly>(cx, UpdateFrequency::Weekly);
        set_frequency_on::<SetUpdateFrequencyMonthly>(cx, UpdateFrequency::Monthly);

        // A prepared update installs whenever the app quits.
        cx.on_app_quit(|cx| {
            if let Some(service) = cx.try_global::<UpdateService>()
                && let Status::Ready(prepared) = &service.status
                && let Err(error) = prepared.spawn_handover(service.relaunch_after_quit)
            {
                eprintln!("Butter Paper could not start its update: {error}");
            }
            async {}
        })
        .detach();

        let Some(installation) = cx.global::<UpdateService>().installation.clone() else {
            return;
        };
        if matches!(installation, Installation::Windows { .. }) {
            cx.background_executor()
                .spawn(async move {
                    if let Err(error) = retire_older_windows_installs(&installation, current) {
                        eprintln!("Butter Paper could not remove older versions: {error}");
                    }
                })
                .detach();
        }
        // Scheduled checks: shortly after launch, then hourly re-evaluation.
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(Duration::from_secs(10))
                .await;
            let mut startup = true;
            loop {
                let due = cx.update(|cx| {
                    let settings = &cx.global::<UpdateService>().settings;
                    let now = format_canonical_utc_timestamp(std::time::SystemTime::now());
                    match settings.frequency() {
                        UpdateFrequency::Startup => startup,
                        _ => settings.is_check_due(&now).unwrap_or(true),
                    }
                });
                if due {
                    cx.update(|cx| check(cx, false));
                }
                startup = false;
                cx.background_executor()
                    .timer(Duration::from_secs(60 * 60))
                    .await;
            }
        })
        .detach();
    }

    /// Review scripts: an update ready to install, as after a download.
    #[cfg(feature = "review-driver")]
    pub(super) fn set_ready_for_review(cx: &mut App, prepared: PreparedUpdate, bundle: PathBuf) {
        let service = cx.global_mut::<UpdateService>();
        service.installation = Some(Installation::Macos { bundle });
        service.status = Status::Ready(prepared);
        refresh_menus(cx);
    }

    pub(super) fn cancel_restart(cx: &mut App) {
        cx.global_mut::<UpdateService>().relaunch_after_quit = false;
    }

    fn set_frequency_on<A: gpui::Action>(cx: &mut App, frequency: UpdateFrequency) {
        cx.on_action(move |_: &A, cx| {
            let service = cx.global_mut::<UpdateService>();
            service.settings.set_frequency(frequency);
            if let Err(error) = service.store.save(&service.settings) {
                service.message = format!("Couldn’t save update settings: {error}");
            }
            refresh_menus(cx);
        });
    }

    pub(super) fn menu_state(cx: &App) -> UpdateMenuState {
        let Some(service) = cx.try_global::<UpdateService>() else {
            return UpdateMenuState::default();
        };
        if service.microsoft_store {
            return UpdateMenuState {
                status: UpdateMenuStatus::Store,
                frequency: None,
            };
        }
        if service.installation.is_none() {
            return UpdateMenuState::default();
        }
        UpdateMenuState {
            status: match &service.status {
                Status::Idle => UpdateMenuStatus::Idle,
                Status::Checking => UpdateMenuStatus::Checking,
                Status::Downloading => UpdateMenuStatus::Downloading,
                Status::Available(update) => UpdateMenuStatus::Available(update.version),
                Status::Ready(prepared) => UpdateMenuStatus::Ready(prepared.version),
            },
            frequency: Some(service.settings.frequency()),
        }
    }

    fn restart_after_quit(cx: &mut App) {
        cx.global_mut::<UpdateService>().relaunch_after_quit = true;
        // The button action is dispatched while its window is borrowed. App
        // dispatch must wait until it can update that active window again.
        cx.defer(|cx| cx.dispatch_action(&RequestApplicationQuit));
    }

    fn refresh_menus(cx: &mut App) {
        let state = menu_state(cx);
        let service = cx.global::<UpdateService>();
        cx.set_global(
            butter_paper::application_settings::ApplicationUpdatePresentation {
                state,
                message: service.message.clone(),
                notes: service.notes.clone(),
                progress: matches!(service.status, Status::Downloading)
                    .then_some(service.download_progress.as_ref())
                    .flatten()
                    .map(
                        |(received, total)| butter_paper::application_settings::UpdateProgress {
                            received: received.load(std::sync::atomic::Ordering::Relaxed),
                            total: *total,
                        },
                    ),
            },
        );
        for story in super::document_window_stories(cx) {
            story.update(cx, |story, cx| story.sync_native_application_menu(cx));
        }
    }

    fn check(cx: &mut App, manual: bool) {
        let service = cx.global::<UpdateService>();
        if service.microsoft_store {
            // The Store updates Store copies: a manual check opens its page.
            if manual {
                cx.open_url(butter_paper::application_shell::MICROSOFT_STORE_URL);
            }
            return;
        }
        if service.installation.is_none() {
            if manual {
                cx.dispatch_action(&butter_paper::application_shell::OpenReleasePage);
            }
            return;
        }
        match &service.status {
            Status::Idle => {}
            Status::Available(_) => return,
            Status::Ready(_) => return,
            Status::Checking | Status::Downloading => return,
        }
        let (feed, current, channel) = (service.feed_url.clone(), service.current, service.channel);
        cx.global_mut::<UpdateService>().status = Status::Checking;
        cx.global_mut::<UpdateService>().message.clear();
        refresh_menus(cx);
        let task = cx.background_executor().spawn(async move {
            let target = UpdateTarget::current()
                .ok_or_else(|| UpdateError::new_public("This platform has no update packages."))?;
            let releases = fetch_releases(&feed)?;
            Ok::<_, UpdateError>(select_update(current, channel, &releases, target))
        });
        cx.spawn(async move |cx| {
            let result = task.await;
            cx.update(|cx| {
                if let Some(update) = finish_check(cx, result) {
                    download(cx, update);
                }
            });
        })
        .detach();
    }

    fn finish_check(
        cx: &mut App,
        result: Result<Option<AvailableUpdate>, UpdateError>,
    ) -> Option<AvailableUpdate> {
        let service = cx.global_mut::<UpdateService>();
        if result.is_ok() {
            let now = format_canonical_utc_timestamp(std::time::SystemTime::now());
            if service.settings.record_successful_check(&now).is_ok() {
                let _ = service.store.save(&service.settings);
            }
        }
        let download = match result {
            Ok(Some(update)) => {
                service.notes = update.notes.clone();
                service.status = Status::Downloading;
                Some(update)
            }
            Ok(None) => {
                service.status = Status::Idle;
                service.notes.clear();
                service.message = format!("Butter Paper {} is up to date.", service.current);
                None
            }
            Err(error) => {
                service.status = Status::Idle;
                service.message = format!("Couldn’t check for updates: {error}");
                None
            }
        };
        refresh_menus(cx);
        download
    }

    fn download(cx: &mut App, update: AvailableUpdate) {
        let installation = cx
            .global::<UpdateService>()
            .installation
            .clone()
            .expect("checks run only for installed copies");
        let work = std::env::temp_dir().join(format!(
            "butter-paper-update-{}-{}",
            update.version,
            std::process::id()
        ));
        let retry_update = update.clone();
        let received = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        cx.global_mut::<UpdateService>().download_progress =
            Some((received.clone(), update.package.size));
        // Show the progress while the download runs.
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                let downloading = cx.update(|cx| {
                    let downloading =
                        matches!(cx.global::<UpdateService>().status, Status::Downloading);
                    if downloading {
                        refresh_menus(cx);
                    }
                    downloading
                });
                if !downloading {
                    break;
                }
            }
        })
        .detach();
        let task = cx.background_executor().spawn(async move {
            let _ = std::fs::remove_dir_all(&work);
            std::fs::create_dir_all(&work)
                .map_err(|_| UpdateError::new_public("The update could not be saved."))?;
            let result = download_update(&update, &work, &received)
                .and_then(|package| prepare_update(&update, &package, &work, &installation));
            if result.is_err() {
                let _ = std::fs::remove_dir_all(&work);
            }
            result
        });
        cx.spawn(async move |cx| {
            let result = task.await;
            cx.update(|cx| {
                let service = cx.global_mut::<UpdateService>();
                service.download_progress = None;
                match result {
                    Ok(prepared) => {
                        service.status = Status::Ready(prepared);
                    }
                    Err(error) => {
                        service.status = Status::Available(retry_update);
                        service.message =
                            format!("Couldn’t download the update: {error}. Try again.");
                    }
                }
                refresh_menus(cx);
            });
        })
        .detach();
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use butter_paper::native_updater::{PackageIdentity, ReleaseAsset};

        #[gpui::test]
        fn restart_dispatch_reaches_quit_after_the_window_action(cx: &mut gpui::TestAppContext) {
            use std::{cell::Cell, rc::Rc};
            let quits = Rc::new(Cell::new(0));
            cx.update(|cx| {
                let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("target/test-scratch/restart-dispatch");
                init(cx, root, NativeReleaseChannel::Stable);
                cx.on_action(|_: &RestartToUpdate, cx| restart_after_quit(cx));
                let quits = quits.clone();
                cx.on_action(move |_: &RequestApplicationQuit, _| quits.set(quits.get() + 1));
            });
            let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
            cx.update(|window, cx| window.dispatch_action(Box::new(RestartToUpdate), cx));
            cx.run_until_parked();
            assert_eq!(quits.get(), 1);
            assert!(cx.update(|_, cx| cx.global::<UpdateService>().relaunch_after_quit));
        }

        #[gpui::test]
        fn discovering_an_update_starts_background_download_and_results_are_visible(
            cx: &mut gpui::TestAppContext,
        ) {
            cx.update(|cx| {
                let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("target/test-scratch/update-settings");
                init(cx, root, NativeReleaseChannel::Stable);
                let version = ReleaseVersion::stable(0, 1, 5);
                let asset = ReleaseAsset {
                    name: "fixture".into(),
                    url: "https://example.invalid/fixture".into(),
                    size: 1,
                };
                let update = AvailableUpdate {
                    version,
                    target: UpdateTarget::MacosArm64,
                    identity: PackageIdentity::Stable,
                    package: asset.clone(),
                    checksums: asset,
                    page_url: String::new(),
                    notes: "Release notes".into(),
                };
                let queued = finish_check(cx, Ok(Some(update)))
                    .expect("discovered updates are queued for automatic download");
                assert_eq!(queued.version, version);
                assert!(matches!(
                    &cx.global::<UpdateService>().status,
                    Status::Downloading
                ));
                assert_eq!(
                    cx.global::<butter_paper::application_settings::ApplicationUpdatePresentation>(
                    )
                    .notes,
                    "Release notes"
                );
                finish_check(cx, Ok(None));
                assert!(matches!(cx.global::<UpdateService>().status, Status::Idle));
                assert!(
                    cx.global::<butter_paper::application_settings::ApplicationUpdatePresentation>(
                    )
                    .message
                    .contains("up to date")
                );
                finish_check(cx, Err(UpdateError::new_public("Connection failed")));
                assert!(
                    cx.global::<butter_paper::application_settings::ApplicationUpdatePresentation>(
                    )
                    .message
                    .contains("Connection failed")
                );
                cx.global_mut::<UpdateService>().relaunch_after_quit = true;
                cancel_restart(cx);
                assert!(!cx.global::<UpdateService>().relaunch_after_quit);
            });
        }
    }
}

#[cfg(feature = "review-driver")]
#[path = "butter-paper/thumb_bench.rs"]
mod thumb_bench;

#[cfg(feature = "review-driver")]
mod review_driver {
    use super::*;
    use gpui::{
        AsyncApp, Bounds, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
        Pixels, PlatformInput, Point, point,
    };
    use std::io::Write as _;
    use std::path::PathBuf;

    static TRACE: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

    pub fn trace(message: &str) {
        if let Ok(mut trace) = TRACE.lock() {
            trace.push(message.to_owned());
        }
    }

    pub fn start(cx: &mut App) {
        let Ok(script) = std::env::var("BP_REVIEW_SCRIPT") else {
            return;
        };
        let out = PathBuf::from(std::env::var("BP_REVIEW_OUT").expect("BP_REVIEW_OUT"));
        std::fs::create_dir_all(&out).expect("review output directory");
        let script = std::fs::read_to_string(script).expect("review script");
        cx.spawn(async move |cx| {
            let mut log = std::fs::File::create(out.join("review.log")).unwrap();
            // Let the startup window restore and paint.
            pause(cx, 2500).await;
            let script_started = std::time::Instant::now();
            let mut frames_saved = 0usize;
            // Failed `expect…` lines: the run exits 1 when any failed.
            let mut failures = 0usize;
            let mut recorder: Option<(std::rc::Rc<std::cell::Cell<bool>>, gpui::Task<()>)> = None;
            for line in script.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
                writeln!(log, "> {line}").unwrap();
                if let Ok(mut trace) = TRACE.lock() {
                    for message in trace.drain(..) {
                        writeln!(log, "trace: {message}").unwrap();
                    }
                }
                cx.update(|cx| {
                    if let Some(entry) = active_document_window(cx) {
                        let _ = entry.handle.update(cx, |_, window, cx| {
                            writeln!(
                                log,
                                "focus={:?} quit_available={} move_available={}",
                                window.focused(cx).is_some(),
                                window.is_action_available(&RequestApplicationQuit, cx),
                                window.is_action_available(&MoveDocumentToNewWindow, cx),
                            )
                            .unwrap();
                        });
                    }
                });
                let words = line.split_whitespace().collect::<Vec<_>>();
                // TEXT runs to the end of the line, spaces after the first separator included.
                let text_argument = line.splitn(3, ' ').nth(2).unwrap_or_default().to_string();
                let text_argument_all = line.split_once(' ').map_or("", |(_, text)| text).to_string();
                let number = |index: usize| words[index].parse::<f32>().unwrap();
                match words[0] {
                    "toggle-menu-bar" => {
                        cx.update(|cx| cx.dispatch_action(&ToggleApplicationMenuBar));
                        pause(cx, 800).await;
                    }
                    "merge-documents" => {
                        // As File ▸ Merge Documents… sends it.
                        cx.update(|cx| {
                            cx.dispatch_action(&butter_paper::document_workspace::MergeDocuments)
                        });
                        pause(cx, 800).await;
                    }
                    "convert-to-word" => {
                        cx.update(|cx| {
                            cx.dispatch_action(&butter_paper::document_workspace::ConvertToWord)
                        });
                        pause(cx, 800).await;
                    }
                    "sign-with-certificate" => {
                        // As File ▸ Sign with Certificate… sends it.
                        cx.update(|cx| {
                            cx.dispatch_action(
                                &butter_paper::document_workspace::SignWithCertificate,
                            )
                        });
                        pause(cx, 800).await;
                    }
                    "appearance" => {
                        // appearance light|dark: every window's theme and
                        // pages, as the system's switch would set them. A
                        // forced App Appearance keeps its theme.
                        let appearance = if words[1] == "dark" {
                            gpui::WindowAppearance::Dark
                        } else {
                            gpui::WindowAppearance::Light
                        };
                        cx.update(|cx| {
                            for entry in document_window_entries(cx) {
                                let _ = entry.handle.update(cx, |_, window, cx| {
                                    butter_paper::system_theme::apply_window_appearance(
                                        appearance, window, cx,
                                    );
                                });
                                butter_paper::system_theme::apply_paper_for_system(
                                    &entry.workspace,
                                    appearance,
                                    cx,
                                );
                            }
                        });
                        // The Settings window follows the system too.
                        cx.update(|cx| {
                            if let Some(handle) =
                                butter_paper::application_settings::review_window(cx)
                            {
                                let _ = handle.update(cx, |_, window, cx| {
                                    butter_paper::system_theme::apply_window_appearance(
                                        appearance, window, cx,
                                    );
                                });
                            }
                        });
                        pause(cx, 500).await;
                    }
                    "app-appearance" => {
                        // app-appearance light|dark|match: View ▸ App
                        // Appearance, as the menu item sends it.
                        match words[1] {
                            "light" => cx.update(|cx| cx.dispatch_action(&SetAppAppearanceLight)),
                            "dark" => cx.update(|cx| cx.dispatch_action(&SetAppAppearanceDark)),
                            _ => {
                                cx.update(|cx| cx.dispatch_action(&SetAppAppearanceMatchSystem))
                            }
                        }
                        pause(cx, 800).await;
                    }
                    "page-appearance" => {
                        // page-appearance original|dark|match: View ▸ Page
                        // Appearance, as the menu item sends it (`dark` is
                        // Force Dark, `match` is Match App).
                        match words[1] {
                            "dark" => cx.update(|cx| cx.dispatch_action(&SetPageAppearanceForceDark)),
                            "match" => cx.update(|cx| cx.dispatch_action(&SetPageAppearanceMatchApp)),
                            _ => cx.update(|cx| cx.dispatch_action(&SetPageAppearanceOriginal)),
                        }
                        pause(cx, 800).await;
                    }
                    "expect-paper" => {
                        // expect-paper W dark|real: the paper window W's
                        // pages draw with.
                        let window = number(1) as usize;
                        let found = cx.update(|cx| {
                            let entry = document_window_entries(cx).get(window).cloned()?;
                            let workspace = entry.workspace.upgrade()?;
                            Some(workspace.read(cx).paper_appearance())
                        });
                        let expected = if words[2] == "dark" {
                            butter_paper::paper_appearance::PaperAppearance::Dark
                        } else {
                            butter_paper::paper_appearance::PaperAppearance::Real
                        };
                        if found == Some(expected) {
                            writeln!(log, "ok: paper {}", words[2]).unwrap();
                        } else {
                            failures += 1;
                            writeln!(log, "FAIL: expected paper {}, found {found:?}", words[2])
                                .unwrap();
                        }
                    }
                    "settings" => {
                        cx.update(|cx| cx.dispatch_action(&butter_paper::application_shell::OpenSettings));
                        pause(cx, 500).await;
                    }
                    "unlock-keychain" => {
                        // unlock-keychain PATH PASSWORD: a test keychain unlocked
                        // in this app's own security session (macOS), as the
                        // login keychain is at login.
                        #[cfg(target_os = "macos")]
                        {
                            let found = butter_paper::system_certificates::keychain_identities(
                                std::path::Path::new(words[1]),
                                words[2],
                            );
                            writeln!(log, "unlock-keychain: {} identities", found.len()).unwrap();
                        }
                        pause(cx, 300).await;
                    }
                    "appearance-settings" => {
                        // Settings ▸ Appearance.
                        cx.update(|cx| {
                            if let Some(window) = cx.windows().first().copied() {
                                let _ = window.update(cx, |_, window, cx| {
                                    butter_paper::application_settings::open_appearance_settings(
                                        window, cx,
                                    )
                                });
                            }
                        });
                        pause(cx, 800).await;
                    }
                    "signature-settings" => {
                        // Settings ▸ Signatures, as the signing dialog opens it.
                        cx.update(|cx| {
                            if let Some(window) = cx.windows().first().copied() {
                                let _ = window.update(cx, |_, window, cx| {
                                    butter_paper::application_settings::open_signature_settings(
                                        window, cx,
                                    )
                                });
                            }
                        });
                        pause(cx, 800).await;
                    }
                    "update-ready" => {
                        // update-ready STAGED: an update staged at the bundle
                        // STAGED replaces this app's bundle when it quits.
                        let executable = std::fs::canonicalize(std::env::current_exe().unwrap()).unwrap();
                        let bundle = executable.ancestors().nth(3).unwrap().to_path_buf();
                        let staged = PathBuf::from(line.split_once(' ').unwrap().1);
                        let work = staged.with_extension("work");
                        std::fs::create_dir_all(&work).unwrap();
                        let prepared = butter_paper::native_updater::PreparedUpdate::staged_macos_for_review(
                            butter_paper::native_updater::ReleaseVersion::stable(99, 0, 0),
                            work,
                            staged,
                            bundle.clone(),
                        );
                        cx.update(|cx| super::updates::set_ready_for_review(cx, prepared, bundle));
                        pause(cx, 300).await;
                    }
                    "update-settings" => {
                        cx.update(|cx| cx.dispatch_action(&butter_paper::application_shell::OpenUpdateSettings));
                        pause(cx, 500).await;
                    }
                    "about" => {
                        cx.update(|cx| cx.dispatch_action(&butter_paper::application_shell::AboutButterPaper));
                        pause(cx, 500).await;
                    }
                    "update-state" => {
                        use butter_paper::{application_settings::ApplicationUpdatePresentation, native_application::{UpdateMenuState, UpdateMenuStatus}, native_update_policy::UpdateFrequency, native_updater::ReleaseVersion};
                        let version = ReleaseVersion::stable(0, 1, 5);
                        let status = match words[1] {
                            "available" | "failed" => UpdateMenuStatus::Available(version),
                            "downloading" => UpdateMenuStatus::Downloading,
                            "ready" => UpdateMenuStatus::Ready(version),
                            "checking" => UpdateMenuStatus::Checking,
                            "idle" => UpdateMenuStatus::Idle,
                            "store" => UpdateMenuStatus::Store,
                            _ => panic!("unknown review update state"),
                        };
                        cx.update(|cx| cx.set_global(ApplicationUpdatePresentation {
                            state: UpdateMenuState {status, frequency: Some(UpdateFrequency::Daily)},
                            message: if words[1] == "failed" { "Couldn’t download the update. Check your connection and try again.".into() } else { String::new() },
                            notes: "## Butter Paper 0.1.5\n\n- Improved update controls and release notes.\n- Added About Butter Paper and Settings.\n\nKeep working while the update downloads.".into(),
                            progress: (words[1] == "downloading").then_some(butter_paper::application_settings::UpdateProgress { received: 12_345_678, total: 56_100_000 }),
                        }));
                        pause(cx, 500).await;
                    }
                    "wait" => pause(cx, number(1) as u64).await,
                    "shot" => {
                        // A background window presents a frame only for
                        // input: plan the tiles a frame would have, then
                        // draw the latest state (finished tiles) before
                        // capturing.
                        for _ in 0..2 {
                            cx.update(|cx| {
                                for entry in document_window_entries(cx) {
                                    if let Some(workspace) = entry.workspace.upgrade() {
                                        let _ = entry.handle.update(cx, |_, window, cx| {
                                            workspace.update(cx, |workspace, cx| {
                                                workspace.run_scheduled_viewport_refresh(window, cx)
                                            })
                                        });
                                    }
                                }
                            });
                            pause(cx, 700).await;
                        }
                        cx.update(|cx| {
                            for entry in document_window_entries(cx) {
                                let _ = entry.handle.update(cx, |_, window, _| window.refresh());
                            }
                        });
                        pause(cx, 300).await;
                        shot(cx, &out, words[1], &mut log)
                    }
                    "shot-now" => {
                        // shot-now NAME: captures the frame on screen now,
                        // without the settling pauses of `shot`, for a
                        // state that lasts a moment (a link's flash).
                        cx.update(|cx| {
                            for entry in document_window_entries(cx) {
                                let _ = entry.handle.update(cx, |_, window, _| window.refresh());
                            }
                        });
                        pause(cx, 120).await;
                        shot(cx, &out, words[1], &mut log)
                    }
                    "new-window" => {
                        cx.update(|cx| cx.dispatch_action(&NewWindow));
                        pause(cx, 1200).await;
                    }
                    "os-drag" => {
                        // os-drag W TAB DX DY NAME, or os-drag W TAB into W2 INDEX NAME:
                        // real operating-system pointer input through
                        // BP_REVIEW_OS_DRAG_CMD ({x1} {y1} {x2} {y2} {mid}, device
                        // pixels; {mid} is a screenshot taken mid-drag).
                        let Ok(command) = std::env::var("BP_REVIEW_OS_DRAG_CMD") else {
                            writeln!(log, "os-drag: BP_REVIEW_OS_DRAG_CMD is not set").unwrap();
                            continue;
                        };
                        let source = number(1) as usize;
                        let tab = number(2) as usize;
                        let name = words[words.len() - 1];
                        let points = cx.update(|cx| {
                            let entries = document_window_entries(cx);
                            let entry = entries.get(source)?;
                            let (tab_bounds, _) =
                                entry.workspace.upgrade()?.read(cx).session_tab_geometry(tab, cx);
                            let start = window_screen_point(entry.handle, tab_bounds?.center(), cx)?;
                            let end = if words[3] == "into" {
                                let target = entries.get(number(4) as usize)?;
                                let workspace = target.workspace.upgrade()?;
                                let (before, strip) =
                                    workspace.read(cx).session_tab_geometry(number(5) as usize, cx);
                                let local = match before {
                                    Some(bounds) => point(bounds.left() + px(6.), bounds.center().y),
                                    None => point(strip.right() - px(40.), strip.center().y),
                                };
                                window_screen_point(target.handle, local, cx)?
                            } else {
                                start + point(px(number(3)), px(number(4)))
                            };
                            let scale = entry
                                .handle
                                .update(cx, |_, window, _| window.scale_factor())
                                .ok()?;
                            Some((start.scale(scale), end.scale(scale)))
                        });
                        let Some((start, end)) = points else {
                            writeln!(log, "os-drag: window or tab not found").unwrap();
                            continue;
                        };
                        let mid = out.join(format!("{name}-mid-screen.png"));
                        let command = command
                            .replace("{x1}", &format!("{:.0}", start.x.0))
                            .replace("{y1}", &format!("{:.0}", start.y.0))
                            .replace("{x2}", &format!("{:.0}", end.x.0))
                            .replace("{y2}", &format!("{:.0}", end.y.0))
                            .replace("{mid}", &mid.display().to_string());
                        writeln!(log, "os-drag {name}: {start:?} -> {end:?}").unwrap();
                        cx.update(|cx| {
                            if let Some(entry) = document_window_entries(cx).get(source) {
                                let frame = entry.handle.update(cx, |_, window, _| {
                                    (window.bounds(), window.viewport_size())
                                });
                                if let Some(workspace) = entry.workspace.upgrade() {
                                    let workspace = workspace.read(cx);
                                    writeln!(
                                        log,
                                        "  frame={frame:?} viewport={:?} tab={:?}",
                                        workspace.session_tab_viewport(),
                                        workspace.session_tab_geometry(tab, cx).0
                                    )
                                    .unwrap();
                                }
                            }
                        });
                        let mut process = if cfg!(windows) {
                            let mut process = std::process::Command::new("powershell.exe");
                            process.args(["-NoProfile", "-Command", &command]);
                            #[cfg(windows)]
                            {
                                use std::os::windows::process::CommandExt as _;
                                process.creation_flags(0x0800_0000);
                            }
                            process
                        } else {
                            let mut process = std::process::Command::new("sh");
                            process.args(["-c", &command]);
                            process
                        };
                        // Run it alongside: the app must keep handling the real events.
                        match process.spawn() {
                            Ok(mut child) => {
                                for _ in 0..200 {
                                    pause(cx, 100).await;
                                    if child.try_wait().ok().flatten().is_some() {
                                        break;
                                    }
                                }
                                writeln!(log, "os-drag {name} finished: {:?}", child.try_wait()).unwrap();
                            }
                            Err(error) => writeln!(log, "os-drag {name}: {error}").unwrap(),
                        }
                        pause(cx, 1200).await;
                    }
                    "float" => {
                        // float: raise every window above others without
                        // activating the app, so frames draw while the user
                        // keeps working (review benchmarks on macOS only).
                        #[cfg(target_os = "macos")]
                        cx.update(|_| unsafe { float_all_windows() });
                        pause(cx, 300).await;
                    }
                    "drag-bench" => {
                        // drag-bench W X1 Y1 X2 Y2 MOVES: a left drag at display
                        // cadence, logging event-handling time and frame intervals.
                        let window = number(1) as usize;
                        let start = point(px(number(2)), px(number(3)));
                        let end = point(px(number(4)), px(number(5)));
                        let moves = number(6) as usize;
                        // Optional event spacing in ms (default 8, ~a 125 Hz mouse).
                        let spacing = words.get(7).and_then(|word| word.parse::<u64>().ok()).unwrap_or(8);
                        let frames = std::rc::Rc::new(std::cell::RefCell::new(Vec::<std::time::Instant>::new()));
                        let running = std::rc::Rc::new(std::cell::Cell::new(true));
                        fn record(
                            window: &mut gpui::Window,
                            frames: std::rc::Rc<std::cell::RefCell<Vec<std::time::Instant>>>,
                            running: std::rc::Rc<std::cell::Cell<bool>>,
                        ) {
                            window.on_next_frame(move |window, _| {
                                frames.borrow_mut().push(std::time::Instant::now());
                                if running.get() {
                                    record(window, frames, running);
                                }
                            });
                        }
                        dispatch(
                            cx,
                            window,
                            PlatformInput::MouseDown(MouseDownEvent {
                                button: MouseButton::Left,
                                position: start,
                                modifiers: Modifiers::default(),
                                click_count: 1,
                                first_mouse: false,
                            }),
                        );
                        pause(cx, 100).await;
                        cx.update(|cx| {
                            if let Some(entry) = document_window_entries(cx).get(window).cloned() {
                                let frames = frames.clone();
                                let running = running.clone();
                                if std::env::var_os("BP_BENCH_FRAME_CALLBACKS").is_some() {
                                    let _ = entry.handle.update(cx, |_, window, _| record(window, frames, running));
                                }
                            }
                        });
                        let mut handling = Vec::new();
                        for step in 1..=moves {
                            let t = (step % 240) as f32 / 240.;
                            let position = start + (end - start) * t;
                            let began = std::time::Instant::now();
                            dispatch(
                                cx,
                                window,
                                PlatformInput::MouseMove(MouseMoveEvent {
                                    position,
                                    pressed_button: Some(MouseButton::Left),
                                    modifiers: Modifiers::default(),
                                }),
                            );
                            handling.push(began.elapsed().as_secs_f64() * 1000.);
                            pause(cx, spacing).await;
                        }
                        running.set(false);
                        dispatch(
                            cx,
                            window,
                            PlatformInput::MouseUp(MouseUpEvent {
                                button: MouseButton::Left,
                                position: end,
                                modifiers: Modifiers::default(),
                                click_count: 1,
                            }),
                        );
                        let stamps = frames.borrow().clone();
                        let mut intervals = stamps
                            .windows(2)
                            .map(|pair| (pair[1] - pair[0]).as_secs_f64() * 1000.)
                            .collect::<Vec<_>>();
                        let summary = |values: &mut Vec<f64>| {
                            if values.is_empty() {
                                return "none".to_owned();
                            }
                            values.sort_by(f64::total_cmp);
                            let mean = values.iter().sum::<f64>() / values.len() as f64;
                            format!(
                                "n {} mean {mean:.2} p50 {:.2} p95 {:.2} max {:.2}",
                                values.len(),
                                values[values.len() / 2],
                                values[values.len() * 95 / 100],
                                values[values.len() - 1]
                            )
                        };
                        let span = stamps
                            .last()
                            .zip(stamps.first())
                            .map(|(last, first)| (*last - *first).as_secs_f64())
                            .unwrap_or(0.);
                        writeln!(
                            log,
                            "drag-bench fps {:.1}; frame interval ms {}; move handling ms {}",
                            stamps.len().saturating_sub(1) as f64 / span.max(0.001),
                            summary(&mut intervals),
                            summary(&mut handling)
                        )
                        .unwrap();
                        pause(cx, 400).await;
                    }
                    "thumb-bench" => {
                        // thumb-bench W [FRACTION] [FLING_MS] [CLICK_ROW] [single|continuous] [SWEEP_PAGES]: see `thumb_bench`.
                        let window = number(1) as usize;
                        let fraction = words.get(2).and_then(|word| word.parse().ok()).unwrap_or(0.9);
                        let fling_ms = words.get(3).and_then(|word| word.parse().ok()).unwrap_or(1_500);
                        let click_row = words.get(4).and_then(|word| word.parse().ok());
                        let continuous = words.get(5) == Some(&"continuous");
                        let sweep = words.get(6).and_then(|word| word.parse().ok()).unwrap_or(0);
                        super::thumb_bench::run(cx, window, fraction, fling_ms, click_row, continuous, sweep, &out, &mut log).await;
                    }
                    "click-id" | "click-beside" => {
                        // click-id W SELECTOR: a left click at the centre of the
                        // element painted with that debug selector. click-beside W
                        // SELECTOR clicks halfway between the window's left edge
                        // and the element, level with its centre: the backdrop
                        // beside a dialog.
                        let window = number(1) as usize;
                        let selector = words[2];
                        let beside = words[0] == "click-beside";
                        let Some(position) = element_point(cx, window, selector, beside) else {
                            failures += 1;
                            writeln!(log, "FAIL: {} {selector}: not painted", words[0]).unwrap();
                            continue;
                        };
                        writeln!(log, "{} {selector} at {position:?}", words[0]).unwrap();
                        for event in [
                            PlatformInput::MouseMove(MouseMoveEvent {
                                position,
                                pressed_button: None,
                                modifiers: Modifiers::default(),
                            }),
                            PlatformInput::MouseDown(MouseDownEvent {
                                button: MouseButton::Left,
                                position,
                                modifiers: Modifiers::default(),
                                click_count: 1,
                                first_mouse: false,
                            }),
                            PlatformInput::MouseUp(MouseUpEvent {
                                button: MouseButton::Left,
                                position,
                                modifiers: Modifiers::default(),
                                click_count: 1,
                            }),
                        ] {
                            dispatch_raw(cx, window, event);
                            pause(cx, 50).await;
                        }
                        pause(cx, 400).await;
                    }
                    "os-click-id" | "os-click-beside" => {
                        // os-click-id W SELECTOR: the same click as click-id, as
                        // real operating-system pointer input through
                        // BP_REVIEW_OS_CLICK_CMD ({x} {y}, screen device pixels),
                        // so it passes through the platform's own event handling.
                        // Without the command it falls back to click-id's.
                        let window = number(1) as usize;
                        let selector = words[2];
                        let beside = words[0] == "os-click-beside";
                        let Some(position) = element_point(cx, window, selector, beside) else {
                            failures += 1;
                            writeln!(log, "FAIL: {} {selector}: not painted", words[0]).unwrap();
                            continue;
                        };
                        let screen = cx.update(|cx| {
                            let entry = document_window_entries(cx).get(window).cloned()?;
                            let scale = entry
                                .handle
                                .update(cx, |_, window, _| window.scale_factor())
                                .ok()?;
                            Some(window_screen_point(entry.handle, position, cx)?.scale(scale))
                        });
                        match (std::env::var("BP_REVIEW_OS_CLICK_CMD"), screen) {
                            (Ok(command), Some(screen)) => {
                                let command = command
                                    .replace("{x}", &format!("{:.0}", screen.x.0))
                                    .replace("{y}", &format!("{:.0}", screen.y.0));
                                writeln!(log, "{} {selector} at screen {screen:?}", words[0]).unwrap();
                                let mut process = if cfg!(windows) {
                                    let mut process = std::process::Command::new("powershell.exe");
                                    process.args(["-NoProfile", "-Command", &command]);
                                    // No console window: one would open over the
                                    // app and take the click.
                                    #[cfg(windows)]
                                    {
                                        use std::os::windows::process::CommandExt as _;
                                        process.creation_flags(0x0800_0000);
                                    }
                                    process
                                } else {
                                    let mut process = std::process::Command::new("sh");
                                    process.args(["-c", &command]);
                                    process
                                };
                                // Run it alongside: the app must keep handling the events.
                                match process.spawn() {
                                    Ok(mut child) => {
                                        for _ in 0..200 {
                                            pause(cx, 100).await;
                                            if child.try_wait().ok().flatten().is_some() {
                                                break;
                                            }
                                        }
                                    }
                                    Err(error) => {
                                        failures += 1;
                                        writeln!(log, "FAIL: {}: {error}", words[0]).unwrap();
                                    }
                                }
                            }
                            _ => {
                                writeln!(log, "{}: no BP_REVIEW_OS_CLICK_CMD; clicking in-app", words[0]).unwrap();
                                for event in [
                                    PlatformInput::MouseMove(MouseMoveEvent {
                                        position,
                                        pressed_button: None,
                                        modifiers: Modifiers::default(),
                                    }),
                                    PlatformInput::MouseDown(MouseDownEvent {
                                        button: MouseButton::Left,
                                        position,
                                        modifiers: Modifiers::default(),
                                        click_count: 1,
                                        first_mouse: false,
                                    }),
                                    PlatformInput::MouseUp(MouseUpEvent {
                                        button: MouseButton::Left,
                                        position,
                                        modifiers: Modifiers::default(),
                                        click_count: 1,
                                    }),
                                ] {
                                    dispatch_raw(cx, window, event);
                                    pause(cx, 50).await;
                                }
                            }
                        }
                        pause(cx, 600).await;
                        // The click must have reached the element: a pointer the
                        // window saw elsewhere means the screen point was wrong,
                        // and what follows would test the wrong thing.
                        let landed = cx.update(|cx| {
                            let entry = document_window_entries(cx).get(window).cloned()?;
                            entry
                                .handle
                                .update(cx, |_, window, _| {
                                    let pointer = window.mouse_position();
                                    // Screen points are whole pixels.
                                    (pointer - position).magnitude() <= 3.
                                })
                                .ok()
                        });
                        if landed != Some(true) {
                            failures += 1;
                            let seen = cx.update(|cx| {
                                document_window_entries(cx).get(window).cloned().and_then(|entry| {
                                    entry.handle.update(cx, |_, window, _| window.mouse_position()).ok()
                                })
                            });
                            writeln!(
                                log,
                                "FAIL: {} {selector}: the pointer reached {seen:?}, not {position:?}",
                                words[0]
                            )
                            .unwrap();
                        }
                    }
                    "expect-dialog" => {
                        // expect-dialog W open|closed
                        let window = number(1) as usize;
                        let want = words[2] == "open";
                        let open = cx.update(|cx| {
                            let entry = document_window_entries(cx).get(window).cloned()?;
                            entry
                                .handle
                                .update(cx, |_, window, cx| {
                                    use gpui_component::WindowExt as _;
                                    window.has_active_dialog(cx)
                                })
                                .ok()
                        });
                        if open == Some(want) {
                            writeln!(log, "ok: dialog {}", words[2]).unwrap();
                        } else {
                            failures += 1;
                            writeln!(log, "FAIL: expected dialog {}, found open={open:?}", words[2]).unwrap();
                        }
                    }
                    "expect-shown" | "expect-hidden" | "expect-hidden-if-active" => {
                        // expect-shown W SELECTOR: the element is painted inside
                        // the window. expect-hidden W SELECTOR: it is not painted.
                        // expect-hidden-if-active W SELECTOR: the same, but only
                        // in a window that is active: GPUI sends no blur event to
                        // an inactive window, and a macOS CI runner cannot make
                        // one active, so a field never closes on a click-out
                        // there. The step logs that it skipped the check.
                        let window = number(1) as usize;
                        let selector = words[2];
                        if words[0] == "expect-hidden-if-active" {
                            let active = cx.update(|cx| {
                                let entry = document_window_entries(cx).get(window).cloned()?;
                                entry.handle.update(cx, |_, window, _| window.is_window_active()).ok()
                            });
                            if active != Some(true) {
                                writeln!(log, "ok: {selector} not checked, window {window} is inactive").unwrap();
                                continue;
                            }
                        }
                        let shown = cx.update(|cx| {
                            let entry = document_window_entries(cx).get(window).cloned()?;
                            entry
                                .handle
                                .update(cx, |_, window, _| {
                                    let viewport = Bounds::new(point(px(0.), px(0.)), window.viewport_size());
                                    window
                                        .debug_bounds(selector)
                                        .is_some_and(|bounds| viewport.contains(&bounds.center()))
                                })
                                .ok()
                        });
                        let want = words[0] == "expect-shown";
                        if shown == Some(want) {
                            writeln!(log, "ok: {selector} {}", if want { "shown" } else { "hidden" }).unwrap();
                        } else {
                            failures += 1;
                            writeln!(log, "FAIL: {} {selector}: shown={shown:?}", words[0]).unwrap();
                        }
                    }
                    "activate" => {
                        // activate W: makes window W the active window, as a
                        // click does under a window manager. Under Xvfb with
                        // none, the window that opens is never active, so no
                        // field gets its focus or blur events. It asks again
                        // for up to 5 s: macOS activates a window after a
                        // few frames. A macOS CI runner may refuse for good;
                        // the step then logs it and passes there, and the
                        // steps that need an active window use
                        // expect-hidden-if-active. Elsewhere it must work.
                        let window = number(1) as usize;
                        let mut active = None;
                        for _ in 0..20 {
                            cx.update(|cx| {
                                cx.activate(true);
                                if let Some(entry) = document_window_entries(cx).get(window).cloned() {
                                    let _ = entry.handle.update(cx, |_, window, _| window.activate_window());
                                }
                            });
                            pause(cx, 250).await;
                            active = cx.update(|cx| {
                                let entry = document_window_entries(cx).get(window).cloned()?;
                                entry.handle.update(cx, |_, window, _| window.is_window_active()).ok()
                            });
                            if active == Some(true) {
                                break;
                            }
                        }
                        if active == Some(true) {
                            writeln!(log, "ok: window {window} active").unwrap();
                        } else if cfg!(target_os = "macos") && active == Some(false) {
                            writeln!(log, "ok: window {window} stays inactive, the macOS runner refuses").unwrap();
                        } else {
                            failures += 1;
                            writeln!(log, "FAIL: window {window} not active: {active:?}").unwrap();
                        }
                    }
                    "expect-tabs" => {
                        // expect-tabs W N: window W holds N documents.
                        let window = number(1) as usize;
                        let found = cx.update(|cx| {
                            let entry = document_window_entries(cx).get(window).cloned()?;
                            Some(entry.workspace.upgrade()?.read(cx).session_count())
                        });
                        if found == Some(number(2) as usize) {
                            writeln!(log, "ok: {} tabs", words[2]).unwrap();
                        } else {
                            failures += 1;
                            writeln!(log, "FAIL: expected {} tabs, found {found:?}", words[2]).unwrap();
                        }
                    }
                    "expect-view" => {
                        // expect-view W continuous|single|two-continuous[-cover]|two[-cover] [split-left|split-right]:
                        // the active document's page view, its cover setting
                        // and which Split View pane is active (none named:
                        // Split View off).
                        let window = number(1) as usize;
                        let found = cx.update(|cx| {
                            let entry = document_window_entries(cx).get(window).cloned()?;
                            let workspace = entry.workspace.upgrade()?;
                            let workspace = workspace.read(cx);
                            let document_id = workspace.active_document_id()?;
                            let view = workspace.document_view_state(document_id, cx)?;
                            let mode = match view.mode() {
                                butter_paper::page_view_control::PageViewMode::Continuous => "continuous",
                                butter_paper::page_view_control::PageViewMode::SinglePage => "single",
                                butter_paper::page_view_control::PageViewMode::TwoPagesContinuous => {
                                    if view.cover_alone() { "two-continuous-cover" } else { "two-continuous" }
                                }
                                butter_paper::page_view_control::PageViewMode::TwoPages => {
                                    if view.cover_alone() { "two-cover" } else { "two" }
                                }
                            };
                            let split = match workspace.split_view_state(document_id, cx) {
                                Some((butter_paper::document_session::PaneSide::Left, _)) => " split-left",
                                Some((butter_paper::document_session::PaneSide::Right, _)) => " split-right",
                                None => "",
                            };
                            Some(format!("{mode}{split}"))
                        });
                        let expected = words[2..].join(" ");
                        if found.as_deref() == Some(expected.as_str()) {
                            writeln!(log, "ok: view {expected}").unwrap();
                        } else {
                            failures += 1;
                            writeln!(log, "FAIL: expected view {expected}, found {found:?}").unwrap();
                        }
                    }
                    "expect-tool" => {
                        // expect-tool W TOOL: the active document's tool, as the
                        // shot log names it (Select, Snapshot…).
                        let window = number(1) as usize;
                        let tool = cx.update(|cx| {
                            let entry = document_window_entries(cx).get(window).cloned()?;
                            let workspace = entry.workspace.upgrade()?;
                            let workspace = workspace.read(cx);
                            let document_id = workspace.active_document_id()?;
                            workspace.annotation_tool(document_id, cx)
                        });
                        let found = format!("{tool:?}");
                        if found == format!("Some({})", words[2]) {
                            writeln!(log, "ok: tool {}", words[2]).unwrap();
                        } else {
                            failures += 1;
                            writeln!(log, "FAIL: expected tool {}, found {found}", words[2]).unwrap();
                        }
                    }
                    "expect-text-selected" | "expect-box" => {
                        // expect-text-selected W yes|no: page text is highlighted
                        // in the active document. expect-box W armed|none: a
                        // selection box is armed or being drawn.
                        let window = number(1) as usize;
                        let found = cx.update(|cx| {
                            let entry = document_window_entries(cx).get(window).cloned()?;
                            let workspace = entry.workspace.upgrade()?;
                            let workspace = workspace.read(cx);
                            let document_id = workspace.active_document_id()?;
                            Some(if words[0] == "expect-box" {
                                workspace.active_selection_marquee(document_id, cx).is_some()
                            } else {
                                workspace.text_highlighted(document_id, cx)
                            })
                        });
                        let expected = matches!(words[2], "yes" | "armed");
                        if found == Some(expected) {
                            writeln!(log, "ok: {} {}", words[0], words[2]).unwrap();
                        } else {
                            failures += 1;
                            writeln!(log, "FAIL: {} expected {}, found {found:?}", words[0], words[2])
                                .unwrap();
                        }
                    }
                    "expect-find" | "log-find" => {
                        // expect-find W COUNT: the find bar of the active
                        // document is open and its count reads COUNT ("3 of
                        // 17", "No results"), once its search is done.
                        // log-find W writes what the bar shows.
                        let window = number(1) as usize;
                        let found = cx.update(|cx| {
                            let entry = document_window_entries(cx).get(window).cloned()?;
                            let workspace = entry.workspace.upgrade()?;
                            let workspace = workspace.read(cx);
                            let document_id = workspace.active_document_id()?;
                            workspace.find_bar_summary(document_id, cx)
                        });
                        if words[0] == "log-find" {
                            writeln!(log, "find: {found:?}").unwrap();
                        } else {
                            let expected = text_argument.trim();
                            match found {
                                Some(summary)
                                    if summary.open
                                        && summary.count == expected
                                        && (summary.finished || summary.hits == 0 && expected.is_empty()) =>
                                {
                                    writeln!(log, "ok: expect-find {expected}").unwrap();
                                }
                                other => {
                                    failures += 1;
                                    writeln!(log, "FAIL: expect-find expected {expected:?}, found {other:?}")
                                        .unwrap();
                                }
                            }
                        }
                    }
                    "log-visual" => {
                        // log-visual W: what the Visual mode of window W's
                        // search panel shows.
                        let window = number(1) as usize;
                        let found = cx.update(|cx| {
                            let entry = document_window_entries(cx).get(window).cloned()?;
                            let workspace = entry.workspace.upgrade()?;
                            workspace.read(cx).visual_panel_summary(cx)
                        });
                        let timing = cx.update(|cx| {
                            let entry = document_window_entries(cx).get(window).cloned()?;
                            let workspace = entry.workspace.upgrade()?;
                            Some(workspace.read(cx).visual_search_timing())
                        });
                        writeln!(log, "visual: {found:?}").unwrap();
                        writeln!(log, "visual timing (first hit, end): {timing:?}").unwrap();
                    }
                    "visual-similarity" => {
                        // visual-similarity W PERCENT: the Visual mode's
                        // similarity slider, as a drag on it sets it.
                        let window = number(1) as usize;
                        let percent = number(2);
                        cx.update(|cx| {
                            let entry = document_window_entries(cx).get(window).cloned()?;
                            let workspace = entry.workspace.upgrade()?;
                            entry
                                .handle
                                .update(cx, |_, window, cx| {
                                    workspace.update(cx, |workspace, cx| {
                                        workspace.set_visual_similarity_percent(percent, window, cx)
                                    })
                                })
                                .ok()
                        });
                        pause(cx, 300).await;
                    }
                    "expect-search" | "log-search" => {
                        // expect-search W TEXT: the search panel of window W
                        // shows and its finished search reads TEXT over the
                        // list ("3 results in 1 document", "No results").
                        // log-search W writes what the panel shows.
                        let window = number(1) as usize;
                        let found = cx.update(|cx| {
                            let entry = document_window_entries(cx).get(window).cloned()?;
                            let workspace = entry.workspace.upgrade()?;
                            workspace.read(cx).search_panel_summary(cx)
                        });
                        if words[0] == "log-search" {
                            writeln!(log, "search: {found:?}").unwrap();
                        } else {
                            let expected = text_argument.trim();
                            match found {
                                Some(summary)
                                    if summary.open
                                        && summary.finished
                                        && summary.summary == expected =>
                                {
                                    writeln!(log, "ok: expect-search {expected}").unwrap();
                                }
                                other => {
                                    failures += 1;
                                    writeln!(log, "FAIL: expect-search expected {expected:?}, found {other:?}")
                                        .unwrap();
                                }
                            }
                        }
                    }
                    "click" | "alt-click" => {
                        // click W X Y [COUNT]: a left click at window
                        // coordinates; alt-click holds Alt (Option).
                        let window = number(1) as usize;
                        let position = point(px(number(2)), px(number(3)));
                        let click_count = words.get(4).map(|value| value.parse().unwrap()).unwrap_or(1);
                        let modifiers = Modifiers {
                            alt: words[0] == "alt-click",
                            ..Modifiers::default()
                        };
                        dispatch(
                            cx,
                            window,
                            PlatformInput::MouseDown(MouseDownEvent {
                                button: MouseButton::Left,
                                position,
                                modifiers,
                                click_count,
                                first_mouse: false,
                            }),
                        );
                        pause(cx, 50).await;
                        dispatch(
                            cx,
                            window,
                            PlatformInput::MouseUp(MouseUpEvent {
                                button: MouseButton::Left,
                                position,
                                modifiers,
                                click_count,
                            }),
                        );
                        pause(cx, 400).await;
                    }
                    "right-click" => {
                        // right-click W X Y: a right click at window
                        // coordinates.
                        let position = point(px(number(2)), px(number(3)));
                        for down in [true, false] {
                            let event = if down {
                                PlatformInput::MouseDown(MouseDownEvent {
                                    button: MouseButton::Right,
                                    position,
                                    modifiers: Modifiers::default(),
                                    click_count: 1,
                                    first_mouse: false,
                                })
                            } else {
                                PlatformInput::MouseUp(MouseUpEvent {
                                    button: MouseButton::Right,
                                    position,
                                    modifiers: Modifiers::default(),
                                    click_count: 1,
                                })
                            };
                            dispatch(cx, number(1) as usize, event);
                            pause(cx, 50).await;
                        }
                        pause(cx, 400).await;
                    }
                    "down" | "up" => {
                        // down W X Y / up W X Y: the left button pressed or
                        // released at window coordinates.
                        let position = point(px(number(2)), px(number(3)));
                        let event = if words[0] == "down" {
                            PlatformInput::MouseDown(MouseDownEvent {
                                button: MouseButton::Left,
                                position,
                                modifiers: Modifiers::default(),
                                click_count: 1,
                                first_mouse: false,
                            })
                        } else {
                            PlatformInput::MouseUp(MouseUpEvent {
                                button: MouseButton::Left,
                                position,
                                modifiers: Modifiers::default(),
                                click_count: 1,
                            })
                        };
                        dispatch(cx, number(1) as usize, event);
                        pause(cx, 50).await;
                    }
                    "hold-move" => {
                        // hold-move W X Y: the pointer moves to window
                        // coordinates with the left button held.
                        dispatch(
                            cx,
                            number(1) as usize,
                            PlatformInput::MouseMove(MouseMoveEvent {
                                position: point(px(number(2)), px(number(3))),
                                pressed_button: Some(MouseButton::Left),
                                modifiers: Modifiers::default(),
                            }),
                        );
                        pause(cx, 16).await;
                    }
                    "page-click" | "page-move" | "page-down" | "page-hold" | "page-up" => {
                        // page-click W PAGE X Y [shift|COUNT], page-move W PAGE
                        // X Y [shift]: a left click at, or a move to, a point of
                        // the active document's page PAGE (1-based), in PDF
                        // points. page-down, page-hold and page-up press the
                        // left button there, move there holding it, and let
                        // it go there, for captures mid-drag.
                        let window = number(1) as usize;
                        let page_index = number(2) as u32 - 1;
                        let pdf_point = butter_paper::annotation_model::PdfPoint {
                            x: f64::from(number(3)),
                            y: f64::from(number(4)),
                        };
                        let modifiers = Modifiers {
                            shift: words.get(5) == Some(&"shift"),
                            ..Modifiers::default()
                        };
                        let position = cx.update(|cx| {
                            let entry = document_window_entries(cx).into_iter().nth(window)?;
                            let workspace = entry.workspace.upgrade()?;
                            let workspace = workspace.read(cx);
                            let position = workspace.page_point_in_window(
                                workspace.active_document_id()?,
                                page_index,
                                pdf_point,
                            )?;
                            Some(script_point(&entry, position, cx))
                        });
                        let Some(position) = position else {
                            writeln!(log, "{line}: page {} is not painted", page_index + 1).unwrap();
                            continue;
                        };
                        match words[0] {
                            "page-down" => {
                                dispatch(
                                    cx,
                                    window,
                                    PlatformInput::MouseDown(MouseDownEvent {
                                        button: MouseButton::Left,
                                        position,
                                        modifiers,
                                        click_count: 1,
                                        first_mouse: false,
                                    }),
                                );
                                pause(cx, 16).await;
                                continue;
                            }
                            "page-hold" => {
                                dispatch(
                                    cx,
                                    window,
                                    PlatformInput::MouseMove(MouseMoveEvent {
                                        position,
                                        pressed_button: Some(MouseButton::Left),
                                        modifiers,
                                    }),
                                );
                                pause(cx, 16).await;
                                continue;
                            }
                            "page-up" => {
                                dispatch(
                                    cx,
                                    window,
                                    PlatformInput::MouseUp(MouseUpEvent {
                                        button: MouseButton::Left,
                                        position,
                                        modifiers,
                                        click_count: 1,
                                    }),
                                );
                                pause(cx, 16).await;
                                continue;
                            }
                            _ => {}
                        }
                        dispatch(
                            cx,
                            window,
                            PlatformInput::MouseMove(MouseMoveEvent {
                                position,
                                pressed_button: None,
                                modifiers,
                            }),
                        );
                        pause(cx, 100).await;
                        if words[0] == "page-click" {
                            // page-click W PAGE X Y 2: a double click, as
                            // one press and release with that click count.
                            let clicks = words
                                .get(5)
                                .and_then(|word| word.parse::<usize>().ok())
                                .unwrap_or(1);
                            for click_count in 1..=clicks {
                                dispatch(
                                    cx,
                                    window,
                                    PlatformInput::MouseDown(MouseDownEvent {
                                        button: MouseButton::Left,
                                        position,
                                        modifiers,
                                        click_count,
                                        first_mouse: false,
                                    }),
                                );
                                pause(cx, 50).await;
                                dispatch(
                                    cx,
                                    window,
                                    PlatformInput::MouseUp(MouseUpEvent {
                                        button: MouseButton::Left,
                                        position,
                                        modifiers,
                                        click_count,
                                    }),
                                );
                                pause(cx, 50).await;
                            }
                        }
                        pause(cx, 400).await;
                    }
                    "drop-files" => {
                        // drop-files W X Y PATH...: files dragged in from the
                        // system and dropped at window point (X, Y), through
                        // the same events a real drop sends. `@document`
                        // names the window's active document's file, which
                        // only brings its open tab forward; `@copy` names a
                        // new copy of that file in BP_REVIEW_OUT, which opens.
                        let window = number(1) as usize;
                        let position = point(px(number(2)), px(number(3)));
                        let active_path = cx.update(|cx| {
                            let entry = document_window_entries(cx).get(window).cloned()?;
                            let workspace = entry.workspace.upgrade()?;
                            let workspace = workspace.read(cx);
                            let document_id = workspace.active_document_id()?;
                            Some(workspace.session(document_id, cx)?.read(cx).path().to_owned())
                        });
                        let paths = words[4..]
                            .iter()
                            .filter_map(|word| match *word {
                                "@document" => active_path.clone(),
                                "@copy" => {
                                    let source = active_path.as_ref()?;
                                    let copy = out.join(format!(
                                        "dropped-{}",
                                        source.file_name()?.to_string_lossy()
                                    ));
                                    match std::fs::copy(source, &copy) {
                                        Ok(_) => Some(copy),
                                        Err(error) => {
                                            writeln!(log, "drop-files: {copy:?} not made: {error}").unwrap();
                                            None
                                        }
                                    }
                                }
                                path => Some(PathBuf::from(path)),
                            })
                            .collect::<Vec<_>>();
                        let events = [
                            gpui::FileDropEvent::Entered {
                                position,
                                paths: gpui::ExternalPaths(paths.into()),
                            },
                            gpui::FileDropEvent::Pending { position },
                            gpui::FileDropEvent::Submit { position },
                        ];
                        for event in events {
                            dispatch(cx, window, PlatformInput::FileDrop(event));
                            pause(cx, 50).await;
                        }
                    }
                    "page-right-click" => {
                        // page-right-click W PAGE X Y: a right click at a
                        // point of the active document's page PAGE
                        // (1-based), in PDF points.
                        let window = number(1) as usize;
                        let page_index = number(2) as u32 - 1;
                        let pdf_point = butter_paper::annotation_model::PdfPoint {
                            x: f64::from(number(3)),
                            y: f64::from(number(4)),
                        };
                        let position = cx.update(|cx| {
                            let entry = document_window_entries(cx).into_iter().nth(window)?;
                            let workspace = entry.workspace.upgrade()?;
                            let workspace = workspace.read(cx);
                            let position = workspace.page_point_in_window(
                                workspace.active_document_id()?,
                                page_index,
                                pdf_point,
                            )?;
                            Some(script_point(&entry, position, cx))
                        });
                        let Some(position) = position else {
                            writeln!(log, "{line}: page {} is not painted", page_index + 1).unwrap();
                            continue;
                        };
                        dispatch(cx, window, PlatformInput::MouseMove(MouseMoveEvent {
                            position,
                            pressed_button: None,
                            modifiers: Modifiers::default(),
                        }));
                        pause(cx, 300).await;
                        for down in [true, false] {
                            let event = if down {
                                PlatformInput::MouseDown(MouseDownEvent {
                                    button: MouseButton::Right,
                                    position,
                                    modifiers: Modifiers::default(),
                                    click_count: 1,
                                    first_mouse: false,
                                })
                            } else {
                                PlatformInput::MouseUp(MouseUpEvent {
                                    button: MouseButton::Right,
                                    position,
                                    modifiers: Modifiers::default(),
                                    click_count: 1,
                                })
                            };
                            dispatch(cx, window, event);
                            pause(cx, 50).await;
                        }
                        pause(cx, 600).await;
                    }
                    "dispatch" => {
                        // dispatch W ACTION: a save, table row, page
                        // rotation, Rotate All Pages or view action, as its
                        // menu item sends it.
                        use butter_paper::document_workspace::{
                            ContinuousView, DeleteTableRow, InsertTableRowAbove,
                            InsertTableRowBelow, NavigateBack, NavigateForward,
                            RotateAllPagesLeft, RotateAllPagesRight,
                            RotatePageLeft, RotatePageRight, Save,
                            ToggleCoverPageAlone, ToggleSplitView, TwoPagesContinuousView,
                            TwoPagesView,
                        };
                        let action: Box<dyn gpui::Action> = match words[2] {
                            "rotate-left" => Box::new(RotatePageLeft),
                            "rotate-right" => Box::new(RotatePageRight),
                            "rotate-all-left" => Box::new(RotateAllPagesLeft),
                            "rotate-all-right" => Box::new(RotateAllPagesRight),
                            "insert-row-above" => Box::new(InsertTableRowAbove),
                            "insert-row-below" => Box::new(InsertTableRowBelow),
                            "delete-row" => Box::new(DeleteTableRow),
                            "save" => Box::new(Save),
                            "continuous" => Box::new(ContinuousView),
                            "two-pages-continuous" => Box::new(TwoPagesContinuousView),
                            "two-pages" => Box::new(TwoPagesView),
                            "cover-alone" => Box::new(ToggleCoverPageAlone),
                            "split-view" => Box::new(ToggleSplitView),
                            "back" => Box::new(NavigateBack),
                            "forward" => Box::new(NavigateForward),
                            "default-pdf-app" => Box::new(SetAsDefaultPdfApp),
                            other => {
                                writeln!(log, "unknown action {other}").unwrap();
                                continue;
                            }
                        };
                        let window = number(1) as usize;
                        cx.update(|cx| {
                            if let Some(entry) = document_window_entries(cx).get(window).cloned()
                                && let Some(workspace) = entry.workspace.upgrade()
                            {
                                let focus = workspace.read(cx).focus_handle();
                                let _ = entry.handle.update(cx, |_, window, cx| {
                                    window.close_all_dialogs(cx);
                                    focus.focus(window, cx);
                                    window.dispatch_action(action, cx);
                                });
                            }
                        });
                        pause(cx, 800).await;
                    }
                    "page-drag" => {
                        // page-drag W PAGE X1 Y1 X2 Y2 [secondary]: a left drag
                        // between two points of the active document's page
                        // PAGE (1-based), in PDF points, in twelve steps;
                        // `secondary` holds Ctrl (Cmd on macOS).
                        let window = number(1) as usize;
                        let page_index = number(2) as u32 - 1;
                        let modifiers = if words.get(7) == Some(&"secondary") {
                            Modifiers::secondary_key()
                        } else {
                            Modifiers::default()
                        };
                        let ends = cx.update(|cx| {
                            let entry = document_window_entries(cx).into_iter().nth(window)?;
                            let workspace = entry.workspace.upgrade()?;
                            let workspace = workspace.read(cx);
                            let document_id = workspace.active_document_id()?;
                            let at = |x: f32, y: f32| {
                                workspace.page_point_in_window(
                                    document_id,
                                    page_index,
                                    butter_paper::annotation_model::PdfPoint {
                                        x: f64::from(x),
                                        y: f64::from(y),
                                    },
                                )
                            };
                            let (start, end) = (at(number(3), number(4))?, at(number(5), number(6))?);
                            Some((script_point(&entry, start, cx), script_point(&entry, end, cx)))
                        });
                        let Some((start, end)) = ends else {
                            writeln!(log, "{line}: page {} is not painted", page_index + 1).unwrap();
                            continue;
                        };
                        dispatch(cx, window, PlatformInput::MouseMove(MouseMoveEvent {
                            position: start,
                            pressed_button: None,
                            modifiers,
                        }));
                        pause(cx, 150).await;
                        dispatch(cx, window, PlatformInput::MouseDown(MouseDownEvent {
                            button: MouseButton::Left,
                            position: start,
                            modifiers,
                            click_count: 1,
                            first_mouse: false,
                        }));
                        for step in 1..=12 {
                            pause(cx, 30).await;
                            dispatch(cx, window, PlatformInput::MouseMove(MouseMoveEvent {
                                position: start + (end - start) * (step as f32 / 12.),
                                pressed_button: Some(MouseButton::Left),
                                modifiers,
                            }));
                        }
                        pause(cx, 30).await;
                        dispatch(cx, window, PlatformInput::MouseUp(MouseUpEvent {
                            button: MouseButton::Left,
                            position: end,
                            modifiers,
                            click_count: 1,
                        }));
                        pause(cx, 600).await;
                    }
                    "log-document" => {
                        // log-document W LABEL: the active document's pages,
                        // text boxes, page text and table edits, and path.
                        let window = number(1) as usize;
                        cx.update(|cx| {
                            if let Some(workspace) = document_window_entries(cx)
                                .get(window)
                                .and_then(|entry| entry.workspace.upgrade())
                            {
                                let workspace = workspace.read(cx);
                                let id = workspace.active_document_id();
                                let snapshot = id.and_then(|id| workspace.annotation_snapshot(id, cx));
                                let text_boxes = snapshot.as_ref().map(|snapshot| {
                                    snapshot
                                        .text_boxes
                                        .iter()
                                        .map(|text_box| {
                                            format!(
                                                "{}@p{}[{:.0},{:.0} {:.0}x{:.0}]{:?}",
                                                text_box.id.as_str(),
                                                text_box.page_index + 1,
                                                text_box.layout_rect.x,
                                                text_box.layout_rect.y,
                                                text_box.layout_rect.width,
                                                text_box.layout_rect.height,
                                                text_box.content(),
                                            )
                                        })
                                        .collect::<Vec<_>>()
                                });
                                writeln!(
                                    log,
                                    "document {} pages={:?} markups={:?} text_boxes={:?} text_edits={:?} table_edits={:?} content_moves={:?} dirty={:?} path={:?} status={:?} file_error={:?}",
                                    words.get(2).copied().unwrap_or_default(),
                                    id.and_then(|id| workspace.page_count(id, cx)),
                                    snapshot.as_ref().map(|snapshot| snapshot.annotation_order.len()),
                                    text_boxes,
                                    snapshot.as_ref().map(|snapshot| snapshot.page_text_edits.len()),
                                    snapshot.as_ref().map(|snapshot| snapshot.page_table_edits.len()),
                                    snapshot.as_ref().map(|snapshot| snapshot.page_content_moves.len()),
                                    snapshot.as_ref().map(|snapshot| snapshot.dirty),
                                    id.and_then(|id| workspace.session(id, cx)).map(|session| session.read(cx).path().to_owned()),
                                    workspace.annotation_status(),
                                    workspace.last_file_error(),
                                )
                                .unwrap();
                            }
                        });
                    }
                    "page-scale" => {
                        // page-scale: opens Page Scale for the current page.
                        cx.update(|cx| {
                            if let Some(entry) = document_window_entries(cx).into_iter().next() {
                                let _ = entry.handle.update(cx, |_, window, cx| {
                                    window.dispatch_action(
                                        Box::new(butter_paper::document_workspace::SetPageScale),
                                        cx,
                                    )
                                });
                            }
                        });
                        pause(cx, 800).await;
                    }
                    "log-scale" => {
                        // log-scale W LABEL: each page's scale and every
                        // measurement's caption in the active document.
                        let window = number(1) as usize;
                        cx.update(|cx| {
                            let Some(workspace) = document_window_entries(cx)
                                .get(window)
                                .and_then(|entry| entry.workspace.upgrade())
                            else {
                                return;
                            };
                            let workspace = workspace.read(cx);
                            let Some(snapshot) = workspace
                                .active_document_id()
                                .and_then(|id| workspace.annotation_snapshot(id, cx))
                            else {
                                return;
                            };
                            let scales = snapshot
                                .page_scales
                                .iter()
                                .map(|scale| {
                                    format!(
                                        "p{}={} ({} per pt {})",
                                        scale.page_index + 1,
                                        butter_paper::page_scale_catalog::scale_label(scale),
                                        scale.scale_x,
                                        scale.real_units.as_str()
                                    )
                                })
                                .collect::<Vec<_>>();
                            let lengths = snapshot
                                .lengths
                                .iter()
                                .map(|length| format!("p{} {}", length.page_index + 1, length.caption()))
                                .chain(snapshot.measurement_paths.iter().map(|path| {
                                    format!("p{} {}", path.page_index + 1, path.caption())
                                }))
                                .collect::<Vec<_>>();
                            writeln!(
                                log,
                                "scale {} scales={scales:?} measurements={lengths:?} dirty={} revision={} status={:?}",
                                words.get(2).copied().unwrap_or_default(),
                                snapshot.dirty,
                                snapshot.revision,
                                workspace.annotation_status(),
                            )
                            .unwrap();
                        });
                    }
                    "move-id" => {
                        // move-id W SELECTOR: the pointer moves to the centre of
                        // the element painted with that debug selector, in one
                        // event, as a fast pointer crosses adjacent buttons.
                        let window = number(1) as usize;
                        let selector = words[2];
                        let Some(position) = element_point(cx, window, selector, false) else {
                            failures += 1;
                            writeln!(log, "FAIL: move-id {selector}: not painted").unwrap();
                            continue;
                        };
                        writeln!(log, "move-id {selector} at {position:?}").unwrap();
                        dispatch_raw(
                            cx,
                            window,
                            PlatformInput::MouseMove(MouseMoveEvent {
                                position,
                                pressed_button: None,
                                modifiers: Modifiers::default(),
                            }),
                        );
                        pause(cx, 400).await;
                    }
                    "move" => {
                        // move W X Y: the pointer moves to window coordinates.
                        dispatch(
                            cx,
                            number(1) as usize,
                            PlatformInput::MouseMove(MouseMoveEvent {
                                position: point(px(number(2)), px(number(3))),
                                pressed_button: None,
                                modifiers: Modifiers::default(),
                            }),
                        );
                        pause(cx, 400).await;
                    }
                    "zoom" => {
                        // zoom W X Y DY: a Ctrl+wheel of DY pixels at X Y.
                        dispatch(
                            cx,
                            number(1) as usize,
                            PlatformInput::ScrollWheel(gpui::ScrollWheelEvent {
                                position: point(px(number(2)), px(number(3))),
                                delta: gpui::ScrollDelta::Pixels(point(px(0.), px(number(4)))),
                                modifiers: Modifiers {
                                    control: true,
                                    ..Modifiers::default()
                                },
                                touch_phase: gpui::TouchPhase::Moved,
                            }),
                        );
                        pause(cx, 600).await;
                    }
                    "scroll" => {
                        // scroll W X Y DX DY: precise two-finger scrolling.
                        dispatch(cx, number(1) as usize, PlatformInput::ScrollWheel(gpui::ScrollWheelEvent {
                            position: point(px(number(2)), px(number(3))),
                            delta: gpui::ScrollDelta::Pixels(point(px(number(4)), px(number(5)))),
                            touch_phase: gpui::TouchPhase::Moved,
                            ..Default::default()
                        }));
                        pause(cx, 600).await;
                    }
                    "wheel" => {
                        // wheel W X Y LINES: one notch of a discrete mouse
                        // wheel; negative LINES turns it down.
                        dispatch(cx, number(1) as usize, PlatformInput::ScrollWheel(gpui::ScrollWheelEvent {
                            position: point(px(number(2)), px(number(3))),
                            delta: gpui::ScrollDelta::Lines(point(0., number(4))),
                            touch_phase: gpui::TouchPhase::Moved,
                            ..Default::default()
                        }));
                    }
                    "frames" => {
                        // frames W wheel LINES|key KEYSTROKE|drag X,Y,DX,DY|click X,Y|action rotate-left|rotate-right COUNT GAP_MS AFTER_MS NAME:
                        // COUNT wheel notches (at the viewport, negative turns
                        // down), key presses or clicks GAP_MS apart, saving every frame
                        // drawn until AFTER_MS after the last. Times are from
                        // the script's start, for a video at true speed.
                        let index = number(1) as usize;
                        let count = number(4) as usize;
                        let gap = Duration::from_millis(number(5) as u64);
                        let after = Duration::from_millis(number(6) as u64);
                        let name = words[7];
                        // drag X,Y,DX,DY: each step moves the held pointer
                        // DX,DY on from X,Y.
                        let drag = matches!(words[2], "drag" | "click").then(|| {
                            words[3]
                                .split(',')
                                .map(|value| value.parse::<f32>().unwrap())
                                .collect::<Vec<_>>()
                        });
                        let input = |step: usize| match (words[2], &drag) {
                            ("click", Some(at)) => PlatformInput::MouseDown(MouseDownEvent {
                                button: MouseButton::Left,
                                position: point(px(at[0]), px(at[1])),
                                modifiers: Modifiers::default(),
                                click_count: 1,
                                first_mouse: false,
                            }),
                            ("drag", Some(drag)) => PlatformInput::MouseMove(MouseMoveEvent {
                                position: point(
                                    px(drag[0] + drag[2] * (step + 1) as f32),
                                    px(drag[1] + drag[3] * (step + 1) as f32),
                                ),
                                pressed_button: Some(MouseButton::Left),
                                modifiers: Modifiers::default(),
                            }),
                            ("wheel", _) => PlatformInput::ScrollWheel(gpui::ScrollWheelEvent {
                                position: point(px(800.), px(450.)),
                                delta: gpui::ScrollDelta::Lines(point(0., number(3))),
                                touch_phase: gpui::TouchPhase::Moved,
                                ..Default::default()
                            }),
                            _ => PlatformInput::KeyDown(gpui::KeyDownEvent {
                                keystroke: gpui::Keystroke::parse(words[3]).unwrap(),
                                is_held: false,
                                prefer_character_input: false,
                            }),
                        };
                        for step in 0..count {
                            writeln!(log, "input {name} {} {} at={}", words[2], words[3], script_started.elapsed().as_millis()).unwrap();
                            if words[2] == "action" {
                                use butter_paper::document_workspace::{RotatePageLeft, RotatePageRight};
                                let action: Box<dyn gpui::Action> = match words[3] {
                                    "rotate-left" => Box::new(RotatePageLeft),
                                    _ => Box::new(RotatePageRight),
                                };
                                cx.update(|cx| {
                                    if let Some(entry) = document_window_entries(cx).get(index).cloned()
                                        && let Some(workspace) = entry.workspace.upgrade()
                                    {
                                        let focus = workspace.read(cx).focus_handle();
                                        let _ = entry.handle.update(cx, |_, window, cx| {
                                            focus.focus(window, cx);
                                            window.dispatch_action(action, cx);
                                        });
                                    }
                                });
                            } else {
                                dispatch(cx, index, input(step));
                            }
                            if let ("click", Some(at)) = (words[2], &drag) {
                                dispatch(
                                    cx,
                                    index,
                                    PlatformInput::MouseUp(MouseUpEvent {
                                        button: MouseButton::Left,
                                        position: point(px(at[0]), px(at[1])),
                                        modifiers: Modifiers::default(),
                                        click_count: 1,
                                    }),
                                );
                            }
                            let until = std::time::Instant::now() + if step + 1 == count { after } else { gap };
                            while std::time::Instant::now() < until {
                                cx.update(|cx| {
                                    let Some(entry) = document_window_entries(cx).get(index).cloned() else {
                                        return;
                                    };
                                    let Some(workspace) = entry.workspace.upgrade() else {
                                        return;
                                    };
                                    let _ = entry.handle.update(cx, |_, window, cx| {
                                        workspace.update(cx, |workspace, cx| {
                                            workspace.run_scheduled_viewport_refresh(window, cx)
                                        });
                                        window.draw(cx).clear(cx);
                                        let probe = workspace.read(cx).thumbnail_bench_probe(cx);
                                        let path = out.join(format!("frame-{:05}.png", frames_saved));
                                        let at = script_started.elapsed().as_millis();
                                        let saved = window.render_to_image().map(|image| image.save(&path).is_ok());
                                        writeln!(
                                            log,
                                            "frame {frames_saved} at={at} {name} step={step} page={:?} zoom={:?} tiles drawn/sharp/planned={:?} base image width={:?} saved={saved:?}",
                                            probe.as_ref().map(|probe| probe.current_page + 1),
                                            probe.as_ref().map(|probe| probe.zoom_percent),
                                            probe.as_ref().map(|probe| (probe.current_tiles_drawn, probe.current_tiles_sharp, probe.current_tiles_planned)),
                                            probe.as_ref().map(|probe| probe.current_base_width),
                                        )
                                        .unwrap();
                                    });
                                });
                                frames_saved += 1;
                                pause(cx, 16).await;
                            }
                        }
                    }
                    "record-start" => {
                        // record-start W NAME: records window W to NAME.mp4
                        // as fast as frames draw (up to 120 a second), timed
                        // by the wall clock, with the pointer and its presses
                        // drawn on, until record-stop. Inputs and frame times
                        // go to NAME-events.log.
                        let index = number(1) as usize;
                        let running = std::rc::Rc::new(std::cell::Cell::new(true));
                        start_recording(&out.join(format!("{}-events.log", words[2])));
                        let task = cx.spawn({
                            let running = running.clone();
                            let video = out.join(format!("{}.mp4", words[2]));
                            async move |cx| record(cx, index, video, running).await
                        });
                        recorder = Some((running, task));
                    }
                    "record-stop" => {
                        if let Some((running, task)) = recorder.take() {
                            running.set(false);
                            task.await;
                        }
                        stop_recording();
                    }
                    "caption" => {
                        // caption TEXT: labels the frames that follow.
                        writeln!(log, "caption at={} {text_argument_all}", script_started.elapsed().as_millis()).unwrap();
                    }
                    "page-view" => {
                        // page-view W single|continuous: the active
                        // document's page view, as the toolbar's pair of
                        // buttons sets it.
                        // page-view W two-continuous|two: Two Pages
                        // Continuous or Two Pages.
                        let mode = match words.get(2) {
                            Some(&"single") => butter_paper::page_view_control::PageViewMode::SinglePage,
                            Some(&"two-continuous") => butter_paper::page_view_control::PageViewMode::TwoPagesContinuous,
                            Some(&"two") => butter_paper::page_view_control::PageViewMode::TwoPages,
                            _ => butter_paper::page_view_control::PageViewMode::Continuous,
                        };
                        cx.update(|cx| {
                            if let Some(workspace) = document_window_entries(cx)
                                .get(number(1) as usize)
                                .and_then(|entry| entry.workspace.upgrade())
                            {
                                workspace.update(cx, |workspace, cx| {
                                    if let Some(id) = workspace.active_document_id() {
                                        workspace.set_page_view_mode(id, mode, cx);
                                    }
                                });
                            }
                        });
                        pause(cx, 800).await;
                    }
                    "resize" => {
                        // resize W WIDTH HEIGHT: window W's content size,
                        // in points, as the user resizing it would.
                        cx.update(|cx| {
                            if let Some(entry) = document_window_entries(cx).get(number(1) as usize) {
                                let size = gpui::size(gpui::px(number(2)), gpui::px(number(3)));
                                let _ = entry.handle.update(cx, |_, window, _| window.resize(size));
                            }
                        });
                        pause(cx, 600).await;
                    }
                    "set-zoom" => {
                        // set-zoom W PERCENT: the active document's zoom.
                        cx.update(|cx| {
                            if let Some(workspace) = document_window_entries(cx)
                                .get(number(1) as usize)
                                .and_then(|entry| entry.workspace.upgrade())
                            {
                                workspace.update(cx, |workspace, cx| {
                                    if let Some(id) = workspace.active_document_id()
                                        && let Some(view) = workspace.document_view_state(id, cx)
                                    {
                                        workspace.set_view_configuration(id, view.mode(), number(2), cx);
                                    }
                                });
                            }
                        });
                        pause(cx, 600).await;
                    }
                    "single-page-scroll" => {
                        // single-page-scroll W: Single Page, Fit Page, and the
                        // mouse wheel set to Scroll.
                        cx.update(|cx| {
                            if let Some(workspace) = document_window_entries(cx)
                                .get(number(1) as usize)
                                .and_then(|entry| entry.workspace.upgrade())
                            {
                                workspace.update(cx, |workspace, cx| {
                                    use butter_paper::page_view_control::{PageViewMode, WheelBehavior};
                                    if let Some(id) = workspace.active_document_id() {
                                        workspace.set_page_view_mode(id, PageViewMode::SinglePage, cx);
                                        workspace.set_fit_preset(id, butter_paper::document_workspace::ViewerFitPreset::Page, cx);
                                        workspace.set_document_wheel_behavior(id, PageViewMode::SinglePage, WheelBehavior::Scroll, cx);
                                    }
                                });
                            }
                        });
                        pause(cx, 600).await;
                    }
                    "pinch" => {
                        // pinch W X Y DELTA COUNT: deliver a burst before repaint.
                        let count = number(5) as usize;
                        let index = number(1) as usize;
                        let at = point(px(number(2)), px(number(3)));
                        let delta = number(4);
                        cx.update(|cx| {
                            if let Some(entry) = document_window_entries(cx).get(index).cloned() {
                                let _ = entry.handle.update(cx, |_, window, cx| {
                                    for _ in 0..count {
                                        let event = PlatformInput::Pinch(gpui::PinchEvent {
                                            position: at, delta,
                                            phase: gpui::TouchPhase::Moved,
                                            ..Default::default()
                                        });
                                        window.dispatch_event(below_title_bar(window, event), cx);
                                    }
                                });
                            }
                        });
                        pause(cx, 600).await;
                    }
                    "drag" => {
                        // drag W X1 Y1 X2 Y2 NAME: a left drag in window W.
                        let start = point(px(number(2)), px(number(3)));
                        let end = point(px(number(4)), px(number(5)));
                        drag(cx, number(1) as usize, start, end, &out, words[6], &mut log).await;
                    }
                    "key" => {
                        // key W KEYSTROKE: a key press in window W, through the
                        // same dispatch path as a real shortcut (e.g. ctrl-shift-n).
                        let window = number(1) as usize;
                        match gpui::Keystroke::parse(words[2]) {
                            Ok(keystroke) => dispatch(
                                cx,
                                window,
                                PlatformInput::KeyDown(gpui::KeyDownEvent {
                                    keystroke,
                                    is_held: false,
                                    prefer_character_input: false,
                                }),
                            ),
                            Err(error) => writeln!(log, "bad keystroke: {error}").unwrap(),
                        }
                        if words[2].ends_with("-q") {
                            // A quit shortcut: trace until the process exits.
                            for tick in 0..40 {
                                pause(cx, 250).await;
                                cx.update(|cx| {
                                    writeln!(
                                        log,
                                        "after quit key {tick}: document windows={}",
                                        document_window_entries(cx).len()
                                    )
                                    .unwrap();
                                });
                            }
                        }
                        pause(cx, 800).await;
                    }
                    "modifiers" => {
                        // modifiers W shift|none: the held modifier keys of
                        // window W change, with no key pressed.
                        let window = number(1) as usize;
                        let modifiers = Modifiers {
                            shift: words.get(2) == Some(&"shift"),
                            ..Modifiers::default()
                        };
                        dispatch(
                            cx,
                            window,
                            PlatformInput::ModifiersChanged(gpui::ModifiersChangedEvent {
                                modifiers,
                                capslock: gpui::Capslock::default(),
                            }),
                        );
                        pause(cx, 300).await;
                    }
                    "hold-key" => {
                        // hold-key W KEYSTROKE COUNT MS: holds a key in window W,
                        // repeating COUNT times MS apart, then lets it go.
                        let window = number(1) as usize;
                        let (count, every) = (number(3) as usize, number(4) as u64);
                        if let Ok(keystroke) = gpui::Keystroke::parse(words[2]) {
                            for repeat in 0..count.max(1) {
                                dispatch(
                                    cx,
                                    window,
                                    PlatformInput::KeyDown(gpui::KeyDownEvent {
                                        keystroke: keystroke.clone(),
                                        is_held: repeat > 0,
                                        prefer_character_input: false,
                                    }),
                                );
                                pause(cx, every).await;
                            }
                            dispatch(
                                cx,
                                window,
                                PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke }),
                            );
                        }
                        pause(cx, 300).await;
                    }
                    "settings-click" => {
                        // settings-click X Y: a left click at a point of the
                        // Settings window, below its title bar.
                        let position = point(px(number(1)), px(number(2)));
                        cx.update(|cx| {
                            if let Some(handle) = butter_paper::application_settings::review_window(cx) {
                                let _ = handle.update(cx, |_, window, cx| {
                                    for event in [
                                        PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers: Modifiers::default() }),
                                        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position, modifiers: Modifiers::default(), click_count: 1, first_mouse: false }),
                                        PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position, modifiers: Modifiers::default(), click_count: 1 }),
                                    ] {
                                        let event = below_title_bar(window, event);
                                        window.dispatch_event(event, cx);
                                    }
                                });
                            }
                        });
                        pause(cx, 800).await;
                    }
                    "settings-key" => {
                        if let Ok(keystroke) = gpui::Keystroke::parse(words[1]) {
                            cx.update(|cx| {
                                if let Some(handle) = butter_paper::application_settings::review_window(cx) {
                                    let _ = handle.update(cx, |_, window, cx| window.dispatch_event(PlatformInput::KeyDown(gpui::KeyDownEvent { keystroke, is_held: false, prefer_character_input: false }), cx));
                                }
                            });
                        }
                        pause(cx, 800).await;
                    }
                    "settings-type" => {
                        // settings-type TEXT: characters into the Settings
                        // window's focused text input, as typing.
                        let text = text_argument_all.clone();
                        cx.update(|cx| {
                            if let Some(handle) = butter_paper::application_settings::review_window(cx) {
                                let _ = handle.update(cx, |_, window, cx| {
                                    for character in text.chars() {
                                        window.dispatch_keystroke(
                                            gpui::Keystroke {
                                                modifiers: gpui::Modifiers::default(),
                                                key: if character == ' ' {
                                                    "space".into()
                                                } else {
                                                    character.to_lowercase().to_string()
                                                },
                                                key_char: Some(character.to_string()),
                                            },
                                            cx,
                                        );
                                    }
                                });
                            }
                        });
                        pause(cx, 800).await;
                    }
                    "settings-place" => {
                        cx.update(|cx| {
                            if let Some(handle) = butter_paper::application_settings::review_window(cx) {
                                let _ = handle.update(cx, |_, window, _| {
                                    window.resize(gpui::size(px(number(1)), px(number(2))));
                                });
                            }
                        });
                        pause(cx, 800).await;
                    }
                    "settings-move" => {
                        cx.update(|cx| {
                            if let Some(handle) = butter_paper::application_settings::review_window(cx) {
                                let _ = handle.update(cx, |_, window, cx| {
                                    let event = below_title_bar(window, PlatformInput::MouseMove(MouseMoveEvent {
                                        position: point(px(number(1)), px(number(2))), pressed_button: None, modifiers: Modifiers::default(),
                                    }));
                                    window.dispatch_event(event, cx)
                                });
                            }
                        });
                        pause(cx, 1000).await;
                    }
                    "type-paced" => {
                        // type-paced W MS TEXT: characters one at a time, MS
                        // apart, as a person types; logs how long each took.
                        let window = number(1) as usize;
                        let gap = number(2) as u64;
                        let text = line.splitn(4, ' ').nth(3).unwrap_or_default().to_string();
                        for character in text.chars() {
                            let started = std::time::Instant::now();
                            cx.update(|cx| {
                                if let Some(entry) = document_window_entries(cx).get(window).cloned() {
                                    let _ = entry.handle.update(cx, |_, window, cx| {
                                        window.dispatch_keystroke(
                                            gpui::Keystroke {
                                                modifiers: gpui::Modifiers::default(),
                                                key: if character == ' ' {
                                                    "space".into()
                                                } else {
                                                    character.to_lowercase().to_string()
                                                },
                                                key_char: Some(character.to_string()),
                                            },
                                            cx,
                                        );
                                    });
                                }
                            });
                            writeln!(log, "keystroke {character:?} handled in {:.2} ms", started.elapsed().as_secs_f64() * 1000.).unwrap();
                            pause(cx, gap).await;
                        }
                        pause(cx, 800).await;
                    }
                    "type" => {
                        // type W TEXT: characters into the focused text input of
                        // window W, through the platform input handler as typing.
                        let window = number(1) as usize;
                        let text = text_argument.clone();
                        cx.update(|cx| {
                            if let Some(entry) = document_window_entries(cx).get(window).cloned() {
                                let _ = entry.handle.update(cx, |_, window, cx| {
                                    for character in text.chars() {
                                        window.dispatch_keystroke(
                                            gpui::Keystroke {
                                                modifiers: gpui::Modifiers::default(),
                                                key: if character == ' ' {
                                                    "space".into()
                                                } else {
                                                    character.to_lowercase().to_string()
                                                },
                                                key_char: Some(character.to_string()),
                                            },
                                            cx,
                                        );
                                    }
                                });
                            }
                        });
                        pause(cx, 800).await;
                    }
                    "drag-smooth" => {
                        // drag-smooth W X1 Y1 X2 Y2 STEPS GAP_MS: a left drag
                        // as a hand makes it, with no captures on the way.
                        let window = number(1) as usize;
                        let start = point(px(number(2)), px(number(3)));
                        let end = point(px(number(4)), px(number(5)));
                        let steps = number(6) as usize;
                        let gap = number(7) as u64;
                        dispatch(cx, window, PlatformInput::MouseDown(MouseDownEvent {
                            button: MouseButton::Left,
                            position: start,
                            modifiers: Modifiers::default(),
                            click_count: 1,
                            first_mouse: false,
                        }));
                        for step in 1..=steps {
                            pause(cx, gap).await;
                            let t = step as f32 / steps as f32;
                            dispatch(cx, window, PlatformInput::MouseMove(MouseMoveEvent {
                                position: start + (end - start) * t,
                                pressed_button: Some(MouseButton::Left),
                                modifiers: Modifiers::default(),
                            }));
                        }
                        pause(cx, gap).await;
                        dispatch(cx, window, PlatformInput::MouseUp(MouseUpEvent {
                            button: MouseButton::Left,
                            position: end,
                            modifiers: Modifiers::default(),
                            click_count: 1,
                        }));
                        pause(cx, 400).await;
                    }
                    "type-slow" => {
                        // type-slow W GAP_MS TEXT: like type, one character
                        // every GAP_MS, as a person types.
                        let window = number(1) as usize;
                        let gap = number(2) as u64;
                        let text = words[3..].join(" ");
                        for character in text.chars() {
                            cx.update(|cx| {
                                if let Some(entry) = document_window_entries(cx).get(window).cloned() {
                                    let _ = entry.handle.update(cx, |_, window, cx| {
                                        window.dispatch_keystroke(
                                            gpui::Keystroke {
                                                modifiers: gpui::Modifiers::default(),
                                                key: if character == ' ' {
                                                    "space".into()
                                                } else {
                                                    character.to_lowercase().to_string()
                                                },
                                                key_char: Some(character.to_string()),
                                            },
                                            cx,
                                        );
                                    });
                                }
                            });
                            pause(cx, gap).await;
                        }
                    }
                    "log-text" => {
                        // log-text W: the edited line's text and the status.
                        let window = number(1) as usize;
                        cx.update(|cx| {
                            if let Some(workspace) = document_window_entries(cx)
                                .get(window)
                                .and_then(|entry| entry.workspace.upgrade())
                            {
                                let workspace = workspace.read(cx);
                                writeln!(
                                    log,
                                    "editing {:?} status {:?} sync {}",
                                    workspace.page_text_editing_text(cx),
                                    workspace.annotation_status(),
                                    workspace
                                        .active_document_id()
                                        .map(|id| workspace.page_text_sync_summary(id))
                                        .unwrap_or_default()
                                )
                                .unwrap();
                            }
                        });
                    }
                    "new-blank" => {
                        // new-blank W: a new blank PDF, as New from Template's
                        // Blank creates it.
                        cx.update(|cx| {
                            if let Some(workspace) = document_window_entries(cx)
                                .get(number(1) as usize)
                                .and_then(|entry| entry.workspace.upgrade())
                            {
                                let disposition = workspace.update(cx, |workspace, cx| {
                                    workspace.request_generated_template("built-in-blank", cx)
                                });
                                writeln!(log, "new-blank: {disposition:?}").unwrap();
                            }
                        });
                        pause(cx, 2000).await;
                    }
                    "log-editor" => {
                        // log-editor W: the in-place markup text editor's text
                        // and the text selected in it.
                        let window = number(1) as usize;
                        cx.update(|cx| {
                            let input = document_window_entries(cx)
                                .get(window)
                                .and_then(|entry| entry.workspace.upgrade())
                                .and_then(|workspace| workspace.read(cx).pending_text_box_input());
                            match input {
                                Some(input) => {
                                    let input = input.read(cx);
                                    writeln!(
                                        log,
                                        "editor {:?} selected {:?}",
                                        input.value(),
                                        input.selected_text().to_string()
                                    )
                                    .unwrap();
                                }
                                None => writeln!(log, "editor closed").unwrap(),
                            }
                        });
                    }
                    "log-markups" => {
                        // log-markups W LABEL: the active document's markups,
                        // tool, status and errors.
                        let window = number(1) as usize;
                        cx.update(|cx| {
                            if let Some(workspace) = document_window_entries(cx)
                                .get(window)
                                .and_then(|entry| entry.workspace.upgrade())
                            {
                                let workspace = workspace.read(cx);
                                let id = workspace.active_document_id();
                                let snapshot = id.and_then(|id| workspace.annotation_snapshot(id, cx));
                                writeln!(
                                    log,
                                    "markups {} order={:?} rectangles={:?} callouts={:?} snapshots={:?} revision={:?} dirty={:?} tool={:?} status={:?} file_error={:?} sessions={:?}",
                                    words.get(2).copied().unwrap_or_default(),
                                    snapshot.as_ref().map(|snapshot| snapshot.annotation_order.len()),
                                    snapshot.as_ref().map(|snapshot| snapshot.rectangles.len()),
                                    // Each Callout's caption box and its
                                    // leader's last point, in PDF points.
                                    snapshot.as_ref().map(|snapshot| {
                                        snapshot
                                            .callouts
                                            .iter()
                                            .map(|item| {
                                                let end = item.leader_points().last().copied();
                                                format!(
                                                    "({:.2},{:.2}) {:.2}x{:.2} end=({:.2},{:.2})",
                                                    item.text_box.x,
                                                    item.text_box.y,
                                                    item.text_box.width,
                                                    item.text_box.height,
                                                    end.map_or(0., |end| end.x),
                                                    end.map_or(0., |end| end.y),
                                                )
                                            })
                                            .collect::<Vec<_>>()
                                    }),
                                    // Each Snapshot's page and its box's
                                    // centre and size, in PDF points.
                                    snapshot.as_ref().map(|snapshot| {
                                        snapshot
                                            .snapshots
                                            .iter()
                                            .map(|item| {
                                                format!(
                                                    "p{}@({:.1},{:.1}) {:.1}x{:.1} vector={}",
                                                    item.page_index + 1,
                                                    item.rect.x + item.rect.width / 2.0,
                                                    item.rect.y + item.rect.height / 2.0,
                                                    item.rect.width,
                                                    item.rect.height,
                                                    item.vector().is_some(),
                                                )
                                            })
                                            .collect::<Vec<_>>()
                                    }),
                                    snapshot.as_ref().map(|snapshot| snapshot.revision),
                                    snapshot.as_ref().map(|snapshot| snapshot.dirty),
                                    id.and_then(|id| workspace.annotation_tool(id, cx)),
                                    workspace.annotation_status(),
                                    workspace.last_file_error(),
                                    workspace.session_debug_states(cx),
                                )
                                .unwrap();
                            }
                        });
                    }
                    "log-form" => {
                        // log-form W: the focused form field, every field's
                        // value and the status.
                        let window = number(1) as usize;
                        cx.update(|cx| {
                            if let Some(workspace) = document_window_entries(cx)
                                .get(window)
                                .and_then(|entry| entry.workspace.upgrade())
                            {
                                let workspace = workspace.read(cx);
                                writeln!(
                                    log,
                                    "form focus {:?} status {:?} values {:?}",
                                    workspace.form_field_focus_summary(cx),
                                    workspace.annotation_status(),
                                    workspace
                                        .active_document_id()
                                        .map(|id| workspace.form_field_values(id, cx))
                                        .unwrap_or_default()
                                )
                                .unwrap();
                            }
                        });
                    }
                    "ime" | "ime-commit" => {
                        // ime W TEXT: an input method composes (marks) TEXT in
                        // window W's page-text editor; ime-commit W TEXT
                        // commits it, through the editor's text input handler.
                        let window = number(1) as usize;
                        let text = text_argument.clone();
                        let compose = words[0] == "ime";
                        cx.update(|cx| {
                            let Some(entry) = document_window_entries(cx).get(window).cloned() else {
                                return;
                            };
                            let Some(workspace) = entry.workspace.upgrade() else {
                                return;
                            };
                            let _ = entry.handle.update(cx, |_, window, cx| {
                                let taken = workspace.update(cx, |workspace, cx| {
                                    workspace.page_text_input_method(&text, compose, window, cx)
                                });
                                writeln!(log, "input method {text:?} compose={compose} taken={taken}")
                                    .unwrap();
                            });
                        });
                        pause(cx, 800).await;
                    }
                    "place" => {
                        // place W X Y WIDTH HEIGHT: frame origin and content size.
                        let window = number(1) as usize;
                        let origin = point(px(number(2)), px(number(3)));
                        let size = gpui::size(px(number(4)), px(number(5)));
                        cx.update(|cx| {
                            if let Some(entry) = document_window_entries(cx).get(window).cloned() {
                                let _ = entry.handle.update(cx, |_, window, _| {
                                    // A client-decorated window's size includes the
                                    // shadow margin around its content.
                                    let margin = gpui_component::window_paddings(window);
                                    window.resize(gpui::size(
                                        size.width + margin.left + margin.right,
                                        size.height + margin.top + margin.bottom,
                                    ));
                                    window.set_origin(origin);
                                });
                            }
                        });
                        pause(cx, 800).await;
                        // Wait until the window reports its new size: on X11 the
                        // frame arrives later, and os-click lines place the real
                        // pointer from it.
                        for _ in 0..30 {
                            let settled = cx.update(|cx| {
                                let entry = document_window_entries(cx).get(window).cloned()?;
                                entry
                                    .handle
                                    .update(cx, |_, window, _| {
                                        let margin = gpui_component::window_paddings(window);
                                        let frame = window.bounds().size;
                                        (frame.width - size.width - margin.left - margin.right).abs()
                                            < px(2.)
                                            && (frame.height - size.height - margin.top - margin.bottom)
                                                .abs()
                                                < px(2.)
                                    })
                                    .ok()
                            });
                            if settled != Some(false) {
                                break;
                            }
                            pause(cx, 100).await;
                        }
                    }
                    "move-to-new-window" => {
                        cx.update(|cx| cx.dispatch_action(&MoveDocumentToNewWindow));
                        pause(cx, 1200).await;
                    }
                    "merge-all-windows" => {
                        cx.update(|cx| cx.dispatch_action(&MergeAllWindows));
                        pause(cx, 1200).await;
                    }
                    "close" => {
                        let window = number(1) as usize;
                        cx.update(|cx| {
                            if let Some(entry) = document_window_entries(cx).get(window).cloned() {
                                request_window_close(&entry, cx);
                            }
                        });
                        pause(cx, 800).await;
                    }
                    "quit" => {
                        if failures > 0 {
                            // A failed check fails the run, without waiting on a
                            // quit that unsaved changes could hold up.
                            writeln!(log, "FAILED: {failures} expectation(s) failed").unwrap();
                            std::fs::write(out.join("FAILED"), format!("{failures}\n")).ok();
                            std::process::exit(1);
                        }
                        writeln!(log, "quitting").unwrap();
                        cx.update(|cx| cx.dispatch_action(&RequestApplicationQuit));
                        // Trace the close transactions until the process exits.
                        for tick in 0..40 {
                            pause(cx, 250).await;
                            cx.update(|cx| {
                                let entries = document_window_entries(cx);
                                let states = entries
                                    .iter()
                                    .filter_map(|entry| entry.close.upgrade())
                                    .map(|close| {
                                        let close = close.read(cx);
                                        format!(
                                            "dialog={:?} quit_intent={} effects={:?}",
                                            close.dialog().is_some(),
                                            close.has_quit_intent(),
                                            close.effects()
                                        )
                                    })
                                    .collect::<Vec<_>>();
                                writeln!(
                                    log,
                                    "after quit {tick}: platform windows={} document windows={} {states:?}",
                                    cx.windows().len(),
                                    entries.len()
                                )
                                .unwrap();
                            });
                        }
                        return;
                    }
                    "drag-tab" => {
                        let source = number(1) as usize;
                        let tab = number(2) as usize;
                        let name = words[words.len() - 1];
                        let Some((start, end)) = cx.update(|cx| {
                            let entries = document_window_entries(cx);
                            let entry = entries.get(source)?;
                            let (tab_bounds, _) = entry
                                .workspace
                                .upgrade()?
                                .read(cx)
                                .session_tab_geometry(tab, cx);
                            let start = tab_bounds?.center();
                            let end = match words[3] {
                                "off" => start + point(px(number(4)), px(number(5))),
                                _ => {
                                    let target = entries.get(number(4) as usize)?;
                                    let index = number(5) as usize;
                                    let workspace = target.workspace.upgrade()?;
                                    let (before, strip) =
                                        workspace.read(cx).session_tab_geometry(index, cx);
                                    let local = match before {
                                        Some(bounds) => point(bounds.left() + px(6.), bounds.center().y),
                                        None => point(strip.right() - px(40.), strip.center().y),
                                    };
                                    let target_frame = frame(target.handle, cx)?;
                                    let source_frame = frame(entry.handle, cx)?;
                                    target_frame.origin + local - source_frame.origin
                                }
                            };
                            Some((start, end))
                        }) else {
                            writeln!(log, "drag-tab: window or tab not found").unwrap();
                            continue;
                        };
                        drag(cx, source, start, end, &out, name, &mut log).await;
                    }
                    other => writeln!(log, "unknown command {other}").unwrap(),
                }
            }
        })
        .detach();
    }

    #[cfg(target_os = "macos")]
    unsafe fn float_all_windows() {
        use std::ffi::{CString, c_void};
        #[link(name = "objc")]
        unsafe extern "C" {
            fn objc_getClass(name: *const std::ffi::c_char) -> *mut c_void;
            fn sel_registerName(name: *const std::ffi::c_char) -> *mut c_void;
            fn objc_msgSend();
        }
        let sel = |name: &str| unsafe { sel_registerName(CString::new(name).unwrap().as_ptr()) };
        let send0: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        let send_count: unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        let send_index: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        let send_level: unsafe extern "C" fn(*mut c_void, *mut c_void, isize) =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe {
            let app = send0(
                objc_getClass(CString::new("NSApplication").unwrap().as_ptr()),
                sel("sharedApplication"),
            );
            let windows = send0(app, sel("windows"));
            for index in 0..send_count(windows, sel("count")) {
                let window = send_index(windows, sel("objectAtIndex:"), index);
                // canJoinAllSpaces | fullScreenAuxiliary: visible over a full-screen Space.
                send_level(window, sel("setCollectionBehavior:"), 1 | 256);
                send_level(window, sel("setLevel:"), 3);
                send0(window, sel("orderFrontRegardless"));
            }
        }
    }

    fn frame(handle: AnyWindowHandle, cx: &mut App) -> Option<Bounds<Pixels>> {
        handle.update(cx, |_, window, _| window.bounds()).ok()
    }

    async fn pause(cx: &mut AsyncApp, ms: u64) {
        cx.background_executor()
            .timer(Duration::from_millis(ms))
            .await;
    }

    /// The input a recording draws: the pointer, whether it is pressed,
    /// and when each press began.
    struct Recording {
        started: std::time::Instant,
        events: std::fs::File,
        pointer: Option<Point<Pixels>>,
        pressed: bool,
        presses: Vec<(std::time::Instant, Point<Pixels>)>,
    }

    static RECORDING: std::sync::Mutex<Option<Recording>> = std::sync::Mutex::new(None);

    fn start_recording(events: &std::path::Path) {
        *RECORDING.lock().unwrap() = Some(Recording {
            started: std::time::Instant::now(),
            events: std::fs::File::create(events).unwrap(),
            pointer: None,
            pressed: false,
            presses: Vec::new(),
        });
    }

    fn stop_recording() {
        RECORDING.lock().unwrap().take();
    }

    fn note_input(event: &PlatformInput) {
        let mut recording = RECORDING.lock().unwrap();
        let Some(recording) = recording.as_mut() else {
            return;
        };
        let at = recording.started.elapsed().as_millis();
        let (kind, position) = match event {
            PlatformInput::MouseDown(event) => {
                recording.pressed = true;
                recording
                    .presses
                    .push((std::time::Instant::now(), event.position));
                (format!("down {:?}", event.button), Some(event.position))
            }
            PlatformInput::MouseUp(event) => {
                recording.pressed = false;
                (format!("up {:?}", event.button), Some(event.position))
            }
            PlatformInput::MouseMove(event) => (
                if event.pressed_button.is_some() {
                    "drag"
                } else {
                    "move"
                }
                .to_owned(),
                Some(event.position),
            ),
            PlatformInput::ScrollWheel(event) => {
                (format!("wheel {:?}", event.delta), Some(event.position))
            }
            PlatformInput::KeyDown(event) => (format!("key {}", event.keystroke), None),
            _ => return,
        };
        if let Some(position) = position {
            recording.pointer = Some(position);
        }
        let _ = writeln!(
            recording.events,
            "t={at} {kind} {}",
            position.map_or(String::new(), |p| format!(
                "{:.0},{:.0}",
                f32::from(p.x),
                f32::from(p.y)
            ))
        );
    }

    /// What the pointer was doing when a frame was captured.
    struct PointerMarks {
        pointer: Option<Point<Pixels>>,
        pressed: bool,
        /// Each press's age, in seconds, and place.
        presses: Vec<(f32, Point<Pixels>)>,
    }

    fn pointer_marks() -> Option<PointerMarks> {
        let recording = RECORDING.lock().unwrap();
        let recording = recording.as_ref()?;
        Some(PointerMarks {
            pointer: recording.pointer,
            pressed: recording.pressed,
            presses: recording
                .presses
                .iter()
                .map(|(at, position)| (at.elapsed().as_secs_f32(), *position))
                .filter(|(age, _)| *age < 0.5)
                .collect(),
        })
    }

    /// Draws the pointer (red while pressed) and a ring that grows from
    /// each press for half a second.
    fn draw_pointer(image: &mut image::RgbaImage, marks: &PointerMarks) {
        let mut disc = |center: Point<Pixels>, inner: f32, outer: f32, color: [u8; 4]| {
            let (cx, cy) = (f32::from(center.x), f32::from(center.y));
            let (width, height) = (image.width() as i64, image.height() as i64);
            for y in (cy - outer) as i64..=(cy + outer) as i64 {
                for x in (cx - outer) as i64..=(cx + outer) as i64 {
                    if x < 0 || y < 0 || x >= width || y >= height {
                        continue;
                    }
                    let distance = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                    if distance >= inner && distance <= outer {
                        let pixel = image.get_pixel_mut(x as u32, y as u32);
                        let alpha = color[3] as f32 / 255.;
                        for channel in 0..3 {
                            pixel.0[channel] = (pixel.0[channel] as f32 * (1. - alpha)
                                + color[channel] as f32 * alpha)
                                as u8;
                        }
                    }
                }
            }
        };
        for (age, position) in &marks.presses {
            let radius = 8. + age * 40.;
            disc(
                *position,
                radius - 2.,
                radius,
                [230, 40, 40, ((1. - age * 2.) * 220.) as u8],
            );
        }
        if let Some(pointer) = marks.pointer {
            disc(pointer, 0., 7., [255, 255, 255, 230]);
            let colour = if marks.pressed {
                [230, 40, 40, 255]
            } else {
                [20, 20, 20, 255]
            };
            disc(pointer, 0., 5., colour);
        }
    }

    /// Records window `index` until `running` is cleared: see record-start.
    /// Frames are scaled, marked and encoded on a thread of their own, so
    /// the app never waits on the encoder; a frame the encoder has no room
    /// for is dropped and counted.
    async fn record(
        cx: &mut AsyncApp,
        index: usize,
        video: PathBuf,
        running: std::rc::Rc<std::cell::Cell<bool>>,
    ) {
        let (send, receive) =
            std::sync::mpsc::sync_channel::<(image::RgbaImage, f32, Option<PointerMarks>)>(6);
        let encoder = std::thread::spawn(move || {
            let mut child: Option<(std::process::Child, u32, u32)> = None;
            let mut encoded = 0usize;
            for (image, scale, marks) in receive {
                // At logical size, to keep the video light.
                let mut image = image::imageops::resize(
                    &image,
                    (image.width() as f32 / scale) as u32 & !1,
                    (image.height() as f32 / scale) as u32 & !1,
                    image::imageops::FilterType::Triangle,
                );
                if let Some(marks) = &marks {
                    draw_pointer(&mut image, marks);
                }
                let (width, height) = image.dimensions();
                if child.is_none() {
                    let spawned = std::process::Command::new("ffmpeg")
                        .args([
                            "-y",
                            "-loglevel",
                            "error",
                            "-use_wallclock_as_timestamps",
                            "1",
                        ])
                        .args([
                            "-f",
                            "rawvideo",
                            "-pix_fmt",
                            "rgba",
                            "-s",
                            &format!("{width}x{height}"),
                        ])
                        .args([
                            "-i", "-", "-vf", "fps=120", "-c:v", "libx264", "-preset", "veryfast",
                        ])
                        .args(["-pix_fmt", "yuv420p", "-crf", "16"])
                        .arg(&video)
                        .stdin(std::process::Stdio::piped())
                        .spawn()
                        .expect("ffmpeg");
                    child = Some((spawned, width, height));
                }
                if let Some((process, w, h)) = child.as_mut()
                    && (*w, *h) == (width, height)
                    && let Some(stdin) = process.stdin.as_mut()
                    && stdin.write_all(image.as_raw()).is_ok()
                {
                    encoded += 1;
                }
            }
            if let Some((mut process, _, _)) = child {
                drop(process.stdin.take());
                let _ = process.wait();
            }
            encoded
        });
        let (mut captured, mut dropped) = (0usize, 0usize);
        let started = std::time::Instant::now();
        while running.get() {
            let next = std::time::Instant::now() + Duration::from_micros(8_333);
            let frame = cx.update(|cx| {
                let entry = document_window_entries(cx).get(index).cloned()?;
                let workspace = entry.workspace.upgrade()?;
                entry
                    .handle
                    .update(cx, |_, window, cx| {
                        workspace.update(cx, |workspace, cx| {
                            workspace.run_scheduled_viewport_refresh(window, cx)
                        });
                        window.draw(cx).clear(cx);
                        let scale = window.scale_factor();
                        window.render_to_image().ok().map(|image| (image, scale))
                    })
                    .ok()
                    .flatten()
            });
            if let Some((image, scale)) = frame {
                captured += 1;
                if send.try_send((image, scale, pointer_marks())).is_err() {
                    dropped += 1;
                }
            }
            // Always let the app's own work run between frames.
            let wait = next
                .saturating_duration_since(std::time::Instant::now())
                .max(Duration::from_millis(2));
            cx.background_executor().timer(wait).await;
        }
        drop(send);
        let seconds = started.elapsed().as_secs_f32();
        let encoded = cx
            .background_executor()
            .spawn(async move { encoder.join().unwrap_or(0) })
            .await;
        if let Some(recording) = RECORDING.lock().unwrap().as_mut() {
            let _ = writeln!(
                recording.events,
                "recorded {captured} frames in {seconds:.2}s ({:.1} a second), {dropped} dropped, {encoded} encoded",
                captured as f32 / seconds
            );
        }
    }

    /// Sends input at raw window coordinates, as an element's painted
    /// bounds give them (no title bar offset to add).
    fn dispatch_raw(cx: &mut AsyncApp, window: usize, event: PlatformInput) {
        note_input(&event);
        cx.update(|cx| {
            if let Some(entry) = document_window_entries(cx).get(window).cloned() {
                let _ = entry
                    .handle
                    .update(cx, |_, window, cx| window.dispatch_event(event, cx));
            }
        });
    }

    /// Where to click the element painted with `selector` in raw window
    /// coordinates: its centre, or beside it on the backdrop.
    fn element_point(
        cx: &mut AsyncApp,
        window: usize,
        selector: &str,
        beside: bool,
    ) -> Option<Point<Pixels>> {
        cx.update(|cx| {
            let entry = document_window_entries(cx).get(window).cloned()?;
            entry
                .handle
                .update(cx, |_, window, _| {
                    let bounds = window.debug_bounds(selector)?;
                    Some(if beside {
                        point((bounds.left() / 2.).max(px(4.)), bounds.center().y)
                    } else {
                        bounds.center()
                    })
                })
                .ok()
                .flatten()
        })
    }

    fn dispatch(cx: &mut AsyncApp, window: usize, event: PlatformInput) {
        note_input(&event);
        cx.update(|cx| {
            if let Some(entry) = document_window_entries(cx).get(window).cloned() {
                let _ = entry.handle.update(cx, |_, window, cx| {
                    window.dispatch_event(below_title_bar(window, event), cx)
                });
            }
        });
    }

    /// A window point as a script measures it: `dispatch` adds the title
    /// bar back.
    fn script_point(
        entry: &DocumentWindowEntry,
        mut position: Point<Pixels>,
        cx: &mut App,
    ) -> Point<Pixels> {
        let (drawn, margin) = entry
            .handle
            .update(cx, |_, window, _| {
                (
                    butter_paper::window_title_bar::uses_window_title_bar(window),
                    gpui_component::window_paddings(window),
                )
            })
            .unwrap_or((false, Default::default()));
        if drawn {
            position.y -= gpui_component::TITLE_BAR_HEIGHT;
        }
        position.x -= margin.left;
        position.y -= margin.top;
        position
    }

    /// Script points are measured from below the title bar, so one script
    /// serves macOS (AppKit's title bar) and platforms where the app draws
    /// its own title bar inside the window. A client-decorated window (Linux
    /// on Wayland) also has a shadow margin around its content.
    fn below_title_bar(window: &gpui::Window, mut event: PlatformInput) -> PlatformInput {
        let drawn = butter_paper::window_title_bar::uses_window_title_bar(window);
        let margin = gpui_component::window_paddings(window);
        let position = match &mut event {
            PlatformInput::MouseDown(event) => &mut event.position,
            PlatformInput::MouseUp(event) => &mut event.position,
            PlatformInput::MouseMove(event) => &mut event.position,
            PlatformInput::ScrollWheel(event) => &mut event.position,
            PlatformInput::Pinch(event) => &mut event.position,
            _ => return event,
        };
        if drawn {
            position.y += gpui_component::TITLE_BAR_HEIGHT;
        }
        position.x += margin.left;
        position.y += margin.top;
        event
    }

    async fn drag(
        cx: &mut AsyncApp,
        window: usize,
        start: Point<Pixels>,
        end: Point<Pixels>,
        out: &std::path::Path,
        name: &str,
        log: &mut std::fs::File,
    ) {
        writeln!(log, "drag {name}: {start:?} -> {end:?}").unwrap();
        dispatch(
            cx,
            window,
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: start,
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
        );
        pause(cx, 60).await;
        cx.update(|cx| {
            if let Some(workspace) = document_window_entries(cx)
                .get(window)
                .and_then(|entry| entry.workspace.upgrade())
            {
                let workspace = workspace.read(cx);
                writeln!(
                    log,
                    "after mouse-down: drag={:?} tabs={:?}",
                    workspace.session_tab_drag_state(),
                    workspace.session_tab_debug_geometry(cx)
                )
                .unwrap();
            }
        });
        let steps = 16;
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            let position = start + (end - start) * t;
            dispatch(
                cx,
                window,
                PlatformInput::MouseMove(MouseMoveEvent {
                    position,
                    pressed_button: Some(MouseButton::Left),
                    modifiers: Modifiers::default(),
                }),
            );
            pause(cx, 70).await;
            cx.update(|cx| {
                let state = document_window_entries(cx)
                    .get(window)
                    .and_then(|entry| entry.workspace.upgrade())
                    .map(|workspace| workspace.read(cx).session_tab_drag_state());
                writeln!(log, "{name} step {step} at {position:?}: drag={state:?}").unwrap();
            });
            shot(cx, out, &format!("{name}-{step:02}"), log);
        }
        dispatch(
            cx,
            window,
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: end,
                modifiers: Modifiers::default(),
                click_count: 1,
            }),
        );
        for step in 0..8 {
            pause(cx, 150).await;
            shot(cx, out, &format!("{name}-{:02}", steps + 1 + step), log);
        }
    }

    fn shot(cx: &mut AsyncApp, out: &std::path::Path, name: &str, log: &mut std::fs::File) {
        // Platforms without in-process frame capture (Windows, Linux) can name
        // a command that captures this machine's display, with `{path}` for
        // the output file. Review VMs only.
        if let Ok(command) = std::env::var("BP_REVIEW_CAPTURE_CMD") {
            let path = out.join(format!("{name}-screen.png"));
            let command = command.replace("{path}", &path.display().to_string());
            let status = if cfg!(windows) {
                let mut process = std::process::Command::new("powershell.exe");
                process.args(["-NoProfile", "-Command", &command]);
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt as _;
                    process.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
                }
                process.status()
            } else {
                std::process::Command::new("sh")
                    .args(["-c", &command])
                    .status()
            };
            writeln!(log, "{name} screen capture: {status:?}").unwrap();
        }
        cx.update(|cx| {
            if let Some(handle) = butter_paper::application_settings::review_window(cx) {
                let path = out.join(format!("{name}-settings.png"));
                if let Ok(image) = handle.update(cx, |_, window, _| window.render_to_image()) {
                    writeln!(log, "{name} settings saved={:?}", image.map(|image| image.save(&path))).unwrap();
                }
            }
            if let Some(handle) = cx.try_global::<TabDragPreview>().map(|preview| preview.handle) {
                let path = out.join(format!("{name}-chip.png"));
                if let Ok((bounds, image)) = handle.update(cx, |_, window, _| {
                    (window.bounds(), window.render_to_image())
                }) {
                    let saved = image.map(|image| image.save(&path).is_ok());
                    writeln!(log, "{name} chip frame={bounds:?} saved={saved:?}").unwrap();
                }
            }
            let active = active_document_window(cx).map(|entry| entry.handle);
            for (index, entry) in document_window_entries(cx).into_iter().enumerate() {
                let titles = entry
                    .workspace
                    .upgrade()
                    .map(|workspace| {
                        let workspace = workspace.read(cx);
                        (workspace.session_debug_states(cx), workspace.active_document_id())
                    })
                    .unwrap_or_default();
                let (tool, workspace_focus, view, picture) = entry
                    .workspace
                    .upgrade()
                    .map(|workspace| {
                        let workspace = workspace.read(cx);
                        let id = workspace.active_document_id();
                        (
                            id.and_then(|id| workspace.annotation_tool(id, cx)),
                            Some(workspace.focus_handle()),
                            id.and_then(|id| workspace.document_view_state(id, cx))
                                .map(|view| {
                                    (
                                        view.mode(),
                                        view.zoom_percent(),
                                        view.scroll(),
                                        workspace.viewport_cursor(),
                                    )
                                }),
                            // Pieces of dragged content's picture, if any.
                            id.and_then(|id| workspace.content_drag_picture_pieces(id)),
                        )
                    })
                    .unwrap_or_default();
                let mut focus = String::new();
                let result = entry.handle.update(cx, |_, window, cx| {
                    focus = format!(
                        "focused={} in_workspace={} cursor_visible={} reduce_motion={} context={:?}",
                        window.focused(cx).is_some(),
                        workspace_focus
                            .as_ref()
                            .is_some_and(|handle| handle.contains_focused(window, cx)),
                        cx.is_cursor_visible(),
                        cx.reduce_motion(),
                        window.context_stack().iter().map(|context| format!("{context:?}")).collect::<Vec<_>>()
                    );
                    let image = window.render_to_image();
                    (window.bounds(), image)
                });
                let Ok((bounds, image)) = result else {
                    continue;
                };
                let path = out.join(format!("{name}-w{index}.png"));
                let saved = image.map_err(|error| error.to_string()).and_then(|image| {
                    image.save(&path).map_err(|error| error.to_string())
                });
                writeln!(
                    log,
                    "{name} w{index} frame={:?} active_window={} tabs={:?} active_tab={:?} tool={:?} view={:?} picture={:?} focus={:?} saved={:?}",
                    bounds,
                    Some(entry.handle) == active,
                    titles.0,
                    titles.1,
                    tool,
                    view,
                    picture,
                    focus,
                    saved.map(|_| path.display().to_string())
                )
                .unwrap();
            }
        });
    }
}

/// Review builds: test identities standing in for the system's, from the
/// `.p12` files in `BP_REVIEW_IDENTITY_P12` (separated as `PATH` is), with
/// the test password, signing as the system's would. Never the reviewer's
/// own certificates.
#[cfg(feature = "review-driver")]
fn review_identities() -> Vec<butter_paper::system_certificates::SystemIdentity> {
    use butter_paper::system_certificates::SystemIdentity;
    let Some(paths) = std::env::var_os("BP_REVIEW_IDENTITY_P12") else {
        return Vec::new();
    };
    std::env::split_paths(&paths)
        .filter_map(|path| {
            let bytes = std::fs::read(&path).ok()?;
            let identity = butter_paper::pdf_signing::SigningIdentity::from_pkcs12(
                &bytes,
                "butter-paper-test",
            )
            .ok()?;
            Some(SystemIdentity {
                name: identity.signer_name(),
                issuer: "Butter Paper Test Root".into(),
                expires: i64::MAX,
                chain: identity.chain().to_vec(),
                key: Box::new(identity),
            })
        })
        .collect()
}
