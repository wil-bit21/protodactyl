# Sketch

A sketch is the shortest way to draw and change screens. Write a few indented lines to a file and run `protodactyl sketch <file>` (or `-` for stdin). One command applies the sketch as a single undo step, checks the layout, renders the screens that changed to `design/.protodactyl/renders/` and prints the ids of new screens. When several screens changed, the `picture` it names shows them side by side. With `--kit ios` or `--kit material3` (and `--target web` for a website) it creates the project first when there is none. A mistake changes nothing and names its line. `--dry-run` shows the diff, `--no-render` skips the pictures and `protodactyl sketch --ids [screen]` prints ids later.

A sketch writes the same JSON files as `protodactyl apply`. Use `apply` for what a sketch cannot say: variants of your own components, gradients, per-platform values and custom devices.

```sketch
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

## Lines

A line without indentation is a statement. Lines indented under it belong to it. Indent with two spaces. `//` starts a comment line.

| Statement | Meaning |
| --- | --- |
| `screen <id> [device] ["Name"]` | Draw a screen from the elements under it. Drawing an existing screen again replaces its elements and keeps its states. Attributes after the id go to the root, which is a full-size column: `screen home gap=12`. |
| `component <id>` | Define a reusable element from the one element under it. `$name` in a text, icon or picture becomes a value that each use fills in, and so does a color: `bg=$tint`, filled with `tint=#CFE8D5` or `tint=primary`. |
| `edit <screen>`, `edit <screen>@<state>`, `edit <component>` | Change what exists with the steps under it. A state is created when it is missing. |
| `drop <screen>`, `drop <screen>@<state>`, `drop <component>` | Delete it. Put `drop` lines first. |
| `start <screen>` | Choose the first screen of the flow. Without it, the first screen drawn is the start. |
| `color.primary #0F766E` | Set a token. One value sets every mode, and the see-through tints of the old color follow it. Two values set light then dark. Also `space.md 20`, `radius.lg 16`, `type.title 28/700/34` (size, weight, line height). |

## Elements

`<kind>[#id] <values> <attributes> [-> target]`

| Kind | Draws |
| --- | --- |
| `col`, `row`, `grid`, `wrap`, `stack` | A container: full width, as high as its content. `row` centers its children vertically; one with `grow` or a height of 400 or more holds the columns of a page and stretches them. `stack` places children freely; give them `abs=x,y`. |
| `scroll` | A column that takes the remaining height and scrolls. |
| `bar` | A bottom bar: padded, above the home indicator. |
| `box` | A column as small as its content. With a size and a color it is a plain block: `box 72x72 bg=surface-container r=md`. |
| `spacer` | Empty space that pushes its neighbours apart. |
| `divider` | A hairline. |
| `title`, `headline`, `body`, `label`, `caption` and every other `type.` token | Text in that style: `caption "Free" muted`. `text "…" style=body` is the long form. |
| `icon <name>` | A 24 by 24 icon. `-filled` at the end of a name fills it: `icon heart-filled`. Names: `protodactyl icon search <word>`. |
| `img <subject>` | A picture, full width and 160 high unless sized. One word draws a placeholder for that subject; `nature/fern` picks a bundled photo of that category; `photo:<id>` pins one. |
| `btn "Label"` | The kit's button. `kind=tinted`, `icon=plus`, `hug` for a narrow one. It is full width, but narrow in a `row` that holds other things than buttons. |
| any component id | That component. Quoted values fill its texts in order, bare words fill its pictures and icons, `name=value` sets one value or variant. One use also takes its own `w`, `h`, `bg`, `border`, `r`, `shadow`, `opacity`, `enter`, `loop` and `press`; everything else is changed in the component. |
| `app-bar "Title"` | Top bar with a back button. `action=search` adds an icon at the end. `-> back` links the back button. |
| `large-title "Title"`, `sheet "Title"`, `toast "Text"` | Ready-made parts. |
| `search-bar "Placeholder"`, `text-field "Label" "Placeholder"` | Fields. |
| `chip-row A\|B\|C` | Filter chips. `selected=2`. |
| `list-row "Title" "Subtitle"` | A list row. `leading=<icon>` or `avatar="Ana Ruiz"`. |
| `card "Title" "meta"` | A photo card. `category=nature`. |
| `tab-bar house:Home\|search:Search` | Bottom tabs, each `icon:Label`. `selected=2`. Give the `scroll` above it `pad=0,0,100`. With a `bar` or another part under the `scroll`, the tabs stand below that part instead of over it. |
| `skeleton`, `skeleton-list rows=5`, `spinner size=28` | Loading lines, a list of rows that shimmer, a spinner that turns. |
| `keyboard`, `status-pad` | An on-screen keyboard, room for the status bar. |

The first screen element clears the status bar by itself.

Attributes:

| Attribute | Values |
| --- | --- |
| `w`, `h`, or `72x72` | A number, `fill` or `hug`. Also `minw`, `maxw`, `minh`, `maxh`. |
| `pad` | `16`, `12,16` (vertical, horizontal), `24,16,8` (top, sides, bottom) or four values. Token names work: `pad=md`. On a text, icon or picture it adds a container named `<id>-pad` around the element. |
| `gap` | A number or a `space` token name. |
| `align`, `justify` | `start`, `center`, `end`, `stretch`; `justify` also takes `between` and `around`. On text, `align` is the text alignment. |
| `cols` | Columns of a `grid`. |
| `bg`, `color` | A `color` token name or `#RRGGBB`. Both set the fill: the background of a container, the color of text and icons. `none` clears it. |
| `r` | A number or a `radius` token name. Four values set each corner. |
| `shadow` | `sm`, `md`, `lg` or `none`. |
| `border` | `outline-variant` or `outline-variant,2` (color, width). |
| `opacity`, `lines`, `role`, `fit`, `note` | `opacity=0.5`; `lines=2` cuts text with an ellipsis; `note="…"` is a remark for the builder. |
| `abs` | `abs=12,8` places it freely from the top left of its parent; a negative number measures from the right or bottom. |
| `enter`, `loop`, `press` | How it moves: see Motion below. |
| `safe` | `safe=top,bottom` keeps it clear of the system bars. |
| a dotted path | Any field of the node, as in `protodactyl schema node`: `layout.rows=2`. |

Flags: `fill` (full width; `h=fill` is full height), `grow` (take the space that is left), `hug`, `center`, `muted` (secondary text color), `scroll`, `clip`, `hidden`, `show`, `strike`, `underline`.

Links: `-> <screen>`, `-> back`, `-> overlay:<screen>`, `-> close`, `-> state:<name>`, `-> https://…` and `-> none` to remove a link. A word after the target sets how the change looks: `-> detail push:300`.

## Motion

Give a mockup the motion the finished app will have. Preview plays it, `context` hands it to the builder and `scaffold html` writes it into the pages. `render` and `compare` show everything at rest.

| In the app | In the mockup |
| --- | --- |
| Open a detail screen | `-> detail push:300`; the way back plays it in reverse |
| Full-screen form or player | `-> compose modal:300` |
| Bottom sheet, dialog, toast | `-> overlay:sheet`; it slides up at the bottom and scales in at the center |
| Switch tabs | `-> search fade-through:200` (Material) or `-> search instant` (iOS) |
| Card grows into its detail screen | `-> detail expand:350` |
| Toggle, expand, select, load | `-> state:on`; what changed moves, resizes and recolors in 250 ms |
| List appears | `enter=slide-up:300:stagger=50` on the container of the rows |
| Success mark, badge | `enter=pop` |
| Loading | `skeleton-list` or `loop=shimmer` on a placeholder block; `spinner` in a button |
| Press a card or button | `press=scale`, `press=ripple` (Android) or `press=highlight` |

| Part | Form |
| --- | --- |
| `enter=` plays once when the screen opens | `<type>[:<ms>[:<easing>]][:delay=<ms>][:stagger=<ms>]`. Types: `fade`, `slide-up`, `slide-down`, `slide-left`, `slide-right`, `scale`, `pop`. With `stagger` the children enter one after the other. |
| `loop=` repeats | `<type>[:<ms>][:delay=<ms>]`. Types: `spin`, `pulse`, `shimmer`, `bounce`, `blink`, `slide`. |
| `press=` answers a finger | `ripple`, `highlight`, `scale` or `none`. |
| after a link target | `<type>[:<ms>[:<easing>[:<direction>]]]`. Types: `instant`, `push`, `slide`, `modal`, `dissolve`, `zoom`, `shared-axis`, `fade-through`, `expand`, `smart`. Direction, for `push`, `slide`, `modal` and `shared-axis`: `left`, `right`, `up`, `down`. |

Easings: `linear`, `ease-in`, `ease-out`, `ease-in-out`, `standard`, `emphasized`, `spring`, `bounce` or four numbers of a cubic Bezier curve, `0.2,0,0,1`. Leave out what you do not need: each type has its own time and easing. A link to a screen is `push` and a link to a state is `smart` when nothing is said. `smart` pairs elements by id, so keep the ids the same in both. `enter=none` and `loop=none` remove motion.

Look at the motion before you hand it over: `protodactyl play home` draws the screen as it opens and `protodactyl play home/card` draws a tap on a linked node, each as one picture of six moments from left to right. `--frames` and `--ms` look closer.

Keep it as quiet as a real app: one entrance for a screen, 150 to 400 ms, and loops only for loading or something live.

## Layout checks

Every sketch reports what is wrong with the screens it drew, so a picture is not needed to find it:

| Code | Meaning |
| --- | --- |
| `TEXT_CUT` | A text is shortened with an ellipsis, or does not fit the box around it. |
| `TEXT_OVERLAP` | A text is drawn over another one, with nothing painted between them. |
| `OFF_SCREEN` | Content lies outside the screen and nothing scrolls to it. |
| `LOW_CONTRAST` | A text has less than 2.5 to 1 contrast with the plain color behind it. |

They never fail the command. `protodactyl validate` repeats `TEXT_OVERLAP` and `OFF_SCREEN` for the whole project.

## Ids

`#id` after the kind names an element. Without it the id comes from the quoted text (`"Add to cart"` becomes `add-to-cart`, at most four words) and otherwise from the kind (`scroll`, then `scroll-2`). The command prints the ids of each screen it draws as a nested list: `scroll[ramen tacos]` holds two elements, and `app-bar*` has parts whose ids start with `app-bar-`, such as `app-bar-title`. `--ids` prints them with their texts.

## Changing what exists

Under `edit`, each line is one step. `root` names the outermost element of a screen or a component. In a component, `name` also finds the element that shows `$name`.

| Step | Meaning |
| --- | --- |
| `~ <id> ["new text"] <attributes> [-> target]` | Change an element. On a component use, quoted text and `name=value` change its values. |
| `+ before <id>`, `+ after <id>`, `+ into <id>`, `+ first <id>` | Add the elements indented under the step. |
| `- <id> <id>` | Remove elements. Links from them go too. |
| `> <id> before <id>` | Move an element. Also `after`, `into` and `first`. |
| `= <id>` | Draw the element again from the one element under the step. It keeps its place and id. `= root` draws a whole component again; values it no longer shows are forgotten where it is used. |

```sketch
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

A state takes `~`, `+` and `-`. Its changes apply to that state only, so `edit plant@sold-out` leaves `plant` as it is. Render one with `protodactyl render plant@sold-out`.

## Sheets and dialogs

A sheet is a screen of its own with a see-through background: `screen add iphone-15 bg=#00000066`, a `spacer`, then the sheet. Open it with `-> overlay:add`. Its picture shows it over the screen that opens it.

## Reading a design as a sketch

`protodactyl inspect <screen> --format sketch` prints a screen in this notation, with the components it uses. It is the shortest way to read a design.
