#!/usr/bin/env python3
"""Draws ../linux/stremiowt-rs.svg as stremiowt-rs.ico, after a change to it: for the program's file and for the tray."""

from pathlib import Path
from struct import pack

import gi

gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf  # noqa: E402

here = Path(__file__).parent


def draw(size):
    return GdkPixbuf.Pixbuf.new_from_file_at_size(str(here / "../linux/stremiowt-rs.svg"), size, size)


def bitmap(size):
    """Not PNG: not every part of Windows reads that in the small sizes."""
    image = draw(size)
    data, stride = image.get_pixels(), image.get_rowstride()
    bgra = bytearray()
    for y in reversed(range(size)):
        for x in range(size):
            r, g, b, a = data[y * stride + 4 * x : y * stride + 4 * x + 4]
            bgra += bytes((b, g, r, a))
    # After the colours comes one bit per pixel, in rows of whole words, from before there was an alpha channel.
    mask = bytes((size + 31) // 32 * 4 * size)
    # The height is that of the two together.
    header = pack("<IiiHHIIiiII", 40, size, 2 * size, 1, 32, 0, len(bgra) + len(mask), 0, 0, 0, 0)
    return header + bgra + mask


images = [(size, bitmap(size)) for size in (16, 20, 24, 32, 40, 48, 64)]
images.append((256, draw(256).save_to_bufferv("png", [], [])[1]))
start = 6 + 16 * len(images)
entries = b""
for size, image in images:
    # 0 is how 256 is written in one byte.
    entries += pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(image), start)
    start += len(image)
file = pack("<HHH", 0, 1, len(images)) + entries + b"".join(image for _, image in images)
(here / "stremiowt-rs.ico").write_bytes(file)
