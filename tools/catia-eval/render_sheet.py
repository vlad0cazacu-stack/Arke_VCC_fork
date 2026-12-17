"""Desenează plasele PLY exportate într-o planșă de imagini izometrice, cu umbrire simplă.

E și un prototip pentru Faza 3: aceeași idee (proiecție izometrică, umbrire după normală,
desenare din spate în față) va fi rescrisă în Rust pentru preview-ul din Arke.
"""
import json
import math
import struct
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont

OUT = "/home/claude/eval/out"
CELL = 300


def read_ply(path):
    """Citește un PLY binar little-endian: vârfuri float32 xyz, fețe ca listă uchar + int32."""
    with open(path, "rb") as f:
        header = []
        while True:
            line = f.readline().decode("ascii").strip()
            header.append(line)
            if line == "end_header":
                break
        nv = int(next(l for l in header if l.startswith("element vertex")).split()[-1])
        nf = int(next(l for l in header if l.startswith("element face")).split()[-1])
        vprops = [l.split() for l in header if l.startswith("property") and "list" not in l]
        vfmt = "<" + "".join("f" if p[1] in ("float", "float32") else "d" for p in vprops)
        vsize = struct.calcsize(vfmt)
        data = f.read(nv * vsize)
        verts = np.array(list(struct.iter_unpack(vfmt, data)))[:, :3]
        faces = []
        flist = next(l for l in header if "list" in l).split()
        cfmt = {"uchar": "B", "uint8": "B", "int": "i", "int32": "i", "uint": "I", "uint32": "I"}
        cnt_fmt, idx_fmt = "<" + cfmt[flist[2]], cfmt[flist[3]]
        for _ in range(nf):
            (n,) = struct.unpack(cnt_fmt, f.read(struct.calcsize(cnt_fmt)))
            idx = struct.unpack("<" + idx_fmt * n, f.read(struct.calcsize(idx_fmt) * n))
            for k in range(1, n - 1):
                faces.append((idx[0], idx[k], idx[k + 1]))
    return verts, np.array(faces, dtype=np.int64)


def render(verts, faces, size):
    """Proiecție izometrică, umbrire Lambert după normala feței, pictorul (spate → față)."""
    yaw, pitch = math.radians(45), math.radians(35.264)
    rz = np.array([[math.cos(yaw), -math.sin(yaw), 0], [math.sin(yaw), math.cos(yaw), 0], [0, 0, 1]])
    rx = np.array([[1, 0, 0], [0, math.cos(pitch), -math.sin(pitch)], [0, math.sin(pitch), math.cos(pitch)]])
    # Z în sus, ca în CATIA: privim dinspre +X+Y+Z.
    v = (verts - verts.mean(axis=0)) @ rz.T
    v = v @ np.array([[1, 0, 0], [0, 0, 1], [0, -1, 0]]).T @ rx.T
    tri = v[faces]
    n = np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0])
    norm = np.linalg.norm(n, axis=1)
    keep = norm > 0
    tri, n = tri[keep], n[keep] / norm[keep, None]
    light = np.array([0.3, 0.5, 0.8]) / np.linalg.norm([0.3, 0.5, 0.8])
    shade = 0.25 + 0.75 * np.abs(n @ light)
    xy = tri[:, :, :2]
    lo, hi = xy.reshape(-1, 2).min(0), xy.reshape(-1, 2).max(0)
    scale = (size * 0.86) / max(hi - lo)
    xy = (xy - (lo + hi) / 2) * scale + size / 2
    xy[:, :, 1] = size - xy[:, :, 1]
    order = np.argsort(tri[:, :, 2].mean(axis=1))
    img = Image.new("RGB", (size, size), (246, 246, 243))
    d = ImageDraw.Draw(img)
    for i in order:
        c = int(255 * shade[i])
        d.polygon([tuple(p) for p in xy[i]], fill=(int(c * 0.55), int(c * 0.68), int(c * 0.82)))
    return img


def main():
    rows = json.load(open("/home/claude/eval/results.json"))
    ok = [r for r in rows if r.get("faces", 0) >= 40]
    ok.sort(key=lambda r: r["faces"])
    pick = [ok[int(i * (len(ok) - 1) / 11)] for i in range(12)]
    sheet = Image.new("RGB", (CELL * 4, (CELL + 22) * 3), "white")
    font = ImageFont.load_default()
    for k, r in enumerate(pick):
        verts, faces = read_ply(f"{OUT}/{r['file']}.ply")
        img = render(verts, faces, CELL)
        x, y = (k % 4) * CELL, (k // 4) * (CELL + 22)
        sheet.paste(img, (x, y))
        label = f"{r['file'][:8]}  {r['faces']} tri  {r['export_s'] * 1000:.0f} ms"
        ImageDraw.Draw(sheet).text((x + 6, y + CELL + 4), label, fill="black", font=font)
    sheet.save("/home/claude/eval/planșa.png")
    print("ok")


if __name__ == "__main__":
    sys.exit(main())
