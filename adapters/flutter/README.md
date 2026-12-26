# protodactyl_flutter

Captures a Flutter screen inside `flutter test` and writes the Protodactyl `capture.json` contract.

- `walkElements(Element root)` walks the element tree and returns `CaptureElement`s.
- `buildCapture(...)` builds the `protodactyl.capture/1` map and `writeCapture(path, map)` writes it.
- `ProtodactylDevice.fromJson(map)` reads a device profile.

Ids come from `ValueKey<String>` keys and `Semantics(identifier:)`, written raw.
