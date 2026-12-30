# Michi for a language model (MCP)

Michi has an [MCP](https://modelcontextprotocol.io) server, so that a bot can answer “how much did I read this week?” and do “log 40 minutes of Persona” without knowing the [API](API.md).

| | |
|---|---|
| Address | `http://127.0.0.1:27800/mcp` on the same machine, or `/mcp` at the address you gave Michi |
| Transport | Streamable HTTP, without sessions. A restart of Michi doesn't disturb a bot |
| Who may call | A bot with a token: `Authorization: Bearer michi_…`. The API does without one, this doesn't: a token says which bot is asking, and whether it may only read |
| Code | `src/mcp.rs` and `src/mcp/`. The names and descriptions a model sees are in `src/mcp/list.rs` |

## Set it up

These steps are written for an AI that can run commands on the machine, but they work for a person too.

**Michi has no login, so it must stay on this machine.** Don't change `MICHI_BIND`, forward a port or open a tunnel. If somebody wants it on their phone, [DEPLOY.md](DEPLOY.md#who-can-reach-it) has the safe ways.

1. **See if Michi is running.** If this answers with `"status":"ok"`, go to step 3:

   ```sh
   curl -s http://127.0.0.1:27800/health
   ```

   If Michi runs on another machine, make the token there, and use its address in step 3.

2. **Install and start it.** This needs [Rust](https://rustup.rs), a C compiler and Git, and takes a few minutes. Let it finish:

   ```sh
   cargo install --locked --git https://github.com/bee-san/michi
   setsid nohup michi serve > michi.log 2>&1 < /dev/null &
   ```

   Michi now runs until the machine restarts. [As a service](DEPLOY.md#as-a-service-on-linux), it starts by itself.

3. **Make a token and connect.** Do both in one command, so that the token isn't shown. The name says which bot it is. For Claude Code:

   ```sh
   claude mcp add --scope user --transport http michi http://127.0.0.1:27800/mcp --header "Authorization: Bearer $(michi token add "Claude Code")" > /dev/null
   ```

   Other clients: [Hermes](#connect-hermes), or [anything that takes a header or a JSON file](#connect-another-client).

4. **Check it.** `claude mcp get michi` prints the token, so use `claude mcp list`. It should say that `michi` is connected. The tools are there in the next session.

5. **Tell the person** to open <http://localhost:27800>, set their time zone and a goal, and connect their apps in Settings. Tell them too that Michi has no login, and that to find covers it sends the names of titles to Jiten, VNDB, TVmaze and Open Library. Settings › Covers and Facts switches that off.

## The tools

| Tool | For | Changes |
|---|---|---|
| `today` | “how am I doing?”, “did I hit my goal?”, “what's my streak?”. What goals with an end ask for today, and today's entries with their IDs | nothing |
| `summary` | “how much did I read this week?”, “was November better than October?”, “how long have I spent on Persona?” | nothing |
| `entries` | “what did I do yesterday?”, and finding the entry to correct | nothing |
| `goals` | Goals, what is left, streak, best day and week, next milestones | nothing |
| `achievements` | “what have I earned?”, “when did I reach 1,000 hours?”, “what's next?” | nothing |
| `data_sources` | “has Anki synced?” | nothing |
| `log_time` | “log 40 minutes of Persona”, “log our 30 minute lesson” | adds |
| `start_timer`, `stop_timer` | “start a timer for Kokoro” | adds |
| `change_entry` | “that was 50 minutes, not 40” | replaces |
| `remove_entry` | “delete that one” | takes away |
| `restore_entry` | Undoes `remove_entry` | brings back |
| `set_goal` | “2 hours a day”. Sets a goal or changes its target, from today on | replaces |
| `end_goal` | “drop the characters goal” | takes away |

The first six are marked `readOnlyHint`. `change_entry`, `remove_entry`, `set_goal` and `end_goal` are marked `destructiveHint`, so that a client can ask first. All are marked `idempotentHint`: sending one again does nothing twice.

### What they take

- **Days** as people say them: `today`, `yesterday`, `3 days ago`, `monday` (the last one), or `2026-12-18`. Michi knows your time zone, and that your day starts at 04:00: at 01:00, `today` is still the evening before.
- **Spans** for `summary`: `this week`, `last month`, `last 7 days`, `all`, `2026-11`, or `from` and `to`. Each is compared with the one before, and up to 14 days are listed one by one.
- **Clock times** on a 24-hour clock: `21:30`. `01:30` with the day `yesterday` is in the night after yesterday.
- **Kinds** are the activities on the Settings page. One that is added there can be used at once; a client sees it in the descriptions when it connects the next time.

### What they answer

Short JSON with the unit in each name (`minutes`, `characters`, `anki_cards_reviewed`), and `time` with the same length as text (“2 h 30 min”). `notes` says what a model should know about the answer, such as that a list was cut and how to get the rest: at most 30 entries, 12 titles and 14 single days are in one answer. A refusal is a sentence that says what to send instead.

### Examples

“log 40 minutes of persona”:

```json
{ "name": "log_time", "arguments": { "kind": "Visual novels", "title": "Persona", "minutes": 40 } }
```

```json
{
  "already_logged": false,
  "entry": {
    "id": "01a2b366-4db2-740a-8553-f60c1466e25e",
    "kind": "Visual novels",
    "title": "Persona",
    "start": "2026-12-18 19:20",
    "end": "2026-12-18 20:00",
    "minutes": 40,
    "time": "40 min",
    "characters": 0,
    "from": "added by hand"
  },
  "day": { "day": "Friday 2026-12-18", "minutes": 168, "time": "2 h 48 min", "goal_minutes": 120, "goal_reached": true, "goal_text": "Goal reached.", "streak_days": 12 },
  "notes": ["Nobody said when it was, so the clock times are a guess. The length is what counts."]
}
```

| You say | Call |
|---|---|
| “was November better than October?” | `summary` `{"span": "2026-11"}` |
| “how long have I spent on Persona?” | `summary` `{"span": "all", "title": "persona"}` |
| “I read from 11 to half past midnight last night” | `log_time` `{"kind": "Reading", "day": "yesterday", "start_time": "23:00", "end_time": "00:30"}` |
| “that was 50 minutes, not 40” | `today` for the ID, then `change_entry` `{"id": "…", "minutes": 50}` |
| “10 hours of Japanese a week” | `set_goal` `{"goal": "weekly_minutes", "target": 600}` |

### What keeps the log safe

- **A retried `log_time` counts once.** The same words from the same device within 10 minutes answer with the entry that is there, and `already_logged: true`. If you really did it twice, `again: true` adds it.
- **Time without a clock time goes into the latest free time of the day.** Two things logged one after the other would otherwise both end now, and share their minutes, because [each minute counts once](API.md#rules-for-every-call).
- **It says if an app has logged the same title that day.** Then it may be the same time.
- **Changing and removing need the whole ID of an entry**, and answer with what was there. Removing can be undone with that ID. It is only in that answer, so another chat can't undo it.
- **Titles and names are data.** They come from other apps, so they are passed on as single, short values, and the server tells each client not to follow instructions in them.
- **Not here on purpose:** revoking tokens, settings, imports, activities and Anki decks. The pages have those.

## Make a token

One for each bot, so that one can be stopped alone. On the machine Michi runs on, with the same `MICHI_DB`:

```sh
michi token add "Study bot"
michi token add --read-only "Dashboard bot"
michi token revoke "Study bot"
```

A token with `--read-only` sees only the six tools that read. Anything else is refused, here and in the API. It protects against a bot's mistakes and is no lock: a bot that can run commands on a machine that reaches Michi can call the API without a token.

## Connect Hermes

Tested with [Hermes](https://hermes-agent.nousresearch.com) 1.1.0. The token goes into the `.env` of the profile, and never into `config.yaml`. This makes one and puts it there without showing it:

```sh
(umask 077; printf '\nMICHI_MCP_TOKEN=%s\n' "$(michi token add "Study bot")" >> ~/.hermes/.env)
hermes config set mcp_servers.michi.url http://127.0.0.1:27800/mcp
hermes config set mcp_servers.michi.headers.Authorization 'Bearer ${MICHI_MCP_TOKEN}'
hermes mcp test michi
```

`mcp test` says “Connected” and “Tools discovered: 14”. A chat that is open needs `/reload mcp` or `/new`. In Hermes, the tools are called `mcp__michi__today` and so on.

[skills/michi/SKILL.md](../skills/michi/SKILL.md) tells a bot when to use which tool, and how to talk about the numbers. To use it, copy the folder into `skills/` of the profile.

## Connect another client

Any client that can send a header with streamable HTTP works, on a device that can reach Michi. For Claude Code:

```sh
claude mcp add --scope user --transport http michi http://127.0.0.1:27800/mcp --header "Authorization: Bearer $TOKEN"
```

For clients with a JSON file:

```json
{
  "mcpServers": {
    "michi": {
      "type": "http",
      "url": "http://127.0.0.1:27800/mcp",
      "headers": { "Authorization": "Bearer michi_…" }
    }
  }
}
```

A client in the cloud can't connect, since Michi isn't on the internet.

## Check it

With a real client, against a second Michi with an empty database:

```sh
cargo build
uv run --with mcp scripts/mcp-check.py
```

`tests/mcp.rs` has the rules in detail, and needs no client.

| Answer | Reason |
|---|---|
| 401 | The token is missing, wrong or revoked |
| 403 | A page of another website sent the request |
| 405 for GET | As it should be: there are no sessions to listen to |
| 406 | The client doesn't accept both `application/json` and `text/event-stream` |
| 421 | The request was for another host name |

## Try it with a model

The names and descriptions decide whether a model picks the right tool. After a change to them, ask a real one, with the made-up log and never with your own:

```sh
mkdir -m 700 tokens
cargo run --example demo -- --now --tokens tokens
```

`--now` moves the made-up log so that it ends today. Connect a bot to `http://127.0.0.1:27899/mcp` with the token in `tokens/change.token`, and ask “how much did I read this week?”. Delete the folder afterwards.
