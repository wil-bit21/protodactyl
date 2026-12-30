# Product

<!-- impeccable:product-schema 1 -->

Facts come from README.md. Lines marked (inferred) were read from the code and have not been confirmed by the owner.

## Platform

web

The editor also ships as a native desktop application (`crates/protodactyl-desktop`) for Windows, macOS and Linux with the same screens, words and shortcuts.

## Users

App and web developers who work with a coding agent. The agent draws and changes the mockup through a command line; the person looks at it, corrects it by hand and approves it before any app code is written.

The editor usually sits beside a terminal or code editor for long stretches, in light and dark rooms (inferred).

## Product Purpose

Move design iteration to before the build. A mockup is cheap to change; an app is not. Success is an agent that builds the approved design and a comparison that lists no differences.

## Positioning

Mockups are plain files in the repository, rendered by one local binary. The same model produces the picture, the build brief, the generated pages, the animated preview and the check of the built app.

## Operating Context

- The editor follows the files live, so an agent's changes appear while the person watches.
- Edits made by hand go into the same files and the same undo history as the agent's.
- Screens are phone, tablet and web sizes, on device frames, in light and dark design modes.

## Capabilities and Constraints

- Runs entirely on the user's machine: no account, no cloud, no telemetry.
- No model calls inside the tool. The user's own agent draws, and manual editing always stays available.
- Motion is part of the design: screen transitions, entrances, loops and press feedback play in the preview and are handed to the build.
- `render` and `compare` always show a screen at rest.
- Terms used in the interface: screen, state, layer, component, token, flow, preview, compare.

## Brand Commitments

- Name: Protodactyl. Logo: `media/protodactyl-logo.svg`.
- Voice: plain, short sentences that name the thing and the next step.

## Evidence on Hand

- Example projects in `examples/showcase/food` and `examples/showcase/store`, plus one per framework in `examples/`.
- No testimonials, customer names or benchmarks exist. Do not invent any.

## Product Principles

- The mockup is the subject; the editor stays quiet around it.
- Every fact on screen comes from the files or from a check that ran.
- What an agent can do from the command line, a person can do by hand.

## Accessibility & Inclusion

Keyboard access to every control, visible focus, text contrast of at least 4.5:1 in both themes, and respect for the system's reduced-motion setting (inferred from the test suite, which enforces them).
