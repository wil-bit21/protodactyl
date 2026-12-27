---
name: protodactyl
description: Use when the user mentions Protodactyl, wants to set it up, or wants the whole path from an app idea to a built and checked app through mockups. For one step alone, use protodactyl-mockup, protodactyl-build, protodactyl-check or protodactyl-import.
argument-hint: "[app idea]"
---

# Protodactyl

Protodactyl is a local command line tool for app and website mockups. Mockups are JSON files in `design/` inside the app. Design there and get the user's approval before writing application code.

## Check the install

Run `protodactyl --version`. If the command is not found, tell the user and ask before installing it.

- macOS and Linux: `curl -fsSL https://github.com/wil-bit21/protodactyl/releases/latest/download/install.sh | sh`
- Windows PowerShell: `irm https://github.com/wil-bit21/protodactyl/releases/latest/download/install.ps1 | iex`

If `protodactyl` is still not found after installing, call it by its full path: `~/.local/bin/protodactyl`, or `$env:LOCALAPPDATA\Programs\protodactyl\protodactyl.exe` on Windows.

## Workflow

Each step has its own skill with the details. If a skill is not installed, the commands here and `protodactyl guide` are enough.

1. **Mock up** (`protodactyl-mockup`). Draw and change screens with `protodactyl sketch - --kit ios`, `--kit material3` or `--kit ios --target web`. One command creates `design/`, applies the sketch, checks the layout and draws one picture of the changed screens. An app that already exists starts from `protodactyl-import` instead.
2. **Get approval.** Start `protodactyl serve --no-open` in the background and give the user the URL it prints. They can edit the mockup there by hand, or tell you what to change, until they approve. Do not start building the app before that.
3. **Build** (`protodactyl-build`). For the web, `protodactyl scaffold html --check` writes and checks the pages. For other frameworks, write each screen from `protodactyl context <screen> --target <framework>`.
4. **Check** (`protodactyl-check`). Run `protodactyl compare <screen> --target <framework>` and fix the findings.

## Look things up cheaply

- `protodactyl <command> --help` for one command, `protodactyl schema op <name>` for one operation, `protodactyl schema node` for node fields.
- `protodactyl guide` prints the full reference for the installed version. Read one chapter with `protodactyl guide --topic <name>`. Do not print `--topic all`: it is about 80 KB.
- `protodactyl inspect <screen> --format sketch` is the shortest way to read a screen; `protodactyl diff` shows what changed since the last commit.
- `protodactyl component pull <folder> [ids]` takes components over from another project.
- An agent without a shell can use `protodactyl mcp`, a local MCP server with the same tools. Protodactyl itself never calls a model: you are the one who draws.
- Do not guess commands or file formats.
