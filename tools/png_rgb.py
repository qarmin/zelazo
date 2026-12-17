"""The pixels of a PNG as RGB bytes without Pillow or ImageMagick: 8-bit RGB or RGBA, not interlaced, which is what
zelazo writes (screenshots, goldens). Enough for the end-to-end scripts on a machine with nothing but Python.
"""

import struct
import zlib

SIGNATURE = b"\x89PNG\r\n\x1a\n"
CHANNELS = {2: 3, 6: 4}


def _paeth(a: int, b: int, c: int) -> int:
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    return b if pb <= pc else c


def _unfilter(kind: int, line: bytearray, previous: bytes | bytearray, step: int) -> None:
    if kind == 1:
        for i in range(step, len(line)):
            line[i] = (line[i] + line[i - step]) & 0xFF
    elif kind == 2:  # noqa: PLR2004 - PNG filter types are numbered by the format
        for i in range(len(line)):
            line[i] = (line[i] + previous[i]) & 0xFF
    elif kind == 3:  # noqa: PLR2004
        for i in range(len(line)):
            left = line[i - step] if i >= step else 0
            line[i] = (line[i] + ((left + previous[i]) >> 1)) & 0xFF
    elif kind == 4:  # noqa: PLR2004
        for i in range(len(line)):
            left = line[i - step] if i >= step else 0
            corner = previous[i - step] if i >= step else 0
            line[i] = (line[i] + _paeth(left, previous[i], corner)) & 0xFF


def decode_rgb(data: bytes) -> tuple[int, int, bytes]:
    """Width, height and the pixels as RGB, rows from the top; alpha is dropped."""
    if not data.startswith(SIGNATURE):
        message = "not a PNG"
        raise ValueError(message)
    position, chunks, header = len(SIGNATURE), [], b""
    while position < len(data):
        (length,) = struct.unpack(">I", data[position : position + 4])
        kind = data[position + 4 : position + 8]
        body = data[position + 8 : position + 8 + length]
        if kind == b"IHDR":
            header = body
        elif kind == b"IDAT":
            chunks.append(body)
        position += 12 + length
    width, height, depth, color, _, _, interlace = struct.unpack(">IIBBBBB", header)
    if depth != 8 or color not in CHANNELS or interlace:  # noqa: PLR2004 - 8 bits per channel
        message = f"only 8-bit RGB or RGBA PNGs without interlacing (depth {depth}, color type {color})"
        raise ValueError(message)
    step = CHANNELS[color]
    stride = width * step
    raw = zlib.decompress(b"".join(chunks))
    previous = bytearray(stride)
    rgb = bytearray(width * height * 3)
    for row in range(height):
        start = row * (stride + 1)
        line = bytearray(raw[start + 1 : start + 1 + stride])
        _unfilter(raw[start], line, previous, step)
        out = row * width * 3
        rgb[out : out + width * 3 : 3] = line[0::step]
        rgb[out + 1 : out + width * 3 : 3] = line[1::step]
        rgb[out + 2 : out + width * 3 : 3] = line[2::step]
        previous = line
    return width, height, bytes(rgb)
