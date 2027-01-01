# For [look photos]: photos as cameras save them, in which a part of the file can be enough for a thumbnail. Needs Pillow.
import io, struct, sys
from PIL import Image

folder, wall = sys.argv[1], Image.open(sys.argv[2]).convert("RGB")


def jpeg(picture, **how):
    out = io.BytesIO()
    picture.save(out, "JPEG", **how)
    return out.getvalue()


def with_saved(photo, small):
    """With a smaller picture behind it, and an index that lists both."""
    def head(first, place):
        index = b"II\x2a\0\x08\0\0\0\x01\0\x02\xb0\x07\0" + struct.pack("<III", 32, 26, 0)
        index += struct.pack("<IIIIIIII", 0x20030000, first, 0, 0, 0x010002, len(small), place, 0)
        return b"\xff\xe2" + struct.pack(">H", len(index) + 6) + b"MPF\0" + index
    first = len(photo) + len(head(0, 0))
    # The index counts from behind its mark, which is 10 bytes from the start of the file.
    return photo[:2] + head(first, first - 10) + photo[2:] + small


for name, size in ("12", (4000, 3000)), ("24", (6000, 4000)), ("45", (8256, 5504)):
    photo = wall.resize(size, Image.BICUBIC)
    grain = Image.effect_noise((size[0] // 3, size[1] // 3), 40).resize(size).convert("RGB")
    photo = Image.blend(photo, grain, 0.15)
    how = dict(quality=93, subsampling=1)
    usual = jpeg(photo, **how)
    small = jpeg(photo.resize((1620, 1620 * size[1] // size[0]), Image.LANCZOS), quality=85)
    for kind, data in ("usual", usual), ("saved", with_saved(usual, small)), ("progressive", jpeg(photo, progressive=True, **how)):
        open(f"{folder}/{name} {kind}.jpg", "wb").write(data)
        print(name, kind, round(len(data) / 1e6, 1), "MB")
