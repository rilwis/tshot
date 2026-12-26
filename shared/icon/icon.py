"""Vẽ AppIcon.icns: python3 shared/icon/icon.py
Icon phẳng 2 màu, PNG 4 bit bảng màu nên cả file chỉ vài KB."""
import math, struct, zlib

RED = (255, 59, 48)
N = 8     # số mức khử răng cưa cho mỗi viền
# Ký hiệu crop trong hệ tọa độ 0..1: hai chữ L lồng nhau
W = 0.062
BARS = [(.345, .245, .345, .655), (.345, .655, .755, .655), (.245, .345, .655, .345), (.655, .345, .655, .755)]


def cover(d, size):    # khoảng cách tới viền (âm = bên trong) -> độ phủ 0..1 của pixel
    return min(max(.5 - d * size, 0), 1)


def tile(x, y, half=.402, r=.18):
    dx, dy = abs(x - .5) - half + r, abs(y - .5) - half + r
    return math.hypot(max(dx, 0), max(dy, 0)) + min(max(dx, dy), 0) - r


def glyph(x, y):
    return min(max(x0 - x, x - x1, y0 - y, y - y1) for x0, y0, x1, y1 in BARS) - W / 2


def png(size):
    # 0..N-1: đỏ với độ đục tăng dần; N..2N-1: đỏ chuyển dần sang trắng
    rows = b""
    for j in range(size):
        line = []
        for i in range(size):
            x, y = (i + .5) / size, (j + .5) / size
            g = cover(glyph(x, y), size)
            line.append(N + round(g * (N - 1)) if g else round(cover(tile(x, y), size) * (N - 1)))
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
open("mac/Resources/AppIcon.icns", "wb").write(b"icns" + struct.pack(">I", len(body) + 8) + body)
