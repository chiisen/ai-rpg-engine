# 產生內嵌用的 Noto Sans TC 子集：固定字重 400，保留 ASCII、標點與 Big5 常用／次常用字
import sys
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from fontTools import subset

src, dst, level = sys.argv[1], sys.argv[2], sys.argv[3]
chars = set(range(0x20, 0x7F)) | set(range(0xA0, 0x100))
chars |= set(range(0x2000, 0x2070)) | set(range(0x2190, 0x2200)) | set(range(0x2500, 0x2600))
chars |= set(range(0x25A0, 0x2700)) | set(range(0x3000, 0x3040)) | set(range(0xFF00, 0xFFF0))
hi_end = 0xC6 if level == "1" else 0xF9
for hi in range(0xA1, hi_end + 1):
    for lo in list(range(0x40, 0x7F)) + list(range(0xA1, 0xFF)):
        try:
            c = bytes([hi, lo]).decode("big5")
            chars.add(ord(c))
        except Exception:
            pass
f = TTFont(src)
f = instancer.instantiateVariableFont(f, {"wght": 400})
opts = subset.Options()
opts.layout_features = ["*"]
opts.name_IDs = ["*"]
opts.notdef_outline = True
s = subset.Subsetter(opts)
s.populate(unicodes=sorted(chars))
s.subset(f)
f.save(dst)
print(len(chars))
