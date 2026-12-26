import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:protodactyl_flutter/protodactyl_flutter.dart';

Future<List<CaptureElement>> walkWidget(
  WidgetTester tester,
  Widget home, {
  Size size = const Size(412, 915),
  Set<String>? loadedFonts,
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(MaterialApp(home: Scaffold(body: home)));
  await tester.pump();
  return walkElements(
    tester.element(find.byType(MaterialApp)),
    loadedFonts: loadedFonts,
  );
}

Iterable<CaptureElement> flatten(Iterable<CaptureElement> roots) sync* {
  for (final element in roots) {
    yield element;
    yield* flatten(element.children);
  }
}

CaptureElement byId(Iterable<CaptureElement> roots, String id) =>
    flatten(roots).firstWhere((e) => e.id == id,
        orElse: () => throw StateError('no element with id $id'));

Future<List<CaptureElement>> walkApp(
  WidgetTester tester,
  Widget app, {
  Size size = const Size(412, 915),
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(app);
  await tester.pump();
  return walkElements(tester.element(find.byWidget(app)));
}
