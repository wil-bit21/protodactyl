import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:protodactyl_flutter/protodactyl_flutter.dart';

import 'support.dart';

const pixel8 = ProtodactylDevice(
  id: 'pixel-8',
  width: 412,
  height: 915,
  density: 2.625,
  platform: 'android',
);

Map<String, Object?> sampleCapture(List<CaptureElement> elements) =>
    buildCapture(
      screen: 'login',
      state: 'default',
      device: pixel8,
      elements: elements,
      frameworkVersion: '3.50.3',
    );

Future<List<CaptureElement>> sampleElements(WidgetTester tester) => walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          const Text(
            'Sign in',
            key: ValueKey('title'),
            style: TextStyle(
              color: Color(0xFF111827),
              fontSize: 24,
              fontWeight: FontWeight.w700,
              height: 1.25,
            ),
          ),
          Container(
            key: const ValueKey('card'),
            width: 300,
            height: 80,
            decoration: BoxDecoration(
              color: const Color(0x802563EB),
              borderRadius: BorderRadius.circular(12),
            ),
          ),
          FilledButton(
            key: const ValueKey('submit'),
            onPressed: () {},
            style: FilledButton.styleFrom(
              backgroundColor: const Color(0xFF2563EB),
              fixedSize: const Size(200, 48),
              shape: RoundedRectangleBorder(
                borderRadius: BorderRadius.circular(12),
              ),
            ),
            child: const Text('Submit'),
          ),
        ],
      ),
    );

void visit(Object? node, void Function(Map<String, Object?>) onElement) {
  if (node is Map<String, Object?>) {
    onElement(node);
    for (final child in node['children']! as List) {
      visit(child, onElement);
    }
  }
}

void main() {
  test('hex_color_formats', () {
    expect(hexColor(const Color(0xFF2563EB)), '#2563EB');
    expect(hexColor(const Color(0x802563EB)), '#2563EB80');
    expect(hexColor(const Color(0x00000000)), '#00000000');
  });

  test('clean_number_drops_float_noise', () {
    expect(cleanNumber(412.0), 412);
    expect(cleanNumber(412.0), isA<int>());
    expect(cleanNumber(57.60000000001), 57.6);
    expect(cleanNumber(1081.5), 1081.5);
  });

  test('build_capture_header', () {
    final capture = sampleCapture([]);
    expect(capture['schema'], 'protodactyl.capture/1');
    expect(capture['source'], 'flutter-host');
    expect(capture['systemUi'], 'excluded');
    expect(capture['device'], 'pixel-8');
    expect(capture['image'], 'screen.png');
    expect(capture['adapter'], {
      'name': 'protodactyl_flutter',
      'version': protodactylFlutterVersion,
      'frameworkVersion': '3.50.3',
    });
    expect(capture['viewport'], {
      'width': 412,
      'height': 915,
      'density': 2.625,
    });
  });

  test('adapter_version_matches_pubspec', () {
    final pubspec = File('pubspec.yaml').readAsStringSync();
    final match = RegExp(r'^version: (\S+)$', multiLine: true)
        .firstMatch(pubspec)!
        .group(1);
    expect(protodactylFlutterVersion, match);
  });

  testWidgets('write_capture_round_trips', (tester) async {
    final capture = sampleCapture(await sampleElements(tester));
    final dir = Directory.systemTemp.createTempSync('protodactyl_flutter_test');
    addTearDown(() => dir.deleteSync(recursive: true));
    final path = '${dir.path}/nested/capture.json';
    writeCapture(path, capture);
    final text = File(path).readAsStringSync();
    expect(text.endsWith('\n'), true);
    expect(jsonDecode(text), jsonDecode(jsonEncode(capture)));
  });

  testWidgets('json_matches_contract', (tester) async {
    final schema = jsonDecode(
      File('test/data/capture.schema.json').readAsStringSync(),
    ) as Map<String, Object?>;
    final defs = schema['\$defs']! as Map<String, Object?>;
    Set<String> props(Map<String, Object?> node) =>
        (node['properties']! as Map<String, Object?>).keys.toSet();
    Set<String> required(Map<String, Object?> node) =>
        ((node['required'] ?? <Object?>[]) as List).cast<String>().toSet();
    Map<String, Object?> def(String name) => defs[name]! as Map<String, Object?>;
    List<Object?> enumOf(String name) => def(name)['enum']! as List<Object?>;

    final capture = sampleCapture(await sampleElements(tester));
    expect(capture.keys.toSet().difference(props(schema)), isEmpty);
    expect(required(schema).difference(capture.keys.toSet()), isEmpty);
    expect(enumOf('CaptureSource'), contains(capture['source']));
    expect(enumOf('SystemUi'), contains(capture['systemUi']));

    final adapter = capture['adapter']! as Map<String, Object?>;
    expect(adapter.keys.toSet().difference(props(def('AdapterInfo'))), isEmpty);
    expect(required(def('AdapterInfo')).difference(adapter.keys.toSet()), isEmpty);
    final viewport = capture['viewport']! as Map<String, Object?>;
    expect(viewport.keys.toSet().difference(props(def('Viewport'))), isEmpty);
    expect(required(def('Viewport')).difference(viewport.keys.toSet()), isEmpty);

    var seen = 0;
    for (final root in capture['elements']! as List) {
      visit(root, (element) {
        seen++;
        expect(element.keys.toSet().difference(props(def('Element'))), isEmpty);
        expect(required(def('Element')).difference(element.keys.toSet()), isEmpty);
        expect(enumOf('StyleSource'), contains(element['styleSource']));
        final bounds = element['bounds'];
        final list = bounds! as List;
        expect(list.length, 4);
        expect(list.every((v) => v is num), true);
        final style = element['style']! as Map<String, Object?>;
        expect(style.keys.toSet().difference(props(def('CapturedStyle'))), isEmpty);
        if (style.containsKey('fontWeight')) {
          expect(style['fontWeight'], isA<int>());
        }
      });
    }
    expect(seen, greaterThan(2));
  });

  testWidgets('sample_capture_matches_committed_file', (tester) async {
    final capture = sampleCapture(await sampleElements(tester));
    final text = encodeCapture(capture);
    final file = File('test/data/sample.capture.json');
    if (Platform.environment['PROTODACTYL_UPDATE_SAMPLE'] == '1') {
      file.writeAsStringSync(text);
    }
    expect(file.readAsStringSync().replaceAll('\r\n', '\n'), text);
    var weights = 0;
    for (final root in jsonDecode(text)['elements'] as List) {
      visit(root, (element) {
        expect((element['bounds'] as List).length, 4);
        final style = element['style']! as Map<String, Object?>;
        if (style.containsKey('fontWeight')) {
          weights++;
          expect(style['fontWeight'], isA<int>());
        }
      });
    }
    expect(weights, greaterThan(0));
  });

  test('atomic_writes_replace_and_leave_no_temp_files', () {
    final dir = Directory.systemTemp.createTempSync('protodactyl atomic ');
    addTearDown(() => dir.deleteSync(recursive: true));
    final png = '${dir.path}/nested/screen.png';
    writeBytesAtomic(png, [1, 2, 3]);
    writeBytesAtomic(png, [4, 5]);
    expect(File(png).readAsBytesSync(), [4, 5]);
    final json = '${dir.path}/nested/capture.json';
    File(json).writeAsStringSync('old');
    writeCapture(json, {'a': 1});
    expect(jsonDecode(File(json).readAsStringSync()), {'a': 1});
    final names = Directory('${dir.path}/nested')
        .listSync()
        .map((e) => e.path.split(RegExp(r'[\\/]')).last)
        .toList()
      ..sort();
    expect(names, ['capture.json', 'screen.png']);
  });
}
