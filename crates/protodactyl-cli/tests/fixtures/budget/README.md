# Budget fixtures

`web-login/` is a saved capture of `examples/web` screen `login` (`capture.json` and `capture.png`). The compare budget test in `budget.rs` compares against it so the timing never includes a browser.

Regenerate it after changing `examples/web`, its design, or the capture format. Microsoft Edge must be installed.

```sh
BLESS=1 cargo test -p protodactyl-cli --locked --test e2e_web bless_budget_fixture -- --ignored
```

Then run the budget. A release build needs the editor built first (`npm ci` and `npm run build` in `editor/`); to time the command line without it, set `PROTODACTYL_ALLOW_MISSING_EDITOR=1`.

```sh
cargo test --release -p protodactyl-cli --locked --test budget -- --nocapture
```
