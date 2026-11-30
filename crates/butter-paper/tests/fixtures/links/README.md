# Internal link fixture

`links.pdf` is the output of `make_links.py` (`python3 make_links.py
links.pdf`), for `tests/link_navigation.rs`. It has three Letter pages in
Helvetica, with four links on page 1:

- `[1]`: `/Dest [page 3 /XYZ 72 98 null]`, the reference line near the
  bottom of page 3 (baseline 86).
- `[2]`: a `GoTo` action to the named destination `ref-two` (in the
  catalog's `/Names /Dests` tree), `[page 3 /XYZ 72 74 0]`, the last line of
  page 3 (baseline 62).
- `Section 2`: `/Dest [page 2 /FitH 504]`, the heading at baseline 488.
- `Page 2`: `/Dest [page 2 /Fit]`, the page only.

Regenerate the file only to add coverage; the tests assert on these places.
