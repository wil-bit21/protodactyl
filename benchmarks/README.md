# Benchmarks

Two questions: how fast is the tool, and does designing a mockup first save an agent money and time?

Results of 26 December 2026, on Windows 10 with 8 logical processors.

## Does mockup first save money and time?

Not on this task, but the gap is now small. Mockup first cost $0.31 against $0.23 for building directly, and took 101 s against 73 s. Before the changes described below it cost $0.95 and took 232 s.

Claude Code (Sonnet 5.6, medium effort) made a 3-screen food-delivery web app, then handled three rounds of change requests. The direct arm changed the code. The mockup arm changed the mockup and built the app at the end. Each arm ran three times. Values are medians, with the range in brackets.

| | Direct | Mockup first | Mockup first, before |
| --- | ---: | ---: | ---: |
| Cost | $0.23 ($0.22 to $0.35) | $0.31 ($0.31 to $0.33) | $0.95 ($0.83 to $0.96) |
| Agent time | 73 s (70 to 111 s) | 101 s (100 to 122 s) | 232 s (217 to 258 s) |
| Output tokens | 10,463 (10,113 to 14,457) | 8,271 (8,070 to 9,274) | 29,677 (27,729 to 33,550) |
| Checks passed, of 12 | 12 (12 to 12) | 12 (12 to 12) | 12 (12 to 12) |

| Step | Direct | Mockup first | Mockup first, before |
| --- | ---: | ---: | ---: |
| First version | $0.12, 35 s | $0.14, 35 s | $0.27, 66 s |
| Change 1: colors and order | $0.04, 13 s | $0.03, 12 s | $0.04, 12 s |
| Change 2: compact cards | $0.05, 18 s | $0.03, 12 s | $0.05, 17 s |
| Change 3: empty state and wording | $0.02, 9 s | $0.03, 11 s | $0.05, 12 s |
| Build from the mockup and compare | | $0.08, 31 s | $0.53, 125 s |

What the table says:

- The three changes together cost $0.09 on the mockup and $0.10 on the code. A change costs about the same either way, so more rounds of changes do not close the gap on an app this small.
- The first mockup costs about as much as the first version of the code.
- The build step is what mockup first adds: $0.08 and 31 s. That is the whole difference between the arms.
- In every run of the mockup arm the built pages passed `protodactyl compare` against the mockup. The direct arm has no design to be checked against.

The "before" column is the run of the same day in `results/2026-12-26-agents.json`. The direct arm was run again with the new mockup arm and came out the same as before ($0.22 then, $0.23 now).

### At high effort, 28 December 2026

The same task with Sonnet 5.6 at high effort, three runs each. "Before" is commit `b75ddf9`. "Tokens" counts everything sent and received, including input read from the cache.

| | Direct | Mockup first, before | Mockup first |
| --- | ---: | ---: | ---: |
| Tokens | 461,489 (367,422 to 867,343) | 1,154,812 (810,264 to 1,420,460) | 1,034,152 (966,286 to 1,082,805) |
| Cost | $0.32 ($0.28 to $0.43) | $0.40 ($0.29 to $0.44) | $0.37 ($0.35 to $0.40) |
| Agent time | 107 s (99 to 159 s) | 139 s (115 to 147 s) | 123 s (109 to 130 s) |
| Checks passed, of 12 | 12 | 12 | 12 |

The new mockup skill did not make this measurably cheaper: the difference is within the spread. It was changed for better designs. On four other apps the same model compared drawings made with the old and the new skill, without knowing which was which: the new one was judged better 14 times and worse 6 times. That is a small sample, and nobody has checked it by eye.

### What changed between the two runs

1. **`protodactyl sketch`.** The agent draws and changes screens in a short indented notation instead of JSON operations. The first version of the app is about 1,200 characters where it was 9,000 to 10,000, and one command applies, checks and renders. With only this change and items 3 to 5, mockup first cost $0.74 (`results/2026-12-26-agents-sketch-only.json`).
2. **`protodactyl scaffold html`.** The web pages are written from the mockup, tagged and using the tokens, so the agent no longer writes the app a second time. This took the build step from $0.45 to $0.08.
3. **Fonts in the token export.** The web export carries the mockup's font files, so text widths match.
4. **Findings in `compare --all`.** It prints the errors and warnings of failing screens instead of links to reports.
5. **A shorter `context`.** Default values are left out and each token is named once.
6. **Shorter skills.** The mockup skill holds the notation and one example, so the agent does not read the guide or the token file first.

### What this does not show

- The task suits the direct arm: three plain HTML pages with no framework, no build step and no existing code. The result may differ for a large app, where a change to the code costs more than a change to a few lines of mockup. We have not measured that.
- Page generation exists for the web only. For Flutter, Compose and React Native the agent still writes the screens from `context`, so the build step there is closer to the old one. We have not measured those targets.
- The time a person spends reviewing is not counted.
- The checks cover content, layout rules, links and the accent color. They do not judge how good the design looks.
- Three runs per arm show a large difference reliably, but not a small one. The differences between single steps of a cent or two are within the spread.
- One run of the new mockup arm was stopped by an account usage limit during the build step and gave no result. It was run again in full. No completed run was left out.

### What remains

Mockup first still costs $0.08 more on this task, and that cannot go to zero: after the mockup the pages still have to be written, checked and looked at once. What would lower it further:

1. **Generate code for the other targets.** `scaffold html` covers the web. The same for Flutter, Compose and React Native would remove most of their build step.
2. **Look at fewer pictures.** After a color change the agent opens the render of every screen. Each picture is sent again with every later request.
3. **Aim the tool at the right work.** For a small static site, building directly is still a little cheaper. Use mockups when several people must agree on a design, when the code is large or slow to build, or when the result must match an approved design.

## How fast is the tool?

Medians of the release build, with 10 runs for each command and 5 for the live page.

| Command | Median | Range |
| --- | ---: | ---: |
| Apply a 3-screen app | 58 ms | 57 to 66 ms |
| Validate | 52 ms | 49 to 58 ms |
| Render one screen, 1x | 82 ms | 80 to 83 ms |
| Render one screen, 3x | 298 ms | 288 to 302 ms |
| Context for one screen | 251 ms | 246 to 258 ms |
| Compare a saved capture | 273 ms | 266 to 296 ms |
| Compare a live page, with browser start | 1,838 ms | 1,805 to 2,186 ms |

Commands are a small part of an agent's time. Making them faster would not change the result above. These timings were taken before `sketch` and `scaffold html` were added.

The same login screen as a mockup and as code, in characters:

| Mockup | Web | React Native | Flutter | Compose |
| ---: | ---: | ---: | ---: | ---: |
| 1,923 | 3,258 | 2,655 | 3,107 | 3,705 |

## Run them yourself

Both need a release build (`cargo build --release -p protodactyl-cli --locked`) and Python 3.

```sh
python benchmarks/speed.py
```

This takes about 30 seconds and uses no model.

```sh
python benchmarks/agents.py --runs 3 --cap 2
```

This spends your Claude usage. It prints the most it can spend and asks before it starts. It needs Claude Code, Node.js, and the editor's packages and browser (`npm ci` and `npx playwright install chromium` in `editor`). Results go to `target/benchmark`, with the app each run made.

| File | Purpose |
| --- | --- |
| `tasks.json` | The brief and the change requests, the same for both arms |
| `agents.py` | Runs both arms and records cost, time and tokens for each step |
| `check.mjs` | The 12 automatic checks on the finished app |
| `shot.mjs` | The screenshot command both arms may use |
| `speed.py` | Times the commands and counts characters |
| `results/` | Raw results |
