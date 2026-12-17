# Decisions

Product and process decisions that still hold. Replace an entry when the owner
changes it; history is in git.

## Product

- Butter Paper is the native Rust/GPUI app. The Electron app is frozen at
  `electron-final` and is a reference only. Startup imports no Electron data
  (`StartupDataPolicy::NativeOnly`). Electron 0.0.32 (tag `v0.0.32`) is the
  last Electron update: its migration installs native 0.1.3. The Electron
  update feed then lapses when its signed metadata expires.
- Bluebeam Revu is the reference: settle markup format and markup UX
  questions by matching what Revu does ([pdf-format.md](pdf-format.md)).
- Supported: macOS 13+ (Apple silicon and Intel), Windows x64 and arm64,
  Linux x64 and arm64. Butter Paper Beta is macOS only.
- Phone signing goes through the HTTPS signature relay
  (`services/signature-relay`), as Electron did, so the phone needs no route
  to the computer's network. The local-network (qrcp) helper is retired.
  The signature panel starts locally. Use Phone starts a QR session.
- Digital signatures are checked natively (`pdf_signatures`, RustCrypto),
  never by a bundled signer or validator (the Electron work used a pyHanko
  sidecar). A signature is valid when its signed bytes and signature match,
  later revisions only added signatures, notes, markups or form entries,
  and its certificate chains to a trusted root and is in date: at a
  trusted timestamp's time, else now (a signer's clock proves nothing), as
  Acrobat and pyHanko judge. Every issuer in a chain must be a CA allowed
  to sign certificates, within its path length, and the signer's
  certificate must allow signing documents (else "trusted, but not for
  signing documents"). A timestamp dates a signature only when its
  authority is for timestamping, chains to a trusted root and was in date
  then. Later changes are found by comparing every object of the file
  with the signed revision (not by where an update wrote it), with pages
  and the page tree recognised by structure: anything the pages draw, the
  page tree (inherited boxes and resources included), the catalog beyond
  validation data, the form and bookkeeping, or an earlier signature's own
  objects changing makes the signature invalid. Trusted roots are the system's and those of
  Adobe's two published trust lists (AATL and the EU Trusted List), which
  hold the document-signing roots system stores omit. Each list is a PDF
  signed through Adobe Root CA G2, which is pinned; it is fetched from
  `trustlist.adobe.com` when a signed PDF first opens in a run, refreshed
  weekly and used only when its signature checks out. Its policy
  restrictions are not applied yet. Revocation comes from what the PDF
  holds (its document security store, Adobe's revocation archive, the
  signature's CRLs), else from the certificates' OCSP responders and CRLs,
  asked in the background once the PDF's own answer is shown, as Acrobat
  does by default. A "not revoked" answer counts only while current for
  the time checked (issued then or later, or before its next update), an
  answer saying revoked wins over others, and an OCSP responder other
  than the issuer must be certified for OCSP signing; OCSP and CRLs are read as raw DER because `x509-ocsp`
  exists only for the previous RustCrypto line. A certificate revoked
  before the signature's trusted time (now without a timestamp) makes it
  invalid; one revoked after a timestamped signature does not. Checks run
  in the app, so every stream they decompress is bounded (64 MB) against
  decompression bombs. RSA keys
  use the `rsa` crate, whose
  timing advisory (RUSTSEC-2023-0071) concerns attackers who can time the
  private-key operations: signature checks use only public keys, and
  signing happens on the user's own computer.
- Digital signing (File ▸ Sign with Certificate…) follows Acrobat's and
  Revu's defaults: a box drawn where the signature goes, the certificate,
  then Save As for the signed copy, and a timestamp only when a timestamp
  server is set (Settings ▸ Signatures; none at first, so nothing is sent
  anywhere unless the user sets one). It appends a PAdES signature
  (ETSI.CAdES.detached, SHA-256, RSA or ECDSA) as an incremental update,
  so earlier signatures stay valid. With a timestamp (B-T; only the
  signature's hash is sent), the chain's OCSP answers (or CRLs) are kept in
  a document security store appended after it (B-LT), so it can be checked
  after the certificates expire. A drawn box shows Acrobat's standard text
  (the name large, then "Digitally signed by", name and date), only the
  details, or nothing (an invisible signature, listed but not drawn); a
  selected handwritten signature can be signed in place of instead, and
  only the signed copy leaves that markup out (matched by its `/NM`), so
  the PDF it came from keeps it. A PDF with only an owner password is
  signed under its own encryption: the update's objects are encrypted with
  the file's key, except the signature's `/Contents`, as the standard
  says; PDFs that need a password to open are refused. Imported
  signatures keep their ink colour, as both apps keep an imported image's.
  The CMS is written by hand in DER: `cms`'s builder does not build with
  the current RustCrypto crates. Every signed file is read back with the
  signature checker before it is written, through a temporary file;
  signing over the PDF itself closes it first so no process holds the
  file.
- Certificates the system holds sign without leaving it: macOS Keychain
  identities through `SecKeyCreateSignature` (smart cards it exposes
  included), and the Windows personal store through CNG
  (`NCryptSignHash`; smart card drivers put their certificates there).
  Only certificates whose key and extended key usages allow signing
  documents are offered, so developers' code-signing certificates are not.
  Linux has no such store; PKCS#11 smart cards there are not supported yet.
- Signatures can be imported from PNG, JPEG or PDF files (a Bluebeam stamp,
  or a page signed in Acrobat and saved): Acrobat's own signature store is
  private and cannot be read.

## Interface

- Capitalisation (decided 2026-11-30 by the owner): follow Apple's Human
  Interface Guidelines. Every menu item uses title case: the native menu bar,
  the in-window application menu, the toolbar dropdown menus, context
  menus, and the section labels
  inside menus. Buttons use title case. Capitalise every
  word except articles (a, an, the), coordinating conjunctions (and, but, or,
  nor, for, so, yet) and prepositions of four letters or fewer (with, from,
  into, onto, over, upon, as, at, by, in, of, on, to, up, via), unless the
  word is first or last or part of a phrasal verb. Examples: Cover Page
  Alone, Two Pages Continuous View, Mouse Wheel, Auto Fit to Text, Sign with
  Certificate. Checkbox labels, radio labels, field labels, tooltip
  sentences, status bar hints and other descriptive text stay in sentence
  case ("Auto fit to text" in the properties panel). Product names and
  acronyms keep their form (PDF, Edit PDF, Cloud+). One command has one name:
  the menu bar and the in-window menus use the same text.

- App Appearance (decided 2026-11-26 by the owner): a setting for the app's
  own theme, apart from Page Appearance. View ▸ App Appearance and Settings ▸
  Appearance ▸ App choose Light, Dark or Match System (default). Light and
  Dark force the theme in every window and ignore the system. Match System
  follows the system as it changes. The setting is global and kept across
  launches. It has no shortcut and no toolbar button. On macOS, Light and
  Dark also set the application's native appearance, so window frames,
  menus and native panels match; Match System clears it.
- Dark pages (decided 2026-11-25 by the owner, changed 2026-11-26): a view
  setting draws pages dark and never changes the document. View ▸ Page
  Appearance and Settings ▸ Appearance ▸ Pages choose Original (default,
  the PDF as it is), Force Dark (always dark) or Match App (dark while the
  app theme is dark, original while it is light). Match App follows the
  effective App Appearance, so with App Appearance on Match System one
  system switch changes the app and the pages. Profiles from 0.6.0 stored
  `light`, `dark` and `match_system`: they load as Original, Force Dark and
  Match App. The setting is global and kept across launches. There is no
  toolbar button and no shortcut. The worker maps ink and paper
  after it renders (paper unblend, then a lift of the ink in OKLab that
  keeps hue). Pictures stay in their real colours: images that are not
  stencil masks, shadings and Stamp annotations. A full-page scan stays real
  and the status bar says so. Markup colours map only where they paint.
  Stored colours, the Properties panel, saves, exports, copies and previews
  keep the real colours. Paper-relative colours follow the dark pages
  setting, never the app theme, and annotation colours stay document data
  (AGENTS.md). Dark pages have a one-pixel grey ring outside the page edge.
- Two Pages view (decided 2026-11-27 by the owner): a third page view, with
  "Cover Page Alone" (a check item) and a mouse-wheel setting (Zoom by
  default, as Single Page; decided 2026-11-28 by the owner; its toolbar
  place changed 2026-12-10, see Four page views). Pages
  show side by side in pairs (1–2, 3–4; with the cover alone, 1, then 2–3,
  4–5) and scroll continuously as rows. It works with Fit Width and Fit
  Page (each fits the row), zoom, each page's own rotation, mixed page
  sizes (a row's pages meet at their tops; the row is centred), the page
  navigator, thumbnails, search, every markup tool on either page and dark
  pages. Print and export do not change. The mode and the cover setting
  are kept per document in the session, as other view state; Single Page's
  per-page memory does not apply to it. Each row is centred. A page
  alone in its row (the cover with Cover Page Alone, an odd last page, a
  document of one page) is centred on its own; Alex chose this over a
  book's column layout. Fit Width and Fit Page fit the full two-column row,
  so the zoom stays the same from row to row; a document of one page fits
  that page. Next and Previous
  page (buttons, menu and keys) turn a spread, to the first page of the
  next or previous row, which becomes current; First and Last go to the
  first and last rows; the page field still goes to any page and shows its
  row.
- Four page views (decided 2026-12-01 by the owner): Continuous, Single
  Page, Two Pages Continuous and Two Pages, each a View menu item. The view
  bar below the toolbar joins them in two groups (decided 2026-12-10 by the
  owner): Continuous and Two Pages Continuous, then Single Page and Two
  Pages, each group ending in its mouse-wheel button. The mouse-wheel
  button shows the setting by its icon (a mouse, with its wheel and a line
  below it, and a magnifier for Zoom, the mouse and up and down arrows for
  Scroll), and a click switches it.
  Two Pages Continuous is the
  Two Pages view above. Two Pages shows one spread (a pair, or a page alone
  in its row) at a time, as Single Page view shows one page: only that
  spread is laid out; the keys, the wheel and a swipe past its edge turn
  spreads with Single Page's rules; a fit fits the spread shown and fits
  each spread turned to again. Single Page's per-page memory does not
  apply. These views replace Two Pages' "Continuous Scroll" option
  (requested 2026-11-30, removed 2026-12-01). The two views that scroll
  share one mouse-wheel setting (Scroll by default), and the two views that
  show one page or pair at a time share another (Zoom by default; decided
  2026-12-10 by the owner, replacing one setting for each view). "Cover
  Page Alone" is one setting for both two-page views, in the View menu. The view is kept per Split View pane, in the session and
  in the file's memory. Both two-page views are written as 0.6.9 wrote Two
  Pages: Two Pages Continuous as `twoPages`, and Two Pages as `twoPages`
  with `continuousScroll` false, so a stored Two Pages with Continuous
  Scroll on opens as Two Pages Continuous, off as Two Pages, and an older
  version still reads the manifest.
- Continuous icon (redesign requested 2026-12-01 by the owner): one page
  with the top half of the next page below it (half since 2026-12-10, so
  that the next page is clear), on the grid, stroke and size of
  the Two Pages Continuous icon, so the two continuous icons and the two
  paged icons (Single Page, Two Pages) read as pairs.
- Double-click rules for the view and fit buttons (decided 2026-12-01 by
  the owner): a view button switches to its view with its fit (the views
  that scroll fit the width, the others the page). Fit Width and Fit Page
  apply their fit and keep the number of pages across: Fit Width turns on
  the view that scrolls, Fit Page the one that shows a page or pair at a
  time. See [interactions.md](interactions.md#viewing).
- Split View (decided 2026-11-27 by the owner): an icon toggle after the
  page views shows the document in two panes side by side, one document
  session and two views. Each pane has its own scroll, zoom, page, fit and
  page view; markups, edits, history, unsaved state and saving are shared.
  One pane is active (a ring in the focus colour) and the toolbar, menus,
  thumbnails, find and search act on it. A draggable divider, also moved
  by the keyboard, separates the panes; each pane keeps at least 240 px.
  A press or wheel in the other pane makes it active and does nothing else
  (decided 2026-11-27 by the owner). Edit PDF is the document's mode and shows
  in both panes; turning it on or off in either pane does so in both
  (decided 2026-11-28 by the owner). Off, the active
  pane's view stays. Split View is kept per document in the session; it
  reopens with both panes on the active pane's view.
- Internal links and Back/Forward (requested 2026-11-30 by the owner; the
  agent chose the details below, for owner review): a followed link into
  the document always shows its destination point in the view and flashes
  its line for about a second, and keeps the current zoom whatever fit the
  destination asks for. Back and Forward record only link jumps and pages
  typed in the page field (the document has no outline panel yet; outline
  jumps will record when one exists); scrolling, page steps, thumbnails and
  Find results do not. Each Split View pane keeps its own history. A page
  arrangement change clears the history. The keys are Cmd+[ and Cmd+] on
  macOS and Alt+Left and Alt+Right elsewhere, outside text fields; the
  mouse's Back and Forward buttons work anywhere in the window. See
  [interactions.md](interactions.md#following-links).
- Settings > Documents sets the initial layout, cover and zoom. A restored
  session takes priority, then the file's last view, then these defaults.
  The last 50 files keep their page, zoom or fit, scroll, layout, Cover Page
  Alone and Split View. The memory uses the session manifest format, so
  a 0.6.3 memory (Continuous, no flags) still loads. A 0.6.3 build cannot
  read a memory that holds Two Pages, a cover or Split View, and starts
  with none: the accepted downgrade risk of `pageViews`.
- Find in document (decided 2026-11-25 by the owner): Cmd+F (Ctrl+F on
  Windows and Linux) opens a find bar that floats at the top right of the
  canvas, 8 px from the top and right edges, so nothing on the page moves.
  It searches the page text and the markups of the active document for
  literal text, with Match case and Match whole word, and shows "3 of 17"
  with Previous, Next and a close X. Matches are yellow on the page (the
  warning look, apart from the blue text selection), the current one
  stronger. The yellows are part of the dark pages sets. Two lines join for
  a phrase when they are of one paragraph, or adjacent, overlapping in
  width, with no table rule between them. With the focus on the page,
  Escape first clears a selection, a drawing or a tool, and closes the bar
  only when nothing else is left; with the focus in the bar it closes it.
- Search panel (decided 2026-11-25 by the owner): the left rail has a
  Search button, and the left sidebar shows Page Thumbnails or Search, one
  at a time, at one shared width and with the same yield rule.
  Cmd+Shift+F (Ctrl+Shift+F) opens it with the focus in the query; Edit ▸
  Find and Find in Documents are in the native and in-window menus. Its
  scope is This document (first, and the default; decided 2026-11-26 by
  the owner) or All open documents (every tab in every window; document
  ids are unique across windows). The find bar and the panel use the
  app's medium controls, as the toolbar and properties panels do (decided
  2026-11-26 by the owner). A query uses a subset of
  a common notes app's search language (words, phrases, OR, exclusion,
  groups, regular expressions, case, and the filters text:, markup:,
  author:, subject:, page: and file:), and all terms match in one unit: a
  page's text, or a markup with its replies. Results group by document and
  page with counts, with Match case, Explain search, Collapse results,
  More context and a Sort menu, and at most 10,000 results. Matches in one
  paragraph that share a snippet are one result row with each match marked.
- Visual search (decided 2026-11-25 by the owner) is the panel's second
  mode, beside Text, with the same scope. The picture to find is a box drawn
  with the Snapshot tool (no markup, no copy) or a picture pasted from the
  clipboard (screen pixels at the zoom in view). Matching uses page content
  only, never markups, drawn in real colours even with dark pages on, at
  the lowest worker priority, with zero-mean normalised cross-correlation
  on grey pictures and no learned model. Turns, sizes from 85 % to 118 %
  (50 % to 200 % for a paste) and mirrored copies are on by default; a
  symmetric picture is searched once for each different orientation. The
  similarity slider (70 % to 99 %, 80 % at first; owner decision) filters without a new
  search, the source box is listed as "Source", and hits are outlined in
  the dark pages colours. Colour is ignored, and marking every hit (as a
  markup) is a later item.
- A page has one scale, stored as Revu stores it (a page-wide `/VP`
  viewport). The view toolbar's Scale turns the current page's scale on and
  off, and its caret drops down the one Page Scale panel that chooses it
  (decided 2026-11-11, replacing a Page Scale button among the measuring
  tools, which read as one of them): standard scales, chosen by group
  (Metric, Architectural, Engineering) and then by scale, the ones the
  page states (suggested, never applied without Apply), a custom ratio, or
  calibration from a line of known length; then the measuring unit,
  precision and pages. Saved scale presets were dropped: they lived only in
  the open document and were lost on closing it, and applying to several
  pages covers reuse.
- Drawing to scale is part of the ordinary drawing tools (Rectangle,
  Ellipse, Line, Arrow, Polyline, Polygon, Arc), not a second set of tools
  as Revu's Sketch to Scale is. On a page with a scale, a shape being drawn
  shows its size beside the pointer with the page's scale
  (`3.214 m · 32° | 1:100`), and typing fixes it, AutoCAD-style: Tab moves
  between a rectangle's width and height or a line's length and angle, a
  typed size may carry its unit (`3.2m`, `36'6"`), Enter places. The markup
  saved is the same ordinary markup, as Sketch to Scale's is. A page without
  a scale shows no size and takes no typed size. Properties show and edit a
  shape's size in the page's real units.
- Angle snap is a snap setting, on at 15° by default (decided 2026-11-23 at
  the owner's request, 90° then; 15° from 2026-11-25; it replaces Shift's fixed horizontal-or-vertical rule
  for lines and its 15-degree rule for turning Edit PDF content). Lines and
  path segments being drawn keep their direction at a multiple of the
  increment (90°, 45°, 30°, 15° or custom), and every rotation knob turns to
  a multiple of it. Shift inverts the setting while it is held. A typed
  angle is exact. The Page Scale calibration line follows it as a line
  does. A point snap (an end, midpoint, centre or intersection in range of
  the pointer) wins over the held direction, as AutoCAD's object snaps win
  over Ortho; grids, Nearest and snap guides act only along the held
  direction (decided 2026-11-23 by the owner). Dragging a placed line end or
  path point follows the same rules: the dragged point keeps its direction,
  from its neighbour, at a multiple of the increment (decided 2026-11-25 by
  the owner; the neighbour is the other end of a line, or the previous point
  in path order). Snap dimensions is on at
  1 mm by default (same date and request). Like the other snap settings, both apply to every open document
  and last while the app is open.
- Measuring is a switch on the drawing tools, not separate tools (decided
  2026-11-11, replacing the Measure section of Length, Polylength and
  Area): Dimension, Polyline and Polygon each have Measure, in the tool's
  properties and a selected markup's. On, they draw Revu's measurements (a
  Length, Polylength or Area), still quantities with captions that Revu
  lists as measurements and saved as Revu writes them; off, the plain
  markup. A Dimension measures by default wherever its page has a scale,
  and takes typed text where it has none; Polyline and Polygon start with
  it off. Adding a scale never turns plain markups into measurements. A
  line drawn to scale is not a Length.
  As in Revu 20 and later, each measurement shows its own unit, independent
  of the page scale's; the page keeps the precision. Geometry is stored
  exactly; units and precision only round what is shown and typed.
- Every feature is free for now. Scale and measurement features (setting a
  scale, measuring, typed sizes) may later be a paid tier; that is why they
  hang off the page scale and the Measure switches rather than off duplicate
  tools. No licensing code until that is decided.

- A window filling half a 1920-pixel screen shows the whole interface with
  its sidebars collapsed: Undo, the page navigator's page field, every
  view control, Edit PDF, the page's Scale and a signed document's
  signatures button, for documents of up to 9,999 pages. Changes to the
  view toolbar keep to that. Every control of the toolbar shows at every
  window size and with every side panel open or closed, in one row
  (decided 2026-11-23); it never scrolls. Where a form has no room for
  a button, a toolbar menu holds its function (decided 2026-12-11 by the
  owner).
- One toolbar above the pages (decided 2026-12-11 by the owner, in place
  of the 0.7.1 view bar below the toolbar). While Edit PDF is on, its
  format bar is below the toolbar.
- The toolbar has four columns in every form (decided 2026-12-11 by the
  owner): Undo (and Redo, until the compact form) at the left edge; the page navigator and the zoom;
  the views (Fit, the two groups of page views and Split View); and Edit PDF, the Scale and the signatures button at the right
  edge. While the toolbar is wider than its form needs, the free space is
  shared between the columns. The Page item has no frame: only its page
  field has an input box, the stock input at the toolbar's 32-point height
  and the zoom menu's text size, and "/ 12" is plain text. Its page
  buttons sit in frames of their own. Each other group of toolbar controls
  sits in its own frame. The signatures button is always the shield
  alone, coloured by the verdict. Its tooltip says the verdict, and a
  click lists the signatures.
- Every gap in the toolbar is the gap between two controls: 8 points, or
  4 in the narrowest form (decided 2026-12-11 by the owner). This is the
  gap between two groups in a column (for example Fit and the continuous
  views), between two controls of a column (Edit PDF and the Scale) and
  the least gap between two columns. The toolbar changes to a narrower
  form exactly when its columns no longer fit with that gap.
- The toolbar has seven forms (decided 2026-12-11 by the owner). Each form
  makes one more group of controls smaller. The whole toolbar changes form
  at once. Every function stays in the toolbar: where a button goes, a
  menu holds its function.
  - Full: every control, with the page's scale beside the Scale's ruler.
  - Wide: the scale beside the ruler goes (the Scale's tooltip and the
    status bar name it), and so do First and Last page.
  - Compact views: the fit and each group of page views become split
    buttons. The button shows the fit or view in use and applies it. A
    group's button shows its view with as many pages across as the view
    in use. The fit's menu holds Fit Width and Fit Page. A group's menu
    holds its two views and its Mouse Wheel setting.
  - Medium: Zoom Out and Zoom In move into the zoom menu, as Acrobat and
    Revu keep them.
  - Compact: Previous and Next page go. The page field, the page keys and
    View ▸ Previous Page and Next Page turn pages. Redo goes too
    (decided 2026-12-11 by the owner, for more room in the narrower
    forms). Shift+click on Undo redoes, and Undo shows as Redo while
    Shift is held. Its tooltip says "Shift+click to redo". Edit ▸ Redo
    and its key still redo.
  - View menu: one View menu button takes the place of the views column.
    It shows the view in use. Its menu holds Fit Width and Fit Page, the
    four views, the Mouse Wheel setting of each group of views, and Split
    View.
  - Narrowest: the zoom menu shows a magnifier for the zoom (its tooltip
    and menu give the zoom), the page field the page in view alone (its
    tooltip gives the page count), and the gaps are halved.
  Undo shows in every form. With the side panels closed, a 960-point
  window shows the compact views. The minimum document width is 640 points.
  If the narrowest toolbar and Page Thumbnails cannot fit side by side,
  the toolbar and the Edit PDF format bar span the page and the open panel.
  The page keeps at least 12.5 rems below the bars, even with window shadows.
  Cover Page Alone is in the menu bar's View menu only.
- Rail popups open to the left of their buttons with an 8-point gap.
  Align the top edges unless the window is too short. Toolbar and tab
  strip popups open below their buttons. Keep actions visible and scroll
  the contents inside the popup when space is limited.
- No toolbar labels: removed in 0.7.0 as visually noisy; tooltips name each
  item. (0.6.9 had a label under each control and View ▸ Show Toolbar
  Labels. The toolbar is 48 points high again, and the stored
  `toolbar_labels` value is ignored.) The inline "Edit:" and "Scale:" texts
  of 0.7.0 are removed too (decided 2026-12-10 by the owner).
- Spacing is an 8pt grid (decided 2026-11-18; `layout_metrics.rs`).
  Controls are 32px. Every edge and every gap between controls is 8px.
  In the view toolbar, groups of controls are 8px apart too. A bar's stated size includes its 1px
  line, drawn inside it without taking layout space: the tab row, the viewer
  toolbar and the panel headers are 48px high (8 + 32 + 8), the left rail is
  48px wide and the two-column tool rail 88px (8 + 32 + 8 + 32 + 8). The status bar is 28px (4 +
  its 20px controls + 4, decided 2026-12-10 by the owner: it holds one line
  of text), with 16px at each end, clear of the window's rounded corners
  on macOS. Panels have 8px margins.
  Stock dialogs and menus keep gpui-component's own spacing.
- Motion is stock (decided 2026-11-18). Every control is the stock
  gpui-component control with its default motion. Where the app has its own
  element with a stock counterpart, the stock one replaces it. Elements with
  no stock counterpart use the stock motion settings:
  - The thumbnails and properties panels show and hide with the stock
    Sidebar's offcanvas motion (200 ms width, ease-in-out).
  - Zoom, Fit Width, Fit Page and rotate animate the view over about
    200 ms. During the motion the page draws the tiles it has. The no-flash
    rules above still apply to every frame. Going to a page still jumps.
  - Reordered thumbnails and document tabs slide to their new places. The
    selection outline and handles fade in, snap guides fade in and out, and
    the Snapshot tool's copied area flashes. Drawing, dragging, resizing and
    nudging are never animated: they follow the pointer or key at once.
  - The app follows the operating system's reduce-motion setting (macOS
    Reduce motion, Windows Animation effects, GNOME Reduce animation and
    the portal's `reduced-motion`, KDE's animation speed). With it on, every
    change takes its end state at once.
- Errors use the stock Alert, choice rows the stock ButtonGroup (vertical in a
  narrow dialog), shortcut hints in tooltips the stock Kbd, and the Recovery
  count the stock Badge. Clickable rows in lists (recent documents, Select
  default template, the merge list, startup recovery) stay Buttons: the stock
  ListItem has no keyboard focus, accessibility role or tooltip. Select
  default template's rows take the stock list's hover and selected colours
  and the stock focus ring, as the Template Library's ListItem rows do.
- A press on the page acts only when the page has the user's attention
  (decided 2026-11-25 by the owner, extending the 2026-11-23 click-out
  decision). Text typed anywhere in the window (the page field, a property
  or default, a form field) makes the press a click-out that only finishes
  the typing, for every tool. On macOS the press that activates an
  inactive window only activates it, as AppKit document views do; on
  Windows and Linux it acts, as those platforms do. A click away from a
  property field keeps the markup selected; the next press deselects it.
  Focus on a button, tab or thumbnail holds no typed text and stops
  nothing. Changed 2026-11-27 by the owner: a press on the selected
  markup's handles or body moves or resizes it at once, also while a field
  has the focus: a properties or default field commits as it does when it
  is left, and text edited in place on a markup (a Text Box, Callout,
  Cloud+ or Dimension caption) commits as one undo step for the text, then
  the gesture starts in the same press. A press on empty page or on another
  markup keeps the rule above: it only finishes the typing.
- In Continuous view a click on a page makes it the current page (decided
  2026-11-25 by the owner), with no scroll, even when the click only
  dismisses. A scroll makes the page level with the view centre current
  again.
- Callout and Cloud+ leader side (decided 2026-11-30 by the owner; this
  replaces the 2026-11-27 rule that later moves never change the side). When
  the text box or the cloud moves or changes size, the leader takes the
  side of the text box that faces the cloud (a Callout's knee, or its tip
  with no knee) again, and keeps its landing length. This includes the drag
  preview, arrow keys, a refit to the text and a style change, and a new
  Cloud+ whose text is still typed. A knee dragged across the text box's
  centre line sets the other side by hand. That side holds until the next
  move or resize ([interactions.md](interactions.md)).

## Release

- `cargo xtask version X.Y.Z`, write the changelog section, commit and push
  `main`, then `cargo xtask release`. Releasing runs no tests: test while
  working; CI tests each push to `main` and each pull request separately.
- Versions count up a digit at a time: after X.Y.9 comes X.(Y+1).0, not
  X.Y.10.
- User-facing app names are Butter Paper (stable) and Butter Paper Beta
  (beta), without a version or architecture suffix on any platform.
- Releases are immutable and published once, complete, with checksums and an
  attested Homebrew bundle; never edit a release, ship a new version.
- PDFium is the approved chromium/7881 build, pinned by SHA-256 in
  `xtask/pdfium.json` and hosted on the `pdfium-7881` release.
- Windows users install from the Microsoft Store; the download page links
  there. Store copies are updated by the Store, so they show no update
  controls and never check GitHub. The Windows zip stays on each release so
  existing zip installs keep updating themselves.
- macOS ships only from GitHub releases and Homebrew, signed with Developer ID
  and notarised; there is no Mac App Store build. The Mac App Store's sandbox
  would need security-scoped bookmarks for recents and recovery, moving storage
  into the app container, sandboxed helpers and no built-in updater.

## Blank document window

- The blank workspace shows up to 20 recently opened PDFs, newest first, with
  filenames and folder paths. Each file can be reopened or revealed separately
  in the system file manager (its button named for it: Show in Finder, File
  Explorer, or the Linux default folder app); long paths truncate in the
  middle with the full path on hover. A tab's right-click menu reveals its
  PDF the same way, unavailable before a new PDF is first saved and for
  another app's copy.
- History is shared across windows and retained across launches. Only successful
  opens and saves enter it; generated blank/template sources enter after saving.
  The list only offers files that exist: it is checked at launch, when a window
  activates and when an entry is clicked. On macOS and Windows a PDF moved or
  renamed within its volume keeps its place at the new path, found by file
  identity (bookmark, file ID) rather than by searching; one deleted, moved
  to the Trash or Recycle Bin, or otherwise not found leaves the list.
- The + after the last tab, and a double-click on the track's empty space,
  open a New Tab: the blank workspace (Open and the recent files) in a tab of
  its own after the documents. There is at most one. Choosing another tab or
  opening a document replaces it; an opened document's tab takes its place at
  once, selected while it loads, and if the open fails or the loading tab
  closes, the New Tab returns. Closing it (its X or ⌘W) shows the document
  that was active before. The blank workspace's Open button still opens the
  file picker.
- PDFs opened from outside the app open in a new tab of the most recently
  active window by default, or in a window of their own (Settings ▸
  Documents ▸ Open documents in; decided 2026-11-25). Dropped PDFs always
  open as tabs in the window they are dropped on. On Windows and Linux one
  app runs per profile for this: a launch with PDFs hands them to the
  running app through a channel private to the user and exits. A launch
  without PDFs still starts its own app. The channel is a Unix socket in the
  user's runtime or temporary folder, used only when that folder is the
  user's alone (owned by the user, mode 0700), each end checking that the
  other runs as the same user; or, on Windows, a named pipe named with the
  user's SID, open only to the user and SYSTEM, refusing remote clients, to
  which a launch sends nothing unless the pipe's server runs as the same
  user (a pipe another user made first gets nothing).
- On macOS, ⌘W closes the active tab; with no tabs, it closes the window.
