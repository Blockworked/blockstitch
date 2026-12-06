#!/usr/bin/env python3
"""Compares a QML capture with a GPUI capture of the same scene.

Usage: compare.py <qml.png> <gpui.png> <out-prefix> [scene.json]

Prints a JSON line of metrics and writes <out-prefix>-side.png (QML | GPUI |
difference) and, with the scene dump, per-kind metrics: pixels inside text
boxes, inside block outlines, and everything else.
"""
import json
import sys

import numpy as np
from PIL import Image, ImageDraw


def load(path):
    return np.asarray(Image.open(path).convert("RGB")).astype(np.int16)


def ssim(a, b):
    """Mean SSIM of luma over 8x8 windows (no scipy needed)."""
    def luma(x):
        return x[..., 0] * 0.299 + x[..., 1] * 0.587 + x[..., 2] * 0.114
    a, b = luma(a.astype(np.float64)), luma(b.astype(np.float64))
    h, w = (a.shape[0] // 8) * 8, (a.shape[1] // 8) * 8
    a = a[:h, :w].reshape(h // 8, 8, w // 8, 8).swapaxes(1, 2).reshape(-1, 64)
    b = b[:h, :w].reshape(h // 8, 8, w // 8, 8).swapaxes(1, 2).reshape(-1, 64)
    ma, mb = a.mean(1), b.mean(1)
    va, vb = a.var(1), b.var(1)
    cov = ((a - ma[:, None]) * (b - mb[:, None])).mean(1)
    c1, c2 = (0.01 * 255) ** 2, (0.03 * 255) ** 2
    s = ((2 * ma * mb + c1) * (2 * cov + c2)) / ((ma ** 2 + mb ** 2 + c1) * (va + vb + c2))
    return float(s.mean())


def metrics(a, b, mask=None):
    d = np.abs(a - b).max(axis=2)
    if mask is not None:
        d = d[mask]
    if d.size == 0:
        return None
    return {
        "pixels": int(d.size),
        "mean": round(float(d.mean()), 3),
        "over16": round(float((d > 16).mean() * 100), 3),
        "over64": round(float((d > 64).mean() * 100), 3),
        "max": int(d.max()),
    }


def main():
    qml, gpui, out = sys.argv[1:4]
    a, b = load(qml), load(gpui)
    if a.shape != b.shape:
        h, w = min(a.shape[0], b.shape[0]), min(a.shape[1], b.shape[1])
        a, b = a[:h, :w], b[:h, :w]
    result = {"all": metrics(a, b), "ssim": round(ssim(a, b), 4)}
    if len(sys.argv) > 4:
        scene = json.load(open(sys.argv[4]))
        k = a.shape[1] / scene["width"]
        masks = {name: np.zeros(a.shape[:2], bool) for name in ("text", "blocks", "icons")}
        for item in scene["items"]:
            name = {"text": "text", "path": "blocks", "icon": "icons"}.get(item["kind"])
            if not name or "w" not in item and "svg" not in item:
                continue
            x, y = item["x"], item["y"]
            w, h = item.get("w", 0), item.get("h", 0)
            x0, y0 = max(0, int(x * k) - 1), max(0, int(y * k) - 1)
            x1, y1 = int((x + w) * k) + 2, int((y + h) * k) + 2
            masks[name][y0:y1, x0:x1] = True
        masks["blocks"] &= ~masks["text"] & ~masks["icons"]
        rest = ~(masks["text"] | masks["blocks"] | masks["icons"])
        for name, mask in list(masks.items()) + [("rest", rest)]:
            result[name] = metrics(a, b, mask)
    d = np.abs(a - b).max(axis=2)
    heat = np.zeros(a.shape, np.uint8)
    heat[..., 0] = np.clip(d * 4, 0, 255)
    heat[..., 1] = np.clip(d * 4 - 255, 0, 255)
    side = np.concatenate([a.astype(np.uint8), b.astype(np.uint8), heat], axis=1)
    img = Image.fromarray(side)
    draw = ImageDraw.Draw(img)
    for i, label in enumerate(("QML", "GPUI", "difference x4")):
        draw.text((i * a.shape[1] + 8, a.shape[0] - 18), label, fill=(255, 255, 0))
    img.save(out + "-side.png")
    print(json.dumps(result))


if __name__ == "__main__":
    main()
