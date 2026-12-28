#!/usr/bin/env python3
"""Checks Michi's MCP server with a real client, the official Python SDK.

    python3 scripts/mcp-check.py [--program target/debug/michi]
    MICHI_TOKEN=… python3 scripts/mcp-check.py --live https://michi.example.com

Without --live it starts a second Michi with an empty database of its own on a free port, connects
with the old and the new version of the protocol, and calls every tool. Everything is deleted at
the end. With --live it only connects to the real site, lists the tools and calls the ones that
read. It prints no numbers from their log.

It needs the package `mcp` 2.x, for example: uv run --with mcp scripts/mcp-check.py
"""

import argparse
import asyncio
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

import httpx2
from mcp import Client
from mcp.client.streamable_http import streamable_http_client

sys.path.insert(0, str(Path(__file__).resolve().parent))
import e2e  # noqa: E402
from e2e import want  # noqa: E402

READS = ["today", "summary", "entries", "goals", "achievements", "data_sources"]
WRITES = ["log_time", "start_timer", "stop_timer", "change_entry", "remove_entry", "restore_entry", "set_goal", "end_goal"]


class Bot:
    """A client with a token, for `async with`."""

    def __init__(self, site, token, mode="auto"):
        headers = {"Authorization": f"Bearer {token}"} if token else {}
        self.http = httpx2.AsyncClient(headers=headers, timeout=30)
        self.client = Client(streamable_http_client(f"{site}/mcp", http_client=self.http), mode=mode)
        self.called = set()

    async def __aenter__(self):
        await self.client.__aenter__()
        return self

    async def __aexit__(self, *error):
        await self.client.__aexit__(*error)
        await self.http.aclose()

    async def tools(self):
        return (await self.client.list_tools()).tools

    async def call(self, tool, **arguments):
        """The answer, or the sentence of a refusal."""
        self.called.add(tool)
        result = await self.client.call_tool(tool, arguments)
        text = result.content[0].text
        if result.is_error:
            return text
        if json.loads(text) != result.structured_content:
            return f"The text and the structured content differ: {text}"
        return result.structured_content


async def gets_in(site, token):
    """Whether a token can connect. Any refusal is an exception, in a group or not."""
    try:
        async with Bot(site, token) as bot:
            await bot.tools()
        return True
    except Exception:
        return False


async def every_tool(site, token, mode):
    print(f"Every tool, with the protocol “{mode}”")
    async with Bot(site, token, mode) as bot:
        print(f"      it is {bot.client.session.protocol_version}")
        tools = await bot.tools()
        want("the tools", READS + WRITES, [tool.name for tool in tools])
        want("those that only read", READS, [tool.name for tool in tools if tool.annotations.read_only_hint])
        want(
            "those that can destroy",
            ["change_entry", "remove_entry", "set_goal", "end_goal"],
            [tool.name for tool in tools if tool.annotations.destructive_hint],
        )
        words = {"kind": "Visual novels", "title": f"Persona 5 ({mode})", "minutes": 40, "day": "yesterday"}
        first = await bot.call("log_time", **words)
        retry = await bot.call("log_time", **words)
        want("time is logged", [False, 40], [first["already_logged"], first["entry"]["minutes"]])
        want("a retry adds nothing", [True, first["entry"]["id"]], [retry["already_logged"], retry["entry"]["id"]])
        entry = first["entry"]["id"]
        day = await bot.call("entries", day="yesterday", title=mode)
        want("it is in the day once", [entry], [found["id"] for found in day["entries"]])

        changed = await bot.call("change_entry", id=entry, minutes=25)
        want("a change says what was there", [40, 25], [changed["before"]["minutes"], changed["after"]["minutes"]])
        removed = await bot.call("remove_entry", id=entry)
        want("removing does too", [entry, 25], [removed["removed"]["id"], removed["removed"]["minutes"]])
        want("it no longer counts", 0, (await bot.call("entries", day="yesterday", title=mode))["entries_in_all"])
        want("it can be brought back", True, (await bot.call("restore_entry", id=entry))["was_removed"])
        found = await bot.call("summary", span="last 7 days", title=mode)
        want("the summary has it", 25, found["matching"]["minutes"])

        want("the timer starts", False, (await bot.call("start_timer", kind="Listening"))["already_running"])
        want("a retry starts no second one", True, (await bot.call("start_timer", kind="Listening"))["already_running"])
        want("today shows it", True, (await bot.call("today"))["timer"]["running"])
        stopped = await bot.call("stop_timer")
        want("the timer stops", "timer", stopped["entry"]["from"])
        await bot.call("remove_entry", id=stopped["entry"]["id"])

        goal = await bot.call("set_goal", goal="daily_minutes", target=90)
        want("a goal is set", 90, goal["after"]["target"])
        want("goals lists it", ["daily_minutes"], [goal["goal"] for goal in (await bot.call("goals"))["goals"]])
        want("a goal ends", None, (await bot.call("end_goal", goal="daily_minutes"))["after"])
        earned = await bot.call("achievements")
        want("the achievements add up", earned["earned_in_all"], len(earned["earned"]))
        want("the sources", 6, len((await bot.call("data_sources"))["sources"]))

        for tool, arguments, words in [
            ("log_time", {"kind": "Reading", "minutes": 5, "day": "2026-02-30"}, "or a date such as"),
            ("log_time", {"kind": "Reading", "minutes": 5, "day": "2099-01-01"}, "still to come"),
            ("log_time", {"kind": "Reading"}, "ask them"),
            ("summary", {"span": "a fortnight"}, "“last week”"),
            ("entries", {"day": "18/12"}, "“yesterday”"),
            ("remove_entry", {"id": entry[:-1]}, "Don’t guess it"),
        ]:
            answer = await bot.call(tool, **arguments)
            want(f"{tool} {arguments} is refused with help", True, isinstance(answer, str) and words in answer)
        want("every tool was called", sorted(READS + WRITES), sorted(bot.called))


async def only_reading(site, token, reader):
    print("A token that can only read")
    async with Bot(site, token) as bot:
        entry = (await bot.call("entries", day="yesterday"))["entries"][0]["id"]
    async with Bot(site, reader) as bot:
        want("it sees the tools that read", READS, [tool.name for tool in await bot.tools()])
        for tool in READS:
            want(f"{tool} works", True, isinstance(await bot.call(tool), dict))
        for tool, arguments in [
            ("log_time", {"kind": "Reading", "minutes": 5}),
            ("remove_entry", {"id": entry}),
            ("set_goal", {"goal": "daily_minutes", "target": 5}),
        ]:
            answer = await bot.call(tool, **arguments)
            want(f"{tool} is refused", True, isinstance(answer, str) and "can only read" in answer)
    async with Bot(site, token) as bot:
        want("nothing has changed", 2, (await bot.call("entries", day="yesterday"))["entries_in_all"])


def second(program):
    with tempfile.TemporaryDirectory(prefix="michi-mcp-") as folder:
        folder = Path(folder)
        with e2e.second_michi(program, folder) as (site, token):
            settings = {"MICHI_DB": str(folder / "michi.db")}

            def tokens(*arguments):
                done = subprocess.run([program, "token", *arguments], env=settings, check=True, capture_output=True, text=True)
                return done.stdout.strip()

            for mode in ["legacy", "auto"]:
                asyncio.run(every_tool(site, token, mode))
            asyncio.run(only_reading(site, token, tokens("add", "--read-only", "Reader")))
            print("Who gets in")
            want("without a token", False, asyncio.run(gets_in(site, None)))
            want("with a wrong one", False, asyncio.run(gets_in(site, "michi_wrong")))
            old = tokens("add", "Old bot")
            want("with a new one", True, asyncio.run(gets_in(site, old)))
            tokens("revoke", "Old bot")
            want("with a revoked one", False, asyncio.run(gets_in(site, old)))
            want("the first one still", True, asyncio.run(gets_in(site, token)))


async def live(site, token):
    print(f"The real site, reading only ({site})")
    async with Bot(site, token) as bot:
        names = [tool.name for tool in await bot.tools()]
        want("the tools that read are there", READS, [name for name in names if name in READS])
        print(f"      this token may {'change things' if len(names) > len(READS) else 'only read'}")
        for tool in READS:
            want(f"{tool} works", True, isinstance(await bot.call(tool), dict))
    want("without a token", False, await gets_in(site, None))
    want("with a wrong one", False, await gets_in(site, "michi_wrong"))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--program", default=str(e2e.ROOT / "target/debug/michi"))
    parser.add_argument("--live", metavar="URL")
    options = parser.parse_args()
    if options.live:
        if not os.environ.get("MICHI_TOKEN"):
            sys.exit("Set MICHI_TOKEN to a device token.")
        asyncio.run(live(options.live.rstrip("/"), os.environ["MICHI_TOKEN"]))
    else:
        second(options.program)
    print(f"{e2e.checks} checks, {e2e.problems} problems")
    sys.exit(1 if e2e.problems else 0)
