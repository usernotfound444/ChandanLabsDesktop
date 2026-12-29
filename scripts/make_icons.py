"""Render the original Chandan Labs mark into Windows icon sizes."""
from pathlib import Path
from PIL import Image, ImageDraw

out = Path(__file__).resolve().parents[1] / 'src-tauri' / 'icons'
out.mkdir(parents=True, exist_ok=True)
im = Image.new('RGBA', (1024, 1024))
d = ImageDraw.Draw(im)
scale = lambda pts: [(x * 4, y * 4) for x, y in pts]
d.rounded_rectangle((32,32,992,992), radius=216, fill='#172523')
d.polygon(scale([(164,61),(95,61),(55,101),(55,155),(95,195),(164,195),(199,160),(151,160),(135,175),(108,175),(84,151),(84,105),(108,81),(135,81),(151,96),(199,96)]), fill='#b9f477')
d.polygon(scale([(146,111),(195,111),(173,144),(124,144)]), fill='#80c760')
for size, name in [(32,'32x32.png'),(128,'128x128.png'),(256,'128x128@2x.png')]:
    im.resize((size,size), Image.Resampling.LANCZOS).save(out / name)
im.resize((256,256), Image.Resampling.LANCZOS).save(out / 'icon.ico', sizes=[(16,16),(32,32),(48,48),(64,64),(128,128),(256,256)])
