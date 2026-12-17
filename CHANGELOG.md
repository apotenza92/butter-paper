# Changelog

All notable Butter Paper changes are recorded here.

## [Unreleased]

## [0.7.5]

- Set the starting zoom, page layout and cover page options for new PDFs
  in Settings > Documents. Butter Paper remembers the page, scroll position,
  zoom, layout and split view for your last 50 files.
- Butter Paper remembers the window size, maximised state, sidebar widths,
  thumbnail panel visibility and mouse wheel settings across restarts.
- Create, edit and reuse signatures in one panel. Preview your name in
  three cursive and three print styles, or choose an installed font.
- Click a saved signature, then click the page to place it. Drag a corner
  to resize it. You can still drag out the size as you place it.
- Preview fonts in the font pickers while editing text.
- Selecting text near the top or bottom of a multiline PDF form field
  keeps the text still. Drag beyond the field to scroll.

## [0.7.4]

- Snap settings and Signature open directly to the left of their buttons.
- Zoom, View, Page Scale and the template picker stay below their buttons
  in short windows. Scroll inside the popup to reach the remaining items.
- Keyboard navigation keeps the focused template in view.

## [0.7.3]

- Document windows can now shrink to 640 points wide. In narrow windows,
  the toolbar and the Edit PDF format bar span the page and the side panel.
- The template picker reduces the preview width to keep the controls in view.

## [0.7.2]

### Toolbar

- The view bar is gone. Fit, the page views and Split View move back into
  the one toolbar, to the right of the zoom.
- Every gap in the toolbar is the gap between two controls (8 points).
  The toolbar changes form when its controls no longer fit with that gap.
- The toolbar has seven forms. Each narrower form makes one more group of
  controls smaller: the scale text and First and Last page go, then the
  fit and the view groups become split buttons with menus, then the zoom
  steps move into the zoom menu, then Previous and Next page and Redo go,
  then one View menu holds the fits, the views, the mouse-wheel settings
  and Split View. The narrowest form shows the zoom as a magnifier and
  the current page alone, with half gaps.
- Every function stays in the toolbar in every form. The fits and the
  two-page views are in menus, not behind a second click.
- Where Redo is hidden, Shift+click on Undo redoes. Undo shows the Redo
  arrow while Shift is held.

### Edit PDF

- The format bar's controls are centred in the bar.
- The font size field is wider, so a size such as 12.66 shows in full.

## [0.7.1]

### Toolbar and view bar

- A view bar below the toolbar holds Fit, the Continuous and Single Page
  view groups with their mouse-wheel buttons, and Split View. A gap
  separates each group. The toolbar keeps Undo, Redo, the page navigator,
  zoom, Edit PDF, the Scale and signatures.
- The "Edit:" and "Scale:" texts are gone.
- The toolbar has three columns and five forms. It changes form only when
  the window becomes too narrow for the current form.
- The view bar has three forms. Below 720 points, Fit Width and Fit Page
  become one button, and each view group becomes one button. A second click
  changes to the other fit or view. Below 512 points, each view group is a
  split button, and its menu holds the two views and the mouse-wheel
  setting.
- Each pair of page views shares one mouse-wheel setting. The mouse-wheel
  button shows the setting by its icon: a mouse and a magnifier for Zoom,
  and a mouse and up and down arrows for Scroll.
  The button keeps its background under the pointer, so it does not look
  selected.
- The page number field is 32 points high.
- Fit Width, Fit Page and auto fit allow for the view bar.

### Icons

- The Continuous and Two Pages Continuous icons show the top half of the
  next page.
- The mouse icon shows a wheel and a line below it, with clear edges at
  the normal size.

### Status bar

- The status bar is thinner (28 points). Its text has 16 points of space
  at each end, clear of rounded window corners.

## [0.7.0]

### Toolbar

- Removed toolbar labels and View ▸ Show Toolbar Labels. The toolbar is 48
  points high again, and each item keeps its tooltip.
- The toolbar has two groups. Undo, Redo, Edit PDF and the Scale are at the
  left edge. The page navigator, zoom, Fit, the page views and the
  signatures button are flush with the right edge.
- A short "Edit:" and "Scale:" text stands before those two buttons while
  the toolbar is wide. It goes before any button collapses.
- The Page item has no outer box. Only the page number field has an input
  box, and "/ 5" is plain text.
- The toolbar zoom buttons, View ▸ Zoom In and Zoom Out, and their keys step
  to the next whole 25% (136% goes to 150% or 125%). The mouse wheel zoom
  does not change.
- The toolbar has three forms in place of seven. While the full toolbar
  fits, only the space between its two groups shrinks, and the "Edit:" and
  "Scale:" texts go first. When the full toolbar no longer fits, it changes
  to the compact form in one step: the page buttons go, Zoom In, Zoom Out
  and the fits go into the zoom menu, the four views and Split View go into
  one View menu, the scale text goes, and Redo goes (Shift+click on Undo
  redoes). The narrowest form is only for a
  window with side panels open.
- In the narrow View menu, each view's Mouse Wheel item and Two Pages'
  options have a real indent. Before, the Mouse Wheel label started with
  spaces, and a screen reader read them.
- The full toolbar keeps room for the scale beside the ruler only while
  the page has a scale. Without a scale, the full toolbar now stays in a
  window 1171 px wide with the side panels closed (a signed document of
  1000 pages or more: 1247 px).
  Before, it changed to the compact form while about 117 px of the gap
  stayed empty.
- A tooltip hides when the window changes size, when its button is no
  longer drawn where it was (for example when the toolbar changes form),
  and when the pointer leaves the window. Before, it stayed until the
  pointer moved (gpui-kit 14bb3df).
- The close button of the Properties panel with the Select tool is named
  "Close properties". Before, it was "Close Select properties".
- After the window changes size (for example Win+Left), a tooltip opens
  only when the pointer moves onto a button again, and it shows the
  current text. Before, the window's new layout under a still pointer
  opened a tooltip with old text, such as "Zoom 191%" for a zoom of 131%.
- On Windows, a tooltip hides when the pointer leaves the window in one
  move. Before, it stayed, because Windows reports this only as the window
  no longer being under the pointer (gpui-kit 805d428).
- After the window changes size, the page number's tooltip, and every
  other tooltip on an item that is not a button, waits for the pointer to
  move too. Before, the page number's tooltip opened about 2 seconds after
  Win+Left with the pointer still.
- On Windows, a button loses its hover background when the pointer leaves
  the window in one move. Before, Split View, for example, stayed grey
  until the pointer came back (gpui-kit a08faaa).
- In the compact toolbar, Undo is disabled when there is nothing to undo
  or redo, for example in a document just opened. Before, it looked
  enabled and a click did nothing.

### Views

- There are four page views, each with its own toolbar button and View menu
  item: Continuous, Single Page, Two Pages Continuous and Two Pages. Two
  Pages Continuous scrolls through the pairs of pages. Two Pages shows one
  pair at a time. Two Pages Continuous has a new icon, and Continuous has a
  matching one: one page with the top of the next page below it.
- Removed the Two Pages "Continuous Scroll" option and View ▸ Continuous
  Scroll. A document or session saved in Two Pages with Continuous Scroll
  on opens in Two Pages Continuous. With it off, it opens in Two Pages.
- Each of the four views has its own Mouse Wheel setting, in its ▾ menu
  and under it in the narrow View menu. Both two-page views zoom with the
  wheel by default, as Two Pages did.
- "Cover Page Alone" is one setting for both two-page views, in the ▾ menu
  of each.
- A double-click on Two Pages Continuous fits the width, so the pair fills
  the width. A double-click on Two Pages fits the page.
- A double-click on Fit Width applies Fit Width and keeps the number of
  pages across: Single Page changes to Continuous, and Two Pages changes to
  Two Pages Continuous. A double-click on Fit Page applies Fit Page:
  Continuous changes to Single Page, and Two Pages Continuous changes to
  Two Pages. Before, Fit Width always changed to Continuous and Fit Page
  to Single Page.
- Tooltips have no period at the end. A tooltip that also tells what a
  click or double-click does shows that on a second line in grey, for
  example "Fit Width" and below it "Double-click to scroll continuously".
  The Split View, signatures and search Sort tooltips also use this form:
  a name, and below it what the control does or shows.
- Continuous and Single Page centre the page after a two-page view with
  Cover Page Alone. Before, the page kept the place of the right column,
  partly out of the view, with a horizontal scroll bar.
- Two Pages Continuous and Two Pages after Single Page centre the pair in
  the view, as when the document opens in them. A pair wider than the view
  shows no empty canvas beside it. Before, the page stayed where Single
  Page put it, and its partner was mostly out of the view.

### Markups

- The properties Text field shows the text from its first line when it
  loses the keyboard, so a markup that you select again shows its text from
  the start. Before, the field kept the place that you scrolled to.
- Auto fit to text is now a setting of every markup with a text box: the
  Text Box, the Callout and the Cloud+. Before, only a Text Box had it, and
  a Callout or Cloud+ caption always fitted its text with no way to turn
  it off. The Callout and Cloud+ properties now show the same "Size" row
  with the "Auto fit to text" checkbox, and the canvas menu shows "Auto
  Fit to Text" when the selection holds any of the three kinds.
- A caption that is refitted keeps the side its leader meets, and its
  leader is routed again. A Cloud+ cloud does not change size.
- The tool defaults of the Text Box, Callout and Cloud+ tools have an
  "Auto fit to text" checkbox, on by default. Every new markup of that kind
  takes it.
- A Callout or Cloud+ opened from a file has Auto fit to text on when its
  caption box already fits its text. Otherwise the box keeps its size.
- With Auto fit to text off, the text of a Text Box, Callout or Cloud+
  wraps at the box width, as it does while you type it, and text below the
  box is clipped. This applies on the page and in the saved PDF. Before,
  each line ran past the right edge of the box. A Text Box drawn with Auto
  fit to text off in its tool defaults keeps its drawn size while you type
  in it. Before, it grew to fit the text.
- While you type the text of a new Cloud+ or a Text Box on the page, the
  properties Text field shows the typed text. Before, it showed the old
  text until you finished typing.
- A Callout drawn with a drag opens its text for typing, as a Callout
  placed with two clicks does. Before, it kept the text "Callout", and the
  letters that you typed went to the tool shortcuts.
- With Auto fit to text off, the text of a Text Box, Callout or Cloud+ that
  you edit again on the page wraps at the box width, as it does in a new
  box. Before, it was one line that scrolled sideways, with a grey scroll
  bar over the text.
- A box with Auto fit to text off shows only the lines that fit whole, on
  the page and in the saved PDF. Before, a thin part of the next line could
  show at the bottom of the box.
- The text editor on the page breaks the lines of a Text Box, Callout or
  Cloud+ with Auto fit to text off at the same places as the box shows them
  after you finish, at every zoom and in every font. Before, the editor
  could break lines at different words or inside a word, mostly on
  Windows. The editor also shows only whole lines, and scrolls by whole
  lines. Before, a part of a line showed at its top or bottom.
- A double-click anywhere in a selected Callout's or Cloud+'s caption box
  edits its text with the word under the pointer selected, or the nearest
  word when the pointer is above or below the text. Before, only a band at
  the middle of the box opened the editor, and it always selected the
  first word. Letters typed in the editor never run tool shortcuts.
- The text editor on the page puts each line where the box shows it after
  you finish: its line height is the markup's own, not rounded to a whole
  pixel. Before, each line was about 0.25 px too low, so in a tall Callout
  or Cloud+ caption that holds all its lines the last line was cut in half
  and Ctrl+End scrolled a few pixels.
- The frame of a Callout's or Cloud+'s caption with Auto fit to text off
  stays at the box's bounds while its text is edited. Before, it grew about
  3 px at the top and the bottom.
- In the text editor, a double-click past the end of a line selects the
  last word of that line. Before, it selected the space at the line's end
  or the line break. A double-click on the space between two words still
  selects that space, as in the text fields of macOS and Windows. This is
  also true for a double-click that opens a Callout's or Cloud+'s caption
  right of a wrapped line. Before, it selected the space where the line
  wraps, and the caret went to the start of the next line.
- A selected Text Box, Callout or Cloud+ caption box, Image, Snapshot,
  Ellipse, Pen or Highlight stroke box and rectangular Cloud shows a thin
  frame through its resize handles, in the colour of the handles, turned
  with the markup. Markups whose handles sit on their own line (Rectangle,
  Redact, lines, paths, measurements, Arc, a drawn Cloud) have no frame.
- Ctrl+Home and Ctrl+End (Cmd+Up and Cmd+Down on macOS) go to the start
  and end of the text in a markup's text editor on the page, and with
  Shift they select to there. Before, Ctrl+Home and Ctrl+End did nothing.
- A click on a markup next to a snap target, such as page text, selects
  it and does not move it. Before, the click could move the markup a few
  points to the snap target.

### Page text

- Select All (Cmd+A, or Ctrl+A) with the Select tool selects all text on the
  current page. A second Select All selects the text of the whole PDF, and
  Copy copies it in reading order, page by page. Large PDFs do not stop
  the app: their text is read as it is needed.
- Edit ▸ Select All Markups (Cmd+Shift+A, or Ctrl+Shift+A) selects the
  current page's markups, which Select All selected before.
- Select All and Select All Markups end a selection box that a click
  started. Before, the box stayed and followed the pointer.
- A text selection drag continues across pages in continuous view and Two
  Pages, and scrolls the view when the pointer is near its edge.
- A press in blank space beside a short line selects nothing. The selection
  starts at the end of the line in the pointer's row, and only a drag
  extends it to other lines. Before, a press there could select text on the
  lines above and below.

## [0.6.9]

### Toolbar

- The toolbar shows a short label under each control or group, such as
  Zoom, Fit and Edit PDF. View ▸ Show Toolbar Labels turns them off. The
  labels are on by default. In the narrowest toolbar the labels are hidden.

### Views

- Two Pages has a new option, "Continuous scroll", in its ▾ menu and in
  View ▸ Continuous Scroll. It is on by default. Off, Two Pages shows one
  pair of pages at a time and turns pages by pairs.
- The narrow toolbar's View menu shows a Mouse wheel submenu under each
  view. Only the current view's submenu is enabled.
- In the Two Pages ▾ menu, a disabled "Cover page alone" is indented, so it
  does not look like a heading.
- In Split View, each pane keeps its own thumbnail selection. Before, a
  change of pane cleared the selection.
- A press on empty space of a page that is not the current page, or on the
  other Split View pane, only makes it current. It does not also start a
  selection box.

### Links

- A link to a place in the document shows that place in the view and
  flashes its line. Before, a link went to the top of the target page, so
  a reference near the page bottom could stay out of view.
- View ▸ Back and View ▸ Forward go back and forward between link jumps and
  page numbers that you type. The mouse side buttons, Cmd+[ and Cmd+] on
  macOS, and Alt+Left and Alt+Right on Windows and Linux do the same.

### Markups

- New Text Boxes have "Auto fit to text", on by default. The box grows and
  shrinks to fit its text, font and size. Change it in the properties panel
  or in the right-click menu. A height resize turns it off.
- A double-click with the Text Box tool opens a one-line box, ready to type.
- Snapping works while the pointer moves before the first press of a
  drawing tool, so the first point snaps too. Cloud, Cloud+, Callout and
  Text Box now snap like Rectangle.
- After you place a new Cloud+, a drag on its knee, tip, cloud handles or
  the edge of its text box moves or resizes it while you type its text.
  Before, that drag only ended the typing.
- A Cloud+ or Callout leader moves to the side of its text box that faces
  the cloud or the knee when the text box or the cloud moves. A knee drag
  still sets the other side, until the next move. Before, the leader kept
  its side after every move.

### Menus

- Every menu item uses title case, such as "Cover Page Alone" and "Auto Fit
  to Text". The toolbar menus and the menu bar now use the same names.

### Text

- In Edit PDF, the blank space inside a paragraph's box shows the I-beam. A
  click there puts the caret at the end of the nearest line. Before, it
  showed the move pointer.
- With the Select tool, the blank space inside a paragraph, such as the end
  of a short line in a table cell, shows the I-beam. A drag from there
  selects text.

### Fixes

- A menu no longer runs a disabled item when you press Enter on it.
- The Text field in the Text Box, Callout and Cloud+ properties grows with
  its text from 2 to 8 lines and shows only whole lines. Before, a wrapped
  second line showed cut through its middle.

## [0.6.8]

### Edit PDF

- Undo in a paragraph that you edit takes back a word at a time, with the
  space or punctuation after it, as in a word processor. A run of
  Backspace or Delete presses undoes the same way. Enter, paste, and each
  style or list change are one step each. Before, each typed letter was
  its own undo step.

### Views

- "Cover page alone" is disabled when the view is not Two Pages, in the
  Two Pages ▾ menu and in View ▸ Cover Page Alone. The narrow toolbar's
  View menu shows it indented under Two Pages View. It keeps its value and
  applies again in Two Pages. Before, it changed the option in any view
  without a visible effect.
- In Split View, Page Thumbnails follow the active pane. The thumbnail of
  its current page is marked and in view, and a thumbnail click moves that
  pane. Each pane keeps the list where it left it. Before, the list stayed
  on the other pane's pages, and the page clicked there stayed marked.
- The current page's outline and a dark page's edge show in full at every
  edge of the view, in every page view. The pages stop 2 px from the view's
  edges, and Fit Width and Fit Page leave that room. Before, Fit Width, Fit
  Page in Continuous and Single Page, and a scroll to the first or last page
  or to the side of a zoomed page cut the outline. In Split View, the
  active pane's ring lies round its view, so it no longer covers the
  outline.
- End in Continuous view stops with the last page's bottom at the bottom
  of the view. Before, it scrolled past the last page onto empty canvas.
- A double-click on Continuous, Single Page or Two Pages switches the view
  and fits it in one smooth motion. Before, a fit in Two Pages slid the
  page to the middle of the view and then jumped back to centre the row,
  and a fit in Single Page bobbed up and down.
- A switch to or from Two Pages with Fit Width or Fit Page in force moves
  to the new fit. Fit Width keeps the top of the view in place, as after a
  resize. Before, the zoom changed in one frame.
- Zoom In and Zoom Out pressed quickly add a step for each press. Before,
  a press during the zoom motion was lost.
- A view switch, a page turn, a thumbnail click or a scroll key during a
  zoom motion no longer undoes itself when the motion ends. Before, the
  view went back to the earlier view or page. A Split View pane change
  during a motion completes the zoom or fit in its pane. Before, that pane
  stayed at a zoom between the start and the end.
- While the view moves, the toolbar shows where it ends, so Fit Width or
  Fit Page stays selected. A second click on a fit button lets the motion
  go on instead of starting it again.

## [0.6.7]

### Edit PDF

- Lists edit as in a word processor. Enter in a list item starts the next
  item with the same bullet or the next number, and Enter in an empty
  item ends the list. Home goes to the start of an item's text, after
  its bullet or number, and Backspace there removes the bullet or number.
  Tab and Shift+Tab move an item one indent deeper or shallower and give
  it the bullet or number of the items at that indent, in their font and
  size. Numbers count on when you add, remove or move items.
- The formatting bar has Bulleted List and Numbered List buttons. They
  make a paragraph a list item, remove an item's marker, or turn bullets
  into numbers and numbers into bullets.
- Edit PDF finds more lists: lettered and roman numbering (`a.`, `(a)`,
  `i.`, `A.`, `I.`), `(1)` numbering, Word's Symbol and Wingdings
  bullets, and nested lists. It finds a list only when the layout is
  certain. A sentence or heading that starts with "1.", a date, a dash in
  prose, a table of contents and a footnote stay plain text.
- The toolbar's Undo and Redo buttons work while you type in a paragraph,
  as Ctrl+Z does. Before, they did nothing until you left the paragraph.

### Views

- Two Pages view centres a page that is alone in its row: the cover with
  Cover page alone, an odd last page, and a document of one page. A
  document of one page fits that page.

## [0.6.6]

### Edit PDF

- A formatting bar shows below the toolbar while Edit PDF is on, as in a
  word processor: typeface, font size, bold, italic, text colour and
  alignment for the text that you edit. Each control makes the same
  change as the Properties panel, as one undo step.
- Ctrl+B and Ctrl+I (Cmd+B and Cmd+I on macOS) make the text that you
  edit bold or italic.
- In Split View, Edit PDF shows in both panes, and turning it off in
  either pane turns it off in both.
- A paragraph that you edit again before you save keeps the space
  between the words at each line end. Before, the last word of a line
  and the first word of the next line could join, as in "thecontractor".
- A save ends the selection of content. Before, the outline of a
  selected paragraph stayed where it was before the save.

### Views and toolbar

- Two Pages view zooms with the mouse wheel by default, as Single Page
  view does. Its View menu still sets Scroll.
- In a view where the mouse wheel zooms, the status bar says to hold
  Ctrl (Control on macOS) to scroll. Before, it always said to hold Ctrl
  to zoom.
- Zoom In is now to the right of the zoom percentage, so minus and plus
  sit on each side of the value.
- A disabled colour control shows its swatch dimmed.

### Windows

- Set as Default PDF App… opens a short guide with a picture of the
  steps in Windows Settings. Its Open Settings button opens Default Apps
  at Butter Paper, and the guide stays open beside it.
- Windows shows the app as "Butter Paper", not "butter-paper", in the
  Open With list, the default app list and Task Manager.

## [0.6.5]

### Fixes

- Delete after a click on a markup's lock button acts on the markup
  again. Before, a properties field kept the keyboard.
- Find in Documents works after a click on Visual in the search panel.
- A screen reader's Increment and Decrement on a properties slider now
  save the change as one undo step.

### Maintenance

- Updated dependencies with security fixes.

## [0.6.4]

### Two Pages view

- A third page view shows pages in pairs. Its menu has Cover page alone,
  which shows the first page by itself, then 2-3, 4-5 and so on. A page
  alone in its row keeps its book column.
- Next and Previous page move one pair at a time. Fit Width and Fit Page
  fit the whole pair.

### Split View

- A new button shows the same document in two panes side by side. Each
  pane has its own scroll, zoom, page and page view. Markups, undo and
  saving are shared. Drag the divider, or use the keyboard on it.
- The first click in the other pane makes it the active pane.

### Toolbar and views

- In narrow windows the page views and Split View merge into one View
  menu. At the narrowest width Redo hides, and Shift+click on Undo
  redoes.
- The View menu on Windows and Linux lists the page views, Cover Page
  Alone and Split View.
- A file opens again in the page view, cover and Split View it had.
- A fit after a window resize keeps the current page.

## [0.6.3]

### Clouds

- A Cloud or Cloud+ drawn as a rectangle has corner and edge handles, so
  a drag on an edge moves that whole side. A cloud drawn point by point
  keeps its point handles.
- The side where a Cloud+ or Callout leader meets its text is yours:
  drag the knee across the text to move it. Moving the text or the cloud
  no longer flips it.
- Intensity is now called Bump size.

### Editing

- While you edit a markup's text, or type in a properties field, a press
  on the selected markup's handles or body moves or resizes it at once.
- Properties change the markup while you drag a slider, type a value or
  scroll over it. Each change is one undo step.
- Colour and size have their own rows. Sizes have - and + buttons.
- A scroll over a number or slider changes it; Shift gives ten steps.
- Routine actions, such as a delete, no longer show a notification.
  Refusals and failures still do.

### Toolbar and search

- The page selector looks the same at rest and while you type.
- Every group of joined toolbar buttons has dividers between them.
- The search panel has This document and All open documents tabs at the
  top. Visual search options are in a collapsed Options section.
- The find bar has a button that opens its search in the search panel.
  Cmd+Shift+F (Ctrl+Shift+F) does the same while the find bar has text.

## [0.6.2]

### Cloud+

- A double-click on Cloud+ text edits the text in place. It no longer
  opens the properties.
- The leader has handles on its tip and its knee, with no rotation knob.
- The landing where the leader meets the text is always level. Its
  default length is 19.8 pt. Drag the knee to change it, or set Landing
  in the Cloud+ properties. Landing in the Cloud+ tool defaults sets it
  for new Cloud+ markups.
- The leader no longer crosses the cloud, the text box or itself, and
  new text goes above and to the right of the cloud.

### Properties

- Measure is a checkbox in the Measure section heading on Dimension,
  Polyline and Polygon. While it is off, the measurement fields show
  disabled. Checking it enables them and opens the section.
- Properties panels keep the same rows when a setting changes. A
  setting that depends on another is indented below it and is disabled
  while the other is off.

### Search

- The find bar and the search panel use the same control sizes and
  layout as the other panels. The search panel has a close button.
- Search looks in this document by default. Look in lists This document
  first, then All open documents.
- Visual search shows the picture on the page colour, a number field for
  Similarity, and its options as switch rows.

## [0.6.1]

### Appearance

- Settings > Appearance has two settings: App (Light, Dark, Match
  System) and Pages (Original, Force Dark, Match App). The View menu has
  App Appearance and Page Appearance.
- Match App shows dark pages while the app is dark.
- On macOS, a Light or Dark app also sets the window frames and menus.
- Page Appearance has no keyboard shortcut now. Dark is now Force Dark,
  Light is Original, and Match System is Match App.

## [0.6.0]

### Search

- Cmd+F (Ctrl+F on Windows and Linux) opens a find bar at the top right of
  the document. It finds page text, steps through the results and
  highlights them on the page.
- Cmd+Shift+F (Ctrl+Shift+F) opens Search in the left rail. It searches
  page text and markups (subject, author, text and replies) in this
  document or in all open documents. Results are grouped by document and
  page, with the text around each hit.
- The search box takes a query language: quoted phrases, `-word` to
  exclude, `OR`, `/regex/`, and `file:`, `page:`, `author:` and `subject:`
  filters. Explain search shows how the query is read.
- Visual search finds a symbol on the pages. Draw a box around one copy,
  or paste a picture, and it finds the other copies, also turned 90°, 180°
  or 270°, at other sizes and mirrored. It runs on this computer.

### Dark pages

- View > Page Appearance: Light, Dark or Match System (Cmd+Shift+D or
  Ctrl+Shift+D switches). Dark pages show dark paper with light ink and
  keep the hue of coloured lines and text. Pictures keep their real
  colours, and highlights stay visible.
- Saved files, exports and copies always use the real colours.

### Pages

- Rotate Left and Rotate Right are in the General section of the rail.
  Shift+click rotates all pages. Page Thumbnails and the Document menu also
  rotate all pages.
- Cmd+A (Ctrl+A) in Page Thumbnails selects all pages.
- Fit Width and Fit Page refit when a rotation turns the page in view.
- In Single Page view, each page remembers its zoom and position. Butter
  Paper keeps this for the last 50 files and opens a file again on its last
  page.
- In Continuous view, a click on a page makes it the current page.
- When a wider window refits Fit Width, the top of the view stays in place.

### Windows and tabs

- Merge All Windows is in the Window menu on macOS and in the View menu on
  Windows and Linux.
- Settings > Documents: open documents in a new tab (default) or a new
  window. A PDF that another app opens goes to the last-used window. A PDF
  dropped on a window always opens as a tab in that window.
- The blank New Tab closes when a document opens from it.
- A PDF dropped on the window after a key press now opens.

### Toolbar

- Undo and Redo are on the left. The page selector is in the centre and
  fits its numbers.
- Edit is an icon button. Page Scale is an icon split button, with the
  scale of the current page beside it. Page Thumbnails show each page's
  scale.

### Drawing

- Angle snap is 15° by default. A dashed guide and the angle show while a
  line snaps, also when you drag a line end or a path point.
- Arrows no longer use Page Scale or a typed angle.
- The Cloud+ tool has a new icon.

### Mouse wheel

- Settings > Mouse wheel: Zoom speed (Fine, Standard, Coarse) and Page
  turning (Deliberate, Balanced, Responsive).
- In Single Page view, a fast wheel spin no longer turns many pages.
- On Windows, one wheel notch zooms by one step.

### Selecting

- A press on the page starts a selection box only when nothing else needs
  the press. A click away from a field, a menu or the page selector only
  moves the focus.

### Files

- PDFs with damaged names in their markups now open with all their
  markups.
- Saves, signatures and snapshots keep PDF objects that Butter Paper cannot
  read, without changes.

## [0.5.7]

### Selecting

- A click away from highlighted page text or selected markups only clears
  them. It no longer also starts a selection box, a text selection or a
  fill, and the pointer and status bar say so. The next click acts as
  usual.

### Tabs

- The selected tab is grey, as a selected toggle button is, with no
  shadow. The other tabs look like the buttons beside them, in light and
  dark. A click on a tab no longer leaves its close button showing; the
  keyboard focus ring shows on a tab only when you move to it with the
  keyboard.
- A selected tab, and a selected toolbar toggle such as Fit Width, now
  fills with the colour of its border. It is clearly darker than a hovered
  one in light mode and clearly lighter in dark mode.
- The menu of open documents (the chevron) is now just after the last tab,
  with a gap before it, and left of the separator. New Tab and New from
  template come after the separator.
- When tabs are scrolled out of sight, the tabs fade at that edge of the
  row.

### Toolbar

- The Scale switch is now labelled Page Scale. The draw tools' tooltips say
  "Page Scale on:".
- Every toolbar control shows at every window width, in one row. The
  toolbar no longer scrolls sideways.
- As the window gets narrower, the whole toolbar changes to a more compact
  form in steps. First, the First, Previous, Next and Last page buttons go.
  Then Zoom Out and Zoom In, and after them Fit Width and Fit Page, move into
  the zoom menu. Then the two page-view menus become one, and icons replace
  the Edit and Page Scale labels.
- In every form, the page navigator stays at the left edge, and Edit and
  Page Scale stay at the right edge. Zoom and the page view stay in the
  centre while they fit there.
- Side panels give way before the toolbar gets too narrow. Page Thumbnails
  and the properties panel get narrower, and Page Thumbnails hide when both
  do not fit. A window on half of a 1080p display, with Page Thumbnails
  collapsed, shows the Edit and Page Scale labels.

### Page Scale

- Choose a scale in two steps: first the group (Metric, Architectural,
  Engineering, Custom or No scale), then a scale in that group. A page
  without a scale opens on Metric, or on Architectural for Letter, ARCH and
  ANSI sheets.
- A custom ratio starts in millimetres on paper (inches when you measure in
  feet or inches). The page keeps the paper unit of a custom ratio
  (`1 mm = 0.1 m`), so the ratio opens again in that unit.
- Calibrate tells you what to click only in the banner over the page. No
  toast repeats it. If you click the second end on a different page, the
  banner tells you where that end goes.
- Fixed: the Page Scale panel, Snap settings and Select default template
  cut off the focus ring of a control at their edge.

### Snapping

- New: angle snap in Snap settings, on at 90° by default. Choose 90°, 45°,
  30°, 15° or a custom angle. Lines, arrows, dimensions, callout leaders,
  path segments and the calibration line keep their direction at a
  multiple of the angle. Rotation knobs turn in steps of the angle.
- Shift inverts angle snap while you hold it. With angle snap on, Shift
  frees the direction. With angle snap off, Shift snaps it to the angle.
  This replaces Shift's horizontal-or-vertical rule for lines and its
  15° rule for Edit PDF content.
- A point snap (an end, midpoint, centre or intersection) wins over the
  angle, so a path still closes exactly on its start point.
- Snap dimensions is on by default, at 1 mm.
- Snap settings opens beside the tool rail, wider, in two columns. At the
  default window size and on half of a 1080p display, all its settings
  show with no scroll bar.

### Templates

- The open-book button beside New from template opens "Select default
  template". A template, paper size or orientation that you choose there
  becomes the default at once. The panel makes no document and has no
  Create button. New from template makes a document from the default.
- The New from template tooltip shows the template's name and, below it,
  its paper size, orientation and pattern (`A3 · Landscape · No page
  grid`).
- In Select default template, Up and Down move among the templates, and
  Enter or Space chooses one. The rows show the standard hover, selected and
  keyboard focus states.

### Messages

- Toasts show at the bottom right of the page area, clear of the right
  rail, open side panels and the status bar.

### Interface size

- Make Interface Bigger, Make Interface Smaller and Reset Interface Size
  are removed from the View menu, with their shortcuts, for now: the layout
  was not correct at larger sizes. If you chose a larger size, the app
  opens at the default size. Your operating system's display scaling still
  makes the whole app larger.

## [0.5.6]

### Drawing

- A Polyline, Polygon, Polylength or Area that you draw snaps to its own
  points and to the middles of its sides. With Nearest on, it also snaps to
  its sides. A Polyline closes exactly on its start point.
- An Area closes when you click within 10 px of its start point, as a
  Polygon does.

### Tooltips

- A draw tool's tooltip shows its shortcut beside its name. Below them,
  "Scale on:" tells what the tool measures on a page with a scale, for
  example "Area measurement" for Polygon.
- The tooltips no longer show the Revu measuring shortcuts. `Shift+Alt+L`,
  `Shift+Alt+Q` and `Shift+Alt+A` still work.

### Layout

- With no document open, the tab row starts with its New Tab and New PDF
  buttons, 8 px from the left edge, without a separator.

## [0.5.5]

### Motion

- Panels slide in and out. Zoom, Fit Width, Fit Page and rotate move the
  view smoothly, and a rotated page turns into place.
- Reordered thumbnails and tabs slide to their new places. The selection
  fades in, snap guides fade in and out, and Snapshot flashes the area it
  copies.
- The app follows the reduce-motion setting of macOS, Windows, GNOME and
  KDE. With it on, every change is immediate.

### Layout

- Spacing follows one 8 px grid. The tab row, the toolbar and the panel
  headers are 48 px high, and every edge and gap is 8 px.
- The tab row is white, and its tabs are as tall as its buttons. Unselected
  tabs have a border, and a full-height line separates the tabs from the
  buttons.
- The template picker shows an open-book icon instead of a down arrow.

### Controls

- Settings, notifications, the page-scale panel, error messages, choice rows
  and the Recovery count use the standard controls. Choice rows in the
  template library stack in a narrow window.
- Tooltips show shortcuts as keys beside the text.
- Fixed: a tooltip disappeared when the pointer moved between New from
  template and the template picker.
- Fixed: Escape and a click outside did not close the page-scale panel.

## [0.5.4]

### View

- Rotating a page no longer flashes. The rotated page turns in the first
  frame and stays sharp, the other pages keep their pictures, and the view
  no longer jumps to the page's top edge a moment later.
- The view never paints a frame without its layout, after any change:
  moved or deleted pages, a save, a recovered worker, a window resize or a
  page turn. A newly opened document no longer shows a small page that
  then grows.

### Tabs and toolbar

- The tab bar is the whole tab row, edge to edge, with square corners, and
  is slimmer. The selected tab's shadow is no longer cut off at its sides.
- New from template sits on the tab row between New Tab (+) and the
  documents menu. Its tooltips say "New from template: <template>" and
  "Select and customise templates". The three buttons are framed on the
  tab row's own colour.
- Buttons in the page and zoom groups fill their group to its edge when
  hovered or pressed.

### Reliability

- Fixed a rare failure to open a document when the app started a PDF worker
  while busy on other threads (the worker was stopped by macOS before it
  ran). Worker errors now say how the worker ended.

## [0.5.3]

### Tabs

- The tab track fills the whole tab strip, so one open tab no longer sits in
  a small grey box.
- New Tab (+) and a new documents menu follow the last tab. The menu lists
  every open document and opens the one you choose. When the tabs do not
  fit, both buttons stay at the track's right end.
- New PDF is centred in a lane of its own above the tool rail, and its
  divider continues the rail's edge. Its icon is now a page with a plus.

### Sidebars

- Page Thumbnails open at any window width. In a narrow window, the toolbar
  scrolls instead. Only an open properties panel can still make them close.
- The tool rail is fixed at two columns and no longer resizes.

## [0.5.2]

### Editing text

- Every markup with text (Text Box, Callout, Cloud+, Dimension) is edited
  where it sits: over a selected markup's text the pointer is an I-beam, and
  a press puts the caret there. A new Dimension goes straight to its text.
- Escape or a click away keeps the text, for every markup with text.
- Double-clicking a markup opens its properties.
- Each of those markups shows its text in a Text field in its properties,
  kept in step with the page. It commits when you leave it or press
  Cmd/Ctrl+Enter, as one undoable change.

### Properties

- The properties panels share one layout, with Lock as an icon button in
  the header.
- On macOS, shortcuts are shown with the Mac's symbols (⌥⇧Q).
- Callout and Cloud+ have their own properties: line, font, opacity, and for
  Cloud+ fill and cloud intensity.
- Opacity sits above Fill. Fill opacity always shows, and is greyed out
  while Fill is off.
- X and Y, and W and H, sit side by side, below their label when the panel
  is too narrow for both values. Sliders move below their label in a
  narrow panel too.
- Reset to defaults asks in a small popup beside its button instead of a
  full-window dialog.
- Long colour names end in an ellipsis and show in full on hover.

### Toolbar and tabs

- The toolbar groups by kind: pages on the left, zoom and page layout in the
  middle (spaced evenly between the sides), and the Edit and Scale switches
  on the right. When narrow, everything packs to the left with fixed gaps.
- The zoom percentage keeps one width, so the toolbar no longer shifts as
  you zoom.
- The Page Scale panel lines up with the right edge of the Scale switch.
- Document tabs use the standard segmented style; closing, reordering and
  moving a tab to a new window work as before.

### Canvas

- Fit, page layout and single-page commands draw the new view in their first
  frame instead of flashing the old one.
- Dialogs fade in smoothly instead of flashing at full strength.
- A Dimension's offset handle sits centred below its text, or above it near
  the bottom of the page.
- Resize handles are centred on the edge they move.

## [0.5.1]

### Measuring

- Every drawing tool a page scale improves says so the same way: its
  tooltip shows its shortcut, then a second line starting "Page scale:"
  with what the scale adds.
- Shift+Alt+S opens Page Scale for the current page.
- Shift+Alt+L, as in Revu, measures on a page without a scale too, asking
  for one on the first click, as Shift+Alt+Q and Shift+Alt+A do. The
  Dimension button still draws typed text there.
- Page Scale's "Measure in" is now "Show measurements in". Detail scales and
  pages with no suggested scale start in millimetres to 0.1 mm; plans stay
  in metres, so areas read in square metres.

## [0.5.0]

### Measuring

- Dimension, Polyline and Polygon each have a Measure switch, in the tool's
  properties and in a selected markup's properties. With it on they draw a
  Length, Polylength or Area; the separate measure tools are gone from the
  rail. Switching it on a selection turns plain markups into measurements,
  or back, in one undoable step.
- Dimension measures by default on a page with a scale, and takes typed text
  elsewhere.
- The toolbar has a Scale switch beside Edit. Off removes the current page's
  scale and switching back on restores it; on a page never scaled it opens
  Page Scale as a panel under the button.
- Remove page scale is in the page's right-click menu.
- A thin outline marks the current page when several pages are in view, and
  the pages a new scale will apply to while Page Scale is open.

### Toolbar and rail

- Edit PDF is now Edit, and toolbar groups sit in frames. At half a 1920
  screen the page navigator shows only its page field.
- The Draw tools sit in pairs: Rectangle and Ellipse, Polygon and Polyline,
  Line and Dimension, Arc and Pen. Dimension has a new icon.
- The smallest document window is 906 pixels wide.

### Edit PDF

- Dragged and turned drawings keep their dashes, line ends, holes, opacity
  and true colours.
- Moved pattern fills take their pattern with them.
- Moves and page reads on large drawing sets are much faster (Moreland: a
  move takes 53 ms instead of 145 ms).
- Large drawing pages read faster (Moreland page 45: 140 → ~85 ms).

### Releases

- Versions tick over at 9, as decimals do: after 0.4.9 comes 0.5.0.

## [0.4.9]

### Edit PDF

- Moving content on large drawings with big photos is live: the page shows
  a move within a fraction of a second instead of several, and the content
  no longer shows twice at the start of a drag.
- A large selection follows the pointer while it is dragged, and a drawing
  of many strokes (such as CAD lettering) follows its resize handles and
  rotation knob, instead of the page catching up in steps.
- Undo and redo of content edits show at once on large files.

### Opening

- A PDF that starts Butter Paper, such as an attachment opened from Outlook
  or Mail, now opens on the first try.

## [0.4.8]

### Viewing

- A two-finger swipe on a trackpad or Magic Mouse turns the page in Single
  Page view, one page a swipe. A page larger than the view scrolls to its
  edge first.

## [0.4.7]

### Edit PDF

- Copied or cut page content pastes onto any page of any open PDF, centred
  on the pointer, with Edit PDF turned on there. Each line, fill, image and
  label stays its own to select, move and resize, with its dashes,
  transparency and fonts. Text with unsaved edits is pasted once saved.
- While content is dragged it is drawn by itself, as the page will draw it:
  what is drawn over a photo no longer moves with it.
- Dragging no longer leaks graphics memory, and a large selection no longer
  holds up the first frame of its drag.

### Selecting

- Hold Ctrl (Cmd on macOS) and drag to draw a selection box from anywhere,
  even over a line, image, text or markup. Shift adds to the selection and
  Alt removes from it.

### Viewing

- Turning pages in Single Page view no longer shows a white page while a
  heavy page loads: the page before stays until the new one can replace it.
- Pages drawn ahead match their size on screen, and draft tiles no longer
  paint over a page image that is already as sharp.

### Clipboard

- Paste, and the signature panel's Paste, take TIFF, bitmap, GIF and WebP
  pictures as well as PNG and JPEG, which is how many macOS and Windows
  apps copy them.

## [0.4.6]

### Snapshots and images

- Snapshots keep their proportions when resized, from their corners, as
  images do. Properties › Lock proportions frees one to stretch from its
  edges.
- Paste places a PNG or JPEG picture copied in another app (a screenshot,
  a browser's Copy Image) as an Image at the pointer.

### Edit PDF

- Drawings on CAD and construction sheets can be selected, moved, resized
  and deleted one by one: a sheet's border and title block no longer count
  as a table, a viewport's contents are no longer one object, and a path
  is picked on its line or fill rather than anywhere in its box.
- A selected drawing, image or block turns with a rotation knob, as markups
  do; Shift turns it in 15° steps.
- Lines a CAD program batches into one path are picked one by one, and a
  click picks the line nearest the pointer.
- Lettering drawn as lines (AutoCAD SHX text, outlined text) is picked a
  line at a time, including dimensions written up a sheet's side;
  Alt-click (Option-click) picks a single stroke or letter.
- A line that shares its bounds with another (a brace corner to corner of
  its frame) moves on its own, and a line drawn twice moves as one.
- Explode block, in Edit PDF's right-click menu and the Edit menu, breaks a
  selected block (a CAD block, a flattened markup, a placed drawing) into
  its parts, as AutoCAD's Explode does.
- A drawing placed into a PDF as one piece, or flattened into one, opens by
  itself: its lines are picked one by one. Transparent blocks (highlighter
  markups) stay whole.
- Cut, Copy and Delete in the page's right-click menu work on page content
  selected in Edit PDF.
- Dragged and turned lines follow the pointer as crisp lines in their own
  colour, without what they frame; small selections no longer crowd their
  handles; hovering stays fast on sheets with tens of thousands of lines.

## [0.4.5]

### Drawing to scale

- On a page with a scale, Line, Arrow, Polyline, Polygon, Rectangle,
  Ellipse and the measuring tools show their real size and the page's scale
  beside the pointer while you draw. Type a number to fix the size, as in
  AutoCAD: Tab moves between length and angle (or width and height), and
  Enter places it exactly that size. Units can be typed too (`3.2 m`,
  `36'-6"`).
- Each measurement can show its own unit (Properties › Unit), independent
  of the page scale's, and keeps it when the page scale changes.
- Length, Polylength and Area on a page without a scale first ask for one
  in Page Scale; Cancel measures paper size, as before.

### Measurements

- A Length, Dimension, Polylength or Area caption can be dragged on its own,
  with a leader back to the markup, and saves where Revu reads it.
  Properties › Reset caption position puts it back.

### Snapshot

- Snapshot copies the box instead of placing it, as in Revu, and keeps
  it as vector drawing (with the markups on it) rather than a blurry
  picture, on any page. It pastes as a Snapshot in Butter Paper, in this PDF
  or another, and as a sharp 300 dpi picture (and a PDF) into other apps.
- A PDF copied in another app pastes into Butter Paper as a vector Snapshot.
- Paste lands centred on the pointer when it is over a page; the page's
  right-click Paste lands where you right-clicked.

## [0.4.4]

### Edit PDF

- While Edit PDF is on, every paragraph you can edit shows its light blue
  box, so you can see what a click edits without hovering; the one under
  the pointer, and the one you are editing, turn dark blue.
- A paragraph's box takes in all its text, spaces and tabs included, and a
  click anywhere in it edits it. Boxes that would overlap, such as table
  cells and paragraphs close together, share an edge instead.

### Saving

- A PDF opened from another app's copy (a Mail, Outlook or Messages
  attachment, a temporary file, a file from inside a zip), a read-only file
  or a read-only disk asks where to save it the first time you change it,
  with Save to Downloads and Choose where to save…, instead of failing to
  save. Save does the same.
- Convert to Word puts such a PDF's Word document in Downloads, and a folder
  that refuses it now offers Save to Downloads in one click, with a shorter
  message that names the folder as you know it.
- When macOS or Windows refuses a folder, the message now says exactly which
  switch allows it (such as Privacy & Security › Files & Folders › Downloads
  Folder under Butter Paper), with a button that opens that page.
- Attachment copies no longer appear in Open Recent; a PDF saved with Save As
  does.
- A tab's right-click menu has Show in Finder (File Explorer on Windows, your
  folder app on Linux), and the recent files' folder button is named the same
  way.

## [0.4.3]

### Edit PDF

- The box round a paragraph you are editing matches the box shown when you
  hover it: it ends at the last letter, not at spaces or a tab the PDF has
  after it.

### Word documents

- Convert to Word no longer fails with "Operation not permitted" for a PDF
  in Downloads, Documents or the Desktop on macOS. Butter Paper now tells
  macOS why it saves in those folders, and when the system refuses (or
  Windows' Controlled folder access does, or the folder is read-only), the
  dialog says so and lets you choose where to save the Word document. On
  macOS it also opens the privacy settings that allow the folder.
- A PDF named `Name.docx.pdf` converts to `Name.docx`, not
  `Name.docx.docx`.

### Saving

- When the system doesn't let Butter Paper save in a PDF's folder (macOS
  Downloads, Documents or Desktop without access, Windows' Controlled folder
  access, or a read-only folder), the Recovery panel now says so in plain
  words instead of "Permission denied", with Retry, Save As… and a button
  to the settings that allow the folder. The PDF is left as it was.

### Viewing

- Zooming with the zoom buttons, the fit buttons or the view menu no longer
  flashes a blurry page before the sharp one: the page stays sharp,
  scaled, until its new render is ready.
- Zoom In and Zoom Out step to the next whole 10% (136% to 140%), not by
  a tenth of the current zoom.

## [0.4.2]

### Pages

- A page navigator sits right of the zoom percentage: First, Previous,
  "3 / 12", Next and Last page. Click the page number to type the page to
  go to.
- In Single Page view, turning to the next or previous page with the mouse
  wheel shows it sharp at once: the pages either side are drawn ahead,
  instead of flashing a blurry thumbnail first.

### Toolbar and windows

- The whole interface fits a window half a 1920-pixel screen wide with its
  sidebars collapsed: Edit PDF, every view control, the page navigator and
  the signatures button, for documents of up to 9,999 pages.
- In a narrower window the toolbar turns compact all at once: the Edit PDF
  switch shows an icon in place of its label, and the page navigator only
  its page number. Document windows can now be as narrow as 746 points.
- A signed PDF's signatures button is now the shield alone, coloured by
  the verdict; hover it for the verdict and click it for the details.

### Clicks

- Clicking a menu item, such as File > Convert to Word Document, no longer
  also starts a selection on the page behind the menu. A press on anything
  drawn over the page only acts there.
- Every dialog closes when you click outside it, as well as by Escape and
  its Cancel or X, except prompts that ask for a decision and dialogs busy
  with work they must not drop.
- Sign with Certificate asks over the page for the box the signature goes
  in, and its X cancels.
- Redaction's reminder that marks don't remove content shows in the status
  bar, so nothing above the page moves when you choose the tool.

### Word documents

- Drawings, plans, maps, posters and slides keep their layout in Convert
  to Word: their drawings and images are pictures in the PDF's order, and
  each line of text is an editable text box at its place on the page.
- Text in PDFs whose fonts leave characters out of their character map
  (common in files from PDF24) now reads in full, for Edit PDF, selecting
  and copying text, and Convert to Word.

## [0.4.1]

### Links

- Links in PDFs work: with the Select tool, a link shows the pointing hand
  and a click opens it. Web and email links open in your browser or mail
  app; links to another page of the document go to that page. Links to
  files, other programs or scripts are not opened.

### Forms

- Form fields stay on their own page when pages are added, moved or
  deleted: a new blank page no longer fills the fields of the page it
  pushed down, and Tab moves through the fields in the new page order.
- The box you type a form field's text in fits the field and uses its text
  size at the current zoom, so text in small fields is no longer cut off
  and multi-line fields no longer shrink while you type.

## [0.4.0]

### Viewing

- Pages fill the view: the grey frame round the page and its margins are
  gone, so Fit Width and Fit Page use the whole view (to a tenth of a
  percent), and the scroll bars float over the page. Pages keep the gap
  between them.
- Resizing a window in Fit Width or Fit Page no longer leaves empty space
  above the first page.

### Toolbar and windows

- The zoom and page view controls stay centred in the toolbar as the
  window narrows, and stay in full view: the toolbar no longer reserves
  empty space round them. On a signed PDF, the signatures button shows only
  its icon when the toolbar is narrow.
- Document windows are at least 828 points wide, wide enough for Edit PDF
  and every toolbar control. Page Thumbnails steps aside while the window
  is too narrow for it and the whole toolbar, and comes back when the
  window widens.
- The Add page menu in Page Thumbnails is no longer in bold.

## [0.3.9]

### Signatures

- Digitally signed PDFs show whether their signatures are valid: a button
  at the right of the toolbar says Signed, Signer not verified or Signature
  invalid, and opens the details of each signature (who signed, whether
  the PDF changed since, whether their certificate is trusted, and when).
  Certificates are checked against the computer's trusted authorities and
  Adobe's trust lists, and whether they were revoked, as Acrobat does.
- File ▸ Sign with Certificate… signs a PDF digitally, as Acrobat and Revu
  do: draw a box where the signature goes (or select a handwritten
  signature you placed), choose a certificate from the macOS Keychain or
  the Windows certificate store (smart cards included) or a .p12/.pfx
  file, and save the signed copy. Earlier signatures stay valid. The
  signature shows your name and the details, only the details, or nothing
  on the page (invisible). Signing in place of a handwritten signature
  leaves it in the original. PDFs protected with only an owner password
  are signed too, and stay protected. Set a timestamp server in Settings ▸
  Signatures to add a trusted timestamp and the revocation data that keeps
  signatures checkable for years.
- Imported signatures keep their ink colour.
- The Signature panel takes your signature from what is already on screen:
  From the page draws a box round a signature on any open PDF, and Paste
  uses a copied picture such as a screenshot. Choose file also takes a PDF,
  such as a Bluebeam stamp.

### Word documents

- File ▸ Convert to Word Document… opens a dialog that stays up while the
  PDF converts, with a progress bar counting the pages, then offers Show in
  Finder (File Explorer, Files) and Open in Word. Before, only the status
  bar said it had started. Asking to replace an existing Word document
  happens in the same dialog, and closing it stops the conversion without
  saving anything.
- Converting to Word is ten to twenty times faster on long documents: a
  1,400-page report takes about a third of a second on an M1 Pro and under
  a second on a six-core laptop, rather than eight. Pages convert on every
  core, and an image repeated on each page (a letterhead's logo) is saved
  in the Word document once.

### Window sizes and dialogs

- Windows can no longer be made too small to use: document windows stop at
  640 × 480 and Settings at 600 × 420.
- Dialogs fit inside the window: one taller than the window scrolls between
  its title and buttons, which were cut off before. On Linux they are
  centred again and no longer cover the title bar.
- On Windows, checkbox labels, such as Snap settings', show the bottoms of
  letters like g, p and y; they were cut off.

### Opening

- PDFs whose pages take their size from the document rather than each page,
  such as files printed to PDF on a Mac and some Acrobat output, open
  again; they failed with "PdfiumLibraryInternalError".

## [0.3.8]

### Edit PDF

- Untagged PDFs, such as Word reports saved without accessibility tags,
  edit a wrapped paragraph as one paragraph again. Lines join only where
  one clearly wraps onto the next.
- Ruled tables in untagged PDFs edit as tables: a cell's text rewraps
  inside its cell, and text that outgrows it grows the row, moving the
  rows below, instead of running over them.
- A paragraph moved onto other text by a new line spacing or larger text
  now shows the "Overlaps other text" warning.
- PDFs whose creator protected their content from changes, such as bank
  statements, can be edited after you agree to a warning; the saved file
  keeps its protection settings. Markups never needed it.
- Clicking text that cannot be edited says why in the status bar, as do
  other status messages, such as conversion progress; before, they were
  never shown.
- Pages whose content Adobe software split into pieces mid-instruction
  (common in bank and government forms) can be edited; before, none of
  their text could be.

### Word documents

- File > Convert to Word Document (was Convert and Open in Word) converts
  the PDF itself, on macOS, Windows and Linux, without Microsoft Word:
  paragraphs flow as paragraphs with their fonts, sizes, bold, italic,
  colour, alignment and spacing; ruled and tagged tables become Word tables;
  images are kept in place; and each page keeps its size and margins. Once
  saved beside the PDF, a dialog offers to show it in Finder, File Explorer
  or the file manager, or open it in your app for Word documents.
- The macOS app no longer asks for permission to control other apps.

### Windows

- Butter Paper installed from the zip starts on a PC without the Microsoft
  Visual C++ runtime: it now carries its own.
- Show in File Explorer, for a recent file or a converted Word document,
  opens File Explorer with the file selected.

## [0.3.7]

### Windows

- The Microsoft Store app's icon in the taskbar, Start menu and search no
  longer sits on a blue accent-coloured square under Windows' light theme.

## [0.3.6]

### Clipboard

- Cut, Copy and Paste work between documents and windows: markups copied in
  one PDF paste into any other open PDF, where they were. The page's
  right-click menu has Cut, Copy, Paste and Delete, and right-clicking a
  markup selects it first. The Edit menu now also enables for selected Edit
  PDF content and page text.

### Templates

- New from template and the Template Library have an Orientation toggle:
  turn any paper size portrait or landscape before creating.
- The Template Library picks one paper size at a time from a dropdown, as
  New from template does, and its rows look the same: the selected one
  filled and ticked instead of outlined in blue.

### Snapping

- Rectangles and ellipses snap to other markups while being drawn.
- Lines snap beside other strokes, not only onto them: edges just touching
  on either side, or flush inside a thicker stroke.

### Selection

- Selection handles and the rotation knob always draw above every markup,
  so a markup drawn later no longer hides them.

### Markup

- Every tool that draws a box or a line takes the same two gestures as
  Rectangle: drag it out, or click one end and then the other.
- Cloud and Cloud+ draw rectangles both ways, instead of clicks making a
  polygon. For a cloud of any shape, turn on Cloud outline in the Polygon
  tool's properties: the polygon is drawn as a cloud.
- Length and Dimension can also be dragged out.
- Text boxes are drawn: drag the box, or click two corners, then type. The
  box grows to fit the text.
- Images and signatures fill the box you drag or click out, keeping their
  proportions. Images dropped from the desktop are still placed where you
  drop them.

### Interface

- The start page offers a new document from your last template beside Open,
  and no longer shows view controls with no page to view.
- Menus, buttons and dialog titles use sentence case throughout, such as
  "Delete page" and "Merge documents"; "Apply colour" is spelt the same in
  every panel.
- A selected area or polylength shows its lock, line and fill once, with a
  separate Label section for its text, instead of two overlapping panels.
- Tool properties name colours plainly ("Colour" for highlights and
  polygons), the Dimension colour label no longer wraps, and the new-document
  button's tooltip says what it makes.

## [0.3.5]

### Tabs

- With a New Tab open, the other tabs can still be dragged to reorder them or
  into a new window, and the overflow menu still appears; the New Tab scrolls
  into view when it opens.

### Templates

- A template saved or removed in another window shows up in the Template
  Library list straight away, instead of after it is next reopened.

## [0.3.4]

### Markup

- Drawing could stop working in every document, with the cursor changing but
  nothing drawn, after a tab with unsaved changes was closed from its prompt.
  A prompt or popover that is no longer shown can no longer block the page.

### Snapping

- The snap settings panel uses full-size controls with room between them, and
  no longer cuts off the bottoms of labels such as "Page grid".

### Templates

- Templates name their paper: the built-ins read "A3 · Landscape" rather than
  "420 × 297 mm · Landscape", and custom sizes keep their millimetres.
- Blank Paper and every patterned built-in now also come in A4 portrait.
- New from template has a Paper size dropdown that lists one size at a time and
  keeps your pattern when you switch size, and the Template Library groups its
  templates under a heading for each paper size.
- Templates imported from a PDF show their first page as their preview.
- A template's Remove button fits its row however long the name, appearing as
  a small delete icon on hover or keyboard focus.

### Tabs

- The + beside the tabs, or a double-click on the tab bar's empty space, opens
  a New Tab showing Open and your recent files, instead of going straight to
  the file picker. Opening a file or choosing another tab replaces it; closing
  it returns to the document you were on.

### Look

- Butter Paper describes itself as a PDF editor as well as a markup app: on the
  download page, in the Windows app and default-app settings, on the Linux
  launcher and in Homebrew.

## [0.3.3]

### Dialogs

- Removing a PDF from Merge Documents, or a template from the Template
  Library, with the keyboard no longer moves focus to the document behind the
  dialog, where Cancel, Escape and Tab stopped reaching the dialog. The same
  holds in any dialog whose focused control goes away.

### Look

- A new icon: a folded paper butterfly, butter yellow for the stable app and
  blueprint blue for the beta. It sits optically centred with room around
  it on macOS and Linux, and Windows Start tiles pad it instead of filling
  the tile edge to edge.
- The download page follows the new colours: butter for stable, blueprint
  for beta. Its keyboard focus ring is now clearly visible on every theme.

## [0.3.2]

### Tables

- Text drawn inside a table that isn't part of any of its cells no longer
  makes editing the table warn "Overlaps other text" and frame that text.
- The "Overlaps other text" label sits under the text that is covered,
  instead of under the table.

## [0.3.1]

### Tables

- Clicking text drawn inside a table that isn't part of any of its cells
  edits that text, instead of opening the cell around it and typing into
  another paragraph.

### Look

- The butterfly icon's lower wings are shorter, pulled back along their
  diagonals.

## [0.3.0]

### Pages

- Add, delete, move, duplicate, copy and paste pages from Page Thumbnails:
  right-click a thumbnail for the page menu (which now also holds Rotate),
  drag thumbnails to reorder them, or use + for a blank page after the
  current page or at the end. With the thumbnails focused, Cmd-C, Cmd-X,
  Cmd-V, Cmd-D and Delete work on pages (Ctrl on Windows). Cmd- or
  Shift-click selects several. A page keeps its markups and edits; each change can be undone.
- Merge documents: File ▸ Merge Documents… lists the open documents to
  tick and drag into order, and takes other PDFs added or dropped on it.
  The merge opens as a new tab; documents with unsaved changes are saved
  first.

### Saving

- On Windows, Save As offers PDF as the file type and adds `.pdf` to a
  name typed without it, instead of listing only "All files" and refusing
  the save. A name typed without `.pdf` on any system now saves as a PDF.
- Choosing the open file itself in Save As saves over it, as Save does,
  instead of refusing.

### Look

- Hovering a tab shows the document's whole name, which a narrow tab cuts
  short.
- The Open and New buttons at the right of the tab strip keep the same size
  and spacing however wide the tool sidebar is, instead of growing when it
  has three or more columns, and the divider before them no longer jumps
  when the sidebar reaches three columns.
- The Page Thumbnails header matches the Properties header, and each
  thumbnail page has an edge so it stands out from the panel.
- Rotating a page turns it in one step, instead of briefly showing the old
  page stretched to its new shape.
- Closing a tab with unsaved changes asks in a roomier box, with a
  shorter explanation.
- A document with unsaved changes shows a larger asterisk in a grey
  circle the size of the close button, as far in from the tab's left edge
  as the close button is from its right.
- A squarer butterfly icon, so it fills its slot in the Windows taskbar,
  Start menu and Dock instead of looking short beside other apps: four
  angled wings on one central spine, with a darker top-left wingtip that
  no longer fades into light backgrounds.
- New windows open centred in the part of the screen the Dock and menu
  bar (or the Windows taskbar) leave free.

### Measuring

- Page Scale is redesigned. One list holds the standard metric,
  architectural and engineering scales, searchable, with the scales the
  drawing itself states (`1/4" = 1'-0"`, `1:100 @ A1`) first and offered as
  buttons; a page without a scale starts at the one it states. The dialog
  shows the page's paper size, what the scale means (`1 cm on paper is 1
  m`), the unit and precision to measure in, and which pages to apply it to.
- Calibrate is quicker and more accurate: the dialog steps aside, the line's
  ends snap to the drawing, the line and its length follow the pointer,
  Shift keeps it straight and Esc goes back. Then type its real length,
  including feet and inches (`36'-6"`) or another unit (`3600 mm`), and use
  the standard scale it is close to with one click.
- A scale can be removed (No scale), and the status bar shows the page's
  scale; click it to change it.
- Imported imperial scales show their standard name (`1/4" = 1'-0"`)
  rather than a ratio.
- Saved scale presets are gone: they were lost when the document closed.

### Opening documents

- Unsaved changes left by a crash or forced quit reopen by themselves in a
  tab when Butter Paper starts, without asking. If their PDF has changed
  since, they open as a new PDF in their own tab instead. Only changes
  that cannot be reopened are left in the Recovery panel, which opens to
  show them.
- Opening a PDF from Recently opened, File > Open or the Finder while
  those changes are reopening no longer does nothing: it opens as soon as
  they are back. A recovery that needs a decision no longer stops other
  PDFs opening.

### Markups

- Images keep their proportions as you resize them, from their corners.
  Turn this off for one image with Lock proportions in its properties, or
  for new images in Settings, which has a new Markups page. Locking a
  stretched image puts it back in shape.
- Drag a PNG or JPEG image onto a page and it is added there straight
  away, selected, with no need to pick the Image tool or click to place it.
  Before, dropping an image did nothing.
- Editing a Cloud+ caption happens in place on the page, instead of in a
  stray panel showing the file name and unrelated buttons.
- A Cloud+ caption box fits its text and stays against its leader, so
  text no longer sits far from the leader when the caption is to the left
  of the cloud.
- Callouts work the same way: their text is edited in place, and its box
  fits the text and grows with extra lines instead of clipping them.
  Double-clicking an existing Callout edits its text, which was not
  possible before. A Callout drawn to the left puts its box on the left,
  instead of over its own leader.
- Deleting several markups at once now removes any dimensions among them.
  Before, a deleted dimension stayed on the page, and its unsaved changes
  could not be recovered after a crash.
- Dimension text and rotated text boxes are edited in a plain text panel,
  instead of the panel of unrelated buttons.
- Selecting or hovering a markup shows small handles at the points you can
  drag, instead of blue dashed lines over and around it, so its own colour
  and line weight stay visible. Leaders no longer turn into a dashed blue
  line, and locked markups show grey handles.
- Pen and Highlight strokes can be resized from handles on their box.
- New Arrows start at 1 pt, like Lines and the other line tools, instead of
  0.5 pt.
- Undo works after saving. It did nothing once a document had been saved,
  because the crash-recovery copy refused to go back past the saved state.

### Tables

- Tables are found only where the PDF says it has one (its tags, as Word,
  Google Docs, LibreOffice and Acrobat write them), never guessed from
  ruled lines. Text that ran past a cell border, or a table that grew into
  the text below it, no longer stops a table being a table.
- Right-click a table cell in Edit PDF to insert a row above or below, or
  delete the row. Drag a column border to resize the two columns beside
  it; their text rewraps to fit.
- Edit PDF's paragraphs are the document's own, from its tags: lines the
  PDF says are separate paragraphs, such as an address block, are no
  longer joined into one because they sit close together. A PDF without
  tags says nothing of its paragraphs, so its lines edit one at a time.
- Saved tables stay tagged as tables, with new rows, columns and cell text
  in their right place, so they edit as tables when opened again and
  screen readers read them as tables.

### Editing PDFs

- Edit PDF is now a switch at the left of the toolbar above the page (or
  Shift+T) instead of a tool in the sidebar. While it is on, the Select
  tool works on the PDF's own content wherever no markup or form field is,
  so markups can still be selected and drawn without changing tools.
- Edit PDF is also in the page's right-click menu, ticked while it is on.
- Paragraphs, drawings and images can be moved: drag a drawing or image,
  or a paragraph by the edge just outside its text (Shift-click to add
  more, or drag a lasso around them), or nudge the selection with the arrow
  keys. Inside a paragraph the pointer is a text cursor and a click types
  there. The content itself follows the pointer smoothly as you drag or
  resize it, and stays put when you let go while the page catches up;
  markups on it move with it. Each move is one undo step and is saved into the page.
- Holding an arrow key moves the selection smoothly, like dragging, and
  the whole hold is one undo step. Shift with an arrow moves it 10 points
  at a time. A hover box no longer stays behind where content was before
  a keyboard move.
- Moving content snaps like moving markups: to markups, other content and
  the grids, with the same guides. The boxes round paragraphs, drawings
  and images are snap targets too, along their sides as well as at their
  corners, for content and markups, and a paragraph snaps by its box. Select's lasso selects content and
  markups together, and they move together.
- A dragged paragraph, drawing or image also lines up with the others on
  the page: its sides or centre snap level with theirs from any distance,
  with a green guide between them.
- A line with a word in another colour, such as a bold name in black in a
  grey sentence, is one line again. Before, it came apart into separate
  pieces that moved and edited on their own.
- Content is framed by one thin box only when the pointer reaches it,
  without tinting it, and the same box shows it hovered, selected or
  edited. Clicking away from text being edited only ends the edit.
- A selected drawing or image has resize handles, which look and behave
  like markups' handles; hovered and selected content use the same blues
  as markups. Delete removes selected
  content, and Copy, Cut and Paste make copies of it on the same page.
- Escape ends a text edit and leaves the paragraph selected.
- Pressing Return at the end of text moves the caret to the new line at
  once, instead of leaving it beside the return mark until you type.
- In a table cell, Return at the end grows the row and pushes its borders
  down straight away, not only once the new line has text.
- A drawing inside its own small clipping area, such as an SVG graphic,
  moves as one piece with its clip and any text in it.
- File > Convert and Open in Word has Microsoft Word convert the PDF,
  saves it beside the PDF with the same name as a .docx and opens it in
  Word. When that .docx is already there, it asks whether to replace it
  or keep both (the new one as Name 2.docx and so on).
  Unsaved changes are saved first. The first time, macOS asks to let
  Butter Paper control Word. Needs Word on macOS or Windows.

### Editing tables

- Text typed into a narrow cell wraps onto new lines that show. In
  documents printed from Google Chrome, a cell's text is clipped to its
  first line's height, and the lines below were cut off.
- Edit PDF edits tables like a word processor: text in a cell
  wraps at the cell's width, and its row grows to fit, moving the rows
  and borders below it down. Empty cells take typing too.
- Tab and Shift+Tab move between cells, selecting the next cell's text.
  For bigger changes to a table, convert the PDF to Word.
- Only the table changes as it grows: the text and drawings below it stay
  where they are. Where the table runs into other text, a small label
  under it says so and the text it covers is framed in amber; drag that
  text out of the way by its edge, even where it lies inside the table.
  A table that runs past the bottom of the page is labelled too, and so
  is an edited paragraph that does either.
- Undo reaches back past a save on a page whose tables changed.
- Typing in a table on a page with a lot of drawing updates the page
  about four times faster.
- Deleting text in a table cell shortens its row.
- Pressing Return at the end of a paragraph keeps empty lines, written as
  a space, as word processors write them.
- Typing is faster: the page you type on is redrawn before its
  thumbnail, which follows once you pause.

## [0.2.3]

### Windows

- Editing no longer makes the page flash. Adding, changing or moving any
  markup, and finishing an Edit PDF Content change, used to drop the page
  to a blurry or blank image until it re-rendered; the page now stays sharp.
  Moving between pages no longer re-renders every thumbnail either.
- Pointing at a markup you can move shows the four-headed move arrow;
  Windows showed the plain arrow because it has no hand cursor.

### Viewing

- Zooming no longer drops the page to a blurry image for a moment: the
  page stays drawn at the previous zoom until the new one is ready.

### Updates

- Every copy has Check for Updates in the Butter Paper menu. In the
  Microsoft Store version it opens Butter Paper's Store page.
- Checking for and downloading an update shows in a slim status button at
  the right end of the menu bar, with the download's progress; Settings
  shows its size and percentage too.
- Updates settings list Automatic checks first, and show What's new only
  when there is an update to install.

## [0.2.2]

### Viewing

- In Single Page view, turning the mouse wheel down now goes to the next
  page and turning it up to the previous one; it was reversed.
- In Single Page view, a page larger than the window scrolls with the mouse
  wheel, arrow keys and Page Up/Page Down until its edge is in view, then
  goes on to the next or previous page at the same zoom and position:
  scrolling down shows the top of the next page, scrolling up the bottom
  of the previous one. A page that fits the window turns with each notch
  or key press.
- Arrow keys and Page Up/Page Down no longer push the page out of view.
- Fit Page keeps the page centred when you turn pages, instead of shifting
  it down slightly.

## [0.2.1]

### Large documents

- Clicking a page thumbnail goes to that page at once, showing its thumbnail
  until the page renders, and a page you click is rendered before anything
  else. In a large drawing set this takes under a second instead of up to
  ten.
- Scrolling far through the page thumbnails no longer slows the app down:
  only the thumbnails you stop on are drawn, starting as soon as you stop.
- Page thumbnails are sharper.
- The page you are looking at no longer flashes while thumbnails load on
  Windows and Linux, and no longer shows another page's image behind it
  after scrolling in Continuous view.
- Memory is released as you move through a document, instead of growing
  with every page viewed.
- Large PDFs open faster.

### Viewing

- Select page text with the Select tool to copy it: drag across it,
  double-click a word or triple-click a paragraph. Markups and form fields
  still take a click first.
- In Single Page view, each mouse-wheel notch turns a page, so you can flick
  through a document as fast as the wheel turns.
- No more thin dark lines between parts of the page while zooming.
- The mouse-wheel menus are only as wide as their choices.
- Page thumbnails no longer have a Set Page Scale button, and their rotate
  buttons are named Rotate Left and Rotate Right.

### Windows

- Set as Default PDF App opens Windows Default Apps instead of File
  Explorer.

## [0.2.0]

### Recent files

- Recent Files only lists PDFs that are still there. A PDF you move or rename
  on the same drive stays in the list at its new location on macOS and
  Windows; one you delete or move to the Trash or Recycle Bin leaves it.

### Windows

- Show the Butter Paper icon on the taskbar and title bar of the GitHub
  build, and make the Store icons fill their space on the taskbar, Start and
  in File Explorer.
- In the Store version, Settings and About link to Butter Paper in the
  Microsoft Store instead of the GitHub releases.

## [0.1.10]

### Forms

- Fill in PDF forms with the Select tool: text fields (multi-line, password,
  maximum length and comb), check boxes, radio buttons, and combo and list
  boxes. Fields are outlined while Select is active, Tab and Shift+Tab move
  between them, and each value is one undoable change.
- Save filled values with appearances other PDF apps show, including text
  in other scripts, and draw fields that have no appearance from their
  values.

### Edit PDF Content

- Rename Edit Text to Edit PDF Content, to set it apart from filling forms.

### Windows

- The download page sends Windows visitors to the Microsoft Store, for x64
  and Arm PCs. The GitHub release still has Windows builds, which keep
  updating themselves.

### Fixes

- Draw Chinese, Japanese and Korean text in Text Boxes, form fields and
  edited text at the regular weight; the bundled fallback font was the thin
  one.
- Show Windows paths in Recent Files without the `\\?\` prefix.
- Put the X that closes an opening error in the error's corner.

## [0.1.9]

### Windows

- Install Butter Paper from the Microsoft Store, which keeps it up to date.

### Updates

- Keep the Update ready button's tooltip from covering its menu.

## [0.1.8]

### Edit Text

- Find lines and paragraphs as a reader sees them, including in multi-column
  layouts such as CVs, and mark hard and wrapped line ends with ↵ and ⤵.
- Show every editable paragraph's box, lined up with the rendered text.
- Make Edit Text properties behave like the other tools' properties.
- Wrap growing headings and table cells before the page edge and the text
  beside them.
- Edit text in more PDFs: LaTeX and other subset fonts, Office maths, the
  Symbol font, broken Unicode maps and pages drawn upside down. Right-to-left
  text is read-only.
- Save text edits much faster in large PDFs by appending only what changed.

## [0.1.7]

### Edit Text

- Add the Edit Text tool (`Shift+T`) for editing a PDF's own text a
  paragraph at a time. Text reflows within the paragraph, keeps its
  alignment and never moves other content; untouched lines keep their bytes.
- Use the embedded font, then an installed font of the same name, then a
  bundled family, so a missing font never blocks editing. The properties
  panel names any substitute.
- Change font, size, bold, italic, colour, alignment and line spacing from
  the Edit Text properties.
- Continue bullets and numbering when Enter adds a list item, and flow
  paragraphs from one column into the next.
- Support input methods, word and line selection, clipboard and undo while
  editing; warn before editing a digitally signed PDF.

### Markups and saving

- Resize Ellipses, Text Boxes, Images, Snapshots and Redactions from anywhere
  along their edges, selected or not, as Rectangles already do.
- Place exported Text Box lines where the canvas shows them.
- Keep owner-password protection and its permissions when saving such a PDF.
- Explain quit and close recovery problems in plain language.

### Window and tabs

- Show an update button only when a downloaded update is ready, with Restart
  to update and release notes in its popup.
- Mark unsaved tabs with an asterisk in a small circle and keep filenames in
  place when the close button appears.
- Group the tool rail into General, Edit, Review, Draw and Measure, with a
  cue when more tools are scrolled out of view.

## [0.1.6]

### Navigation and drawing

- Keep two-finger trackpad gestures scrolling, with Ctrl-scroll for zoom;
  preserve the document position during rapid pinch-to-zoom gestures.
- Clarify the Mouse wheel menu with Zoom and Scroll choices and a reminder
  that holding Ctrl performs the opposite action.
- Add a full-width contextual help bar with drawing gestures, navigation
  shortcuts and tooltips that fit narrow windows.
- Keep drawing cursors visible when switching tools without moving the mouse.
- Prevent clicks on controls over a scrolled page from starting canvas edits.
- Show live previews for dragged Clouds, clicked paths, Cloud+'s first
  segment, Arc construction, Length measurements and Snapshot boundaries.
- Explain click and drag behaviour in each drawing tool's help.

## [0.1.5]

### Settings and updates

- Add About Butter Paper and Settings to the application menus, with a
  dedicated Settings window and keyboard shortcut.
- Use a category rail, heading shortcuts and one scrollable Settings view;
  narrow windows switch to compact navigation.
- Show a quiet Update available button beside the template control, including
  when the in-app menu bar is hidden. It opens Updates Settings with release
  notes; downloads start when you choose Download update.
- Show update check results and errors in Settings. After downloading, offer
  Restart to update while preserving the normal unsaved-work decision flow.
- Default automatic checks to startup for beta builds and weekly for stable
  builds, preserving existing saved preferences.

### Popup and tab styling

- Give popovers, menus and selects the standard GPUI medium shadow, while
  keeping the stronger dialog shadow.
- Use circular hover, pressed and focus backgrounds for tab close buttons.

## [0.1.4]

### Selecting and editing markups

- Move and resize rectangles directly from hover, with the same hit areas as
  selected rectangles. Wider resize zones have move zones on both sides;
  the middle of an unfilled rectangle stays clear for selecting other items.
- Show an open hand over movable markups before selecting them, and a closed
  hand while moving. Selection outlines, handles and dashed rotation stems
  stay visible during moves, resizes and rotation.
- Double-click a rotation knob to reset the markup to zero degrees.
- Rotated rectangles save and reopen correctly despite PDF number rounding.
- On Windows, save changes back to the opened PDF through an atomic staged
  replacement, checking that the file is still the one originally opened.

### Tabs, panels and recovery

- Use consistent controls, layouts and top-right close buttons across
  properties, settings, templates and other transient panels.
- Keep dialog text and actions inside the window, including long filenames
  and unsaved-change prompts.
- Replace sprawling recovery banners with a conditional recovery button and
  a contained panel for reviewing, restoring or dismissing recoverable work.
- Show recently opened files in an empty window, with their folder paths,
  full-path tooltips and a separate button to reveal each file in its folder.
- On macOS, Command-W closes the window when no document tabs remain.

### Viewing and installation

- Keep fit, zoom and page navigation consistent across viewing modes, panning
  and window resizing.
- Remove the inset page border that could leave doubled lines along page
  edges.
- Use clear application names in native menus and packages. Windows installs
  share one owned Start menu shortcut, and updates retire the previous
  package without breaking the PDF default-app choice.

## [0.1.3]

### Updating

- Windows: updates finish installing. Until now the update installed the new
  version beside the old one but never switched over, so Butter Paper kept
  opening the old version. If you have more than one Butter Paper entry in the
  Start menu, open the newest; this version and later ones update in place.

## [0.1.2]

### Selecting and editing markups

- The blue dashed outline now sits just outside a selected markup, so the
  markup itself stays visible, and the yellow handle dots are gone.
- Resize a selected rectangle from anywhere along an edge, or from a corner;
  the pointer shows the resize direction and keeps it while you drag.
- Drag inside a selected markup, or along its dashed outline, to move it
  (open hand to grab, closed hand while moving). The rotation knob stays on
  the outline.
- Double-click a text box to edit its text in place on the page, without the
  properties panel.
- New text boxes pad their text evenly, so a single line sits in the middle.

### Viewing

- Pan freely past the edges of the page into blank space, as in the Electron
  app, and zoom with the pointer over blank space without the page jumping.

### Signatures

- Phone signing works again: it goes through the secure relay, as the
  Electron app did, and opening Signature shows the phone QR code straight
  away (Draw here instead, Type and Image are still there).

### Tabs and dialogs

- Hovering a tab no longer shifts its title; the title truncates to make
  room for the close button.
- The template list and preview split the space evenly, in both New from
  template and Manage templates.
- Dialog close buttons respond to hover across the whole button.

## [0.1.1]

### Tools

- Cloud: drag to draw a rectangular cloud, or click its corners and
  double-click to finish.
- Polyline and Polygon finish with a double-click, as in Revu (Enter still
  works).
- Snapshot: drag a box to capture it (two clicks still work).
- Length, Polylength and Area measure straight away on a page without a
  scale, at Revu's default of 1 in = 1 in. Set the page scale to change it.
- Every drawing tool is now covered by a test that draws with it the way
  you would.

### Scrolling and zooming

- Trackpad pinch zooms smoothly about the point between your fingers.
- Ctrl+wheel zoom goes the natural way: scrolling up zooms in, whichever way
  macOS natural scrolling or tools such as LinearMouse set the wheel.
  Reverse Scroll Zoom still flips it.
- Zoom keeps the point under the pointer in place.
- The document's scroll bars stay on the edges of the view instead of
  moving with the page.

## [0.1.0]

Butter Paper is now a single native app built from a clean Rust codebase,
with the old Electron and migration-era code removed. From this release
Butter Paper updates itself on macOS, Windows and Linux, and Butter Paper
Beta (macOS) follows beta releases.

### Updating to 0.1.0

- Homebrew: `brew upgrade --cask --greedy butter-paper` (or `butter-paper@beta`); `--greedy` is needed once, because older versions could not update themselves.
  If Homebrew says the Beta app "is not there", the move from Electron already
  replaced it: run `brew uninstall --cask --force butter-paper@beta`, then
  `brew install --cask --force butter-paper`.
- Butter Paper 0.0.26 cannot update itself, so install 0.1.0 by hand once:
  on macOS replace the app; on Windows run the new `install.ps1`, then the
  old version's `uninstall.ps1`; on Linux run the old version's
  `uninstall-user.sh`, then the new `install-user.sh`. Your settings,
  templates and signatures carry over.
- The Electron app updates itself to 0.1.0. As with the move to 0.0.26, the
  native app starts with fresh settings; your Electron files stay on disk.

### Packages

- Each package carries complete third-party notices for everything it
  contains, including every Rust library.
- Butter Paper Beta has its own icon.

### Markup files

- Markups are saved exactly as Bluebeam Revu saves the same tool: standard PDF
  and Revu's own keys only, no Butter Paper private data. Revu reads every
  Butter Paper markup with the same properties as its own, and Revu's markups
  open in Butter Paper as the matching tool.
- Markups from other apps that you have not edited are saved unchanged, byte
  for byte. Page scales are stored as Revu does, so Revu shows them too.
- Files saved by older Butter Paper versions are no longer read specially:
  their markups open as ordinary PDF markups.
- Measurements show Revu's figures: thousands separators, "sq" area units, and
  page-scale lengths no longer drift by a few parts per million.
- Files Revu has edited and saved incrementally now open correctly.
- Length measurements and dimensions are drawn as Revu draws them: extension
  lines, a dimension line 10 pt out, closed arrowheads that move outside when
  the caption fills the gap, and the caption centred on the line.
- New dimensions start without a label, like Revu's; you can still add one.
- Callouts and Cloud+ text draw a border round their text whenever the line
  width is not the default 1 pt, as in Revu.
- Clouds can be filled. Revu clouds keep their fill when you edit them.
- Callouts whose text was deleted in Revu open as callouts, and dash patterns
  from Revu survive edits that keep the same line style.
- Text boxes, callouts and Cloud+ text use the margin stored with the text
  (3 pt for new text, as in Revu) on screen and in the saved file.
- Area captions are centred on the area, as in Revu.
- Clouds have Revu's round curls with small hooks where they meet, on
  screen and in saved files.
- Cloud+ markups can be filled.
- Length and dimension captions turn to follow sloped lines, as in Revu.
- Revu snapshots can be moved, resized and rotated. Butter Paper keeps
  Revu's own vector drawing in the file.
- Pressing Return to finish a callout, Cloud+ or dimension label no longer
  replaces the selected text with a line break.

### Updates

- Butter Paper now updates itself. It checks GitHub weekly by default (change
  this under Butter Paper > Check Automatically, or use Check for Updates…),
  downloads the new version in the background, verifies it against the
  published checksums (and, on macOS, its Developer ID signature), and installs
  it when you quit or choose Restart. Beta copies also receive newer stable
  releases.
- Butter Paper Beta for macOS is published with each release. It installs
  beside Butter Paper, keeps its own settings and stays on the Beta channel.

### Windows and tabs

- File > New Window opens another window. Drag a tab to reorder it, onto
  another window's tab bar to move it there, or away from the window to open
  it in a new one. Document > Move Document to New Window does the same.
- Each window reopens where you left it, with its own documents.
- Window titles list the open documents, active one first.

### Fixes

- Single-key tool shortcuts keep working after using a menu, a dialog or the
  inspector; clicking the page returns them.
- Clicking to close a menu, popup or dialog no longer starts a selection box or
  draws on the page.
- Drawing and moving markups is much faster on large drawings with many
  markups: snapping no longer rescans every line on each mouse move, and the
  app no longer rebuilds unrelated state while you drag.
- The app icon is larger and uses the macOS 26 icon style.
- Windows and Linux no longer use Ctrl+Q to quit; closing the last window
  quits, as on those platforms.

## [0.0.30]

### Move to the native app

- Moves to the native Butter Paper 0.0.26 app automatically after this update
  restarts: Butter Paper downloads the verified native package for your
  computer, installs it, removes the old Butter Paper apps and opens the new
  one. Your PDFs are not changed.
- macOS 12 stays on this version, because the native app requires macOS 13 or
  later.

## [0.0.29]

### Move to the native app

- Fixes the move to the native Butter Paper 0.0.26 app, which did not start in
  0.0.27. On first launch, Butter Paper asks to update, then downloads the
  verified native package for your computer, installs it, removes the old
  Butter Paper apps and opens the new one. Your PDFs are not changed.
- macOS 12 stays on this version, because the native app requires macOS 13 or
  later.

## [0.0.27]

### Move to the native app

- Moves existing Butter Paper and Butter Paper Beta installs to the native
  Butter Paper 0.0.26 app. On first launch, Butter Paper asks to update, then
  downloads the verified native package for your computer, installs it,
  removes the old Butter Paper apps and opens the new one. Your PDFs are not
  changed.
- macOS 12 stays on this version, because the native app requires macOS 13 or
  later.

## [0.0.26]

### Native desktop application

- Rebuilt Butter Paper as a native GPUI application for macOS, Windows, and
  Linux, with packages for both ARM64 and x64 systems.
- Preserved the core PDF editing workflow, including annotation tools,
  properties, templates, signatures, safe saving, recovery, and Electron data
  migration.

### Rendering and release delivery

- Added isolated PDF rendering workers, production PDFium preparation, and
  deterministic cross-platform package verification.
- Added signed and notarised macOS packages plus integrity-verified unsigned
  Windows and Linux packages for this first native release.
- Optically lowered the butterfly glyph within the application icon for more
  balanced platform presentation.

## [0.0.25]

### Startup performance

- Made blank and PDF launches faster by delaying non-essential updater,
  registration, template, signature, and PDF services until they are needed.
- Reused inspected PDF bytes during document opening to avoid reading the same
  file twice, while keeping PDF preparation available for direct file launches.

### Templates and verification

- Improved long template-name layout and kept the last-template preview within
  constrained windows.
- Added detailed startup timing diagnostics and expanded deterministic and
  packaged checks for blank documents, direct PDF launches, and lazy runtime
  boundaries.

## [0.0.23]

### Rendering and navigation

- Added adaptive rendering that responds to display refresh rate, available
  memory, processor capacity, render latency, and PDF.js backlog pressure.
- Improved page sharpness during normal scrolling while reducing background
  prefetch and high-quality work when the device or document is under load.
- Added direct arrow-key viewport scrolling, Page Up and Page Down scrolling,
  Home and End document navigation, and primary-modifier page navigation.

### Signatures and document controls

- Improved phone signature drawing controls and added context-menu deletion for
  individual recent signatures.
- Kept template and snapping popovers within constrained windows and removed
  obsolete blank-PDF settings compatibility code.

### Release delivery

- Reduced duplicate native release checks and artifact transfers, parallelized
  post-publication verification, and added non-publishing release simulations.
- Added an exact-commit candidate promotion simulation that verifies asset
  names, checksums, attestations, and update-feed sealing without publishing.

## [0.0.22]

### Templates and document workflow

- Added a reusable blank PDF template library with built-in and custom
  templates, PDF import, live previews, last-template reuse, and direct access
  from the document tab bar.
- Added cloud-storage source detection and opening progress for large PDFs.
  Improved safe save and Save As handling around opaque file access grants.
- Improved page thumbnails, blank-page previews, document opening feedback,
  constrained-window layout, and menu and rail controls.

### Markup tools and properties

- Added redaction placement, locked-markup handling, calibration-line feedback,
  dimension-increment snapping, and more consistent selection hit zones.
- Expanded tool properties with bundled standard annotation fonts, live text
  appearance updates, compact colour controls, persistent sortable colour
  presets, and construction-grid feedback.
- Improved annotation import and export fidelity for appearance, geometry,
  rotation, text, line endings, images, snapshots, and page content.

### Verification

- Added deterministic coverage for templates, saving, storage progress,
  calibration, colour presets, PDF round trips, phone-transfer limits, and
  packaged drag-and-drop behavior.
- Allowed explicitly isolated local macOS GUI checks while keeping updater
  replacement tests restricted to disposable GitHub Actions runners.

## [0.0.21]

- Introduced the Butter Paper brand identity with Trace Teal, Markup Coral,
  Studio Violet, Vellum, and Carbon across the repository and download page.
- Replaced the stable and beta application icons with the exact faceted origami
  butterfly geometry and channel colours derived from the master palette.
- Optically sized the transparent icon artwork to fill 80% of the canvas for
  clear native presentation on macOS, Windows, and Linux.

## [0.0.20]

### Signatures and image appearances

- Added a complete visual-signature workflow for drawing a signature, typing a
  signature with the bundled Allura face, importing a PNG or JPEG, or capturing
  a signature with a camera. Signatures remain ordinary image appearances and
  do not add certificate signing or claim cryptographic document approval.
- Added automatic paper removal, ink normalization, edge smoothing, transparent
  cropping, image-dimension limits, and isolated image decoding before a
  signature can enter the document or recent-signature store.
- Added up to five encrypted recent signatures with move-to-front reuse,
  explicit per-item deletion, clear-all handling, corruption checks, bounded
  operations, safe temporary files, and fail-closed behavior when secure system
  storage is unavailable.
- Added the end-to-end encrypted phone-transfer client and a disabled-by-default
  Cloudflare relay package with short-lived capability URLs, authenticated
  encryption, one-time payload acknowledgement, strict size and attempt limits,
  restrictive browser headers, and rate limiting. Public builds keep phone
  transfer unavailable until a reviewed HTTPS relay origin is configured.
- Added narrowly scoped macOS camera entitlement and usage descriptions. The
  runtime permission policy accepts only main-frame video from the application
  renderer and rejects microphone and unrelated permission requests.

### Markup creation and direct manipulation

- Reworked rectangle, ellipse, arc, line, polygon, polyline, pen, highlight,
  image, cloud, Cloud+, and callout placement around consistent click, drag,
  completion, cancellation, and post-placement selection behavior.
- Added stable three-point circular arc creation and direct arc hit testing,
  movement, and resizing. Added Shift-constrained circles and orthogonal segment
  placement without incorrectly constraining arc bulge points.
- Improved polygon and polyline node placement, Enter and Escape completion,
  start-node closure, screen-space cloud closure, multiline compound-markup
  growth, and native Cloud+ leader restoration.
- Added transient move and resize previews so pointer cancellation discards an
  edit and a completed drag creates only one document revision.
- Improved overlapping-markup targeting with topmost hit testing, direct handle
  interaction, double-click property opening, and selection behavior that stays
  consistent between the visible preview and committed edit.
- Added a tool cursor that combines a crosshair with the active markup glyph,
  and kept navigation cursors separate from drawing and direct manipulation.

### Snapping and tool properties

- Added acquired tracking points, horizontal and vertical tracking paths,
  virtual intersections, edge projections, PDF-content intersections, and
  precise-role priority within a viewport-pixel snap tolerance.
- Added equal-width, equal-height, equal-gap, and repeated-spacing snapping for
  new, moved, and resized annotations, with dedicated guide bars and source
  highlighting.
- Separated snapping behavior from guide visibility. Users can keep snapping
  active while hiding all guides or selected guide types, and real resize nodes
  remain visible when snapping is disabled.
- Added per-tool default property storage and reset controls. New annotations
  receive the active tool defaults without changing existing markups.
- Refined tool property panels, snap settings, confirmation controls, keyboard
  focus, and constrained-window scrolling with standard shadcn/Base UI controls.

### Blank PDFs and page controls

- Expanded blank PDF creation with A5 through A0 ordering, portrait and
  landscape controls, custom dimensions, page count, background color, and an
  exact aspect-ratio preview.
- Added grid, dot, lined, isometric, and triangle paper with configurable
  spacing and alphabetized pattern colors. Generated patterns use bounded PDF
  content and reject settings that would create excessive output.
- Improved page-scale presets, calibration interactions, thumbnail actions,
  pattern round trips, page rotations, and native image/snapshot appearance
  reuse.
- Improved thumbnail sizing for landscape and portrait pages and aligned the
  annotation overlay with capped preview geometry.

### Desktop shell and document workflow

- Added a native-height custom title bar with integrated window state,
  macOS full-screen behavior, menu-bar visibility control, and accessible
  stable and beta window identities.
- Added application zoom shortcuts, protected tab and window close shortcuts,
  macOS quit handling, document Home and End navigation, neighboring-page
  navigation, and canvas copy, paste, and select-all commands.
- Replaced blocking dirty-document prompts with anchored save and discard
  confirmations for tab closing and other local destructive actions.
- Improved toolbar, rail, tab, menu, popover, sidebar, and page-scale behavior
  at constrained sizes. Tool shortcuts remain available from non-editing
  controls without stealing keys from text fields, overlays, or system chords.
- Opened dropped PDFs in new tabs through an operating-system-backed path grant
  instead of relying on the removed renderer file-path property.
- Added macOS application registration repair that removes stale stable and beta
  registrations before registering the current installed application.

### Brand, packaging, and verification

- Replaced the quill artwork with the reviewed glass-document icon: a warm
  trace-paper slab, monochrome document content, a revision cloud, and a callout.
  Stable uses ruby-red annotation glass and beta uses violet annotation glass.
- Added canonical 1024 px light and dark artwork, reproducible Blender scene
  sources, adaptive macOS layers, and regenerated Windows ICO, macOS ICNS,
  Linux PNG, README, and download-page assets from one checked pipeline.
- Added third-party license notices for Signature Pad, Allura, QRCode, and its
  transitive QR dependency, and included the notice file in desktop packages.
- Expanded release verification for camera entitlements and usage strings,
  adaptive raster icon sources, dropped-file authorization, app registration,
  signature isolation, encrypted storage, and the disabled production relay
  boundary.
- Added broad deterministic coverage for markup placement, overlap handling,
  snapping, tool defaults, signatures, blank-paper patterns, window controls,
  menus, keyboard navigation, and packaging. The complete release gate now
  passes 995 deterministic application and relay tests.
- Windows and Linux users upgrading directly from 0.0.11 still need one manual
  installation to bootstrap authenticated updates. Later TUF-enabled releases
  continue to update automatically.

## [0.0.19]

- Made CAD View an explicit opt-in while preserving safe snapshot restoration
  when the feature is unavailable.
- Stabilized toolbar tooltip behaviour across pointer and keyboard interaction,
  including constrained popover and menu controls.
- Replaced the stable and beta icon artwork with the approved textured quill
  and faceted ink-pot mark, regenerated for macOS, Windows, Linux, and the
  download page, with dark artwork using the exact light-artwork black-to-white
  contour swap.
- Added deterministic checks for the icon geometry, channel palettes, release
  asset contract, download-page assets, Homebrew publication, and non-signing
  release boundary.

## [0.0.18]

- Redesigned the PDF workspace with clearer toolbar and rail organisation,
  resizable property panels, concise control hints, constrained menus, and
  consistent Base UI Nova controls.
- Expanded annotation workflows with improved snapping and visible snap
  markers, richer property controls, context menus, page rotation, refined
  selection and markup geometry, and stronger Cloud, Cloud+, Callout, and
  measurement behaviour.
- Added a complete blank-PDF workflow with reusable page settings and integrated
  it with document tabs, thumbnails, open, Save As, and normal PDF.js rendering.
- Removed the unused native Rust/PDFium renderer so the desktop app has one
  supported PDF.js rendering path, fewer native build requirements, and no
  dormant backend selector.
- Hardened renderer file access with owner-scoped document and Save As
  capabilities instead of renderer-supplied privileged paths.
- Added development source freshness checks, exact build provenance in the
  development window title, stale-renderer rejection, and repeatable desktop
  performance measurements for empty, one-page, and 100-page workloads.
- Replaced the stable and beta application icons with refreshed,
  channel-specific artwork across macOS, Windows, and Linux, simplifying the
  composition to one centred, faceted pen, and added a public download page
  with deterministic copy and asset checks.
- Expanded deterministic and hosted GUI coverage for the redesigned shell,
  properties, snapping, context menus, blank PDFs, page layouts, accessibility,
  constrained windows, and application provenance.

## [0.0.17]

- Standardized annotation interaction chrome across tools: hovering now shows
  faint blue geometry with pale handles, selected objects use dark blue chrome
  with solid yellow handles, and a hovered handle becomes visibly actionable.
- Added direct manipulation of unselected handles without forcing selection;
  clicking a handle still selects its object, and the first click after placing
  an annotation now deselects it instead of creating an accidental duplicate.
- Added CAD-style multi-object selection with Shift toggling, left-to-right
  contained selection, right-to-left crossing selection, freeform lasso,
  explicit add/remove zones, directional blue/green styling, operation badges,
  and cursor-following hotkey guidance.
- Simplified the annotation rails into stable Review and Draw groups while
  preserving resizing, overflow access, tooltips, accessibility, and the custom
  Butter Paper tool icons.
- Restored saved desktop window size and position safely across launches and
  display changes, while retaining the reviewed default and minimum geometry.
- Reworked cloud scallops as continuous cubic lobes with matching sampled hit
  geometry for a cleaner Bluebeam-style appearance and dependable selection.
- Expanded deterministic and hosted Electron coverage for annotation creation,
  hover and handle behavior, multi-selection geometry, window restoration,
  rail layout, keyboard accessibility, and shell overflow.

## [0.0.16]

- Replaced the experimental Butter Canvas surface with native blank PDFs that
  can be created in standard paper sizes, orientations, and page counts, then
  saved, annotated, and reopened through the normal document workflow.
- Refined the Nova desktop shell with integrated closable and reorderable
  document tabs, configurable annotation rails, streamlined tool controls, and
  safer unsaved-document handling.
- Standardized new desktop windows at 1200×800 with a 900×600 minimum while
  preserving accessible menus, popovers, dialogs, scrolling, and constrained
  layouts.
- Refreshed the renderer against the official shadcn Base UI Nova registry,
  moved typography to Geist Variable, and preserved Butter Paper's custom AEC
  and document-view icon geometry.
- Changed automatic-update defaults for new installations to weekly on the
  stable channel and daily on the beta channel. Existing saved preferences are
  preserved.
- Expanded deterministic and hosted Electron coverage for blank-PDF lifecycle,
  document tabs, shell overflow, rail behavior, update scheduling, and
  repository UI-component hygiene.

## [0.0.15]

- Added immediate, accessible in-app feedback for manual update checks,
  including checking, authenticated download progress, up-to-date,
  failure/retry, and ready-to-install states.
- Kept automatic checks quiet until an update is ready, while ensuring every
  manual check ends with visible success, no-update, or error feedback.
- Allowed the update progress window to close without cancelling its background
  download; the ready-to-install prompt still appears when that download
  completes.
- Preserved isolated stable and beta application identities and feeds. This
  stable release advances both products without converting beta installations
  into the stable app.

## [0.0.14]

- Updated Electron to the supported 43 release line while preserving macOS 12
  compatibility.
- Refreshed the development and packaging toolchain to patched releases.
- Corrected the packaged TUF dependency graph and patched its glob-matching
  dependency so delegated update metadata can be evaluated safely.
- Added package-boundary checks that execute delegated TUF path matching from
  the actual packaged application archive on macOS, Windows, and Linux.
- Updated electron-builder to use an NSIS-compatible ARM64 payload filter,
  removing the duplicated Windows executable and DLL workaround and adding
  package-size regression gates.
- Preserved isolated stable and beta application identities and updater feeds.
  Stable releases advance both feeds; beta prereleases advance only beta.
- Windows and Linux users upgrading directly from 0.0.11 still need one manual
  install to bootstrap authenticated updates. Existing 0.0.13 installations
  update automatically.

## [0.0.13]

- Added authenticated automatic updates on native Windows ARM64/x64 and Linux
  ARM64/x64 AppImages using an embedded, reviewed TUF root. Windows and Linux
  users upgrading from 0.0.11 must install 0.0.13 manually once to bootstrap
  the new updater; later releases can update automatically.
- Added fail-closed update verification for corrupt, expired, incorrectly
  signed, missing, redirected, mismatched, and path-escaping metadata, while
  preserving any newer TUF root already trusted by an installed application.
- Added native Windows install/update/restart/data-preservation/uninstall and
  Linux AppImage update/restart/data-preservation release gates on matching
  ARM64 and x64 hosts. DEB and RPM upgrades remain managed by the system
  package manager.
- Added an offline-root/three-online-key TUF signing ceremony, protected
  metadata refresh workflow, deterministic release projections, and
  independent public-feed verification.
- Windows installers and Linux packages remain unsigned in this release.
  Published SHA-256 checksums, GitHub provenance, and TUF-authenticated
  automatic-update metadata protect distribution without implying platform
  code signing.
- Added native PDF file registration and a user-controlled Set as Default PDF App command on macOS, Windows, and Linux.
- Opened PDFs delivered at startup, through macOS open-file events, or to an existing application instance.
- Made this changelog the source for GitHub release notes and the automatic updater's in-app release notes.
- Reduced packaged-app overhead by retaining only the English Electron locale, excluding source maps, and keeping renderer-only libraries out of production dependencies.
- Kept Electron E2E, packaged-app smoke, and updater GUI verification off local
  macOS desktops; these checks now run only on disposable GitHub Actions hosts.

## [0.0.11]

- Removed the unused Edit, View, and Document menus from the application menu bar.
- Moved Set Page Scale into the PDF viewer toolbar so preset, custom, and calibrated page scaling remains directly accessible.

## [0.0.10]

- Preserved the native adaptive stable and beta icons introduced for 0.0.7.
- Kept strict signed-package verification compatible with macOS asset catalogs that expose light/dark stacks without separate artwork-layer metadata.

## [0.0.9]

- Preserved the native adaptive stable and beta icons introduced for 0.0.7.
- Accepted both native-vector and explicit full-canvas Icon Composer dimensions when verifying signed macOS packages across supported Apple runners.

## [0.0.8]

- Preserved the native adaptive stable and beta icons introduced for 0.0.7.
- Accepted both explicit and implicit native Icon Composer system-background layers when verifying signed macOS packages across supported Apple runners.

## [0.0.7]

- Added native macOS Icon Composer artwork with separate light and dark stable/beta appearances that fill the complete adaptive icon canvas.
- Added distinct generated light stable/beta icon assets for Windows and Linux while preserving each platform's native package formats.
- Added deterministic icon generation and packaged-catalog verification, and moved native macOS packaging to the macOS 26 runners required by Icon Composer.

## [0.0.6]

- Canonicalized temporary macOS executable paths before detecting an updater-started replacement process.

## [0.0.5]

- Accepted the conventional standalone argument separator in the native macOS updater harness across pnpm forwarding behaviors.

## [0.0.4]

- Hardened draft release staging with numeric release IDs and exact remote size and SHA-256 verification before publication.
- Preserved hidden static update-feed files in sealed publication artifacts.
- Updated Homebrew cask rendering, auditing, installation, and cleanup for current Homebrew behavior.

## [0.0.3]

- Passed the selected stable or beta identity through every native package verifier.
- Restored the Windows ARM64 executable and Electron runtime libraries after NSIS archive extraction so the native assisted installer contains the complete packaged application.
- Expanded manual package CI to exercise both release channels at native package boundaries before tagging.

## [0.0.2]

- Corrected native release packaging for macOS OpenSSL 3 signing, canonical Linux architecture filenames, Windows ARM64 installation readiness, and slower hosted beta launches.

## [0.0.1]

- Added the first cross-platform Butter Paper desktop release for native Apple Silicon, Intel Mac, Windows ARM64/x64, and Linux ARM64/x64 packages.
- Added separate stable and beta application identities, data directories, branding, and release channels so both variants can coexist.
- Added signed and notarised macOS packages with configurable automatic update checks, dirty-document protection, channel isolation, and native N-1 verification.
- Added deterministic package, release-asset, checksum, updater, accessibility, and document-persistence coverage while preserving the custom AEC, Fit Width, Fit Page, Continuous, and Butter Canvas icons.
- Adopted the maintained shadcn/ui Base UI and Rhea component conventions for standard desktop controls.
