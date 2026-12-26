import 'dart:ui';

class ProtodactylDevice {
  const ProtodactylDevice({
    required this.id,
    required this.width,
    required this.height,
    required this.density,
    required this.platform,
  });

  factory ProtodactylDevice.fromJson(Map<Object?, Object?> json) {
    String text(String key) {
      final value = json[key];
      if (value is String && value.isNotEmpty) return value;
      throw FormatException('device profile needs a string "$key"');
    }

    double number(String key) {
      final value = json[key];
      if (value is num && value.isFinite && value > 0) return value.toDouble();
      throw FormatException('device profile needs a positive number "$key"');
    }

    return ProtodactylDevice(
      id: text('id'),
      width: number('width'),
      height: number('height'),
      density: number('density'),
      platform: text('platform'),
    );
  }

  final String id;
  final double width;
  final double height;
  final double density;
  final String platform;

  Size get logicalSize => Size(width, height);

  Size get physicalSize => Size(width * density, height * density);

  Map<String, Object?> toJson() => {
        'id': id,
        'width': width,
        'height': height,
        'density': density,
        'platform': platform,
      };
}
