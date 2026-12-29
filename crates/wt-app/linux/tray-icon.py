#!/usr/bin/env python3
"""Draws stremiowt-rs.svg again as the tray's pixels, after a change to it: ARGB, as D-Bus wants them."""

from pathlib import Path

import gi

gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf  # noqa: E402

here = Path(__file__).parent
for size in (24, 48):
    image = GdkPixbuf.Pixbuf.new_from_file_at_size(str(here / "stremiowt-rs.svg"), size, size)
    data, stride = image.get_pixels(), image.get_rowstride()
    argb = bytearray()
    for y in range(size):
        for x in range(size):
            r, g, b, a = data[y * stride + 4 * x : y * stride + 4 * x + 4]
            argb += bytes((a, r, g, b))
    (here / f"tray-{size}.argb").write_bytes(argb)
