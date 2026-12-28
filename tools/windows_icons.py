"""The icon, the manifest and the version information of a Windows executable (`zelazo-build`) as Windows itself reads them, and the
icons a window has: the small one of the title bar and the big one of the taskbar and Alt+Tab.
"""

import ctypes
import struct
from ctypes import wintypes

import win32
from live import fail

WM_GETICON = 0x7F
ICON_SMALL, ICON_BIG = 0, 1
SIDES = {"title bar": (ICON_SMALL, 16), "taskbar": (ICON_BIG, 32)}
DEFAULT_DPI = 96
BITMAP_HEADER = 40
PNG_MAGIC = b"\x89PNG"
RT_ICON, RT_GROUP_ICON, RT_MANIFEST = 3, 14, 24
ICON_GROUP_ID = MANIFEST_ID = 1
GROUP_HEADER, GROUP_ENTRY = 6, 14
LOAD_LIBRARY_AS_DATAFILE = 2
MANIFEST_SETTINGS = (b"longPathAware", b"activeCodePage")

shell32 = win32.library("shell32")
version = win32.library("version")
kernel32 = win32.library("kernel32")
kernel32.LoadLibraryExW.restype = ctypes.c_void_p
kernel32.LoadLibraryExW.argtypes = (wintypes.LPCWSTR, ctypes.c_void_p, wintypes.DWORD)
kernel32.FreeLibrary.argtypes = (ctypes.c_void_p,)
kernel32.FindResourceW.restype = ctypes.c_void_p
kernel32.FindResourceW.argtypes = (ctypes.c_void_p,) * 3
kernel32.LoadResource.restype = ctypes.c_void_p
kernel32.LoadResource.argtypes = (ctypes.c_void_p,) * 2
kernel32.LockResource.restype = ctypes.c_void_p
kernel32.LockResource.argtypes = (ctypes.c_void_p,)
kernel32.SizeofResource.argtypes = (ctypes.c_void_p,) * 2
win32.user32.SendMessageW.restype = ctypes.c_ssize_t
win32.user32.GetIconInfo.argtypes = (ctypes.c_void_p, ctypes.c_void_p)


class IconInfo(ctypes.Structure):
    _fields_ = (
        ("fIcon", wintypes.BOOL),
        ("xHotspot", wintypes.DWORD),
        ("yHotspot", wintypes.DWORD),
        ("hbmMask", ctypes.c_void_p),
        ("hbmColor", ctypes.c_void_p),
    )


def executable_has(binary: str, description: str) -> None:
    if shell32.ExtractIconExW(binary, -1, None, None, 0) != 1:
        fail(f"{binary} has no icon Explorer could show")
    size = version.GetFileVersionInfoSizeW(binary, None)
    buffer = ctypes.create_string_buffer(size)
    value, length = ctypes.c_wchar_p(), wintypes.UINT()
    found = (
        size
        and version.GetFileVersionInfoW(binary, 0, size, buffer)
        and version.VerQueryValueW(
            buffer, r"\StringFileInfo\040904B0\FileDescription", ctypes.byref(value), ctypes.byref(length)
        )
    )
    if not found or value.value != description:
        fail(f"{binary} is described as {value.value!r}, not {description!r}")
    manifest = resources(binary, [(MANIFEST_ID, RT_MANIFEST)])[0]
    missing = [setting for setting in MANIFEST_SETTINGS if setting not in manifest]
    if missing:
        fail(f"the manifest of {binary} lacks {missing}")
    print(f"ok     executable: an icon, a manifest and the description {description!r}")


def resources(binary: str, wanted: list[tuple[int, int]]) -> list[bytes]:
    """The resources of these ids and types, as stored; an absent one is empty."""
    module = kernel32.LoadLibraryExW(binary, None, LOAD_LIBRARY_AS_DATAFILE)
    if not module:
        fail(f"{binary} cannot be opened (error {win32.last_error()})")
    found = []
    try:
        for identifier, kind in wanted:
            resource = kernel32.FindResourceW(module, identifier, kind)
            if not resource:
                found.append(b"")
                continue
            data = kernel32.LockResource(kernel32.LoadResource(module, resource))
            found.append(ctypes.string_at(data, kernel32.SizeofResource(module, resource)))
    finally:
        kernel32.FreeLibrary(module)
    return found


def window_shows(window: win32.Window, binary: str) -> None:
    """At a scale whose sizes the executable has, the window must hold those very pictures, not ones Windows stretched."""
    stored = bitmaps(binary)
    for place, (which, side_at_100) in SIDES.items():
        handle = win32.user32.SendMessageW(window.hwnd, WM_GETICON, which, 0)
        if not handle:
            fail(f"the window has no icon for the {place}")
        side = round(side_at_100 * window.dpi() / DEFAULT_DPI)
        shown_side, pixels = icon_pixels(handle)
        if shown_side != side:
            fail(f"the icon of the {place} is {shown_side} pixels wide, not {side}")
        if side in stored and visible(pixels) != visible(stored[side]):
            fail(f"the icon of the {place} is not the picture of {side} pixels in {binary}")
    print("ok     icons: the title bar and the taskbar show the pictures of the executable")


def visible(bgra: bytes) -> list[bytes]:
    """Pixels without the color of the fully transparent ones, which Windows does not keep."""
    return [bgra[i : i + 4] if bgra[i + 3] else b"" for i in range(0, len(bgra), 4)]


def icon_pixels(handle: int) -> tuple[int, bytes]:
    info = IconInfo()
    if not win32.user32.GetIconInfo(handle, ctypes.byref(info)):
        fail(f"GetIconInfo failed (error {win32.last_error()})")
    screen = win32.user32.GetDC(None)
    try:
        header = win32.BitmapInfoHeader(ctypes.sizeof(win32.BitmapInfoHeader))
        color = ctypes.c_void_p(info.hbmColor)
        win32.gdi32.GetDIBits(screen, color, 0, 0, None, ctypes.byref(header), 0)
        side = header.biWidth
        header = win32.BitmapInfoHeader(ctypes.sizeof(win32.BitmapInfoHeader), side, -side, 1, 32, 0, 0, 0, 0, 0, 0)
        buffer = ctypes.create_string_buffer(side * side * 4)
        win32.gdi32.GetDIBits(screen, color, 0, side, buffer, ctypes.byref(header), 0)
    finally:
        win32.user32.ReleaseDC(None, screen)
        win32.gdi32.DeleteObject(ctypes.c_void_p(info.hbmColor))
        win32.gdi32.DeleteObject(ctypes.c_void_p(info.hbmMask))
    return side, buffer.raw


def bitmaps(binary: str) -> dict[int, bytes]:
    """The pictures of the executable's icon stored as bitmaps, by their side: BGRA from the top row down."""
    group = resources(binary, [(ICON_GROUP_ID, RT_GROUP_ICON)])[0]
    starts = range(GROUP_HEADER, len(group), GROUP_ENTRY)
    ids = [struct.unpack_from("<H", group, start + GROUP_ENTRY - 2)[0] for start in starts]
    pictures = {}
    for start, picture in zip(starts, resources(binary, [(identifier, RT_ICON) for identifier in ids]), strict=True):
        if picture.startswith(PNG_MAGIC):
            continue
        side = group[start]
        row = side * 4
        rows = [picture[BITMAP_HEADER + y * row : BITMAP_HEADER + (y + 1) * row] for y in range(side)]
        pictures[side] = b"".join(reversed(rows))
    return pictures
