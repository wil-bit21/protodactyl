---
name: protodactyl-check
description: Use when the user wants to check, compare or verify a built screen against its Protodactyl mockup, asks why the app does not match the design, or wants a design check in a script or CI.
---

# Check a built screen against its mockup

1. Tell Protodactyl where the screen is, once per screen:
   - Web: pages written by `protodactyl scaffold html` are recorded already. For any other page: `protodactyl scaffold web <screen> --url http://localhost:5173/<path>`. An HTML file path works too. Start the dev server first.
   - Flutter, Compose, React Native: `protodactyl scaffold <target> <screen>`. The adapter must be installed; see `protodactyl guide --topic compare --target <target>`.
2. Run `protodactyl compare <screen> --target <target>`. Use `<screen>@<state>` for a state and `--all` for every screen.
3. Fix `error` findings first, then `warn`. Each finding names the element, the expected and actual value and a hint. A finding sits at the cause, so a wrong padding on a parent is one finding.
4. Compare again until it passes.

| Exit code | Meaning |
| --- | --- |
| 0 | The screen matches |
| 3 | There are differences to fix (`--strict` counts warnings too) |
| 4 | The capture failed: the page is not running, or no browser or toolchain was found |

- Many `size` errors of a few pixels on text mean the app uses another font than the mockup. On the web, link the file from `protodactyl token export`, which carries the font. Do not tune the widths one by one.
- If the same findings remain after two rounds of fixes, stop and show them to the user.
- `compare --all` prints the summary and then the errors and warnings of every failing screen. Do not open the report files as well.
- An `info` finding that asks for a tag means the element was matched by guessing. Add the tag.
- Do not raise tolerances or change the mockup to make a check pass, unless the user decides that the design is wrong.
- The report is in `design/.protodactyl/reports/`. `protodactyl report open` shows it to the user. Read the text output yourself; the pictures are rarely needed.
