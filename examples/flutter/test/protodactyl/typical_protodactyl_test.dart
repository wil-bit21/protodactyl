import 'package:protodactyl_example_flutter/app.dart';
import 'package:protodactyl_example_flutter/typical.dart';
import 'package:protodactyl_flutter/protodactyl_flutter.dart';

void main() {
  protodactylCapture(
    ProtodactylScreen(
      name: 'typical',
      states: {'default': () => buildApp(const TypicalScreen())},
    ),
  );
}
