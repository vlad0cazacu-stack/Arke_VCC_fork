"""Randare cu z-buffer (pixel cu pixel), ca să elimin artefactele desenării „de la spate la față”.

Prototip pentru rasterizatorul din Faza 3: pentru fiecare triunghi, pentru fiecare pixel din
interiorul lui, păstrăm culoarea doar dacă e mai aproape de privitor decât ce era deja acolo.
"""
import math
import sys

import numpy as np
from PIL import Image

sys.path.insert(0, "/home/claude/eval")
from render_sheet import read_ply  # noqa: E402


def render_z(verts, faces, size=420):
    yaw, pitch = math.radians(45), math.radians(35.264)
    rz = np.array([[math.cos(yaw), -math.sin(yaw), 0], [math.sin(yaw), math.cos(yaw), 0], [0, 0, 1]])
    rx = np.array([[1, 0, 0], [0, math.cos(pitch), -math.sin(pitch)], [0, math.sin(pitch), math.cos(pitch)]])
    v = (verts - verts.mean(axis=0)) @ rz.T
    v = v @ np.array([[1, 0, 0], [0, 0, 1], [0, -1, 0]]).T @ rx.T
    lo, hi = v[:, :2].min(0), v[:, :2].max(0)
    s = size * 0.86 / max(hi - lo)
    px = (v[:, :2] - (lo + hi) / 2) * s + size / 2
    px[:, 1] = size - px[:, 1]
    depth = v[:, 2]
    zbuf = np.full((size, size), -np.inf)
    img = np.zeros((size, size, 3), np.uint8)
    img[:] = (246, 246, 243)
    light = np.array([0.3, 0.5, 0.8]) / np.linalg.norm([0.3, 0.5, 0.8])
    for a, b, c in faces:
        n = np.cross(v[b] - v[a], v[c] - v[a])
        ln = np.linalg.norm(n)
        if ln == 0:
            continue
        sh = 0.25 + 0.75 * abs(n @ light) / ln
        col = np.array([0.55, 0.68, 0.82]) * 255 * sh
        P = px[[a, b, c]]
        x0, y0 = np.floor(P.min(0)).astype(int).clip(0, size - 1)
        x1, y1 = np.ceil(P.max(0)).astype(int).clip(0, size - 1)
        if x1 < x0 or y1 < y0:
            continue
        xs, ys = np.meshgrid(np.arange(x0, x1 + 1) + 0.5, np.arange(y0, y1 + 1) + 0.5)
        (ax, ay), (bx, by), (cx, cy) = P
        den = (by - cy) * (ax - cx) + (cx - bx) * (ay - cy)
        if abs(den) < 1e-12:
            continue
        w0 = ((by - cy) * (xs - cx) + (cx - bx) * (ys - cy)) / den
        w1 = ((cy - ay) * (xs - cx) + (ax - cx) * (ys - cy)) / den
        w2 = 1 - w0 - w1
        inside = (w0 >= -1e-6) & (w1 >= -1e-6) & (w2 >= -1e-6)
        z = w0 * depth[a] + w1 * depth[b] + w2 * depth[c]
        sub = zbuf[y0:y1 + 1, x0:x1 + 1]
        win = inside & (z > sub)
        sub[win] = z[win]
        img[y0:y1 + 1, x0:x1 + 1][win] = col
    return Image.fromarray(img)


if __name__ == "__main__":
    verts, faces = read_ply(sys.argv[1])
    render_z(verts, faces).save(sys.argv[2])
