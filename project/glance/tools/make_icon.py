"""Generate assets/glance.ico and assets/icon-32.png (no third-party deps).

The mark mirrors the design: an accent-coloured rounded square
(oklch(0.5 0.15 250) ~ #2f62c4) with a lighter inner "lens" square.
Run:  python3 tools/make_icon.py
"""
import os, struct, zlib

ACCENT = (0x2F, 0x62, 0xC4)
INNER = (0xDC, 0xE7, 0xFB)
HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "assets")


def rr_alpha(x, y, x0, y0, x1, y1, r):
    """Coverage of pixel (x,y) inside a rounded rect, 4x4 supersampled."""
    hit = 0
    for sy in range(4):
        for sx in range(4):
            px, py = x + (sx + 0.5) / 4, y + (sy + 0.5) / 4
            if px < x0 or px > x1 or py < y0 or py > y1:
                continue
            cx = min(max(px, x0 + r), x1 - r)
            cy = min(max(py, y0 + r), y1 - r)
            if (px - cx) ** 2 + (py - cy) ** 2 <= r * r:
                hit += 1
    return hit / 16


def render(n):
    px = []
    m = n * 0.06
    for y in range(n):
        row = []
        for x in range(n):
            a = rr_alpha(x, y, m, m, n - m, n - m, n * 0.22)
            i = rr_alpha(x, y, n * 0.30, n * 0.30, n * 0.70, n * 0.70, n * 0.09)
            c = tuple(round(ACCENT[k] * (1 - i) + INNER[k] * i) for k in range(3))
            row.append(c + (round(255 * a),))
        px.append(row)
    return px


def png(px):
    n = len(px)
    raw = b"".join(b"\x00" + bytes(v for p in row for v in p) for row in px)
    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", n, n, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def main():
    os.makedirs(OUT, exist_ok=True)
    sizes = [16, 24, 32, 48, 64, 256]
    imgs = {s: png(render(s)) for s in sizes}
    with open(os.path.join(OUT, "icon-32.png"), "wb") as f:
        f.write(imgs[32])
    head = struct.pack("<HHH", 0, 1, len(sizes))
    off = 6 + 16 * len(sizes)
    dirs, data = b"", b""
    for s in sizes:
        d = imgs[s]
        dirs += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(d), off + len(data))
        data += d
    with open(os.path.join(OUT, "glance.ico"), "wb") as f:
        f.write(head + dirs + data)


if __name__ == "__main__":
    main()
