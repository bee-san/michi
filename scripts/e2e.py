#!/usr/bin/env python3
"""Checks a whole Michi from the outside, the way a device sees it.

    cargo build
    python3 scripts/e2e.py

It starts a Michi with an empty database of its own on a free port, sends it a small file from
each app, and then all of them again. Everything is deleted at the end. It needs Python 3.11 or
later and nothing else.
"""

import argparse
import contextlib
import json
import os
import re
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from datetime import date, datetime, timedelta
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
checks = 0
problems = 0


def want(what, wanted, got):
    global checks, problems
    checks += 1
    if wanted == got:
        print(f"ok    {what}: {short(got)}", flush=True)
    else:
        problems += 1
        print(f"WRONG {what}: {short(got)}, not {short(wanted)}", flush=True)


def short(value):
    text = value if isinstance(value, str) else json.dumps(value, ensure_ascii=False, sort_keys=True)
    return text if len(text) < 200 else text[:200] + "…"


def call(url, token=None, body=None, kind=None, headers=()):
    """Asks for an address. With a body it is a POST. Gives the status and the answer."""
    request = urllib.request.Request(url, data=body)
    if token:
        request.add_header("Authorization", f"Bearer {token}")
    if kind:
        request.add_header("Content-Type", kind)
    for name, value in headers:
        request.add_header(name, value)
    try:
        with urllib.request.urlopen(request, timeout=60) as answer:
            status, text = answer.status, answer.read()
    except urllib.error.HTTPError as error:
        status, text = error.code, error.read()
    try:
        return status, json.loads(text)
    except ValueError:
        return status, text.decode(errors="replace")


# ---------- Imports, into a Michi of its own ----------

# The files of tests/apps_data, and what docs/API.md says about each.
FILES = {
    "telly": (4, "4 entries on 2 days, the last one on 2026-12-18. 9,300 characters and 3 cards mined."),
    "gsm": (6, "6 entries on 3 days, the last one on 2026-12-18. 210 characters and 3 cards mined."),
    "lfg": (2, "2 entries on 1 day, the last one on 2026-12-18. 30 characters and 2 cards mined."),
    "bsm": (2, "2 entries on 1 day, the last one on 2026-12-18. 36 characters and 2 cards mined."),
    "gromit": (4, "4 entries on 2 days, the last one on 2026-12-18. 1,530 characters and 0 cards mined."),
    "tidepool": (8, "6 entries, the last one on 2026-12-18. 250 characters of subtitles."),
}
ANKI = (4, "9 reviews on 3 days, the last one on 2026-12-18. 1 card known.")

# Added up by hand from the files: characters, cards mined, cards answered in Anki, and the
# sources. Tidepool's copies of GSM, Telly and Anki don't count again. What only Tidepool has
# keeps the name it has there (auto, toggl, added), and its subtitles are from “tidepool”.
DAYS = {
    "2026-12-13": (60, 1, 0, {"gsm"}),
    "2026-12-16": (0, 0, 4, {"anki"}),
    "2026-12-17": (3600 + 1000 + 50 + 200 + 50, 0, 2, {"anki", "gromit", "gsm", "telly", "tidepool"}),
    "2026-12-18": (
        3700 + 1000 + 100 + 30 + 36 + 1330 + 200, 9, 2,
        {"added", "anki", "auto", "bsm", "gromit", "gsm", "lfg", "telly", "tidepool", "toggl"},
    ),
}


def make_collection(folder):
    """The three days of tests/common/mod.rs. The connection stays open and keeps its lock, as
    Anki's sync server does, so the newest rows are only in the WAL."""
    conn = sqlite3.connect(folder / "collection.anki2", isolation_level=None)
    conn.create_collation("unicase", lambda a, b: (a.lower() > b.lower()) - (a.lower() < b.lower()))
    conn.execute("PRAGMA locking_mode = EXCLUSIVE")
    conn.execute("PRAGMA journal_mode = WAL")
    conn.executescript((ROOT / "tests/common/collection.sql").read_text())
    conn.execute("PRAGMA wal_checkpoint(TRUNCATE)")
    conn.execute("PRAGMA wal_autocheckpoint = 0")
    for deck in [(100, "Japanese\x1fMining"), (200, "歴史")]:
        conn.execute("INSERT INTO decks VALUES (?, ?, 0, 0, x'', x'')", deck)
    for card, deck, kind, queue in [(1, 100, 2, 2), (2, 100, 2, 2), (3, 100, 2, -1), (4, 100, 0, 0), (5, 200, 1, 1)]:
        conn.execute(
            "INSERT INTO cards VALUES (?1, ?1 + 1000, ?2, 0, 0, 0, ?3, ?4, 0, 0, 0, 0, 0, 0, 0, 0, 0, '')",
            (card, deck, kind, queue),
        )
    for at, card, rating, seconds, kind in [
        ("2026-12-16T09:00:10Z", 1, 3, 10, 0),
        ("2026-12-16T09:00:20Z", 2, 1, 10, 0),
        ("2026-12-16T09:00:30Z", 2, 3, 10, 0),
        ("2026-12-16T09:00:40Z", 3, 4, 10, 0),
        ("2026-12-16T09:00:50Z", 99, 3, 10, 0),
        ("2026-12-16T09:01:00Z", 1, 0, 0, 4),
        ("2026-12-16T09:01:10Z", 1, 0, 0, 5),
        ("2026-12-17T12:00:10Z", 2, 2, 10, 1),
        ("2026-12-18T03:30:00Z", 1, 1, 5, 1),
        ("2026-12-18T10:00:10Z", 2, 3, 10, 1),
        ("2026-12-18T10:00:20Z", 1, 3, 10, 2),
    ]:
        conn.execute(
            "INSERT INTO revlog VALUES (?, ?, 0, ?, 1, 1, 2500, ?, ?)",
            (int(datetime.fromisoformat(at).timestamp() * 1000), card, rating, seconds * 1000, kind),
        )
    return conn


def make_file(folder, app):
    file = folder / f"{app}.sqlite"
    with contextlib.closing(sqlite3.connect(file)) as conn:
        conn.executescript((ROOT / f"tests/apps_data/{app}.sql").read_text())
    return file.read_bytes()


def form(content):
    """A form with one file, as curl's -F file=@… sends it."""
    edge = "michi-e2e-edge"
    head = f'--{edge}\r\nContent-Disposition: form-data; name="file"; filename="app.sqlite"\r\n\r\n'
    return head.encode() + content + f"\r\n--{edge}--\r\n".encode(), f"multipart/form-data; boundary={edge}"


@contextlib.contextmanager
def second_michi(program, folder):
    """A Michi with an empty database in `folder`. It gets no setting from outside, so it can't
    find the real database, port or collection."""
    settings = {
        "PATH": os.environ["PATH"],
        "MICHI_DB": str(folder / "michi.db"),
        "MICHI_BIND": "127.0.0.1:0",
        "MICHI_ANKI_MINUTES": "0",
        "MICHI_ANKI_DIR": str(folder / "anki"),
        "NO_COLOR": "1",
    }
    # A name of its own each time: the second start uses the same database.
    name = f"Test {time.monotonic_ns()}"
    token = subprocess.run([program, "token", "add", name], env=settings, check=True, capture_output=True, text=True)
    log = folder / "log"
    with log.open("w") as out:
        server = subprocess.Popen([program, "serve"], env=settings, stdout=out, stderr=out)
    try:
        for _ in range(100):
            if found := re.search(r"http://127\.0\.0\.1:\d+", log.read_text()):
                break
            if server.poll() is not None:
                break
            time.sleep(0.1)
        if not found:
            sys.exit(f"The second Michi didn't start:\n{log.read_text()}")
        yield found[0], token.stdout.strip()
    finally:
        server.terminate()
        server.wait(10)


def imports(program):
    print(f"Imports, into a second Michi with an empty database ({program})")
    with tempfile.TemporaryDirectory(prefix="michi-e2e-") as folder:
        folder = Path(folder)
        (folder / "anki").mkdir()
        collection = make_collection(folder / "anki")
        with second_michi(program, folder) as (site, token):
            before = send_everything(site, token, folder)
        # The same database again, as after a restart of the service.
        with second_michi(program, folder) as (site, token):
            want("after a restart the history is the same", True, history(site) == before)
        collection.close()


def history(site):
    status, answer = call(f"{site}/api/v1/history?from=2026-12-10&to=2026-12-19")
    if status != 200:
        sys.exit(f"/history answers {status}: {answer}")
    return answer["days"]


def send_everything(site, token, folder):
    # Nothing is sent unless this one really is new.
    if any(day["sources"] for day in history(site)):
        sys.exit("The second Michi isn't empty. Nothing was sent.")
    want("it starts empty", 0, sum(day["seconds"] for day in history(site)))
    want("/health", 200, call(f"{site}/health")[0])
    want("an import with a wrong token", 401, call(f"{site}/api/v1/ingest/telly", "michi_wrong", b"{}")[0])
    upload = form(make_file(folder, "telly"))
    (folder / "telly.sqlite").unlink()
    for origin in ("https://evil.example", "null"):
        want(f"an upload from a page of {origin}", 403, call(f"{site}/api/v1/ingest/telly", None, *upload, [("Origin", origin)])[0])
    want("it is still empty", 0, sum(day["seconds"] for day in history(site)))

    def send(source, token=None):
        if source == "anki":
            return call(f"{site}/api/v1/ingest/anki", token, b"")
        return call(f"{site}/api/v1/ingest/{source}", token, *form(make_file(folder, source)))

    # Tidepool first, so that its copies have to give way when the apps themselves arrive.
    sources = {"tidepool": FILES["tidepool"], **FILES, "anki": ANKI}
    for source, (added, note) in sources.items():
        status, answer = send(source)
        want(f"{source}, first time", [200, added, 0, 0, note], [status, *(answer.get(key) for key in ("added", "updated", "skipped", "note"))])
        (folder / f"{source}.sqlite").unlink(missing_ok=True)

    first = history(site)
    for day in first:
        characters, mined, cards, names = DAYS.get(day["day"], (0, 0, 0, set()))
        found = [day["characters"], day["cards_mined"], day["cards"]]
        want(f"{day['day']}: characters, cards mined, cards answered", [characters, mined, cards], found)
        want(f"{day['day']}: sources", sorted(names), day["sources"])
        want(f"{day['day']}: has time", bool(names), day["seconds"] > 0)

    # An app that has a key may go on sending it, and one that had one may leave it out.
    for how, key in [("again, with a token", token), ("again, without it", None)]:
        for source, (added, note) in sources.items():
            status, answer = send(source, key)
            want(f"{source}, {how}", [200, 0, 0, note], [status, *(answer.get(key) for key in ("added", "updated", "note"))])
            (folder / f"{source}.sqlite").unlink(missing_ok=True)
    want("the history is the same as before", True, history(site) == first)

    status, answer = call(f"{site}/api/v1/ingest/status")
    want("every source is ok", {source: "ok" for source in sources}, {row["source"]: row["status"] for row in answer["sources"]})
    return first


def main():
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("part", nargs="?", choices=["imports"], default="imports")
    options.add_argument("--program", type=Path, help="the Michi to test, instead of the newest one in target/")
    options = options.parse_args()

    built = [path for kind in ("debug", "release") if (path := ROOT / f"target/{kind}/michi").exists()]
    program = options.program or max(built, key=lambda path: path.stat().st_mtime, default=None)
    if not program:
        sys.exit("Build Michi first: cargo build")
    imports(program.resolve())
    print(f"{checks} checks, {problems} problems")
    sys.exit(1 if problems else 0)


if __name__ == "__main__":
    main()
