import 'dart:convert';
import 'dart:io';

class ChildResult {
  ChildResult(this.exitCode, this.output, this.out);

  final int exitCode;
  final String output;
  final Directory out;

  File file(String name) => File('${out.path}/$name');

  Map<String, Object?> json(String name) =>
      jsonDecode(file(name).readAsStringSync()) as Map<String, Object?>;
}

const String pixel8 =
    '{"id":"pixel-8","width":412,"height":915,"density":2.625,"platform":"android"}';

const String iphone =
    '{"id":"iphone","width":390,"height":844,"density":3,"platform":"ios"}';

String flutterExecutable() {
  final root = Platform.environment['FLUTTER_ROOT']!;
  return Platform.isWindows ? '$root/bin/flutter.bat' : '$root/bin/flutter';
}

Future<ProcessResult> runFlutter(List<String> args, {String? cwd}) =>
    Process.run(
      flutterExecutable(),
      args,
      workingDirectory: cwd,
      runInShell: Platform.isWindows,
    );

File writeDefines(
  Directory dir, {
  required String screen,
  required String state,
  required String device,
  required String out,
}) {
  final defines = File('${dir.path}/defines.json');
  defines.writeAsStringSync(jsonEncode({
    'PROTODACTYL_SCREEN': screen,
    'PROTODACTYL_STATE': state,
    'PROTODACTYL_OUT': out.replaceAll('\\', '/'),
    'PROTODACTYL_DEVICE_JSON': device,
  }));
  return defines;
}

final Map<String, Future<ChildResult>> _shared = {};

Future<ChildResult> runChild({
  required String state,
  String device = pixel8,
  String screen = 'child',
  String dirPrefix = 'protodactyl_child_',
  bool outIsFile = false,
  bool fresh = false,
}) {
  if (fresh || outIsFile) {
    return _runChild(
      state: state,
      device: device,
      screen: screen,
      dirPrefix: dirPrefix,
      outIsFile: outIsFile,
    );
  }
  return _shared.putIfAbsent(
    '$state|$device|$screen|$dirPrefix',
    () => _runChild(
      state: state,
      device: device,
      screen: screen,
      dirPrefix: dirPrefix,
      outIsFile: false,
    ),
  );
}

Future<ChildResult> _runChild({
  required String state,
  required String device,
  required String screen,
  required String dirPrefix,
  required bool outIsFile,
}) async {
  final dir = Directory.systemTemp.createTempSync(dirPrefix);
  final out = outIsFile ? File('${dir.path}/not_a_dir') : Directory('${dir.path}/out');
  if (outIsFile) (out as File).writeAsStringSync('x');
  final defines = writeDefines(
    dir,
    screen: screen,
    state: state,
    device: device,
    out: out.path,
  );
  final result = await runFlutter([
    'test',
    'test/child/capture_child.dart',
    '--suppress-analytics',
    '--dart-define-from-file=${defines.path}',
    '--reporter',
    'expanded',
  ]);
  return ChildResult(
    result.exitCode,
    '${result.stdout}\n${result.stderr}',
    out is Directory ? out : dir,
  );
}

Future<ChildResult> runIconApp() async {
  final dir = Directory.systemTemp.createTempSync('protodactyl_icon_app_');
  final adapter = Directory.current.path.replaceAll('\\', '/');
  File('${dir.path}/pubspec.yaml').writeAsStringSync('''
name: icon_app
publish_to: none
environment:
  sdk: ^3.14.3
  flutter: 3.50.3
dependencies:
  flutter:
    sdk: flutter
  flutter_test:
    sdk: flutter
  protodactyl_flutter:
    path: $adapter
''');
  Directory('${dir.path}/test').createSync();
  File('${dir.path}/test/icon_capture.dart').writeAsStringSync('''
import 'package:flutter/material.dart';
import 'package:protodactyl_flutter/protodactyl_flutter.dart';

void main() {
  protodactylCapture(
    ProtodactylScreen(
      name: 'icons',
      states: {
        'default': () => const Directionality(
              textDirection: TextDirection.ltr,
              child: Icon(Icons.add),
            ),
      },
    ),
  );
}
''');
  final out = Directory('${dir.path}/out');
  final defines = writeDefines(
    dir,
    screen: 'icons',
    state: 'default',
    device: pixel8,
    out: out.path,
  );
  final result = await runFlutter([
    'test',
    'test/icon_capture.dart',
    '--suppress-analytics',
    '--dart-define-from-file=${defines.path}',
    '--reporter',
    'expanded',
  ], cwd: dir.path);
  return ChildResult(result.exitCode, '${result.stdout}\n${result.stderr}', out);
}

Future<ChildResult> runSmoke(String file) async {
  final dir = Directory.systemTemp.createTempSync('protodactyl_smoke_');
  final result = await runFlutter([
    'test',
    file,
    '--suppress-analytics',
    '--reporter',
    'expanded',
  ]);
  return ChildResult(result.exitCode, '${result.stdout}\n${result.stderr}', dir);
}
