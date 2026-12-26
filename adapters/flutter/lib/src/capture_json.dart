import 'dart:convert';
import 'dart:io';
import 'dart:ui';

import 'device.dart';

const String protodactylFlutterVersion = '0.1.0';
const String captureSchema = 'protodactyl.capture/1';
const String captureSource = 'flutter-host';
const String adapterName = 'protodactyl_flutter';

String hexColor(Color color) {
  final argb = color.toARGB32();
  final alpha = (argb >> 24) & 0xFF;
  String two(int shift) =>
      ((argb >> shift) & 0xFF).toRadixString(16).padLeft(2, '0').toUpperCase();
  final rgb = '#${two(16)}${two(8)}${two(0)}';
  if (alpha == 255) return rgb;
  return '$rgb${alpha.toRadixString(16).padLeft(2, '0').toUpperCase()}';
}

Object cleanNumber(num value) {
  final rounded = (value.toDouble() * 1000).round() / 1000;
  if (rounded == rounded.roundToDouble()) return rounded.toInt();
  return rounded;
}

class CaptureElement {
  CaptureElement({
    this.id,
    required this.nativeType,
    this.role = 'none',
    required this.bounds,
    this.text,
    Map<String, Object?>? style,
    this.styleSource = 'none',
    this.visible = true,
    List<CaptureElement>? children,
  })  : style = style ?? <String, Object?>{},
        children = children ?? <CaptureElement>[];

  String? id;
  String nativeType;
  String role;
  List<double> bounds;
  String? text;
  Map<String, Object?> style;
  String styleSource;
  bool visible;
  List<CaptureElement> children;

  Map<String, Object?> toJson() => {
        'id': id,
        'nativeType': nativeType,
        'role': role,
        'bounds': [for (final v in bounds) cleanNumber(v)],
        'text': text,
        'style': {
          for (final entry in style.entries)
            if (entry.value != null)
              entry.key: entry.value is double
                  ? cleanNumber(entry.value! as double)
                  : entry.value,
        },
        'styleSource': styleSource,
        if (!visible) 'visible': false,
        'children': [for (final child in children) child.toJson()],
      };
}

Map<String, Object?> buildCapture({
  required String screen,
  required String state,
  required ProtodactylDevice device,
  required List<CaptureElement> elements,
  String? image = 'screen.png',
  String? frameworkVersion,
}) {
  return {
    'schema': captureSchema,
    'source': captureSource,
    'adapter': {
      'name': adapterName,
      'version': protodactylFlutterVersion,
      if (frameworkVersion != null) 'frameworkVersion': frameworkVersion,
    },
    'screen': screen,
    'state': state,
    'device': device.id,
    'viewport': {
      'width': cleanNumber(device.width),
      'height': cleanNumber(device.height),
      'density': cleanNumber(device.density),
    },
    if (image != null) 'image': image,
    'systemUi': 'excluded',
    'elements': [for (final element in elements) element.toJson()],
  };
}

String encodeCapture(Map<String, Object?> capture) =>
    '${const JsonEncoder.withIndent('  ').convert(capture)}\n';

void writeBytesAtomic(String path, List<int> bytes) {
  final file = File(path);
  file.parent.createSync(recursive: true);
  final temp = File('$path.tmp');
  try {
    temp.writeAsBytesSync(bytes, flush: true);
    temp.renameSync(path);
  } catch (_) {
    if (temp.existsSync()) temp.deleteSync();
    rethrow;
  }
}

void writeCapture(String path, Map<String, Object?> capture) {
  writeBytesAtomic(path, utf8.encode(encodeCapture(capture)));
}
