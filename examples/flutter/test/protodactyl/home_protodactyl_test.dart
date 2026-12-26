import 'package:protodactyl_example_flutter/app.dart';
import 'package:protodactyl_example_flutter/home.dart';
import 'package:protodactyl_flutter/protodactyl_flutter.dart';

void main() {
  protodactylCapture(
    ProtodactylScreen(
      name: 'home',
      states: {'default': () => buildApp(const HomeScreen())},
    ),
  );
}
