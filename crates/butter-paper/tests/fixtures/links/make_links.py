#!/usr/bin/env python3
"""Writes links.pdf: three Letter pages whose page 1 links to places on
pages 2 and 3. Run it from any folder: python3 make_links.py OUT.pdf"""

import sys

PAGE = (612, 792)


def text(lines):
    """A content stream: (x, baseline, size, text) lines in Helvetica."""
    out = []
    for x, y, size, line in lines:
        line = line.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")
        out.append(f"BT /F1 {size} Tf {x} {y} Td ({line}) Tj ET")
    return "\n".join(out).encode("latin-1")


def page_one():
    return text(
        [
            (72, 720, 18, "Link fixture"),
            (72, 690, 11, "Each line below links to a place later in this document."),
            (72, 640, 11, "[1] Explicit XYZ destination near the bottom of page 3"),
            (72, 610, 11, "[2] Named destination ref-two at the bottom of page 3"),
            (72, 580, 11, "Section 2: a FitH destination on page 2"),
            (72, 550, 11, "Page 2: a Fit destination, the page only"),
        ]
    )


def page_two():
    lines = [(72, y, 11, f"Page 2 body text, line {n}.") for n, y in enumerate(range(740, 520, -20), 1)]
    lines.append((72, 488, 14, "Section 2"))
    lines += [(72, y, 11, f"Section 2 body text, line {n}.") for n, y in enumerate(range(460, 60, -20), 1)]
    return text(lines)


def page_three():
    lines = [(72, y, 11, f"Page 3 body text, line {n}.") for n, y in enumerate(range(740, 130, -20), 1)]
    lines += [
        (72, 110, 12, "References"),
        (72, 86, 11, "[1] A. Author. An explicit destination reference. 2026."),
        (72, 62, 11, "[2] B. Author. A named destination reference. 2026."),
    ]
    return text(lines)


def main(out_path):
    objects = {}
    # 1 catalog, 2 pages, 3 font, 4-6 pages, 7-9 contents, 10-13 links,
    # 14 names, 15 dests tree.
    contents = [page_one(), page_two(), page_three()]
    page_ids = [4, 5, 6]
    links = [
        ([72, 636, 400, 652], "/Dest [6 0 R /XYZ 72 98 null]"),
        ([72, 606, 400, 622], "/A << /S /GoTo /D (ref-two) >>"),
        ([72, 576, 400, 592], "/Dest [5 0 R /FitH 504]"),
        ([72, 546, 400, 562], "/Dest [5 0 R /Fit]"),
    ]
    objects[1] = b"<< /Type /Catalog /Pages 2 0 R /Names 14 0 R >>"
    objects[2] = b"<< /Type /Pages /Kids [4 0 R 5 0 R 6 0 R] /Count 3 >>"
    objects[3] = b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
    for index, page_id in enumerate(page_ids):
        annots = " /Annots [10 0 R 11 0 R 12 0 R 13 0 R]" if index == 0 else ""
        objects[page_id] = (
            f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE[0]} {PAGE[1]}] "
            f"/Resources << /Font << /F1 3 0 R >> >> /Contents {7 + index} 0 R{annots} >>"
        ).encode()
        stream = contents[index]
        objects[7 + index] = b"<< /Length %d >>\nstream\n" % len(stream) + stream + b"\nendstream"
    for index, (rect, target) in enumerate(links):
        rect = " ".join(str(value) for value in rect)
        objects[10 + index] = (
            f"<< /Type /Annot /Subtype /Link /Rect [{rect}] /Border [0 0 0] {target} >>"
        ).encode()
    objects[14] = b"<< /Dests 15 0 R >>"
    objects[15] = b"<< /Names [(ref-two) [6 0 R /XYZ 72 74 0]] >>"

    out = bytearray(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n")
    offsets = {}
    for number in sorted(objects):
        offsets[number] = len(out)
        out += b"%d 0 obj\n" % number + objects[number] + b"\nendobj\n"
    xref = len(out)
    count = max(objects) + 1
    out += b"xref\n0 %d\n0000000000 65535 f \n" % count
    for number in range(1, count):
        out += b"%010d 00000 n \n" % offsets[number]
    out += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (count, xref)
    with open(out_path, "wb") as file:
        file.write(out)


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "links.pdf")
