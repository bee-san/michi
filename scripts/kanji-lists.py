#!/usr/bin/env python3
"""Makes src/kanji/lists.txt from the sources it is worked out from.

    python3 scripts/kanji-lists.py kanjidic2.xml.gz n5.html n4.html n3.html n2.html n1.html

- kanjidic2.xml.gz: http://www.edrdg.org/kanjidic/kanjidic2.xml.gz (EDRDG,
  CC BY-SA 4.0): the school grade and the place among the 2,501 most used.
- n5.html to n1.html: http://www.tanos.co.uk/jlpt/jlpt5/kanji/ and so on
  (Jonathan Waller, CC BY). The site was gone in December 2026, so these came
  from the Internet Archive.
"""

import gzip
import re
import sys
from pathlib import Path
from xml.etree import ElementTree

# The jōyō list has the first form of these four. Nearly everybody, their cards
# included, writes the second one, so that is the one Michi goes by.
USUAL = {"𠮟": "叱", "塡": "填", "剝": "剥", "頰": "頬"}
HEAD = """\
# Which kanji is on which list. Made by scripts/kanji-lists.py; don't edit it.
#
# grade, secondary, common: from KANJIDIC2 ({version}), © the Electronic
# Dictionary Research and Development Group (https://www.edrdg.org), under
# CC BY-SA 4.0. So this file is under CC BY-SA 4.0 as well.
# jlpt: from Jonathan Waller's JLPT Resources (http://www.tanos.co.uk/jlpt/),
# under CC BY. There is no official list since 2010.
#
# Changed: only these lists were taken out, and 叱, 填, 剥 and 頬 are in the form
# that is in use.
#
# Grades 1 to 6 and secondary are the 2,136 jōyō kanji. common has the most used
# first, by how often they stood in newspapers.
"""


def main() -> None:
    book, *pages = map(Path, sys.argv[1:])
    if len(pages) != 5:
        sys.exit(__doc__)
    root = ElementTree.parse(gzip.open(book)).getroot()
    grades: dict[str, list[str]] = {}
    ranks: dict[str, int] = {}
    for character in root.iter("character"):
        kanji = character.findtext("literal")
        kanji = USUAL.get(kanji, kanji)
        grade = character.findtext("misc/grade")
        rank = character.findtext("misc/freq")
        if grade:
            name = "secondary" if grade == "8" else f"grade{grade}"
            grades.setdefault(name, []).append(kanji)
        if rank:
            ranks[kanji] = int(rank)
    lists = {name: grades[name] for name in [*(f"grade{n}" for n in range(1, 7)), "secondary"]}
    seen: set[str] = set()
    for level, page in zip((5, 4, 3, 2, 1), pages):
        data = page.read_bytes()
        text = (gzip.decompress(data) if data[:2] == b"\x1f\x8b" else data).decode("utf-8", "replace")
        # Each kanji of the table links to its own page.
        found = [USUAL.get(kanji, kanji) for kanji in re.findall(r">\s*([\u4e00-\u9fff])\s*</a>", text)]
        found = [kanji for kanji in dict.fromkeys(found) if kanji not in seen]
        seen.update(found)
        lists[f"n{level}"] = found
    lists["common"] = sorted(ranks, key=ranks.__getitem__)

    joyo = [kanji for name, all_ in lists.items() if name.startswith(("grade", "secondary")) for kanji in all_]
    assert len(joyo) == len(set(joyo)) == 2136, len(joyo)
    version = root.findtext("header/date_of_creation")
    place = Path(__file__).parent.parent / "src/kanji/lists.txt"
    place.parent.mkdir(exist_ok=True)
    place.write_text(HEAD.format(version=version) + "".join(f"{name} {''.join(all_)}\n" for name, all_ in lists.items()))
    print({name: len(all_) for name, all_ in lists.items()})


main()
