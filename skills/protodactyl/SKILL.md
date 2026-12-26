---
name: protodactyl
description: Use when the user wants to mock up, sketch, design or iterate on app screens before building them, preview what an app will look like, turn an existing app's screens into mockups, or check a built screen against its mockup.
---

# Protodactyl

Protodactyl is a local command line tool for app mockups. Mockups are JSON files in `design/` inside the app. Design there and get the user's approval before writing application code.

## Check the install

Run `protodactyl --version`. If the command is not found, tell the user and ask before installing it.

- macOS and Linux: `curl -fsSL https://github.com/OWNER/protodactyl/releases/latest/download/install.sh | sh`
- Windows PowerShell: `irm https://github.com/OWNER/protodactyl/releases/latest/download/install.ps1 | iex`

If `protodactyl` is still not found after installing, call it by its full path: `~/.local/bin/protodactyl`, or `$env:LOCALAPPDATA\Programs\protodactyl\protodactyl.exe` on Windows.

## Learn the commands

Run `protodactyl guide` first and follow it. It is the reference for the installed version, so do not guess commands or file formats. Read a chapter with `protodactyl guide --topic <name>`. Add `--target flutter|compose|rn|web` for framework setup.

## Workflow

1. If there is no `design/` folder, run `protodactyl init --kit ios` or `protodactyl init --kit material3` in the app's root folder.
2. Build the screens with `protodactyl apply` and `protodactyl snippet`.
3. Run `protodactyl validate`, then `protodactyl render <screen> --out <file.png>` and look at the image. Fix what looks wrong.
4. Start `protodactyl serve --no-open` in the background and give the user the URL it prints.
5. Ask for changes and repeat until the user approves. Do not start building the app before that.
6. Build each screen from `protodactyl context <screen> --target <framework>`.
7. Check the result with `protodactyl compare <screen> --target <framework>` and fix the findings.
