import 'package:protodactyl_example_flutter/app.dart';
import 'package:protodactyl_example_flutter/login.dart';
import 'package:protodactyl_flutter/protodactyl_flutter.dart';

void main() {
  protodactylCapture(
    ProtodactylScreen(
      name: 'login',
      states: {
        'default': () => buildApp(const LoginScreen()),
        'error': () => buildApp(
          const LoginScreen(emailHelper: 'Enter a valid email'),
        ),
        'loading': () => buildApp(const LoginScreen()),
      },
    ),
  );
}
