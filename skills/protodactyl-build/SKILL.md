---
name: protodactyl-build
description: Use when the user wants app or website code written from an approved Protodactyl mockup, or asks to implement a screen that exists in design/screens/.
argument-hint: "[screen or framework]"
---

# Build an app from its mockup

The mockup in `design/` is the specification. If the user has not approved it, ask before building.

Find the target: `web`, `flutter`, `compose` or `rn`. Store it once with `protodactyl config set targets=<target>`.

## Web: generate the pages

Do not write the pages by hand, and do not read `protodactyl context` first.

1. Run `protodactyl scaffold html --check`. It writes one page for each screen (the first screen is `index.html`), a shared `screens.css`, `tokens.css` and the fonts. The pages already match the mockup: every element carries its `data-mock-id`, states are in the page (`page.html?state=<name>`), links follow the flows, the mockup's motion is in `screens.css` and `motion.js` (off for people who ask for reduced motion), and the addresses for `compare` are recorded. `--out <folder>` chooses the folder and `--stylesheet styles.css` the stylesheet's name. When the user wants a single CSS file, add `--one-stylesheet`: the tokens then go in it too. `--check` compares every page with the mockup in the same command.
2. When it says that all pages match, the pages are done, load nothing from outside and need no build step: do not compare them again, do not search or read them, and do not take pictures of them unless the user asks. If they ask, take all pictures in one step and open all of them in the next.
3. Make only the changes the user asked for that a mockup cannot hold: real data, form behavior, file names, moving the markup into the app's framework. Keep the classes and the `data-mock-id` attributes. Keep `tokens.css` as its own file and do not read it. Open a page only when you have to change it.
4. After such changes, compare once more and fix what it reports (`protodactyl-check`).

## Flutter, Compose and React Native: write the screens

1. Export the tokens and use them for every color, space, radius and type style: `protodactyl token export --target <target> --out <file>`.
2. Use the mockup's font, or every text differs in width. Tell the user if the app has no copy of the font; do not search their disk for one.
3. For each screen, run `protodactyl context <screen> --target <target>` once. It lists every element with its size, spacing, tokens, states and flows. Read this instead of the raw JSON files or a picture. A value it does not print is the default: no gap, no padding, `start` alignment, left-aligned text.
4. Write the screen. Tag each element with its mockup id, using the pattern that `context` prints. The check depends on these tags.
5. Build every state that `context` lists (such as `loading` and `error`), and the navigation from its flows. Build the motion too: the Motion section gives the times, the curves and the framework's own tool for each. Turn it off when the system asks for reduced motion.
6. Check each screen with `protodactyl-check` before starting the next one, so one mistake is not repeated on every screen.

If the mockup is wrong or cannot be built, change the mockup and tell the user. Do not let the code and the design drift apart. After a mockup change on the web, run `protodactyl scaffold html --force` again only if you have not edited the pages; otherwise make the same change by hand.

Framework setup: `protodactyl guide --topic compare --target <target>`.
