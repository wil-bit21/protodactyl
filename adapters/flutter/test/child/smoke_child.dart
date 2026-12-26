import 'package:flutter/material.dart';
import 'package:protodactyl_flutter/protodactyl_flutter.dart';

import 'capture_child.dart' show Timers;

Widget app(Widget body) => MaterialApp(
      debugShowCheckedModeBanner: false,
      theme: ThemeData(fontFamily: 'Inter'),
      home: Scaffold(body: body),
    );

void main() {
  protodactylCapture(
    ProtodactylScreen(
      name: 'smoke',
      states: {
        'default': () => app(const Text('Hello')),
        'timers': () => app(const Timers(leak: false)),
      },
    ),
  );
}
