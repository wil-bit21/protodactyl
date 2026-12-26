import 'package:flutter/material.dart';
import 'package:protodactyl_flutter/protodactyl_flutter.dart';

Widget app(Widget body) => MaterialApp(
      debugShowCheckedModeBanner: false,
      theme: ThemeData(fontFamily: 'Inter'),
      home: Scaffold(body: body),
    );

void main() {
  protodactylCapture(
    ProtodactylScreen(
      name: 'smoke_bad',
      states: {
        'default': () => app(
              const Text('x', style: TextStyle(fontFamily: 'Nope')),
            ),
        'throws': () => app(
              Builder(builder: (_) => throw StateError('no provider')),
            ),
      },
    ),
  );
}
