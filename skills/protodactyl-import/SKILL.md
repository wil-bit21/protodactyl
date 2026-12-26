---
name: protodactyl-import
description: Use when the user already has a running app or website and wants its screens turned into editable Protodactyl mockups, for example to redesign it.
---

# Turn an existing app into mockups

1. Run `protodactyl init --target <web|rn|flutter|compose>` if there is no `design/` folder.
2. Import a screen. The app must be running, except for an HTML file:

   ```sh
   protodactyl import web dashboard --url http://localhost:5173/dashboard --device web-desktop
   protodactyl import rn --all
   ```

   Flutter and Compose import through their test tooling: run `protodactyl scaffold <target> <screen>` first.
3. Read `report.md` in the newest folder under `design/.protodactyl/imports/`. It lists generated ids, guessed layouts and new tokens.
4. Render the draft with `protodactyl render <screen> --out <file.png>` and look at it next to the app. Fixed widths can come through as content-sized; fix those with `protodactyl node set`.
5. Rename generated tokens: `protodactyl token rename <old> <new>` updates every reference.
6. Tag the app's elements with the ids from the draft (`data-mock-id` on the web), so `protodactyl-check` can match them.

Tell the user that an import is a draft, and what you had to correct. Then change the design with `protodactyl-mockup`.
