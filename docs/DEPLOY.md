# Running it all the time

**Michi has no login. Never put it on the open internet.** Whoever can open the page can read the log, change it and delete from it.

## Who can reach it

Michi asks nobody for a password or a key, so your network is the whole lock.

- **As it comes, only the machine it runs on.** It listens on `127.0.0.1:27800`.
- **For your phone and other devices, use a private network** such as [Tailscale](https://tailscale.com) or WireGuard. Everything in that network can then read and change the log, so take a lost device out of it.
- **Don't forward a port to it in your router, and don't use Tailscale Funnel or a public tunnel.** If you have to go through a public server, put a login in front of all of Michi, `/api` and `/mcp` too. The apps can't get through such a login.
- **On a shared machine,** every user of it can open `127.0.0.1:27800`.

Requests from pages of other websites are refused, and so are requests for a name that isn't `MICHI_HOST`. That protects against a web page you happen to visit. It is no login.

The tokens for [bots](MCP.md) say which bot is asking. They don't lock the API, which answers without one.

### With Tailscale

This gives Michi an address with HTTPS that only your own devices can open. Take the name of the machine from `tailscale status`:

```sh
echo 'MICHI_HOST=machine.your-tailnet.ts.net' >> ~/.config/michi.env
systemctl --user restart michi
tailscale serve --bg 27800
```

Then enter `https://machine.your-tailnet.ts.net` in the apps.

### In your home network

`MICHI_BIND=0.0.0.0:27800` lets every device in the same network in, guests and televisions too, without encryption. `MICHI_HOST` is then the name or address you type, without the port.

## As a service on Linux

In a clone of the repository:

```sh
cargo build --release --locked
install -Dm755 target/release/michi ~/.local/bin/michi
install -Dm644 deploy/michi.service ~/.config/systemd/user/michi.service
install -Dm600 deploy/michi.env ~/.config/michi.env
mkdir -p ~/.local/share/michi
systemctl --user daemon-reload
systemctl --user enable --now michi
curl http://127.0.0.1:27800/health
```

`loginctl enable-linger` keeps it running while you aren't logged in. The settings are in `~/.config/michi.env`; restart Michi after a change. If something is wrong, `journalctl --user -u michi -n 50` says what.

The service may use 384 MB of memory. It needs about 60 MB, and up to about 245 MB for a moment while it reads a large Anki collection.

If Michi gets Anki's collection over SSH, it runs `ssh` without its configuration files. So the host has to be in `known_hosts`, and `MICHI_ANKI_SSH` needs the real name or address.

## The dictionary

Michi counts words with SudachiDict core. It isn't in the program or the repository:

```sh
deploy/dictionary.sh
```

This downloads 77 MB from GitHub, compares the hash, and puts 202 MB and the licences into `~/.local/share/michi/dictionary`. Restart Michi afterwards. Without the dictionary everything else works, and no words are counted.

Another version can write a word another way (`key` in the table `words`), and that word would then be new again. So don't change it without a reason.

## Backups

Michi makes none. Everything is in one file, and this copies it while Michi runs:

```sh
sqlite3 ~/.local/share/michi/michi.db ".backup michi-copy.db"
```

Anki and the files of the apps can be read again. Time you added by hand, corrections, goals and tokens are only in that file.

**After Delete the Text,** copies from before still have the text of the lines, if it was kept.

## Update

Make a copy of the database first, as above: a newer Michi changes the database when it starts, and an older one can't open it any more.

```sh
git pull
cargo build --release --locked
install -Dm755 target/release/michi ~/.local/bin/michi
systemctl --user restart michi
```

To go back, stop Michi, build the old version, and put the copy in the place of `michi.db`. Delete `michi.db-wal` and `michi.db-shm`. What was logged since the copy is gone.
