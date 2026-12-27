---
name: protodactyl-mockup
description: Use when the user wants to mock up, sketch, design, prototype or restyle app or website screens before they are built, or to change an existing Protodactyl mockup in design/.
argument-hint: "[what to draw or change]"
---

# Mock up screens with Protodactyl

The result is mockup files in `design/`. Write no application code here. This page is all you need: do not read the guide, the token file or the JSON in `design/` first.

## Draw

Send the whole app in one command. It creates `design/` when there is none, applies everything or nothing, checks the layout and draws the pictures:

```sh
protodactyl sketch - --kit ios --target web <<'EOF'
...the sketch...
EOF
```

| Look | Flags | Device |
| --- | --- | --- |
| iPhone | `--kit ios` | `iphone-15` |
| Android | `--kit material3` | `pixel-8` |
| Website | `--kit ios --target web` | `web-mobile`, `web-desktop` |

Without a POSIX shell, write the sketch to a file and pass its name instead of `-`. A sketch looks like this:

```
color.primary #2F6B4F
component plant-card
  row pad=12 gap=12 bg=surface r=lg shadow=sm
    img $photo 72x72 r=md
    col gap=2 grow
      label $name
      caption $care muted
screen shop iphone-15 gap=12
  large-title "Fern & Co"
  search-bar "Search plants"
  chip-row All|Indoor|Outdoor
  scroll pad=16 gap=12
    plant-card#monstera monstera "Monstera" "Bright light · $24.00" -> plant
    plant-card#pothos pothos "Golden Pothos" "Low light · $12.00"
screen plant iphone-15
  app-bar "Monstera" -> back
  scroll pad=16 gap=16
    img monstera h=200 r=lg
    body "Easy to grow, with large split leaves" muted
    row justify=between
      body "Ceramic pot"
      body "$8.00" muted
  bar
    btn#add "Add to cart" -> shop
```

- A line is `kind[#id] "text" attributes -> target`. Indent children by two spaces.
- Containers: `col`, `row`, `grid cols=2`, `scroll` (takes the remaining height), `bar` (bottom bar), `box`, `stack`, `spacer`, `divider`.
- Text: `title`, `headline`, `body`, `label`, `caption`. Also `icon <name>`, `btn "Label"` (full width; `kind=tinted`, `icon=plus`, `hug` for a narrow one).
- Pictures: `img <subject>` draws a photo placeholder. For a plain colored block write `box 72x72 bg=surface-container r=md`.
- Ready-made: `app-bar "Title"`, `large-title "Title"`, `search-bar "Hint"`, `chip-row A|B|C`, `list-row "Title" "Subtitle" leading=<icon>`, `card "Title" "meta"`, `tab-bar house:Home|user:Account`, `text-field "Label" "Hint"`, `toast "Text"`.
- A `component` is drawn once and used by its name. `$name` marks what each use fills in: quoted values fill texts in order, a bare word fills the picture. Colors cannot be filled in.
- Attributes: `w` `h` `72x72` `pad=16` `pad=12,16` `gap` `align` `justify=between` `bg` `color` `r` `shadow=sm` `border=outline-variant` `lines=1` `opacity`. Flags: `grow` (take the space that is left) `fill` (full width) `hug` `center` `muted` `hidden`.
- Colors are token names: `primary`, `on-primary`, `surface`, `surface-container`, `on-surface`, `on-surface-variant`, `outline-variant`. Spacing and radius take numbers or `xs` `sm` `md` `lg` `xl`.
- An id comes from `#id`, else from the quoted text (`"Add to cart"` is `add-to-cart`), else from the kind.
- Links: `-> screen`, `-> back`, `-> state:name`, `-> overlay:screen`.

## Change

Never draw a finished screen again for a change. Send only the steps, all of them in one `protodactyl sketch -`:

```
color.primary #1D4ED8
edit shop
  > chip-row before search-bar
  ~ monstera "Monstera Deliciosa"
  - pothos
  + into scroll
    plant-card#fern fern "Boston Fern" "Shade · $15.00"
edit plant-card
  ~ label color=primary
edit plant@sold-out
  - scroll bar
  + into root
    col grow center gap=16
      headline "Sold out" center
      btn#browse "Browse plants" -> shop
```

`~ id` changes text, attributes or the link. `+ before|after|into|first id` adds the lines under it. `- id` removes. `> id before|after|into id` moves. `= id` draws one element again. `root` is the outermost element of a screen or component. `edit screen@state` adds a state such as empty, loading or error and leaves the screen itself alone; it takes `~`, `+` and `-`.

## Check and review

The command answers with four things: what it wrote, `layout checks`, the `picture` to open, and the ids of new screens (`x*` means its parts are named `x-…`).

1. Fix every finding with `~` steps, all in one sketch. `TEXT_CUT`, `TEXT_OVERLAP`, `OFF_SCREEN` and `LOW_CONTRAST` name the element.
2. When the checks report no problems, open the `picture` once. It holds all changed screens side by side, so do not open the single renders. Judge what the checks cannot: balance, spacing, hierarchy, and whether it looks like a real app.
3. After a change of only colors or wording with no findings, the picture is not needed.
4. An error names the line and suggests the fix. Correct that line and send the sketch again.

For review, run `protodactyl serve --no-open` in the background and give the user the URL. When they approve, continue with `protodactyl-build`.

Everything else (all attributes, states, tokens, parts): `protodactyl guide --topic sketch`. For what a sketch cannot say, such as variants and gradients, use `protodactyl apply` (`protodactyl guide --topic authoring`).
