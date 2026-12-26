import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:protodactyl_flutter/protodactyl_flutter.dart';

class MapBundle extends CachingAssetBundle {
  MapBundle(this.files);

  final Map<String, List<int>> files;

  @override
  Future<ByteData> load(String key) async {
    final bytes = files[key];
    if (bytes == null) throw FlutterError('missing asset $key');
    return ByteData.sublistView(Uint8List.fromList(bytes));
  }
}

List<int> inter(String name) =>
    File('test/data/fonts/Inter-$name.ttf').readAsBytesSync();

void main() {
  testWidgets('loads_declared_fonts', (tester) async {
    final bundle = MapBundle({
      'FontManifest.json': utf8.encode(jsonEncode([
        {
          'family': 'Inter',
          'fonts': [
            {'asset': 'fonts/Inter-Regular.ttf'},
            {'asset': 'fonts/Inter-Bold.ttf', 'weight': 700},
          ],
        },
        {'family': 'Empty', 'fonts': []},
      ])),
      'fonts/Inter-Regular.ttf': inter('Regular'),
      'fonts/Inter-Bold.ttf': inter('Bold'),
    });
    final loaded =
        (await tester.runAsync(() => loadAppFonts(bundle: bundle)))!;
    expect(loaded, {'Inter'});
  });

  testWidgets('missing_manifest_loads_nothing', (tester) async {
    final loaded =
        (await tester.runAsync(() => loadAppFonts(bundle: MapBundle({}))))!;
    expect(loaded, isEmpty);
  });

  testWidgets('unloaded_families_resolve_inherited_and_null', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: ThemeData(fontFamily: 'Inter'),
        home: Scaffold(
          body: Column(
            children: [
              const Text('a'),
              const Text('b', style: TextStyle(fontFamily: 'Other')),
              const Text.rich(
                TextSpan(
                  text: 'c',
                  children: [
                    TextSpan(text: 'd', style: TextStyle(fontFamily: 'Deep')),
                  ],
                ),
              ),
              const Icon(Icons.add),
              const SizedBox(width: 100, child: TextField()),
            ],
          ),
        ),
      ),
    );
    final root = tester.binding.renderViews.first;
    expect(unloadedFontFamilies(root, {'Inter', 'MaterialIcons'}),
        {'Other', 'Deep'});
    expect(unloadedFontFamilies(root, {'Inter'}),
        {'Other', 'Deep', 'MaterialIcons'});
    expect(unloadedFontFamilies(root, {}),
        {'Inter', 'Other', 'Deep', 'MaterialIcons'});
  });

  testWidgets('font_fallback_list_satisfies_the_check', (tester) async {
    await tester.pumpWidget(
      const MaterialApp(
        home: Scaffold(
          body: Column(
            children: [
              Text(
                'a',
                style: TextStyle(
                  fontFamily: 'Inter_regular',
                  fontFamilyFallback: ['Inter'],
                ),
              ),
              Text(
                'b',
                style: TextStyle(
                  fontFamily: 'Inter',
                  fontFamilyFallback: ['Missing'],
                ),
              ),
            ],
          ),
        ),
      ),
    );
    final root = tester.binding.renderViews.first;
    expect(unloadedFontFamilies(root, {'Inter'}), isNot(contains('Inter_regular')));
    expect(unloadedFontFamilies(root, {'Inter'}), isNot(contains('Inter')));
    expect(unloadedFontFamilies(root, {'Other'}), contains('Inter_regular'));
    expect(unloadedFontFamilies(root, {'Other'}), contains('Inter'));
  });

  test('hints_name_the_fix', () {
    expect(hintForFamily('MaterialIcons'),
        'set uses-material-design: true in pubspec.yaml');
    expect(hintForFamily('Nope'),
        'bundle the font under assets and declare it in pubspec.yaml');
  });

  test('system_font_hints_name_the_theme', () {
    const themed =
        'set ThemeData(fontFamily: ...) or the CupertinoThemeData text theme to the mockup font, or bundle the font under assets and declare it in pubspec.yaml';
    expect(hintForFamily('Roboto'), themed);
    expect(hintForFamily('CupertinoSystemText'), themed);
    expect(hintForFamily('CupertinoSystemDisplay'), themed);
    expect(hintForFamily('.SF Pro Text'), themed);
    expect(hintForFamily('Robotoish'),
        'bundle the font under assets and declare it in pubspec.yaml');
    expect(hintForFamily('Inter'),
        'bundle the font under assets and declare it in pubspec.yaml');
  });
}
