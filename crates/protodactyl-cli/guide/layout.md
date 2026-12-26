# Layout rules

Read this before you build a screen with more than a few nodes. The rules below are what the renderer, `inspect` and `context` do, and a real app does the same. The `json ops` blocks are written for a project made with `protodactyl init --kit ios` and are applied in order to that one project, after the blocks of `protodactyl guide --topic authoring`: they use its `home` screen and make two more screens, `inbox` and `map`. On another kit read Using the examples on another kit in the authoring chapter and swap the token and component names first.

## Sizes, rows and columns

- Every frame lays out its children by `layout.mode`: `column`, `row`, `wrap`, `grid` or `none`. In `none` each child sits at its own `position`. Always set a mode on a frame that has children you want laid out.
- `size.w` and `size.h` take a number, a token such as `{space.xl}`, `"hug"` or `"fill"`. `hug` fits the content. `fill` takes the free space on the main axis, and on the cross axis stretches to the parent. Frames and text default to `hug`. A `rect`, `icon`, `image` or `ellipse` with no size is 0 by 0 and draws nothing, so always give those a `size`.
- `minW`, `maxW`, `minH` and `maxH` limit a size: `{ "w": "fill", "maxW": 340 }`.
- `gap` goes between children. `padding` goes inside the edges. A child with a fixed `size` does not need margins: put the space in the parent's `gap` and `padding`. There is no `margin` field.
- `align` (cross axis) is `start`, `center`, `end` or `stretch`. `justify` (main axis) is `start`, `center`, `end`, `space-between` or `space-around`. A row of an icon, a text that fills and an icon is `align: center` with the text `w: fill`.
- Run `protodactyl inspect <screen>` to see every node's box when something is not where you expect.

## L1. Fixed sizes do not shrink

A child whose main-axis size is a number or a dimension token keeps that size, even when its siblings need more room. It overflows the parent instead. A `hug` child shrinks when the row is too narrow, but never below its content's smallest width (the longest word of a text). A `fill` child takes what is left.

So a 40 by 40 avatar next to a long title stays 40 wide, and the title wraps or truncates. Give long titles `"maxLines": 1, "overflow": "ellipsis"` and `"w": "fill"`.

## L2. Text wraps between words

Text never breaks inside a word when it has room to wrap between words. A word wider than a fixed `w` still breaks. Give a text a `w` of `fill` (or a number) so it wraps at the container, and use `maxLines` to cap it. A text with `hug` width grows on one line.

## L3. Fill on an absolute child

An absolute child is one in a `none` frame, or a child with `position.absolute: true` in any frame. `"w": "fill"` stretches it to the parent's far edge and keeps the offset on the anchored side:

- `constraints.h` `left` (the default): left inset `x`, right inset 0.
- `right`: right inset `x`, left inset 0.
- `left-right`: both insets `x`. Use this for a bar with side margins.
- `center` and `scale`: the full parent width.

`"h": "fill"` works the same way with `top`, `bottom`, `top-bottom`, `center` and `scale` in `constraints.v`. Insets are measured from the parent's outer box, padding ignored.

## L4. Offsets are measured from the anchored edge

With `constraints.v: "bottom"`, `position.y` is the distance from the parent's bottom edge to the node's bottom edge, not from the top. `constraints.h: "right"` does the same for `x`. So a bar pinned to the bottom with `y: 0` sits on the bottom edge. `y: 756` would push it off the screen, and `render`, `inspect` and `context` warn with `ANCHOR_OFFSET_LARGE` when a bottom or right offset is more than half the parent: the hint gives the value you probably meant.

## L5. An instance size changes only the fields it names

`size` on an `instance` replaces `w`, `h`, `minW`, `maxW`, `minH` and `maxH` one by one. `{ "w": "fill" }` on a button keeps the button's own height. To reset an axis to content size write `"h": "hug"`. `position` and `constraints` on an instance still replace the component's whole.

## L6. Scrolling

A frame with `scroll` lays its children out at full size on the scrolled axes and clips them to its own box. `axis` is `x`, `y` or `both`. Optional `x` and `y` set how far it is scrolled, in design units, to draw a screen that is already scrolled. The scroll frame needs a size it can be smaller than its content: give it `fill` or a number on a scrolled axis. `hug` on a scrolled axis is the warning `SCROLL_HUG`, because the frame would grow to fit and never scroll.

Nodes that fall completely outside their scroll frame are marked off-screen. `compare` does not expect them in the built app, since lazy lists do not build them. Put what is always visible (header, search field, bars) outside the scroll frame and the list inside.

This block makes the feed on `home` scroll under its header, and shows it already scrolled in a state.

```json ops
[
  {
    "op": "node.set",
    "screen": "home",
    "id": "feed",
    "set": { "scroll": { "axis": "y" }, "size": { "w": "fill", "h": "fill" } }
  },
  {
    "op": "state.override",
    "screen": "home",
    "state": "scrolled",
    "override": { "target": "feed", "set": { "scroll": { "axis": "y", "y": 320 } } }
  }
]
```

## L7. Safe areas

A device has areas the app should not draw content into: the status bar and cutout at the top, the home indicator at the bottom. `safeArea` on a frame is a list of edges (`top`, `right`, `bottom`, `left`). The frame's padding on those edges grows by the device's inset, so its content stays clear of the system UI. The inset comes from the device profile and shows in `inspect` and `context` as, for example, `padding 8 + safe area 59`. `compare` uses the inset of the capture.

- `safeArea` works on frames with a layout mode other than `none`. On a `none` frame it does nothing and `validate` warns `SAFE_AREA_IGNORED`.
- `status-pad`, `app-bar`, `large-title`, `tab-bar`, `sheet` and `keyboard` already use it. A `safeArea` top adds the inset unless the layout proves that something at least as tall as the inset lies above the frame: an earlier sibling in a column that starts at the top, with a fixed height or a top inset it already added. So `status-pad` followed by `app-bar` leaves one inset, not two, and a `large-title` below a picture of fixed height leaves no blank band. In every other case the frame keeps its inset, even if that leaves a blank band: inside a `wrap`, `row`, `grid` or `none` parent, or below a sibling that is hidden, or whose height is `hug`, `fill` or comes from its text. Each state is decided on its own. `inspect` and `context` list only the edges that are applied. In your own bars add `"safeArea": ["bottom"]` to a bottom bar and `["top"]` to a header at the top.
- Do not also add 59 or 34 by hand: that doubles the gap.

## Bottom bars and floating bars

A bottom bar needs no special node. There are two patterns.

**A bar in the flow.** The screen root is a column. It holds the header, then a body that scrolls and fills the free space, then the bar. The body shrinks to what is left, so the bar always stays at the bottom and the body scrolls above it. Nothing needs reserved space. Use this for action bars with a button or two.

**A bar over the content.** A node with `position.absolute: true`, `constraints.v: "bottom"`, `constraints.h: "left-right"`, `size.w: "fill"` and `position.y: 0` is pinned to the bottom and covers what is under it. The `tab-bar`, `sheet`, `keyboard` and `toast` snippets are built this way. The scroll body does not know about it, so give the body bottom padding at least as tall as the bar (a tab bar is 49 plus the home-indicator inset). Without it the last item hides behind the bar.

**A floating bar.** A bar that does not touch the edge, such as a card with a button over a map, is the same absolute node with a `y` above the edge and `x` as the side margin: `constraints.h: "left-right"` with `x: 16` gives 16 on both sides, and `constraints.v: "bottom"` with `y: 40` puts its bottom edge 40 above the screen bottom. Put the home-indicator inset into `y` yourself, because `safeArea` has no effect in a `none` frame.

This block builds an `inbox` screen with a bar in the flow.

```json ops
[
  {
    "op": "screen.add",
    "id": "inbox",
    "name": "Inbox",
    "device": "iphone-15",
    "root": {
      "id": "root",
      "type": "frame",
      "fill": "{color.background}",
      "layout": { "mode": "column" },
      "size": { "w": "fill", "h": "fill" }
    }
  },
  {
    "op": "snippet.insert",
    "screen": "inbox",
    "parent": "root",
    "snippet": "app-bar",
    "params": { "title": "Inbox", "leading": "menu", "action": "pen-line" }
  },
  {
    "op": "node.add",
    "screen": "inbox",
    "parent": "root",
    "node": {
      "id": "body",
      "type": "frame",
      "fill": "{color.surface}",
      "layout": { "mode": "column" },
      "scroll": { "axis": "y" },
      "size": { "w": "fill", "h": "fill" }
    }
  },
  {
    "op": "snippet.insert",
    "screen": "inbox",
    "parent": "body",
    "id": "row-1",
    "snippet": "list-row",
    "params": { "title": "Maya Chen", "subtitle": "Are we still on for the tasting on Friday?", "avatar": "maya-chen" }
  },
  {
    "op": "snippet.insert",
    "screen": "inbox",
    "parent": "body",
    "id": "row-2",
    "snippet": "list-row",
    "params": { "title": "Roast & Co.", "subtitle": "Your order is out for delivery", "leading": "package" }
  },
  {
    "op": "snippet.insert",
    "screen": "inbox",
    "parent": "body",
    "id": "row-3",
    "snippet": "list-row",
    "params": { "title": "Dev Patel", "subtitle": "Sent you a photo", "avatar": "dev-patel" }
  },
  {
    "op": "snippet.insert",
    "screen": "inbox",
    "parent": "body",
    "id": "row-4",
    "snippet": "list-row",
    "params": { "title": "Weekly digest", "subtitle": "12 new roasters near you this week", "leading": "newspaper" }
  },
  {
    "op": "snippet.insert",
    "screen": "inbox",
    "parent": "body",
    "id": "row-5",
    "snippet": "list-row",
    "params": { "title": "Sam Rivera", "subtitle": "Thanks, see you there", "avatar": "sam-rivera" }
  },
  {
    "op": "snippet.insert",
    "screen": "inbox",
    "parent": "body",
    "id": "row-6",
    "snippet": "list-row",
    "params": { "title": "Account security", "subtitle": "A new device signed in to your account", "leading": "shield-check" }
  },
  {
    "op": "snippet.insert",
    "screen": "inbox",
    "parent": "body",
    "id": "row-7",
    "snippet": "list-row",
    "params": { "title": "Priya Nair", "subtitle": "Can you send the menu again?", "avatar": "priya-nair" }
  },
  {
    "op": "snippet.insert",
    "screen": "inbox",
    "parent": "body",
    "id": "row-8",
    "snippet": "list-row",
    "params": { "title": "Receipts", "subtitle": "Your March receipt is ready", "leading": "receipt" }
  },
  {
    "op": "snippet.insert",
    "screen": "inbox",
    "parent": "body",
    "id": "row-9",
    "snippet": "list-row",
    "params": { "title": "Luca Romano", "subtitle": "Ordered two bags of the Ethiopian", "avatar": "luca-romano" }
  },
  {
    "op": "snippet.insert",
    "screen": "inbox",
    "parent": "body",
    "id": "row-10",
    "snippet": "list-row",
    "params": { "title": "Roast & Co.", "subtitle": "Rate your last order", "leading": "star" }
  },
  {
    "op": "node.add",
    "screen": "inbox",
    "parent": "root",
    "node": {
      "id": "action-bar",
      "type": "frame",
      "fill": "{color.surface}",
      "layout": { "mode": "column" },
      "safeArea": ["bottom"],
      "size": { "w": "fill", "h": "hug" },
      "children": [
        { "id": "action-bar-rule", "type": "frame", "fill": "{color.outline-variant}", "size": { "w": "fill", "h": 1 } },
        {
          "id": "action-bar-row",
          "type": "frame",
          "layout": { "mode": "row", "gap": 12, "padding": [12, 16, 12, 16] },
          "size": { "w": "fill", "h": "hug" },
          "children": [
            { "id": "mark-read", "type": "instance", "component": "button", "props": { "label": "Mark all read" }, "variant": { "kind": "tinted" }, "size": { "w": "fill" } },
            { "id": "compose", "type": "instance", "component": "button", "props": { "label": "Compose" }, "variant": { "kind": "filled" }, "size": { "w": "fill" } }
          ]
        }
      ]
    }
  }
]
```

This block builds a `map` screen with a bar over the content at the top and a floating card at the bottom. The root is a `none` frame, so every child has a `position`. The picture uses `fill` on both axes, which stretches it over the screen (L3).

```json ops
[
  {
    "op": "screen.add",
    "id": "map",
    "name": "Map",
    "device": "iphone-15",
    "root": {
      "id": "root",
      "type": "frame",
      "fill": "{color.background}",
      "layout": { "mode": "none" },
      "size": { "w": "fill", "h": "fill" },
      "children": [
        {
          "id": "map-picture",
          "type": "image",
          "src": "placeholder:city-map",
          "fit": "cover",
          "position": { "x": 0, "y": 0 },
          "size": { "w": "fill", "h": "fill" }
        },
        {
          "id": "search-pill",
          "type": "frame",
          "fill": "{color.surface}",
          "radius": "{radius.full}",
          "effects": ["{elevation.md}"],
          "layout": { "mode": "row", "align": "center", "gap": 10, "padding": [0, 16, 0, 16] },
          "constraints": { "h": "left-right", "v": "top" },
          "position": { "x": 16, "y": 64 },
          "size": { "w": "fill", "h": 48 },
          "children": [
            { "id": "search-pill-icon", "type": "icon", "src": "search", "size": { "w": 20, "h": 20 }, "fill": "{color.on-surface-variant}" },
            { "id": "search-pill-text", "type": "text", "text": "Coffee near me", "style": "{type.body}", "fill": "{color.on-surface}", "size": { "w": "fill" } }
          ]
        },
        {
          "id": "place-card",
          "type": "frame",
          "fill": "{color.surface}",
          "radius": "{radius.xl}",
          "effects": ["{elevation.lg}"],
          "layout": { "mode": "column", "gap": 4, "padding": [16, 16, 16, 16] },
          "constraints": { "h": "left-right", "v": "bottom" },
          "position": { "x": 16, "y": 40 },
          "size": { "w": "fill", "h": "hug" },
          "children": [
            { "id": "place-name", "type": "text", "text": "Roast & Co. Harbourside", "style": "{type.headline}", "fill": "{color.on-surface}" },
            { "id": "place-meta", "type": "text", "text": "0.4 mi · Open until 8 pm · 4.8 (312)", "style": "{type.subhead}", "fill": "{color.on-surface-variant}" },
            { "id": "place-go", "type": "instance", "component": "button", "props": { "label": "Directions", "icon": "navigation" }, "variant": { "kind": "filled" }, "size": { "w": "fill" } }
          ]
        }
      ]
    }
  }
]
```
