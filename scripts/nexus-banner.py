# Варианты главной картинки Nexus (1920x1080) из своих материалов. python -I banner.py <editor> <release> <out>
import json, random, sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter, ImageFont, ImageEnhance

# Вариант E (1.5.7): прежняя обложка + миникарта в правом верхнем углу (как в игре) и строка разделов с MINIMAP.
# python -I banner.py minimap <editor> <обложка 1920x1080> <миникарта PNG с прозрачным фоном> <out.png>
if len(sys.argv) > 1 and sys.argv[1] == 'minimap':
    ED, COVER, MM, OUTF = map(Path, sys.argv[2:6])
    img = Image.open(COVER).convert('RGBA')
    W, H = img.size
    # старая строка разделов (y 732..770) — закрашиваем плавным переходом между строками над и под ней
    px = img.load()
    y0, y1 = 731, 771
    for x in range(470, 1460):
        a, b = px[x, y0], px[x, y1]
        for y in range(y0 + 1, y1):
            t = (y - y0) / (y1 - y0)
            px[x, y] = tuple(round(a[i] * (1 - t) + b[i] * t) for i in range(4))
    d = ImageDraw.Draw(img)
    tag = 'CHARACTER  ·  INVENTORY  ·  SKILLS  ·  MAP  ·  MINIMAP  ·  TRAINER'
    f = ImageFont.truetype(str(ED / 'src/assets/fonts/NotoSerif-Regular.ttf'), 28)
    widths = [d.textlength(ch, font=f) for ch in tag]
    sp = 3
    x = (W - (sum(widths) + sp * (len(tag) - 1))) / 2
    for ch, w in zip(tag, widths):
        d.text((x, 733), ch, font=f, fill=(225, 215, 235))
        x += w + sp
    # миникарта: круг с мягкой тенью и золотым свечением
    mm = Image.open(MM).convert('RGBA')
    D = 400
    mm = mm.resize((D, D), Image.LANCZOS)
    mx, my = W - D - 80, 36
    alpha = mm.split()[3]
    glow = Image.new('RGBA', img.size, (0, 0, 0, 0))
    g = Image.new('RGBA', (D, D), (236, 190, 110, 255)); g.putalpha(alpha.point(lambda v: 150 if v else 0))
    glow.alpha_composite(g, (mx, my))
    glow = glow.filter(ImageFilter.GaussianBlur(26))
    sh = Image.new('RGBA', img.size, (0, 0, 0, 0))
    s2 = Image.new('RGBA', (D, D), (0, 0, 0, 255)); s2.putalpha(alpha.point(lambda v: 230 if v else 0))
    sh.alpha_composite(s2, (mx + 8, my + 14))
    sh = sh.filter(ImageFilter.GaussianBlur(18))
    img.alpha_composite(glow)
    img.alpha_composite(sh)
    img.alpha_composite(mm, (mx, my))
    img.convert('RGB').save(OUTF)
    print('minimap banner ok')
    sys.exit(0)

ED, REL, OUT = map(Path, sys.argv[1:4])
OUT.mkdir(parents=True, exist_ok=True)
W, H = 1920, 1080
A = ED / 'src/assets'
BOLD = str(A / 'fonts/NotoSerif-Bold.ttf')
REG = str(A / 'fonts/NotoSerif-Regular.ttf')
GOLD, GOLD2, PALE = (236, 201, 128), (180, 130, 60), (225, 215, 235)
ICON = Image.open(ED / 'src-tauri/icons/source/app-icon-signed.png').convert('RGBA')


def font(p, s):
    return ImageFont.truetype(p, s)


def cover(img, w, h):
    s = max(w / img.width, h / img.height)
    img = img.resize((round(img.width * s), round(img.height * s)), Image.LANCZOS)
    x, y = (img.width - w) // 2, (img.height - h) // 2
    return img.crop((x, y, x + w, y + h))


def spaced(draw, xy, text, f, fill, spacing, anchor='l'):
    """Текст с разрядкой; anchor l/c — от левого края или по центру."""
    widths = [draw.textlength(ch, font=f) for ch in text]
    total = sum(widths) + spacing * (len(text) - 1)
    x, y = xy
    if anchor == 'c':
        x -= total / 2
    for ch, w in zip(text, widths):
        draw.text((x, y), ch, font=f, fill=fill)
        x += w + spacing
    return total


def gold_text(base, xy, text, size, spacing=6, anchor='l', glow=True):
    f = font(BOLD, size)
    mask = Image.new('L', base.size, 0)
    spaced(ImageDraw.Draw(mask), xy, text, f, 255, spacing, anchor)
    if glow:  # тень/свечение под буквами
        sh = mask.filter(ImageFilter.GaussianBlur(size / 6))
        base.paste(Image.new('RGBA', base.size, (0, 0, 0, 255)), (0, 0), sh.point(lambda v: v * 0.9))
    # вертикальный золотой градиент
    grad = Image.new('RGBA', base.size)
    gd = ImageDraw.Draw(grad)
    y0, y1 = xy[1], xy[1] + size * 1.3
    for y in range(int(y0), int(y1)):
        t = (y - y0) / (y1 - y0)
        c = tuple(int(GOLD[i] * (1 - t) + GOLD2[i] * t) for i in range(3)) + (255,)
        gd.line([(0, y), (W, y)], fill=c)
    base.paste(grad, (0, 0), mask)


def plain(base, xy, text, size, fill=PALE, spacing=3, anchor='l', f=REG):
    d = ImageDraw.Draw(base)
    spaced(d, xy, text, font(f, size), fill, spacing, anchor)


def vignette(img, strength=0.85):
    m = Image.new('L', img.size, 0)
    d = ImageDraw.Draw(m)
    d.ellipse((-W * 0.25, -H * 0.35, W * 1.25, H * 1.35), fill=255)
    m = m.filter(ImageFilter.GaussianBlur(220))
    dark = Image.new('RGBA', img.size, (8, 4, 18, 255))
    return Image.composite(img, Image.blend(img, dark, strength), m)


def shadowed(base, im, xy, r=40, border=GOLD2):
    x, y = xy
    sh = Image.new('RGBA', (im.width + r * 4, im.height + r * 4), (0, 0, 0, 0))
    ImageDraw.Draw(sh).rectangle((r * 2, r * 2, r * 2 + im.width, r * 2 + im.height), fill=(0, 0, 0, 230))
    sh = sh.filter(ImageFilter.GaussianBlur(r))
    base.alpha_composite(sh, (x - r * 2, y - r * 2))
    base.alpha_composite(im, (x, y))
    ImageDraw.Draw(base).rectangle((x - 2, y - 2, x + im.width + 1, y + im.height + 1), outline=border, width=3)


TAG = 'CHARACTER  ·  INVENTORY  ·  SKILLS  ·  MAP  ·  TRAINER'

# ---------- A: интерфейс справа, заголовок слева ----------
world = Image.open(A / 'map/world.webp').convert('RGBA')
bg = cover(world, W, H).filter(ImageFilter.GaussianBlur(6))
bg = Image.blend(bg, Image.new('RGBA', (W, H), (30, 12, 60, 255)), 0.55)
bg = vignette(bg, 0.8)
shot = Image.open(REL / 'screenshots/01-editor-en.png').convert('RGBA')
s = shot.resize((1180, round(1180 * shot.height / shot.width)), Image.LANCZOS)
shadowed(bg, s, (W - s.width - 60, (H - s.height) // 2 + 40))
left = Image.new('RGBA', (W, H), (0, 0, 0, 0))
ImageDraw.Draw(left).rectangle((0, 0, 760, H), fill=(6, 3, 14, 200))
left = left.filter(ImageFilter.GaussianBlur(80))
bg.alpha_composite(left)
ic = ICON.resize((150, 150), Image.LANCZOS)
bg.alpha_composite(ic, (90, 250))
gold_text(bg, (90, 430), 'GAME', 120, 10)
gold_text(bg, (90, 560), 'EDITOR', 120, 10)
plain(bg, (96, 720), 'for Enshrouded', 48, PALE, 2)
plain(bg, (96, 820), 'Character · Inventory · Skills', 30, (200, 185, 215), 1)
plain(bg, (96, 862), 'Map · Trainer', 30, (200, 185, 215), 1)
bg.convert('RGB').save(OUT / 'A-interface.png')

# ---------- B: карта на весь фон, заголовок по центру ----------
mapshot = Image.open(REL / 'screenshots/04-map-en.png').convert('RGBA').crop((392, 165, 1880, 940))
bg = cover(mapshot, W, H)
bg = ImageEnhance.Brightness(bg).enhance(0.75)
bg = vignette(bg, 0.75)
band = Image.new('RGBA', (W, H), (0, 0, 0, 0))
ImageDraw.Draw(band).rectangle((0, 330, W, 760), fill=(8, 4, 18, 205))
band = band.filter(ImageFilter.GaussianBlur(60))
bg.alpha_composite(band)
gold_text(bg, (W / 2, 380), 'ENSHROUDED', 64, 22, 'c')
gold_text(bg, (W / 2, 470), 'GAME EDITOR', 150, 14, 'c')
plain(bg, (W / 2, 680), TAG, 30, PALE, 3, 'c')
bg.convert('RGB').save(OUT / 'B-map.png')

# ---------- C: витрина предметов, значок и заголовок по центру ----------
items = json.load(open(ED / 'src/data/items.json', encoding='utf-8'))
index = json.load(open(A / 'items/index.json', encoding='utf-8'))
pool = [i for i in items if i['rarity'] in ('Legendary', 'Epic') and i['category'] in ('Weapons', 'Equipment') and str(i['id']) in index]
random.seed(7)
random.shuffle(pool)
bg = Image.new('RGBA', (W, H), (16, 8, 32, 255))
pat = Image.open(A / 'ui/skilltree_bg_layer_01.webp').convert('RGBA')
bg.alpha_composite(Image.blend(Image.new('RGBA', (W, H), (16, 8, 32, 255)), cover(pat, W, H), 0.6))
cell, gap = 120, 18
cols, rows = W // (cell + gap) + 1, H // (cell + gap) + 1
k = 0
rar = {'Legendary': (226, 160, 60), 'Epic': (170, 90, 220)}
for r in range(rows):
    for c in range(cols):
        it = pool[k % len(pool)]
        k += 1
        x, y = c * (cell + gap) + (r % 2) * 60 - 40, r * (cell + gap) + 10
        tile = Image.new('RGBA', (cell, cell), (30, 18, 50, 255))
        ImageDraw.Draw(tile).rectangle((0, 0, cell - 1, cell - 1), outline=rar[it['rarity']], width=3)
        icon = Image.open(A / 'items' / index[str(it['id'])]).convert('RGBA').resize((cell - 12, cell - 12), Image.LANCZOS)
        tile.alpha_composite(icon, (6, 6))
        bg.alpha_composite(tile, (x, y))
bg = vignette(Image.blend(bg, Image.new('RGBA', (W, H), (10, 5, 22, 255)), 0.35), 0.9)
center = Image.new('RGBA', (W, H), (0, 0, 0, 0))
ImageDraw.Draw(center).ellipse((W / 2 - 720, H / 2 - 360, W / 2 + 720, H / 2 + 380), fill=(8, 4, 18, 235))
bg.alpha_composite(center.filter(ImageFilter.GaussianBlur(90)))
ic = ICON.resize((200, 200), Image.LANCZOS)
bg.alpha_composite(ic, ((W - 200) // 2, 180))
gold_text(bg, (W / 2, 420), 'GAME EDITOR', 150, 14, 'c')
plain(bg, (W / 2, 630), 'for Enshrouded', 54, PALE, 3, 'c')
plain(bg, (W / 2, 740), TAG, 28, (200, 185, 215), 3, 'c')
bg.convert('RGB').save(OUT / 'C-items.png')
print('ok')

# ---------- D: шапка страницы мода 1300x372 (стиль C) ----------
HW, HH = 1300, 372
hd = Image.new('RGBA', (HW, HH), (16, 8, 32, 255))
cell, gap = 96, 14
k = 0
for r in range(HH // (cell + gap) + 2):
    for c in range(HW // (cell + gap) + 2):
        it = pool[k % len(pool)]
        k += 1
        x, y = c * (cell + gap) + (r % 2) * 50 - 40, r * (cell + gap) - 30
        tile = Image.new('RGBA', (cell, cell), (30, 18, 50, 255))
        ImageDraw.Draw(tile).rectangle((0, 0, cell - 1, cell - 1), outline=rar[it['rarity']], width=3)
        icon = Image.open(A / 'items' / index[str(it['id'])]).convert('RGBA').resize((cell - 10, cell - 10), Image.LANCZOS)
        tile.alpha_composite(icon, (5, 5))
        hd.alpha_composite(tile, (x, y))
hd = Image.blend(hd, Image.new('RGBA', (HW, HH), (10, 5, 22, 255)), 0.35)
c2 = Image.new('RGBA', (HW, HH), (0, 0, 0, 0))
ImageDraw.Draw(c2).ellipse((HW / 2 - 560, 20, HW / 2 + 560, HH - 10), fill=(8, 4, 18, 240))
hd.alpha_composite(c2.filter(ImageFilter.GaussianBlur(50)))
W0 = W
W = HW  # gold_text рисует градиент на ширину W
ic = ICON.resize((96, 96), Image.LANCZOS)
hd.alpha_composite(ic, ((HW - 96) // 2, 34))
gold_text(hd, (HW / 2, 138), 'GAME EDITOR', 96, 10, 'c')
plain(hd, (HW / 2, 272), 'for Enshrouded', 36, PALE, 2, 'c')
W = W0
hd.convert('RGB').save(OUT / 'D-header.png')
print('header ok')
