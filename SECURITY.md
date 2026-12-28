# Security

## Michi has no login

This is on purpose, and it decides where you can run it. Whoever can reach Michi can read the log, change it and delete from it. As it comes, only the machine it runs on can. **Never put it on the open internet.** [docs/DEPLOY.md](docs/DEPLOY.md#who-can-reach-it) has safe ways to use it from other devices.

So these are not security holes:

- The API answers without a token.
- Somebody in the same private network can change the log.

These are, and a report is welcome:

- A web page of another site can read or change the log of somebody who visits it.
- A file or a request from an app makes Michi run code, or read or write files it shouldn't.
- A title, a cover or a line of text runs as code in the page.
- A bot with a read-only token changes something through `/mcp`.
- Michi sends more to another site than [docs/COVERS.md](docs/COVERS.md#what-leaves-the-server) says.

## Report something

Please don't open a public issue. Use [Report a vulnerability](https://github.com/bee-san/michi/security/advisories/new), or write to github@skerritt.blog. Leave your own log and tokens out of it: the demo (`cargo run --example demo -- --story`) is good for showing a problem.

Only the newest version on `main` gets fixes.
