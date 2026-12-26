import 'dart:convert';

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

const String materialIconsFamily = 'MaterialIcons';

const String fontFallbackFamily = 'Roboto';

const String fontHint =
    'bundle the font under assets and declare it in pubspec.yaml';

const String materialIconsHint = 'set uses-material-design: true in pubspec.yaml';

Future<Set<String>> loadAppFonts({required AssetBundle bundle}) async {
  final String manifestText;
  try {
    manifestText = await bundle.loadString('FontManifest.json');
  } catch (_) {
    return <String>{};
  }
  final decoded = jsonDecode(manifestText);
  final loaded = <String>{};
  if (decoded is! List) return loaded;
  for (final entry in decoded) {
    if (entry is! Map) continue;
    final family = entry['family'];
    final fonts = entry['fonts'];
    if (family is! String || fonts is! List) continue;
    final loader = FontLoader(family);
    var count = 0;
    for (final font in fonts) {
      if (font is! Map) continue;
      final asset = font['asset'];
      if (asset is! String) continue;
      loader.addFont(bundle.load(asset));
      count++;
    }
    if (count == 0) continue;
    await loader.load();
    loaded.add(family);
  }
  return loaded;
}

const String systemFontHint =
    'set ThemeData(fontFamily: ...) or the CupertinoThemeData text theme to the mockup font, or bundle the font under assets and declare it in pubspec.yaml';

String hintForFamily(String family) {
  if (family == materialIconsFamily) return materialIconsHint;
  if (family == fontFallbackFamily ||
      family.startsWith('CupertinoSystem') ||
      family.startsWith('.SF')) {
    return systemFontHint;
  }
  return fontHint;
}

Set<String> unloadedFontFamilies(RenderObject root, Set<String> loaded) {
  final missing = <String>{};
  void visit(RenderObject object) {
    if (object is RenderParagraph) {
      _collectFamilies(object.text, null, loaded, missing);
    } else if (object is RenderEditable) {
      final text = object.text;
      if (text != null) _collectFamilies(text, null, loaded, missing);
    }
    object.visitChildren(visit);
  }

  visit(root);
  return missing;
}

void _collectFamilies(
  InlineSpan span,
  TextStyle? inherited,
  Set<String> loaded,
  Set<String> missing,
) {
  if (span is! TextSpan) return;
  final own = span.style;
  final style = own == null ? inherited : (inherited?.merge(own) ?? own);
  final text = span.text;
  if (text != null && text.isNotEmpty) {
    final family = style?.fontFamily ?? fontFallbackFamily;
    final candidates = [family, ...?style?.fontFamilyFallback];
    if (!candidates.any(loaded.contains)) missing.add(family);
  }
  final children = span.children;
  if (children == null) return;
  for (final child in children) {
    _collectFamilies(child, style, loaded, missing);
  }
}
