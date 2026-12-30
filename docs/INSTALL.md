# Install Michi

You need a current [Rust](https://rustup.rs), a C compiler and Git. Michi is made for Linux. macOS and Windows aren't tested.

```sh
cargo install --locked --git https://github.com/bee-san/michi
michi serve
```

Open <http://localhost:27800>. Set your time zone and a goal, then connect your apps in Settings. The log is one SQLite file, `~/.local/share/michi/michi.db`.

**Michi has no login. Never put it on the open internet.** [Who can reach it](DEPLOY.md#who-can-reach-it) says how to open it from your phone.

- **Anki:** start Michi with `MICHI_ANKI_DIR` set to the folder that has `collection.anki2` in it. [More about that](INGEST.md#where-it-is)
- **Words:** in a clone of the repository, `deploy/dictionary.sh` downloads the dictionary that Michi counts words with (202 MB). Everything else works without it. [More about that](DEPLOY.md#the-dictionary)
- **All the time, and from other devices:** [DEPLOY.md](DEPLOY.md)
- **Every command and setting:** [COMMANDS.md](COMMANDS.md)

From a clone, `cargo install --locked --path .` does the same as the first command.

## Update

Make a [backup](DEPLOY.md#backups) first: a newer Michi changes the database when it starts, and an older one can't open it any more. Then run the `cargo install` command again and restart Michi. If it runs as a service, [DEPLOY.md](DEPLOY.md#update) has the steps.

## Try the demo

This opens Michi with a made-up log:

```sh
git clone https://github.com/bee-san/michi
cd michi
cargo run --example demo -- --story
```

Open <http://localhost:27899>. It is a Friday morning there. `curl -X POST localhost:27899/demo/next` moves the day on, in six steps, and `/demo/reset` begins it again. Nothing is kept when you stop it.
