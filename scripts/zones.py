#!/usr/bin/env python3
"""Makes src/web/zones.js: every time zone with its country, and old names.

    python3 scripts/zones.py [/usr/share/zoneinfo]

From zone.tab and tzdata.zi of the time zone database, which is in the public
domain. Run it after an update of chrono-tz; tests/zones.rs compares the two.
"""

import sys
from pathlib import Path

place = Path(sys.argv[1] if len(sys.argv) > 1 else "/usr/share/zoneinfo")
zi = (place / "tzdata.zi").read_text().splitlines()
version = zi[0].removeprefix("# version ")

countries = {}
for line in (place / "zone.tab").read_text().splitlines():
    if line and not line.startswith("#"):
        code, _, zone = line.split("\t")[:3]
        countries.setdefault(code, []).append(zone)
zones = {zone for some in countries.values() for zone in some}

links = {new: old for _, old, new in (line.split() for line in zi if line.startswith("L "))}
old_names = {}
for name in sorted(links):
    zone = name
    while zone not in zones and zone in links:
        zone = links[zone]
    if name not in zones and zone in zones:
        old_names.setdefault(zone, []).append(name)

out = [
    f"// Made by scripts/zones.py from the time zone database {version}, which is in",
    "// the public domain. Don't edit it.",
    "",
    "/** The time zones of each country. */",
    "export const COUNTRIES = {",
    *(f'  {code}: "{" ".join(sorted(some))}",' for code, some in sorted(countries.items())),
    "};",
    "",
    "/** What else a time zone was or is called. */",
    "export const OLD_NAMES = {",
    *(f'  "{zone}": "{" ".join(some)}",' for zone, some in sorted(old_names.items())),
    "};",
]
target = Path(__file__).parent.parent / "src/web/zones.js"
target.write_text("\n".join(out) + "\n")
print(f"{len(zones)} time zones and {sum(map(len, old_names.values()))} old names, from {version}")
