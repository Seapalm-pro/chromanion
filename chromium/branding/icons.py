r"""Regenerate the Chromanion logo resources in a Chromium checkout.

Usage: python icons.py C:\chromanion\src  (requires Pillow)
"""
import base64, io, struct, sys
from pathlib import Path
from PIL import Image
src = Image.open(Path(__file__).with_name('chromanion.png')).convert('RGBA')
full = src.crop(src.getchannel('A').getbbox())
def square(im, margin):
    w, h = im.size; s = int(max(w, h) * (1 + 2 * margin))
    out = Image.new('RGBA', (s, s), (0, 0, 0, 0))
    out.paste(im, ((s - w) // 2, (s - h) // 2), im)
    return out
master = square(full, 0.02)
root = Path(sys.argv[1]) / 'chrome/app/theme'
def sized(s):
    return master.resize((s, s), Image.LANCZOS)
def png(s):
    b = io.BytesIO(); sized(s).save(b, 'PNG', optimize=True); return b.getvalue()
for s in (16, 24, 48, 64, 128, 256):
    (root / f'chromium/product_logo_{s}.png').write_bytes(png(s))
for scale, d in ((1, 'default_100_percent'), (2, 'default_200_percent')):
    for s in (16, 32):
        (root / d / f'chromium/product_logo_{s}.png').write_bytes(png(s * scale))
(root / 'chromium/win/tiles/Logo.png').write_bytes(png(600))
(root / 'chromium/win/tiles/SmallLogo.png').write_bytes(png(176))

def bmp_entry(s):
    # 32-bit BGRA DIB with an all-zero AND mask, as rc.exe and the shell expect.
    im = sized(s); px = im.load()
    rows = b''.join(bytes(c for x in range(s) for c in (px[x, y][2], px[x, y][1], px[x, y][0], px[x, y][3]))
                    for y in reversed(range(s)))
    mask = b'\0' * (((s + 31) // 32) * 4 * s)
    return struct.pack('<IiiHHIIiiII', 40, s, s * 2, 1, 32, 0, len(rows) + len(mask), 0, 0, 0, 0) + rows + mask
def ico(path, sizes):
    images = [png(s) if s >= 256 else bmp_entry(s) for s in sizes]
    out = struct.pack('<HHH', 0, 1, len(sizes)); offset = 6 + 16 * len(sizes)
    for s, data in zip(sizes, images):
        out += struct.pack('<BBBBHHII', s % 256, s % 256, 0, 0, 1, 32, len(data), offset); offset += len(data)
    path.write_bytes(out + b''.join(images))
ico(root / 'chromium/win/chromium.ico', (16, 20, 24, 32, 40, 48, 64, 256))
ico(root / 'chromium/win/app_list.ico', (16, 32, 48, 256))
# The installer shows the same figure as the browser.
installer = Path(sys.argv[1]) / 'chrome/installer'
ico(installer / 'mini_installer/mini_installer.ico', (16, 32, 48, 256))
ico(installer / 'setup/setup.ico', (16, 32, 48))
svg = ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">'
       f'<image width="256" height="256" href="data:image/png;base64,{base64.b64encode(png(256)).decode()}"/></svg>')
(root / 'chromium/product_logo.svg').write_text(svg)
