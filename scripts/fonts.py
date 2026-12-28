#!/usr/bin/env python3
"""Cuts LINE Seed JP into src/web/fonts/, with the style sheet for it.

    uv run --with fonttools --with brotli scripts/fonts.py ExtraBold.ttf Regular.ttf

Both files are from https://github.com/google/fonts/tree/main/ofl/lineseedjp
(LY Corporation, SIL Open Font License, src/web/fonts/OFL.txt).

A browser keeps a font for a year under its name. After any change here, raise
CUT here, in src/web.rs, app.css, app.js and index.html, or a page is drawn with
letters of two versions.
"""

import io
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

CUT = 2
WEB = Path(__file__).resolve().parent.parent / "src/web"
FONTS = WEB / "fonts"

# Without U+0304: Seed has no ō, and a browser would put its macron next to an o.
LATIN = (
    "U+0000-00FF, U+0131, U+0152-0153, U+02BB-02BC, U+02C6, U+02DA, U+02DC, U+0308, U+0329, "
    "U+2000-206F, U+20AC, U+2122, U+2191, U+2193, U+2212, U+2215, U+FEFF, U+FFFD"
)
# What a page uses of the font besides its letters: pairs, digits of one width,
# and signs that stand upright. The rest (half widths, narrow kana, old forms) is
# a third of a file, and more than two thirds of the one with kana.
FOR_LATIN = ["ccmp", "kern", "liga", "locl", "mark", "tnum"]
FOR_JAPANESE = ["ccmp", "vert", "vrt2"]


def signs(ranges):
    found = set()
    for part in ranges.split(","):
        first, _, last = part.strip()[2:].partition("-")
        found |= set(range(int(first, 16), int(last or first, 16) + 1))
    return found


def cut(path, wanted, features):
    options = subset.Options()
    options.flavor = "woff2"
    options.layout_features = features
    options.hinting = False
    options.name_IDs = []
    font = subset.load_font(str(path), options)
    cutter = subset.Subsetter(options)
    cutter.populate(unicodes=wanted)
    cutter.subset(font)
    out = io.BytesIO()
    subset.save_font(font, out, options)
    return out.getvalue()


def ranges(group):
    runs = []
    for sign in sorted(group):
        if runs and runs[-1][1] == sign - 1:
            runs[-1][1] = sign
        else:
            runs.append([sign, sign])
    return ",".join(f"U+{a:x}" + (f"-{b:x}" if b > a else "") for a, b in runs)


def pieces(group, size):
    count = max(1, round(len(group) / size)) if group else 0
    return [group[i * len(group) // count : (i + 1) * len(group) // count] for i in range(count)]


def groups(there):
    """What is used most often stands together with what is used as often, in small
    files. So a title fetches the kanji it has and few others."""
    left = set(there)

    def take(wanted):
        taken = [sign for sign in wanted if sign in left]
        left.difference_update(taken)
        return taken

    hiragana = take([*range(0x3040, 0x30A0), *map(ord, "・ー、。「」『』！？～〜…（）　")])
    katakana = take(range(0x30A0, 0x3100))
    lists = (WEB.parent / "kanji/lists.txt").read_text()
    common = next(line for line in lists.splitlines() if line.startswith("common"))
    common = take(ord(sign) for sign in common.split(None, 1)[1] if not sign.isspace())

    def jis(sign):
        """JIS has its everyday kanji first."""
        try:
            code = int.from_bytes(chr(sign).encode("shift_jis"), "big")
        except UnicodeEncodeError:
            return (2, sign)
        return (int(code >= 0x989F), code)

    kanji = [sign for sign in left if 0x3400 <= sign <= 0x9FFF or 0xF900 <= sign <= 0xFAFF or sign >= 0x20000]
    level = {n: take(sorted((s for s in kanji if jis(s)[0] == n), key=jis)) for n in range(3)}
    return [hiragana, katakana, *pieces(common, 8), *pieces(level[0], 12), *pieces(level[1], 32), *pieces(level[2], 48), *pieces(sorted(left), 48)]


def main(bold, regular):
    for old in FONTS.glob("seed*"):
        old.unlink()
    latin = signs(LATIN)
    there = set(TTFont(bold).getBestCmap())
    (FONTS / f"seed{CUT}-400.woff2").write_bytes(cut(regular, latin, FOR_LATIN))
    (FONTS / f"seed{CUT}-800.woff2").write_bytes(cut(bold, latin, FOR_LATIN))

    files, rules = [], []
    # U+0300 to U+036F are marks that stand on another letter, which is in another file.
    for n, group in enumerate(groups({sign for sign in there - latin if sign >= 0x20 and not 0x300 <= sign < 0x370})):
        files.append(cut(bold, group, FOR_JAPANESE))
        rules.append(
            f"@font-face{{font-family:Seed;font-weight:800;font-display:swap;src:url(seed{CUT}-800-{n}.woff2);unicode-range:{ranges(group)}}}\n"
        )
    # One file with all of them, and how long each one is.
    (FONTS / "japanese.bin").write_bytes(b"".join(files))
    (FONTS / "japanese.txt").write_text(" ".join(str(len(file)) for file in files) + "\n")
    (FONTS / f"seed{CUT}.css").write_text(
        "/* The bold weight of LINE Seed JP for Japanese, a few signs to a file. A browser\n"
        "   fetches only those a title needs. app.css has the Latin ones. Made by\n"
        "   scripts/fonts.py; don't edit it. */\n" + "".join(rules)
    )
    print(f"{len(files)} files, {sum(map(len, files)):,} bytes")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
