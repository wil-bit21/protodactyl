import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import 'capture_json.dart';
import 'device.dart';
import 'fonts.dart';
import 'walker.dart';

const String _screenDefine = String.fromEnvironment('PROTODACTYL_SCREEN');
const String _stateDefine = String.fromEnvironment('PROTODACTYL_STATE');
const String _outDefine = String.fromEnvironment('PROTODACTYL_OUT');
const String _deviceDefine = String.fromEnvironment('PROTODACTYL_DEVICE_JSON');

const String codeFontNotLoaded = 'font_not_loaded';
const String codeUnknownState = 'unknown_state';
const String codePumpException = 'pump_exception';
const String codeBadDefines = 'bad_defines';
const String codeHarnessError = 'harness_error';
const String codePendingTimer = 'pending_timer';

const String harnessHint =
    'the capture harness stopped on an unexpected error; see the summary and fix the screen or its test file';

const String timerHint =
    'a timer is still running when the capture ends; cancel it in dispose';

const String pumpHint =
    'fix the exception thrown while building the screen; create providers and navigators inside the state builder';

class ProtodactylScreen {
  ProtodactylScreen({required this.name, required this.states}) {
    if (!states.containsKey('default')) {
      throw ArgumentError('ProtodactylScreen "$name" needs a "default" state');
    }
  }

  final String name;
  final Map<String, Widget Function()> states;
}

class ProtodactylCaptureFailure implements Exception {
  ProtodactylCaptureFailure({
    required this.code,
    required this.message,
    required this.hint,
    required this.summary,
  });

  final String code;
  final String message;
  final String hint;
  final String summary;

  Map<String, Object?> toJson() => {
        'code': code,
        'message': message,
        'hint': hint,
        'summary': summary,
      };

  @override
  String toString() => 'ProtodactylCaptureFailure($code): $message\n$summary';
}

const Duration _settleStep = Duration(milliseconds: 100);
const Duration _settleLimit = Duration(seconds: 2);
const Duration _fallbackPump = Duration(milliseconds: 300);

class _TrackedTimer {
  _TrackedTimer(this.timer, this.periodic, this.duration)
      : stack = StackTrace.current;

  final Timer timer;
  final bool periodic;
  final Duration duration;
  final StackTrace stack;
}

class _TimerTracker {
  final List<_TrackedTimer> all = [];

  ZoneSpecification get spec => ZoneSpecification(
        createTimer: (self, parent, zone, duration, f) {
          final timer = parent.createTimer(zone, duration, f);
          all.add(_TrackedTimer(timer, false, duration));
          return timer;
        },
        createPeriodicTimer: (self, parent, zone, period, f) {
          final timer = parent.createPeriodicTimer(zone, period, f);
          all.add(_TrackedTimer(timer, true, period));
          return timer;
        },
      );

  List<_TrackedTimer> get active => [
        for (final tracked in all)
          if (tracked.timer.isActive) tracked,
      ];
}

TargetPlatform? _platformFor(String platform) {
  switch (platform.toLowerCase()) {
    case 'ios':
      return TargetPlatform.iOS;
    case 'android':
      return TargetPlatform.android;
    default:
      return null;
  }
}

const ProtodactylDevice _smokeDevice = ProtodactylDevice(
  id: 'pixel-8',
  width: 412,
  height: 915,
  density: 2.625,
  platform: 'android',
);

void protodactylCapture(ProtodactylScreen screen) {
  if (_outDefine.isEmpty) {
    final names = screen.states.keys.toList()..sort();
    for (final state in names) {
      testWidgets('protodactyl smoke ${screen.name}@$state', (tester) async {
        await _guarded(tester, '', (firstError, tracker) async {
          await _render(
            tester,
            screen.states[state]!,
            _smokeDevice,
            firstError,
          );
          await _drainTimers(tester, tracker, firstError);
        });
      });
    }
    return;
  }
  testWidgets('protodactyl capture ${screen.name}', (tester) async {
    await _guarded(tester, _outDefine, (firstError, tracker) {
      return _capture(tester, screen, firstError, tracker);
    });
  });
}

Future<void> _guarded(
  WidgetTester tester,
  String outDir,
  Future<void> Function(
    FlutterErrorDetails? Function() firstError,
    _TimerTracker tracker,
  ) body,
) async {
  FlutterErrorDetails? firstError;
  final previousHandler = FlutterError.onError;
  FlutterError.onError = (details) {
    firstError ??= details;
    previousHandler?.call(details);
  };
  final tracker = _TimerTracker();
  try {
    await runZoned(
      () => body(() => firstError, tracker),
      zoneSpecification: tracker.spec,
    );
  } catch (error, stack) {
    if (outDir.isNotEmpty) {
      final failure = error is ProtodactylCaptureFailure
          ? error
          : ProtodactylCaptureFailure(
              code: codeHarnessError,
              message: _firstLine(error.toString()),
              hint: harnessHint,
              summary: [
                _summaryLines(error.toString()),
                ...stack.toString().trim().split('\n').take(20),
              ].join('\n'),
            );
      try {
        _writeFailure(outDir, failure);
      } catch (writeError) {
        stderr.writeln(
          'protodactyl: could not write capture-error.json: $writeError',
        );
        stderr.writeln('protodactyl: original failure: $error');
      }
    }
    rethrow;
  } finally {
    debugDefaultTargetPlatformOverride = null;
    FlutterError.onError = previousHandler;
  }
}

typedef _Rendered = ({
  GlobalKey key,
  RenderRepaintBoundary boundary,
  Set<String> loaded,
});

Future<void> _settle(WidgetTester tester) async {
  try {
    await tester.pumpAndSettle(
      _settleStep,
      EnginePhase.sendSemanticsUpdate,
      _settleLimit,
    );
  } catch (error) {
    if (!_isSettleTimeout(error)) rethrow;
    await tester.pump(_fallbackPump);
  }
}

Future<bool> _decodeImages(WidgetTester tester, Element root) async {
  final images = <Element>[];
  void visit(Element element) {
    if (element.widget is Image) images.add(element);
    element.visitChildren(visit);
  }

  visit(root);
  if (images.isEmpty) return false;
  await tester.runAsync(() async {
    for (final element in images) {
      final widget = element.widget as Image;
      await precacheImage(
        widget.image,
        element,
        onError: widget.errorBuilder == null ? null : (_, _) {},
      );
    }
  });
  return true;
}

Future<_Rendered> _render(
  WidgetTester tester,
  Widget Function() builder,
  ProtodactylDevice device,
  FlutterErrorDetails? Function() firstError,
) async {
  final loaded =
      (await tester.runAsync(() => loadAppFonts(bundle: rootBundle)))!;

  tester.view.physicalSize = device.physicalSize;
  tester.view.devicePixelRatio = device.density;
  addTearDown(tester.view.reset);
  debugDefaultTargetPlatformOverride = _platformFor(device.platform);

  final rootKey = GlobalKey();
  await tester.pumpWidget(RepaintBoundary(
    key: rootKey,
    child: ColoredBox(color: const Color(0xFFFFFFFF), child: builder()),
  ));
  _failOnPumpError(tester, firstError);
  await _settle(tester);
  _failOnPumpError(tester, firstError);
  if (await _decodeImages(tester, tester.element(find.byKey(rootKey)))) {
    await tester.pump();
    await _settle(tester);
    _failOnPumpError(tester, firstError);
  }

  final boundary =
      tester.renderObject<RenderRepaintBoundary>(find.byKey(rootKey));
  final missing = unloadedFontFamilies(boundary, loaded).toList()..sort();
  if (missing.isNotEmpty) {
    throw ProtodactylCaptureFailure(
      code: codeFontNotLoaded,
      message: 'font family "${missing.first}" is not loaded',
      hint: hintForFamily(missing.first),
      summary: 'families not loaded: ${missing.join(', ')}; '
          'loaded: ${(loaded.toList()..sort()).join(', ')}',
    );
  }
  return (key: rootKey, boundary: boundary, loaded: loaded);
}

Future<void> _capture(
  WidgetTester tester,
  ProtodactylScreen screen,
  FlutterErrorDetails? Function() firstError,
  _TimerTracker tracker,
) async {
  final ProtodactylDevice device;
  try {
    final decoded = jsonDecode(_deviceDefine);
    if (decoded is! Map) {
      throw const FormatException('PROTODACTYL_DEVICE_JSON is not an object');
    }
    device = ProtodactylDevice.fromJson(decoded.cast<Object?, Object?>());
  } on FormatException catch (error) {
    throw ProtodactylCaptureFailure(
      code: codeBadDefines,
      message: 'invalid PROTODACTYL_DEVICE_JSON: ${error.message}',
      hint: 'run the capture through protodactyl capture flutter',
      summary: '',
    );
  }
  final state = _stateDefine.isEmpty ? 'default' : _stateDefine;
  final name = _screenDefine.isEmpty ? screen.name : _screenDefine;
  final builder = screen.states[state];
  if (builder == null) {
    final known = screen.states.keys.toList()..sort();
    throw ProtodactylCaptureFailure(
      code: codeUnknownState,
      message: 'unknown protodactyl state "$state"',
      hint: 'available states: ${known.join(', ')}',
      summary: '',
    );
  }

  final rendered = await _render(tester, builder, device, firstError);
  final boundary = rendered.boundary;

  final bytes = (await tester.runAsync(() async {
    final captured = await boundary.toImage(pixelRatio: device.density);
    final width = (device.width * device.density).round();
    final height = (device.height * device.density).round();
    final recorder = ui.PictureRecorder();
    final canvas = Canvas(
      recorder,
      Rect.fromLTWH(0, 0, width.toDouble(), height.toDouble()),
    );
    canvas.drawRect(
      Rect.fromLTWH(0, 0, width.toDouble(), height.toDouble()),
      Paint()..color = const Color(0xFFFFFFFF),
    );
    canvas.drawImage(captured, Offset.zero, Paint());
    final picture = recorder.endRecording();
    final image = await picture.toImage(width, height);
    final data = await image.toByteData(format: ui.ImageByteFormat.png);
    captured.dispose();
    picture.dispose();
    image.dispose();
    return data!.buffer.asUint8List();
  }))!;

  final elements = walkElements(
    tester.element(find.byKey(rendered.key)),
    loadedFonts: rendered.loaded,
  );
  final capture = buildCapture(
    screen: name,
    state: state,
    device: device,
    elements: elements,
    frameworkVersion: FlutterVersion.version ?? 'unknown',
  );
  await _drainTimers(tester, tracker, firstError);
  writeBytesAtomic('$_outDefine/screen.png', bytes);
  writeCapture('$_outDefine/capture.json', capture);
}

bool _isSettleTimeout(Object error) {
  if (error is TimeoutException) return true;
  return error is FlutterError &&
      error.toString().contains('pumpAndSettle timed out');
}

Future<void> _drainTimers(
  WidgetTester tester,
  _TimerTracker tracker,
  FlutterErrorDetails? Function() firstError,
) async {
  await tester.pumpWidget(const SizedBox.shrink());
  for (var round = 0; round < 3; round++) {
    final active = tracker.active;
    if (active.isEmpty || active.any((t) => t.periodic)) break;
    await tester.pump(const Duration(minutes: 30));
  }
  _failOnPumpError(tester, firstError);
  final leaked = tracker.active;
  if (leaked.isEmpty) return;
  final lines = <String>[];
  for (final tracked in leaked) {
    lines.add(
      '${tracked.periodic ? 'periodic' : 'one-shot'} timer, '
      'duration ${tracked.duration}, created at:',
    );
    lines.addAll(tracked.stack.toString().trim().split('\n').take(6));
  }
  throw ProtodactylCaptureFailure(
    code: codePendingTimer,
    message: '${leaked.length} timer is still running when the capture ends',
    hint: timerHint,
    summary: lines.join('\n'),
  );
}

void _failOnPumpError(
  WidgetTester tester,
  FlutterErrorDetails? Function() firstError,
) {
  final pending = tester.takeException();
  final details = firstError();
  if (pending == null && details == null) return;
  final text = details == null
      ? pending.toString()
      : details.exceptionAsString();
  final context = details?.context?.toDescription();
  final lines = <String>[
    if (context != null) context,
    ..._summaryLines(text).split('\n'),
  ];
  throw ProtodactylCaptureFailure(
    code: codePumpException,
    message: _firstLine(text),
    hint: pumpHint,
    summary: lines.join('\n'),
  );
}

String _firstLine(String text) {
  final trimmed = text.trim();
  final index = trimmed.indexOf('\n');
  return index < 0 ? trimmed : trimmed.substring(0, index);
}

String _summaryLines(String text) =>
    text.trim().split('\n').take(12).join('\n');

void _writeFailure(String outDir, ProtodactylCaptureFailure failure) {
  writeBytesAtomic(
    '$outDir/capture-error.json',
    utf8.encode(
      '${const JsonEncoder.withIndent('  ').convert(failure.toJson())}\n',
    ),
  );
}
