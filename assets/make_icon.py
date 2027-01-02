# -*- coding: utf-8 -*-
"""生成「视频库」应用图标 assets/app.ico（多尺寸 PNG 打包进 ICO）。

用法：python assets/make_icon.py   （需要 numpy + Pillow）
生成后直接 cargo build / go build 即可，资源会由 build.rs（Rust）或 rsrc_windows_amd64.syso（Go）嵌入 exe。
设计：品牌橙→珊瑚粉渐变圆角方块 + 高光/内描边/投影 + 深色圆角播放三角，
与应用内 logo（橙粉渐变 + 深色 play）保持一致，但做了立体光泽与细节打磨。
"""
import os, struct, io
import numpy as np
from PIL import Image

WORK = os.path.dirname(os.path.abspath(__file__))
OUT = WORK
os.makedirs(OUT, exist_ok=True)

def hexc(s):
    s = s.lstrip("#")
    return np.array([int(s[i:i+2], 16) / 255.0 for i in (0, 2, 4)], dtype=np.float32)

ACCENT_A = hexc("#FFA24F")   # 左上暖橙
ACCENT_B = hexc("#FF6E4E")   # 中段珊瑚橙
ACCENT_C = hexc("#F93A70")   # 右下玫红
INK_TOP  = hexc("#2B1208")   # 三角顶部
INK_BOT  = hexc("#170802")   # 三角底部


def smoothstep(e0, e1, x):
    t = np.clip((x - e0) / (e1 - e0 + 1e-12), 0.0, 1.0)
    return t * t * (3 - 2 * t)


def fft_blur(a, sigma_px):
    """高斯模糊（FFT 实现，精度好、与尺寸无关）。"""
    if sigma_px <= 0:
        return a
    pad = int(np.ceil(sigma_px * 3.2))
    h, w = a.shape
    H, W = h + 2 * pad, w + 2 * pad
    ap = np.zeros((H, W), dtype=np.float32)
    ap[pad:pad + h, pad:pad + w] = a
    fy = np.fft.fftfreq(H)[:, None]
    fx = np.fft.rfftfreq(W)[None, :]
    g = np.exp(-2.0 * (np.pi * sigma_px) ** 2 * (fx * fx + fy * fy)).astype(np.float32)
    out = np.fft.irfft2(np.fft.rfft2(ap) * g, s=(H, W)).astype(np.float32)
    return out[pad:pad + h, pad:pad + w]


def render(S, small=False):
    """在 SxS 画布上渲染图标（返回 float RGBA，未预乘 alpha 的 straight alpha）。"""
    px = 1.0 / S
    lin = (np.arange(S, dtype=np.float32) + 0.5) / S
    X, Y = np.meshgrid(lin, lin)

    # 视觉参数（small=True 用于 <=48px，小尺寸加粗主体、减弱装饰）
    m = 0.062 if not small else 0.045
    hx = 0.5 - m                      # 方形半边长
    rad = 0.208 if not small else 0.212
    cx, cy = 0.5, 0.5

    # ---------- 罩形 SDF ----------
    qx = np.abs(X - cx) - (hx - rad)
    qy = np.abs(Y - cy) - (hx - rad)
    sdf = np.sqrt(np.maximum(qx, 0) ** 2 + np.maximum(qy, 0) ** 2) + np.minimum(np.maximum(qx, qy), 0) - rad
    cov = np.clip(0.5 - sdf / px, 0.0, 1.0)
    inside = cov

    # ---------- 背景渐变 ----------
    t = np.clip((X * 0.52 + Y * 0.48 - 0.06) / 0.88, 0, 1)
    c = np.zeros((S, S, 3), dtype=np.float32)
    lo = t < 0.5
    tt = (t / 0.5)[..., None]
    c[lo] = (ACCENT_A * (1 - tt) + ACCENT_B * tt)[lo]
    tt = ((t - 0.5) / 0.5)[..., None]
    c[~lo] = (ACCENT_B * (1 - tt) + ACCENT_C * tt)[~lo]

    # 左上暖白高光（径向）
    d = np.sqrt((X - 0.24) ** 2 + (Y - 0.12) ** 2)
    glow = np.exp(-(d / 0.50) ** 2) * (0.22 if not small else 0.16)
    c = c + (1.0 - c) * glow[..., None] * np.array([1.0, 0.93, 0.80], dtype=np.float32)

    # 右下压深（增加体积感）
    d2 = np.sqrt((X - 1.02) ** 2 + (Y - 1.04) ** 2)
    deep = smoothstep(0.70, 0.0, d2) * (0.30 if not small else 0.20)
    c = c * (1 - deep[..., None]) + hexc("#D62E69") * deep[..., None]

    # 顶部玻璃光泽：斜向柔和亮带
    if not small:
        band = smoothstep(0.34, 0.0, Y) * smoothstep(0.02, 0.34, Y) * 0.0
    # 斜向高光弧（左上角弧形反光）
    diag = (X * 0.62 + Y * 0.38)
    sheen = np.exp(-((diag - 0.30) / 0.17) ** 2) * np.exp(-((X - 0.30) ** 2 + (Y - 0.24) ** 2) / 0.55 ** 2)
    sheen = sheen * (0.10 if not small else 0.05)
    c = c + (1.0 - c) * sheen[..., None] * 0.92

    # ---------- 圆形/方形边缘明暗（内描边、底部内阴影） ----------
    edge_w = 0.020 if not small else 0.028
    band_in = np.clip(1.0 - (-sdf) / edge_w, 0, 1) * (sdf <= 0)   # 0(边缘)→1(内部)
    band_in = band_in ** 2.2
    # 顶部亮边强、底部弱
    top_w = smoothstep(1.05, 0.30, Y)          # 越靠上越亮
    rim_a = band_in * (0.10 + 0.46 * top_w)
    c = c * (1 - rim_a[..., None]) + 1.0 * rim_a[..., None] * np.array([1.0, 0.985, 0.96], dtype=np.float32)
    # 底部内暗边
    bot_w = smoothstep(0.60, 1.0, Y)
    dark_a = band_in * (0.16 * bot_w)
    c = c * (1 - dark_a[..., None]) + hexc("#7A1236") * dark_a[..., None]

    # 背景层
    img = np.dstack([c, inside]).astype(np.float32)  # straight alpha: rgb + cov alpha

    # ---------- 播放三角（圆角，精确 SDF） ----------
    if small:
        scale = 1.075
    else:
        scale = 1.0
    tcx, tcy = (0.512, 0.50) if not small else (0.512, 0.50)
    hh = 0.236 * scale
    hw = 0.204 * scale
    rT = 0.060 * scale if not small else 0.074 * scale
    A = np.array([tcx - hw, tcy - hh], dtype=np.float32)
    B = np.array([tcx - hw, tcy + hh], dtype=np.float32)
    C = np.array([tcx + hw * 1.02, tcy], dtype=np.float32)
    verts = [A, B, C]
    # 逆时针给出（屏幕坐标 y 向下）：A(左上) → B(左下) → C(右)
    normals = []
    for i in range(3):
        p0 = verts[i]
        p1 = verts[(i + 1) % 3]
        e = p1 - p0
        n = np.array([e[1], -e[0]], dtype=np.float32)   # 右法向（屏幕坐标）
        n = n / np.linalg.norm(n)
        # 验证朝外：取质心反方向
        cen = (A + B + C) / 3.0
        if np.dot(cen - p0, n) > 0:
            n = -n
        normals.append((p0, n))
    sdfT = np.full((S, S), -1e9, dtype=np.float32)
    for p0, n in normals:
        sdfT = np.maximum(sdfT, (X - p0[0]) * n[0] + (Y - p0[1]) * n[1])
    sdfT = sdfT - rT
    covT = np.clip(0.5 - sdfT / px, 0.0, 1.0)

    # 三角填充：竖向渐变 + 顶部内亮边 + 底部内暗边
    vg = np.clip((Y - (tcy - hh)) / (2 * hh), 0, 1)
    tc = INK_TOP * (1 - vg[..., None]) + INK_BOT * vg[..., None]
    if not small:
        # 内缘高光（左上边缘受光）
        eb = np.clip(1.0 - (-sdfT) / (0.012 * scale), 0, 1) ** 2.2
        lw = smoothstep(tcy + hh * 1.05, tcy - hh * 0.55, Y)
        hi = eb * (0.06 + 0.22 * lw)
        tc = tc + (1.0 - tc) * hi[..., None] * np.array([1.0, 0.88, 0.78], dtype=np.float32)
    tc = np.clip(tc, 0, 1)

    # 三角投影（在渐变层之上、三角之下）
    sh_sig = (0.030 if not small else 0.036) * S
    sh = fft_blur(covT, sh_sig)
    sh_off_y = int(round((0.026 if not small else 0.020) * S))
    if sh_off_y > 0:
        sh = np.roll(sh, sh_off_y, axis=0)
        sh[:sh_off_y, :] = 0
    sh_a = sh * (0.52 if not small else 0.42) * inside

    rgb = img[..., :3]
    al = img[..., 3]
    # 合成投影（颜色 #5E1106）
    sh_col = hexc("#5E1106")
    na = sh_a + al * (1 - sh_a)
    rgb = np.where(na[..., None] > 1e-6,
                   (sh_col * sh_a[..., None] + rgb * (al * (1 - sh_a))[..., None]) / np.maximum(na[..., None], 1e-6),
                   0)
    al = na
    # 合成三角
    na = covT + al * (1 - covT)
    rgb = np.where(na[..., None] > 1e-6,
                   (tc * covT[..., None] + rgb * (al * (1 - covT))[..., None]) / np.maximum(na[..., None], 1e-6),
                   0)
    al = na

    # ---------- 整体外投影 ----------
    if not small:
        sdf_sig = 0.038 * S
        shadow_src = inside
        shw = fft_blur(shadow_src, sdf_sig)
        oy = int(round(0.030 * S))
        shw = np.roll(shw, oy, axis=0)
        shw[:oy, :] = 0
        shw = np.clip(shw * 0.36, 0, 1)
    else:
        shw = np.clip(fft_blur(inside, 0.03 * S) * 0.22, 0, 1)
        oy = int(round(0.01 * S))
        shw = np.roll(shw, oy, axis=0)
        shw[:oy, :] = 0

    out_a = al + shw * (1 - al)
    out_rgb = np.where(out_a[..., None] > 1e-6,
                       (rgb * al[..., None]) / np.maximum(out_a[..., None], 1e-6),
                       0)
    # 外投影为纯黑（位于形状下方）：straight rgb = rgb*al / out_a，已在上式完成

    out = np.dstack([np.clip(out_rgb, 0, 1), np.clip(out_a, 0, 1)])
    return out


def to_pil(arr):
    a8 = (np.clip(arr, 0, 1) * 255.0 + 0.5).astype(np.uint8)
    return Image.fromarray(a8, "RGBA")


def render_size(px):
    small = px <= 48
    S = px * 4 if px <= 128 else 1024
    arr = render(S, small=small)
    im = to_pil(arr)
    if S != px:
        im = im.resize((px, px), Image.LANCZOS)
    return im


# ---------------------------------------------------------------- ICO 打包
ICO_SIZES = [16, 24, 32, 48, 64, 128, 256]


def ico_entry(size, im):
    """返回 (width_field, height_field, payload)。<=128 用 32bpp BMP + AND 掩码，256 用 PNG。"""
    import io
    im = im.convert("RGBA")
    w = h = size
    if size >= 256:
        buf = io.BytesIO()
        im.save(buf, "PNG", optimize=True)
        return (0, 0, buf.getvalue())
    rgba = im.tobytes()
    rows = []
    for y in range(h - 1, -1, -1):
        base = y * w * 4
        row = bytearray()
        for x in range(w):
            r, g, b, a = rgba[base + x * 4: base + x * 4 + 4]
            row += bytes((b, g, r, a))
        rows.append(bytes(row))
    xor_data = b"".join(rows)
    stride = ((w + 31) // 32) * 4
    mask = bytearray()
    for y in range(h - 1, -1, -1):
        row = bytearray(stride)
        base = y * w * 4
        for x in range(w):
            if rgba[base + x * 4 + 3] < 128:
                row[x >> 3] |= 0x80 >> (x & 7)
        mask += row
    header = struct.pack("<IiiHHIIiiII", 40, w, h * 2, 1, 32, 0, len(xor_data) + len(mask), 0, 0, 0, 0)
    return (w if w < 256 else 0, h if h < 256 else 0, header + xor_data + bytes(mask))


def main():
    entries = []
    for s in ICO_SIZES:
        im = render_size(s)
        wf, hf, payload = ico_entry(s, im)
        entries.append((wf, hf, payload))
    n = len(entries)
    header = struct.pack("<HHH", 0, 1, n)
    offset = 6 + 16 * n
    dirs, blobs = b"", b""
    for wf, hf, data in entries:
        dirs += struct.pack("<BBBBHHII", wf, hf, 0, 0, 1, 32, len(data), offset)
        blobs += data
        offset += len(data)
    ico_path = os.path.join(OUT, "app.ico")
    with open(ico_path, "wb") as f:
        f.write(header + dirs + blobs)
    print("已生成", ico_path, len(header + dirs + blobs), "bytes,", n, "个尺寸")


if __name__ == "__main__":
    main()
