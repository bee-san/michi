# Work on Michi

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build && python3 scripts/e2e.py
```

After a change to the pages, also run the [browser check](UI.md#look-at-them-and-check-them). The tests run every example in `docs/API.md`; `MICHI_UPDATE_DOCS=1 cargo test --test docs` writes new answers into it.

The [demo](INSTALL.md#try-the-demo) has a made-up log to work with.
