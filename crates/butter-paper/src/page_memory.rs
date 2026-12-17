//! The last view of each file, including Single Page's per-page memory.
//!
//! A tab remembers each page's zoom and scroll (`native_document_view_state`).
//! When the tab closes, that memory moves here, for the last
//! [`MAX_REMEMBERED_FILES`] files, least recently used first out, and returns
//! when the same file opens again. It lives in the application's own data,
//! never in the PDF.
//!
//! A file is known by its canonical path. A file that moved within its
//! volume is found again by file identity (`file_locator`: a bookmark on
//! macOS, the file ID on Windows; Linux has none). The session manifest codec
//! writes the memory, so paths survive any spelling and a write is atomic.
use crate::{
    native_document_view_state::{RememberedPageView, RestartView, RestartZoom},
    page_view_control::PageViewMode,
    session_manifest::{SessionManifestStore, SessionSnapshot, encode_path, normalized_path_key},
};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use gpui::{Context, Task};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

/// The most files whose pages are remembered. The least recently used is
/// forgotten first.
pub const MAX_REMEMBERED_FILES: usize = 50;
const LOCATORS_NAME: &str = "page-memory-locators.json";

/// One page's remembered view: its zero-based page index and its view.
pub type PageViews = Vec<(u32, RememberedPageView)>;

struct Entry {
    path: PathBuf,
    view: RestartView,
}

#[derive(Default)]
pub struct PageMemory {
    /// The least recently used file first.
    entries: Vec<Entry>,
    /// File identities by `locator_key`; a hint, checked when resolved.
    locators: HashMap<String, Vec<u8>>,
    root: Option<PathBuf>,
    store: Option<Arc<SessionManifestStore>>,
    publication: Option<Task<()>>,
}

impl PageMemory {
    /// The memory kept in `root`, made if it is missing. A damaged file only
    /// means that nothing is remembered.
    pub fn open(root: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        let store = Arc::new(
            SessionManifestStore::open(root.clone()).map_err(|error| format!("{error:?}"))?,
        );
        let entries = match store.load() {
            Ok(plan) => {
                let (documents, active) = plan.into_documents();
                documents
                    .into_iter()
                    .map(|document| {
                        let view = document.view();
                        Entry {
                            view: if active.is_none() {
                                Self::legacy_view(&view)
                            } else {
                                view
                            },
                            path: document.into_path(),
                        }
                    })
                    .collect()
            }
            Err(error) => {
                eprintln!("Page memory could not be loaded: {error:?}");
                Vec::new()
            }
        };
        let mut memory = Self {
            entries,
            locators: load_locators(&root),
            root: Some(root),
            store: Some(store),
            publication: None,
        };
        memory.trim();
        Ok(memory)
    }

    /// Wait for a pending write during application shutdown.
    pub fn take_pending_publication(&mut self) -> Option<Task<()>> {
        self.publication.take()
    }

    /// Removing the final native window can stop the foreground executor.
    /// Keep the close in the write queue so concurrent windows stay ordered.
    pub(crate) fn close_after_publication(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pending) = self.publication.take() else {
            window.remove_window();
            return;
        };
        self.publication = Some(cx.spawn_in(window, async move |_, window| {
            pending.await;
            let _ = window.update(|window, _| window.remove_window());
        }));
    }

    /// The files remembered, the least recently used first.
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.entries.iter().map(|entry| entry.path.as_path())
    }

    /// The pages remembered for the file at `path`: by path, or, for a file
    /// that moved since, by file identity. Empty when there are none.
    pub fn lookup(&self, path: &Path) -> PageViews {
        self.position(path)
            .map(|index| self.entries[index].view.page_views().to_vec())
            .unwrap_or_default()
    }

    pub fn restart_view(&self, path: &Path) -> Option<RestartView> {
        Some(self.entries[self.position(path)?].view.clone())
    }

    /// Older versions stored the active Single Page view among the other
    /// pages and wrote a placeholder fit in the top-level view.
    fn legacy_view(view: &RestartView) -> RestartView {
        if matches!(
            view.mode(),
            PageViewMode::Continuous | PageViewMode::SinglePage
        ) && view.zoom() == RestartZoom::FitWidth
            && view.scroll() == (0., 0.)
            && let Some((_, shown)) = view
                .page_views()
                .iter()
                .find(|(page, _)| *page == view.current_page())
        {
            let (x, y) = shown.scroll();
            return RestartView::new(
                view.current_page(),
                PageViewMode::SinglePage,
                shown.zoom(),
                x,
                y,
            )
            .with_page_views(
                view.page_views()
                    .iter()
                    .filter(|(page, _)| *page != view.current_page())
                    .copied()
                    .collect(),
            )
            .with_cover_alone(view.cover_alone())
            .with_split_view(view.split_view());
        }
        view.clone()
    }

    pub fn remember(&mut self, path: PathBuf, view: RestartView, cx: &mut Context<Self>) {
        if self.record_view(path, view) {
            cx.notify();
            self.publish(cx);
        }
    }

    fn record_view(&mut self, path: PathBuf, view: RestartView) -> bool {
        let existing = self.position(&path);
        if let Some(index) = existing
            && index + 1 == self.entries.len()
            && self.entries[index].path == path
            && self.entries[index].view == view
        {
            return false;
        }
        if let Some(index) = existing {
            let old = self.entries.remove(index);
            if old.path != path {
                // The identity follows the file to its new path.
                if let Some(locator) = self.locators.remove(&locator_key(&old.path)) {
                    self.locators.insert(locator_key(&path), locator);
                }
            }
        }
        self.entries.push(Entry { path, view });
        self.trim();
        true
    }

    /// The entry for the file at `path`: the one with its path, else the one
    /// whose identity now resolves to it.
    fn position(&self, path: &Path) -> Option<usize> {
        let key = normalized_path_key(path);
        if let Some(index) = self
            .entries
            .iter()
            .position(|entry| normalized_path_key(&entry.path) == key)
        {
            return Some(index);
        }
        // Only a file that is gone from its old path can have moved.
        self.entries.iter().position(|entry| {
            self.locators
                .get(&locator_key(&entry.path))
                .is_some_and(|locator| {
                    !entry.path.exists()
                        && crate::file_locator::resolve(locator)
                            .is_some_and(|found| normalized_path_key(&found) == key)
                })
        })
    }

    fn trim(&mut self) {
        let excess = self.entries.len().saturating_sub(MAX_REMEMBERED_FILES);
        for entry in self.entries.drain(..excess) {
            self.locators.remove(&locator_key(&entry.path));
        }
    }

    fn snapshot(&self) -> SessionSnapshot {
        let (paths, views): (Vec<_>, Vec<_>) = self
            .entries
            .iter()
            .map(|entry| (entry.path.clone(), entry.view.clone()))
            .unzip();
        // The last file is the most recently used. Older memories had no
        // active index and stored a placeholder zoom instead of the view.
        let active = paths.len().checked_sub(1);
        SessionSnapshot::new(paths, active).with_restart_views(views)
    }

    fn publish(&mut self, cx: &mut Context<Self>) {
        let Some(store) = self.store.clone() else {
            return;
        };
        let snapshot = self.snapshot();
        // Files with no identity yet get one, off the main thread.
        let missing = self
            .entries
            .iter()
            .map(|entry| entry.path.clone())
            .filter(|path| !self.locators.contains_key(&locator_key(path)))
            .collect::<Vec<_>>();
        let known = self.locators.clone();
        let root = self.root.clone();
        let previous = self.publication.take();
        let background = cx.background_executor().clone();
        self.publication = Some(cx.spawn(async move |this, cx| {
            if let Some(previous) = previous {
                previous.await;
            }
            let found = background
                .spawn(async move {
                    if let Err(error) = store.replace(&snapshot) {
                        eprintln!("Page memory could not be saved: {error:?}");
                    }
                    let found = missing
                        .into_iter()
                        .filter_map(|path| {
                            let locator = crate::file_locator::locate(&path)?;
                            Some((locator_key(&path), locator))
                        })
                        .collect::<HashMap<_, _>>();
                    if let Some(root) = root {
                        let mut all = known;
                        all.extend(found.clone());
                        if let Err(error) = save_locators(&root, &all) {
                            eprintln!("Page memory locations could not be saved: {error}");
                        }
                    }
                    found
                })
                .await;
            if found.is_empty() {
                return;
            }
            let _ = this.update(cx, |this, _| {
                for (key, locator) in found {
                    // Only a file still remembered keeps its identity.
                    if this
                        .entries
                        .iter()
                        .any(|entry| locator_key(&entry.path) == key)
                    {
                        this.locators.insert(key, locator);
                    }
                }
            });
        }));
    }
}

fn locator_key(path: &Path) -> String {
    encode_path(path).1
}

/// A missing or unreadable locator file only means moves are not followed.
fn load_locators(root: &Path) -> HashMap<String, Vec<u8>> {
    let Ok(text) = std::fs::read_to_string(root.join(LOCATORS_NAME)) else {
        return HashMap::new();
    };
    let Ok(serde_json::Value::Object(file)) = serde_json::from_str(&text) else {
        return HashMap::new();
    };
    let Some(serde_json::Value::Object(locators)) = file.get("locators") else {
        return HashMap::new();
    };
    locators
        .iter()
        .filter_map(|(key, value)| Some((key.clone(), BASE64.decode(value.as_str()?).ok()?)))
        .collect()
}

fn save_locators(root: &Path, locators: &HashMap<String, Vec<u8>>) -> Result<(), String> {
    let locators = locators
        .iter()
        .map(|(key, locator)| (key.clone(), serde_json::Value::from(BASE64.encode(locator))))
        .collect::<serde_json::Map<_, _>>();
    let text = serde_json::json!({ "version": 1, "locators": locators }).to_string();
    let temporary = root.join(format!("{LOCATORS_NAME}.tmp"));
    std::fs::write(&temporary, text).map_err(|error| error.to_string())?;
    std::fs::rename(&temporary, root.join(LOCATORS_NAME)).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_document_view_state::{RememberedPageView, RestartZoom};

    impl PageMemory {
        fn record(&mut self, path: PathBuf, pages: PageViews) -> bool {
            self.record_at(path, 0, pages)
        }
        fn record_at(&mut self, path: PathBuf, page: u32, pages: PageViews) -> bool {
            self.record_view(
                path,
                RestartView::new(
                    page,
                    PageViewMode::Continuous,
                    RestartZoom::FitWidth,
                    0.,
                    0.,
                )
                .with_page_views(pages),
            )
        }
    }

    fn views(pages: &[u32]) -> PageViews {
        pages
            .iter()
            .map(|page| {
                (
                    *page,
                    RememberedPageView::new(RestartZoom::Manual(150. + *page as f32), 12., 34.),
                )
            })
            .collect()
    }

    fn path(name: &str) -> PathBuf {
        std::env::temp_dir()
            .join("butter-paper-page-memory")
            .join(name)
    }

    #[test]
    fn a_file_gets_its_pages_back_and_another_file_is_unaffected() {
        let mut memory = PageMemory::default();
        assert!(memory.lookup(&path("a.pdf")).is_empty());
        assert!(memory.record(path("a.pdf"), views(&[0, 3])));
        assert!(memory.record(path("b.pdf"), views(&[1])));
        assert_eq!(memory.lookup(&path("a.pdf")), views(&[0, 3]));
        assert_eq!(memory.lookup(&path("b.pdf")), views(&[1]));
        assert!(memory.lookup(&path("c.pdf")).is_empty());
        // Newer pages for a file replace its older ones, not another's.
        assert!(memory.record(path("a.pdf"), views(&[2])));
        assert_eq!(memory.lookup(&path("a.pdf")), views(&[2]));
        assert_eq!(memory.lookup(&path("b.pdf")), views(&[1]));
        // The same pages again are no change.
        assert!(!memory.record(path("a.pdf"), views(&[2])));
    }

    #[test]
    fn even_an_unchanged_view_overrides_later_defaults() {
        let mut memory = PageMemory::default();
        memory.record_view(path("a.pdf"), RestartView::default());
        assert_eq!(
            memory.restart_view(&path("a.pdf")),
            Some(RestartView::default())
        );
    }

    #[test]
    fn the_last_fifty_files_stay_and_the_least_recently_used_goes_first() {
        let mut memory = PageMemory::default();
        for index in 0..MAX_REMEMBERED_FILES {
            memory.record(path(&format!("file-{index}.pdf")), views(&[index as u32]));
        }
        assert_eq!(memory.paths().count(), 50);
        // Using the oldest file again makes the next oldest the first to go.
        memory.record(path("file-0.pdf"), views(&[0, 9]));
        memory.record(path("file-50.pdf"), views(&[50]));
        assert_eq!(memory.paths().count(), 50);
        assert!(memory.lookup(&path("file-1.pdf")).is_empty());
        assert_eq!(memory.lookup(&path("file-0.pdf")), views(&[0, 9]));
        assert_eq!(memory.lookup(&path("file-50.pdf")), views(&[50]));
        assert_eq!(memory.lookup(&path("file-2.pdf")), views(&[2]));
        for index in 51..60 {
            memory.record(path(&format!("file-{index}.pdf")), views(&[0]));
        }
        assert_eq!(memory.paths().count(), 50);
        assert_eq!(
            memory.paths().next().unwrap(),
            path("file-11.pdf"),
            "the oldest nine went in order of use"
        );
        assert_eq!(memory.lookup(&path("file-0.pdf")), views(&[0, 9]));
    }

    #[test]
    fn the_memory_is_read_back_from_its_file_in_order_and_stays_at_fifty() {
        let root = std::env::temp_dir().join(format!("bp-page-memory-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut memory = PageMemory::open(root.clone()).unwrap();
        for index in 0..MAX_REMEMBERED_FILES + 5 {
            memory.record(path(&format!("file-{index}.pdf")), views(&[index as u32]));
        }
        memory.record(path("file-5.pdf"), views(&[5, 6]));
        memory
            .store
            .as_ref()
            .unwrap()
            .replace(&memory.snapshot())
            .unwrap();
        let reread = PageMemory::open(root.clone()).unwrap();
        assert_eq!(reread.paths().count(), MAX_REMEMBERED_FILES);
        assert_eq!(
            reread.paths().collect::<Vec<_>>(),
            memory.paths().collect::<Vec<_>>()
        );
        assert_eq!(reread.paths().last().unwrap(), path("file-5.pdf"));
        assert_eq!(reread.lookup(&path("file-5.pdf")), views(&[5, 6]));
        // The page shown is kept with the pages.
        let mut shown = PageMemory::open(root.clone()).unwrap();
        shown.record_at(path("file-5.pdf"), 6, views(&[5, 6]));
        shown
            .store
            .as_ref()
            .unwrap()
            .replace(&shown.snapshot())
            .unwrap();
        let view = PageMemory::open(root.clone())
            .unwrap()
            .restart_view(&path("file-5.pdf"))
            .unwrap();
        assert_eq!(view.current_page(), 6);
        assert!(reread.lookup(&path("file-0.pdf")).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_file_reopens_on_the_page_it_was_left_on_with_that_pages_view() {
        let mut memory = PageMemory::default();
        let shown = views(&[4]);
        memory.record_at(path("a.pdf"), 4, [views(&[1, 2]), shown.clone()].concat());
        let raw = memory.restart_view(&path("a.pdf")).unwrap();
        assert_eq!(raw.mode(), PageViewMode::Continuous);
        let view = PageMemory::legacy_view(&raw);
        assert_eq!(view.current_page(), 4);
        assert_eq!(view.mode(), PageViewMode::SinglePage);
        assert_eq!(view.zoom(), shown[0].1.zoom());
        assert_eq!(view.scroll(), shown[0].1.scroll());
        assert_eq!(view.page_views(), views(&[1, 2]).as_slice());
        // Continuous keeps its current page too.
        memory.record_at(path("b.pdf"), 7, views(&[1]));
        assert_eq!(
            memory.restart_view(&path("b.pdf")).unwrap().current_page(),
            7
        );
        assert_eq!(memory.restart_view(&path("c.pdf")), None);
    }

    #[test]
    fn a_file_reopens_in_two_pages_with_its_cover_and_split_view() {
        let mut memory = PageMemory::default();
        for mode in PageViewMode::ALL {
            let view = RestartView::new(5, mode, RestartZoom::Manual(137.), 22., 119.)
                .with_cover_alone(mode.pairs())
                .with_split_view(true);
            memory.record_view(path("a.pdf"), view.clone());
            assert_eq!(memory.restart_view(&path("a.pdf")), Some(view));
        }
    }

    #[test]
    fn the_layout_is_read_back_and_a_0_6_3_memory_still_loads() {
        let root =
            std::env::temp_dir().join(format!("bp-page-memory-layout-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut memory = PageMemory::open(root.clone()).unwrap();
        // As 0.6.3 wrote it: Continuous, no flags, pages remembered.
        let old = RestartView::new(1, PageViewMode::Continuous, RestartZoom::FitWidth, 0., 0.)
            .with_page_views(views(&[1]));
        memory
            .store
            .as_ref()
            .unwrap()
            .replace(
                &SessionSnapshot::new(vec![path("old.pdf")], None).with_restart_views(vec![old]),
            )
            .unwrap();
        memory = PageMemory::open(root.clone()).unwrap();
        memory.record_view(
            path("new.pdf"),
            RestartView::new(3, PageViewMode::TwoPages, RestartZoom::FitPage, 0., 0.)
                .with_cover_alone(true),
        );
        memory.record_view(
            path("pairs.pdf"),
            RestartView::new(
                2,
                PageViewMode::TwoPagesContinuous,
                RestartZoom::FitWidth,
                0.,
                0.,
            ),
        );
        let continuous = RestartView::new(
            3,
            PageViewMode::Continuous,
            RestartZoom::Manual(112.),
            14.,
            300.,
        );
        memory.record_view(path("scroll.pdf"), continuous.clone());
        memory
            .store
            .as_ref()
            .unwrap()
            .replace(&memory.snapshot())
            .unwrap();
        let text =
            std::fs::read_to_string(root.join(crate::session_manifest::MANIFEST_NAME)).unwrap();
        // Both two-page views are written as 0.6.9 wrote Two Pages, so an
        // older version still reads them.
        assert_eq!(text.matches("\"twoPages\"").count(), 2, "{text}");
        assert_eq!(text.matches("coverAlone").count(), 1, "{text}");
        assert_eq!(
            text.matches("\"continuousScroll\":false").count(),
            1,
            "{text}"
        );
        assert!(!text.contains("splitView"), "written only when on: {text}");
        let reread = PageMemory::open(root.clone()).unwrap();
        assert_eq!(reread.restart_view(&path("scroll.pdf")), Some(continuous));
        assert_eq!(
            reread.restart_view(&path("old.pdf")).unwrap().zoom(),
            views(&[1])[0].1.zoom()
        );
        assert_eq!(
            reread.restart_view(&path("old.pdf")).unwrap().mode(),
            PageViewMode::SinglePage
        );
        let view = reread.restart_view(&path("new.pdf")).unwrap();
        assert_eq!(view.mode(), PageViewMode::TwoPages);
        assert!(view.cover_alone() && !view.split_view());
        assert_eq!(
            reread.restart_view(&path("pairs.pdf")).unwrap().mode(),
            PageViewMode::TwoPagesContinuous
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
