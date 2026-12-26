import 'package:flutter/material.dart' as old;
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart' as mui;
import 'package:protodactyl_flutter/protodactyl_flutter.dart';

import 'support.dart';

void expectBlueButton(List<CaptureElement> elements) {
  final button = byId(elements, 'b');
  expect(button.role, 'button');
  expect(button.bounds, [0, 4, 120, 40]);
  expect(button.text, 'Go');
  expect(button.style['background'], '#2563EB');
  expect(button.style['radius'], 12);
  expect(button.styleSource, 'exact');
  expect(button.children, isEmpty);
  expect(flatten(elements).where((e) => e.role == 'button').length, 1);
}

void main() {
  testWidgets('flutter_material_button_is_captured', (tester) async {
    final elements = await walkApp(
      tester,
      old.MaterialApp(
        home: old.Scaffold(
          body: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              old.ElevatedButton(
                key: const ValueKey('b'),
                onPressed: () {},
                style: old.ElevatedButton.styleFrom(
                  backgroundColor: const Color(0xFF2563EB),
                  fixedSize: const Size(120, 40),
                  shape: RoundedRectangleBorder(
                    borderRadius: BorderRadius.circular(12),
                  ),
                ),
                child: const Text('Go'),
              ),
            ],
          ),
        ),
      ),
    );
    expectBlueButton(elements);
  });

  testWidgets('material_ui_button_is_captured', (tester) async {
    final elements = await walkApp(
      tester,
      mui.MaterialApp(
        home: mui.Scaffold(
          body: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              mui.ElevatedButton(
                key: const ValueKey('b'),
                onPressed: () {},
                style: mui.ElevatedButton.styleFrom(
                  backgroundColor: const Color(0xFF2563EB),
                  fixedSize: const Size(120, 40),
                  shape: RoundedRectangleBorder(
                    borderRadius: BorderRadius.circular(12),
                  ),
                ),
                child: const Text('Go'),
              ),
            ],
          ),
        ),
      ),
    );
    expectBlueButton(elements);
  });

  for (final flavour in ['flutter_material', 'material_ui']) {
    testWidgets('keyed_gesture_detector_reads_child_decoration_$flavour',
        (tester) async {
      final tap = GestureDetector(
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
      );
      final body = Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [tap],
      );
      final app = flavour == 'material_ui'
          ? mui.MaterialApp(home: mui.Scaffold(body: body))
          : old.MaterialApp(home: old.Scaffold(body: body));
      final elements = await walkApp(tester, app);
      final element = byId(elements, 'tap');
      expect(element.bounds, [0, 0, 200, 48]);
      expect(element.style['background'], '#2563EB');
      expect(element.style['radius'], 8);
      expect(element.styleSource, 'exact');
    });
  }
}
