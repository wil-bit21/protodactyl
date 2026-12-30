---
name: protodactyl-mockup
description: Use when the user wants to mock up, sketch, design, prototype or restyle app or website screens before they are built, or to change an existing Protodactyl mockup in design/.
argument-hint: "[what to draw or change]"
---

# Mock up screens with Protodactyl

The result is mockup files in `design/`. Write no application code here. This page is all you need: do not read the guide or the files in `design/`, and do not look around the folder first.

## Draw

You draw the screens. Send the whole app in one command. It creates `design/` when there is none, applies everything or nothing, checks the layout and draws the pictures:

```sh
protodactyl sketch - --kit ios --target web <<'EOF'
...the sketch...
EOF
```

| Look | Flags for the first sketch | Device |
| --- | --- | --- |
| iPhone | `--kit ios` | `iphone-15` |
| Android | `--kit material3` | `pixel-8` |
| Website | `--kit ios --target web` | `web-mobile`, `web-desktop` |

Without a POSIX shell, write the sketch to a file and pass its name instead of `-`.

A line is `kind[#id] "text" attributes -> target`; indent children by two spaces:

```
color.primary #2F6B4F
component plant-card
  row pad=12 gap=12 bg=surface r=lg shadow=sm
    img $photo 72x72 r=md
    col gap=2 grow
      label $name
      caption $care muted
    box pad=4,10 r=full bg=$tint
      caption $stock
screen shop iphone-15 gap=12
  large-title "Fern & Co"
  search-bar "Search plants"
  chip-row All|Indoor|Outdoor
  scroll pad=16 gap=12
    plant-card#monstera nature/monstera "Monstera" "Bright light · $24.00" "In stock" tint=#CFE8D5 -> plant
screen plant iphone-15
  app-bar "" -> back
  scroll pad=16 gap=16
    img nature/monstera h=220 r=lg
    col gap=4
      title "Monstera"
      body "Easy to grow, with large split leaves" muted
    col pad=0,16 bg=surface r=lg
      row pad=14,0 gap=12
        icon square color=on-surface-variant
        body "Ceramic pot" grow
        body "$8.00" muted
  bar
    btn#add "Add to cart" -> shop
```

## Change

Never draw a finished screen again for a change. Send only the steps, all of them in one `protodactyl sketch -`:

```
color.primary #1D4ED8
edit shop
  > chip-row before search-bar
  ~ monstera "Monstera Deliciosa"
  - pothos
  + into scroll
    plant-card#fern nature/fern "Boston Fern" "Shade · $15.00" "2 left" tint=#F6E0B5
edit plant-card
  = root
    col pad=12 gap=8 bg=surface r=lg
      img $photo h=120 r=md
      label $name color=primary
      caption $care muted
      caption $stock color=$tint
edit plant@sold-out
  - scroll bar
  + into root
    col grow center gap=16
      headline "Sold out" center
      btn#browse "Browse plants" -> shop
```

`~ id` changes text, attributes or link. `+ before|after|into|first id` adds the lines under it. `- id` removes. `> id before|after|into id` moves. `= id` draws an element again. `root` is the outermost element of a screen or component. `edit screen@state` makes a state (empty, loading, error) and leaves the screen alone; only `~`, `+`, `-`. Change what repeats once, in its component; one use of it takes its own texts, `tint`, `bg` and `border`. `drop shop`, before all other steps, deletes a screen.

If you do not know the ids, `protodactyl inspect <screen> --format sketch` prints a screen in a few lines. The user can also edit the mockup by hand in the browser, so read a screen this way before you change it in a later conversation.

## Notation

- Containers: `col` `row` `grid cols=2` `scroll` (takes the remaining height) `bar` (fixed at the bottom, after the scroll) `box` (hugs its content) `stack` `spacer` `divider`.
- Text: `title` `headline` `body` `label` `caption`. `icon <lucide name>`, solid with `-filled` (`icon heart-filled`). `btn "Label"` (full width; `kind=tinted`, `kind=plain` for a less important one; `icon=plus` `hug`).
- `img place/lisbon` is a real photo: `food/` `people/` `product/` `place/` `interior/` or `nature/` and any word; the same words give the same picture everywhere. `img lisbon` is only a soft blur. `r=full` for a face. A plain colored block is `box 72x72 bg=#F2C9A8 r=md`.
- Ready-made: `app-bar "Title"`, `large-title "Title"`, `search-bar "Hint"`, `chip-row A|B`, `list-row "Title" "Subtitle" leading=<icon>`, `card "Title" "meta"`, `tab-bar house:Home|user:Account selected=2`, `text-field "Label" "Hint"`, `toast "Text"`. Use `search-bar` and `text-field` for every input: only they become real fields in the built page. They bring their own side padding and drop it inside a padded parent; give your own containers `pad=16`.
- `$name`s of a component: quoted values fill the texts in order, a bare word the `img $photo`, and `tint=#A9CDB4` a color `bg=$tint`.
- Attributes: `w` `h` `72x72` `pad=16` `pad=12,16` (vertical, horizontal) `gap` `align` `justify=between` `bg` `color` `r` `shadow=sm` `border=outline-variant` `lines=1` `opacity` `abs=x,y`. Flags: `grow` (take the space left) `fill` (full width) `hug` `center` `muted` `hidden`.
- Colors: `primary` `on-primary` `surface` `surface-container` `on-surface` `on-surface-variant` `outline-variant` or `#RRGGBB`. Spacing: numbers or `xs` to `xl`. Radius: numbers, `sm` to `xl` or `full`.
- Without `#id` an id comes from the quoted text (`add-to-cart`), else from the kind; in a component `name` also finds the element that shows `$name`. Ids are unique in a screen.
- Links: `-> screen`, `back`, `state:name`, `overlay:screen`, `close`. A link goes on the line that uses a component, never inside the component; draw a part that holds several links, such as a sidebar, on each screen.
- Motion, as the real app will have it: after a link target `push:300` `modal` `fade-through:200` (tabs) `expand` (card to detail) `instant`, `:spring` to change the easing; links to a state animate by themselves. `enter=slide-up:300:stagger=50` on a list's container, `enter=pop`, `loop=spin|pulse|shimmer`, `press=scale|ripple`. Loading: `skeleton-list`, `spinner`.
- A sheet or dialog is a screen of its own, drawn over the screen that opens it: `screen add iphone-15 bg=#00000066`, then `spacer`, then `col pad=16 gap=16 bg=surface r=xl`; open it with `-> overlay:add`.
- Devices: `iphone-15` `pixel-8` `web-mobile` `web-desktop`.

## Design it like a finished product

What the request says about the look comes before these rules.

- Use every text in the request word for word. Every screen has its title, every number its label, every field its hint. Invent no other content.
- Show on each screen where the user is: the right tab or menu item is selected.
- One accent color, for the main button and what is selected. Photos, covers and people are real photos (`img food/ramen`), but if the request asks for plain or colored blocks, use no `img` at all: a `box` in a soft, distinct color per subject, the same on every screen (`box 72x72 bg=$tint r=md` in a component).
- Each text has its own weight: the name first, details `muted`, and the one value people look for in `color=primary`.
- The name of the thing a screen is about is a `title` in the content, not small in the app bar.
- Put related rows in one card (`bg=surface r=lg`) with a `divider` between them, prices and values aligned at the right edge, a total in `headline`.
- What needs attention or is selected is marked on its whole row or card, with a soft `bg` or a `border`, not only by a small text.
- The main action of a phone screen sits in `bar`; the button next to or under it is quieter.
- `list-row` has a chevron: use it only for rows that open something. A choice is a `row` with `icon square` or `icon circle`.
- 4 to 8 between things that belong together, 16 to 24 between groups. A subtitle sits right under its title.
- An empty state is one centered group: a large icon, the message, the button.

## Give it the app's motion

The user runs the mockup in Preview, so it should move like the app will. Add this while drawing, in the same sketch:

| In the app | In the mockup |
| --- | --- |
| Open a detail screen | `-> detail push:300`; the way back plays it in reverse |
| Full-screen form or player | `-> compose modal:300` |
| Bottom sheet, dialog, toast | `-> overlay:sheet`; it slides up at the bottom and scales in at the center |
| Switch tabs | `-> search fade-through:200` (Material) or `-> search instant` (iOS) |
| Card grows into its detail screen | `-> detail expand:350` |
| Toggle, expand, select, load | `-> state:on`; what changed moves, resizes and recolors in 250 ms |
| List appears | `enter=slide-up:300:stagger=50` on the container of the rows |
| Loading | `skeleton-list` or `loop=shimmer` on a placeholder block; `spinner` in a button |
| Press a card or button | `press=scale`, `press=ripple` (Android) or `press=highlight` |

One entrance for a screen, 150 to 400 ms, loops only for loading or something live. Look at it with `protodactyl play home` (the screen opening) or `protodactyl play home/card` (a tap on a linked node): one picture, six moments from left to right. All other pictures and checks show everything at rest, so motion never causes a finding. All types and easings: the Motion part of `protodactyl guide --topic sketch`.

## Check, then stop

Every further command sends this whole conversation again, so use as few as you can.

1. Fix every finding of `layout checks` with `~` steps, all in one sketch. `TEXT_CUT`, `TEXT_OVERLAP`, `OFF_SCREEN` and `LOW_CONTRAST` name the element.
2. When the checks report no problems, open the file after `picture` once. It holds all changed screens side by side. Compare it with the request sentence by sentence: is every text, state and mark there? Then judge balance, spacing and hierarchy. Correct what is wrong in one sketch.
3. After a change of only colors or wording with no findings, the picture is not needed.
4. The `links` lines list every tap. Do not check again with `inspect`, `render` or `validate`, and do not read `design/`.
5. An error names the line and suggests the fix. Correct that line and send the sketch again.

`protodactyl undo` takes the last change back.

## Review

Run `protodactyl serve --no-open` in the background and give the user the URL. There they can move, resize, retype and restyle everything by hand; you both work on the same files. `protodactyl diff` shows what changed since the last commit, before and after. When they approve, continue with `protodactyl-build`.

Everything else (all attributes, states, tokens, parts): `protodactyl guide --topic sketch`. For what a sketch cannot say, such as variants and gradients, use `protodactyl apply` (`protodactyl guide --topic authoring`).
