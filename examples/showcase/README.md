# Showcase projects

These two projects are the source of the pictures in the main README.

- `food` is a phone app with three linked screens. `ops.json` holds the operations that create it, as an example of what an agent writes.
- `store` is a web dashboard. `dashboard.html` is the built page, and `design/` was imported from it with `protodactyl import web`.

Open one in the editor from the repository root:

```sh
protodactyl serve --project examples/showcase/food
```

Create `food` again from its operations:

```sh
cd examples/showcase/food
rm -rf design
protodactyl init --kit ios --name Foodie
protodactyl apply ops.json
protodactyl flow start home
protodactyl config set targets=web
```

Compare the store page with its design:

```sh
protodactyl compare dashboard --project examples/showcase/store --target web
```

`npm run screenshots` in the `editor` folder takes the pictures again. For the compare picture it works on a copy of `dashboard.html` with three deliberate mistakes.
