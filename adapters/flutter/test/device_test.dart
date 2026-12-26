import 'package:flutter/painting.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:protodactyl_flutter/protodactyl_flutter.dart';

void main() {
  test('from_json_reads_a_profile_and_ignores_extra_fields', () {
    final device = ProtodactylDevice.fromJson({
      'id': 'pixel-8',
      'width': 412,
      'height': 915.0,
      'density': 2.625,
      'platform': 'android',
      'safeArea': [24, 0, 0, 0],
      'statusBar': 24,
    });
    expect(device.id, 'pixel-8');
    expect(device.width, 412.0);
    expect(device.height, 915.0);
    expect(device.density, 2.625);
    expect(device.platform, 'android');
    expect(device.logicalSize, const Size(412, 915));
    expect(device.physicalSize, const Size(1081.5, 2401.875));
    expect(ProtodactylDevice.fromJson(device.toJson()).id, 'pixel-8');
  });

  test('from_json_rejects_bad_profiles', () {
    expect(
      () => ProtodactylDevice.fromJson({'id': 'x', 'width': 1}),
      throwsFormatException,
    );
    expect(
      () => ProtodactylDevice.fromJson({
        'id': 'x',
        'width': 0,
        'height': 1,
        'density': 1,
        'platform': 'ios',
      }),
      throwsFormatException,
    );
    expect(
      () => ProtodactylDevice.fromJson({
        'id': '',
        'width': 1,
        'height': 1,
        'density': 1,
        'platform': 'ios',
      }),
      throwsFormatException,
    );
  });
}
