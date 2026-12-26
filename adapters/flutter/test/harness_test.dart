import 'dart:convert';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter_test/flutter_test.dart';


import 'child_runner.dart';

const String fractional =
    '{"id":"fractional","width":101,"height":200,"density":2.25,"platform":"android"}';

const Timeout slow = Timeout(Duration(minutes: 6));

({int width, int height}) pngSize(Uint8List bytes) {
  final data = ByteData.sublistView(bytes);
  expect(bytes.sublist(0, 8), [137, 80, 78, 71, 13, 10, 26, 10]);
  return (width: data.getUint32(16), height: data.getUint32(20));
}

Future<List<int>> rawPixels(WidgetTester tester, List<int> png) async {
  return (await tester.runAsync(() async {
    final codec = await ui.instantiateImageCodec(Uint8List.fromList(png));
    final frame = await codec.getNextFrame();
    final data = await frame.image.toByteData(format: ui.ImageByteFormat.rawRgba);
    return data!.buffer.asUint8List().toList();
  }))!;
}

void main() {
  test('undeclared_font_fails_capture', () async {
    final result = await runChild(state: 'undeclared');
    expect(result.exitCode, isNot(0), reason: result.output);
    final error = result.json('capture-error.json');
    expect(error['code'], 'font_not_loaded');
    expect(error['message'], 'font family "Nope" is not loaded');
    expect(error['hint'],
        'bundle the font under assets and declare it in pubspec.yaml');
    expect(error['summary'], contains('Nope'));
    expect(result.file('screen.png').existsSync(), isFalse);
    expect(result.file('capture.json').existsSync(), isFalse);
  }, timeout: slow);

  test('null_family_text_fails_capture_naming_roboto', () async {
    final result = await runChild(state: 'null_family');
    expect(result.exitCode, isNot(0), reason: result.output);
    final error = result.json('capture-error.json');
    expect(error['code'], 'font_not_loaded');
    expect(error['message'], 'font family "Roboto" is not loaded');
    expect(result.file('screen.png').existsSync(), isFalse);
  }, timeout: slow);

  test('unknown_state_fails_capture', () async {
    final result = await runChild(state: 'nope');
    expect(result.exitCode, isNot(0), reason: result.output);
    final error = result.json('capture-error.json');
    expect(error['code'], 'unknown_state');
    expect(error['message'], 'unknown protodactyl state "nope"');
    expect(error['hint'], contains('default'));
  }, timeout: slow);

  test('writes_png_of_device_size', () async {
    final result = await runChild(state: 'default', dirPrefix: 'protodactyl child ');
    expect(result.exitCode, 0, reason: result.output);
    expect(result.file('capture-error.json').existsSync(), isFalse);
    final size = pngSize(result.file('screen.png').readAsBytesSync());
    expect((size.width, size.height), (1082, 2402));
    final capture = result.json('capture.json');
    expect(capture['screen'], 'child');
    expect(capture['state'], 'default');
    expect(capture['image'], 'screen.png');
    final adapter = capture['adapter']! as Map<String, Object?>;
    expect(adapter['frameworkVersion'], isNot('unknown'));
    final elements = capture['elements']! as List<Object?>;
    final ids = <String>[];
    void walk(List<Object?> nodes) {
      for (final node in nodes.cast<Map<String, Object?>>()) {
        final bounds = (node['bounds']! as List<Object?>).cast<num>();
        expect(bounds, hasLength(4));
        expect(bounds[0] + bounds[2], lessThanOrEqualTo(412.5));
        expect(bounds[1] + bounds[3], lessThanOrEqualTo(915.5));
        if (node['id'] is String) ids.add(node['id']! as String);
        walk((node['children'] as List<Object?>?) ?? const []);
      }
    }

    walk(elements);
    expect(ids, containsAll(['title', 'plus', 'tap']));
  }, timeout: slow);

  test('loading_spinner_does_not_hang', () async {
    final first = await runChild(state: 'spinner');
    final second = await runChild(state: 'spinner', fresh: true);
    expect(first.exitCode, 0, reason: first.output);
    expect(second.exitCode, 0, reason: second.output);
    final a = first.file('screen.png').readAsBytesSync();
    final b = second.file('screen.png').readAsBytesSync();
    expect(a, isNotEmpty);
    expect(a, b);
    final control = await runChild(state: 'default', dirPrefix: 'protodactyl child ');
    expect(control.file('screen.png').readAsBytesSync(), isNot(a));
  }, timeout: slow);

  test('pump_exception_is_capture_failed', () async {
    final result = await runChild(state: 'throws');
    expect(result.exitCode, isNot(0), reason: result.output);
    final error = result.json('capture-error.json');
    expect(error['code'], 'pump_exception');
    expect(error['message'], contains('no provider'));
    expect(error['summary'], contains('Bad state: no provider'));
    expect(error['hint'], isNotEmpty);
    expect(result.file('screen.png').existsSync(), isFalse);
  }, timeout: slow);

  test('timers_are_drained_after_capture', () async {
    final result = await runChild(state: 'timers');
    expect(result.exitCode, 0, reason: result.output);
    expect(result.file('capture-error.json').existsSync(), isFalse);
    expect(result.json('capture.json')['state'], 'timers');
    expect(result.file('screen.png').existsSync(), isTrue);
  }, timeout: slow);

  test('uncancelled_periodic_timer_is_pending_timer', () async {
    final result = await runChild(state: 'timer_leak');
    expect(result.exitCode, isNot(0), reason: result.output);
    final error = result.json('capture-error.json');
    expect(error['code'], 'pending_timer');
    expect(error['message'], contains('timer is still running'));
    expect(error['hint'], contains('cancel it in dispose'));
    expect(result.file('screen.png').existsSync(), isFalse);
    expect(result.file('capture.json').existsSync(), isFalse);
  }, timeout: slow);

  test('output_path_with_space_works', () async {
    final result = await runChild(state: 'default', dirPrefix: 'protodactyl child ');
    expect(result.exitCode, 0, reason: result.output);
    expect(result.out.path, contains(' '));
    expect(result.file('screen.png').existsSync(), isTrue);
    expect(result.file('capture.json').existsSync(), isTrue);
    expect(
      result.out.listSync().map((e) => e.path.split(RegExp(r'[\\/]')).last),
      unorderedEquals(['screen.png', 'capture.json']),
    );
  }, timeout: slow);

  test('unwritable_failure_file_keeps_original_error', () async {
    final result = await runChild(state: 'nope', outIsFile: true);
    expect(result.exitCode, isNot(0), reason: result.output);
    expect(result.output, contains('unknown protodactyl state "nope"'));
    expect(result.output, contains('could not write capture-error.json'));
  }, timeout: slow);

  test('ios_device_uses_ios_typography', () async {
    final result = await runChild(state: 'null_family', device: iphone);
    expect(result.exitCode, isNot(0), reason: result.output);
    final error = result.json('capture-error.json');
    expect(error['code'], 'font_not_loaded');
    expect(error['message'], 'font family "CupertinoSystemText" is not loaded');
  }, timeout: slow);

  test('missing_material_icons_fails_capture_with_hint', () async {
    final result = await runIconApp();
    expect(result.exitCode, isNot(0), reason: result.output);
    final error = result.json('capture-error.json');
    expect(error['code'], 'font_not_loaded');
    expect(error['message'], 'font family "MaterialIcons" is not loaded');
    expect(error['hint'], 'set uses-material-design: true in pubspec.yaml');
    expect(result.file('screen.png').existsSync(), isFalse);
  }, timeout: slow);

  testWidgets('bare_text_png_is_fully_opaque', (tester) async {
    final result = (await tester.runAsync(() => runChild(state: 'bare')))!;
    expect(result.exitCode, 0, reason: result.output);
    final pixels = await rawPixels(tester, result.file('screen.png').readAsBytesSync());
    expect(pixels.length, 1082 * 2402 * 4);
    final alphas = [for (var i = 3; i < pixels.length; i += 4) pixels[i]];
    expect(alphas.every((a) => a == 255), isTrue);
  }, timeout: slow);

  test('png_size_is_rounded_not_ceiled', () async {
    final result = await runChild(state: 'default', device: fractional);
    expect(result.exitCode, 0, reason: result.output);
    final size = pngSize(result.file('screen.png').readAsBytesSync());
    expect((size.width, size.height), (227, 450));
  }, timeout: slow);

  test('image_asset_is_painted_and_sized', () async {
    final result = await runChild(state: 'image');
    expect(result.exitCode, 0, reason: result.output);
    final capture = result.json('capture.json');
    final elements = (capture['elements']! as List<Object?>).cast<Map<String, Object?>>();
    Map<String, Object?>? swatch;
    void find(List<Map<String, Object?>> nodes) {
      for (final node in nodes) {
        if (node['id'] == 'swatch') swatch = node;
        find(((node['children'] as List<Object?>?) ?? const []).cast());
      }
    }

    find(elements);
    expect(swatch, isNotNull);
    expect((swatch!['bounds']! as List<Object?>).cast<num>(), [0, 0, 40, 30]);
    expect(swatch!['role'], 'image');
  }, timeout: slow);

  testWidgets('image_asset_pixels_are_not_white', (tester) async {
    final result = (await tester.runAsync(() => runChild(state: 'image')))!;
    expect(result.exitCode, 0, reason: result.output);
    final pixels = await rawPixels(tester, result.file('screen.png').readAsBytesSync());
    int at(int x, int y) => (y * 1082 + x) * 4;
    final inside = at(40, 40);
    expect(pixels.sublist(inside, inside + 4), [0x25, 0x63, 0xEB, 255]);
    final outside = at(400, 400);
    expect(pixels.sublist(outside, outside + 3), isNot([0x25, 0x63, 0xEB]));
  }, timeout: slow);

  test('google_fonts_pattern_captures_and_reports_the_loaded_family', () async {
    final result = await runChild(state: 'google');
    expect(result.exitCode, 0, reason: result.output);
    expect(result.file('capture-error.json').existsSync(), isFalse);
    final capture = result.json('capture.json');
    final text = jsonEncode(capture['elements']);
    expect(text, contains('"fontFamily":"Inter"'));
    expect(text, isNot(contains('Inter_regular')));
  }, timeout: slow);

  test('google_fonts_pattern_without_a_loaded_fallback_fails', () async {
    final result = await runChild(state: 'google_missing');
    expect(result.exitCode, isNot(0), reason: result.output);
    final error = result.json('capture-error.json');
    expect(error['code'], 'font_not_loaded');
    expect(error['message'], 'font family "Inter_regular" is not loaded');
    expect(error['hint'], 'bundle the font under assets and declare it in pubspec.yaml');
  }, timeout: slow);

  test('scaffolded_tests_pass_a_plain_flutter_test_as_smoke_tests', () async {
    final result = await runSmoke('test/child/smoke_child.dart');
    expect(result.exitCode, 0, reason: result.output);
    expect(result.output, contains('protodactyl smoke smoke@default'));
    expect(result.output, contains('protodactyl smoke smoke@timers'));
    expect(result.output, contains('All tests passed'));
  }, timeout: slow);

  test('smoke_run_fails_on_a_missing_font_and_on_a_throwing_screen', () async {
    final result = await runSmoke('test/child/smoke_bad_child.dart');
    expect(result.exitCode, isNot(0), reason: result.output);
    expect(result.output, contains('font family "Nope" is not loaded'));
    expect(result.output, contains('protodactyl smoke smoke_bad@throws'));
    expect(result.output, contains('Bad state: no provider'));
  }, timeout: slow);
}
