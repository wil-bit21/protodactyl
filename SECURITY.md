# Security policy

## Supported versions

Protodactyl is in early development. Security fixes go into the latest release only, so please update before reporting a problem.

## Reporting a vulnerability

Please do not open a public issue for a security problem. Report it privately on GitHub: open the [Security tab](https://github.com/wil-bit21/protodactyl/security) of this repository and choose **Report a vulnerability**.

Include what you can of the following:

- the output of `protodactyl --version` and your operating system
- the steps, command or design files that trigger the problem
- what an attacker could do with it

Please give us a reasonable time to release a fix before you share the details publicly.

## What to know when using Protodactyl

- **The editor is local.** `protodactyl serve` listens on `127.0.0.1` only and requires a random token, which is part of the link it prints. Anyone with that link and access to your machine can edit the design while the server runs, so do not share it or expose the port through a tunnel or proxy.
- **Capturing runs your project's code.** `capture`, `compare` and `import` can start your project's own test tooling, dev server or pages. Use them only on projects you trust, as you would with running their tests.

Examples of problems we want to hear about: reaching the editor server without its token, reading or writing files outside the project through the editor server, a design file that runs code when it is opened or rendered, and a way around the checksum check in the installers.
