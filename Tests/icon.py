"""Vẽ AppIcon.icns: python3 Tests/icon.py
Icon phẳng 2 màu, PNG 4 bit bảng màu nên cả file chỉ vài KB."""
import struct, zlib

RED = (255, 59, 48)
N = 8     # số mức khử răng cưa cho mỗi viền
# Ký hiệu crop trong hệ tọa độ 0..1: hai chữ L lồng nhau
W = 0.062
BARS = [(.345, .245, .345, .655), (.345, .655, .755, .655), (.245, .345, .655, .345), (.655, .345, .655, .755)]


def in_tile(x, y, lo=.098, hi=.902, r=.18):
    if not (lo <= x <= hi and lo <= y <= hi):
        return False
    dx, dy = max(lo + r - x, x - hi + r, 0), max(lo + r - y, y - hi + r, 0)
    return dx * dx + dy * dy <= r * r


def in_glyph(x, y):
    h = W / 2
    return any(x0 - h <= x <= x1 + h and y0 - h <= y <= y1 + h for x0, y0, x1, y1 in BARS)


def png(size):
    SS = 6 if size <= 256 else 3    # lấy mẫu con mỗi chiều
    # 0..N-1: đỏ với độ đục tăng dần; N..2N-1: đỏ chuyển dần sang trắng
    rows = b""
    for j in range(size):
        line = []
        for i in range(size):
            pts = [((i + (a + .5) / SS) / size, (j + (b + .5) / SS) / size) for a in range(SS) for b in range(SS)]
            glyph = sum(in_glyph(*p) for p in pts) / len(pts)
            tile = sum(in_tile(*p) for p in pts) / len(pts)
            line.append(N + round(glyph * (N - 1)) if glyph else round(tile * (N - 1)))
        rows += b"\0" + bytes(line[k] << 4 | line[k + 1] for k in range(0, size, 2))
    palette = bytes(RED) * N + b"".join(bytes(round(c + (255 - c) * k / (N - 1)) for c in RED) for k in range(N))
    alpha = bytes(round(255 * k / (N - 1)) for k in range(N))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 4, 3, 0, 0, 0)) + chunk(b"PLTE", palette)
            + chunk(b"tRNS", alpha) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))


body = b""
for kind, size in [(b"ic11", 32), (b"ic12", 64), (b"ic07", 128), (b"ic08", 256), (b"ic09", 512), (b"ic10", 1024)]:
    data = png(size)
    body += kind + struct.pack(">I", len(data) + 8) + data
open("AppIcon.icns", "wb").write(b"icns" + struct.pack(">I", len(body) + 8) + body)
