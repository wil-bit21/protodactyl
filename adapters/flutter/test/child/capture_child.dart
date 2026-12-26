import 'dart:async';

import 'package:flutter/material.dart';
import 'package:protodactyl_flutter/protodactyl_flutter.dart';

Widget app(Widget body, {String? family}) => MaterialApp(
      debugShowCheckedModeBanner: false,
      theme: ThemeData(fontFamily: family),
      home: Scaffold(body: body),
    );

class Timers extends StatefulWidget {
  const Timers({super.key, required this.leak});

  final bool leak;

  @override
  State<Timers> createState() => TimersState();
}

class TimersState extends State<Timers> {
  Timer? periodic;

  @override
  void initState() {
    super.initState();
    Future<void>.delayed(const Duration(seconds: 10));
    periodic = Timer.periodic(const Duration(seconds: 1), (_) {});
  }

  @override
  void dispose() {
    if (!widget.leak) periodic?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) =>
      const Text('timers', style: TextStyle(fontFamily: 'Inter'));
}

void main() {
  protodactylCapture(
    ProtodactylScreen(
      name: 'child',
      states: {
        'default': () => app(
              Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  const Text('Hello', key: ValueKey('title')),
                  const Icon(Icons.add, key: ValueKey('plus')),
                  GestureDetector(
                    key: const ValueKey('tap'),
                    onTap: () {},
                    child: Container(
                      width: 200,
                      height: 48,
                      decoration: BoxDecoration(
                        color: const Color(0xFF2563EB),
                        borderRadius: BorderRadius.circular(8),
                      ),
                    ),
                  ),
                ],
              ),
              family: 'Inter',
            ),
        'timers': () => app(const Timers(leak: false), family: 'Inter'),
        'timer_leak': () => app(const Timers(leak: true), family: 'Inter'),
        'bare': () => const Directionality(
              textDirection: TextDirection.ltr,
              child: Text('bare', style: TextStyle(fontFamily: 'Inter')),
            ),
        'undeclared': () => app(
              const Text('x', style: TextStyle(fontFamily: 'Nope')),
              family: 'Inter',
            ),
        'null_family': () => app(const Text('x')),
        'image': () => app(
              Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Image.asset(
                    'test/data/images/swatch.png',
                    key: const ValueKey('swatch'),
                  ),
                ],
              ),
              family: 'Inter',
            ),
        'google': () => app(
              const Text(
                'Hello',
                key: ValueKey('g'),
                style: TextStyle(
                  fontFamily: 'Inter_regular',
                  fontFamilyFallback: ['Inter'],
                ),
              ),
            ),
        'google_missing': () => app(
              const Text(
                'Hello',
                style: TextStyle(
                  fontFamily: 'Inter_regular',
                  fontFamilyFallback: ['Nope'],
                ),
              ),
            ),
        'spinner': () => app(
              const Center(child: CircularProgressIndicator()),
              family: 'Inter',
            ),
        'throws': () => app(
              Builder(builder: (_) => throw StateError('no provider')),
              family: 'Inter',
            ),
      },
    ),
  );
}
