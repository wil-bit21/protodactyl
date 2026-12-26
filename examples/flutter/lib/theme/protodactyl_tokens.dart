import 'package:flutter/material.dart';

class AppColors extends ThemeExtension<AppColors> {
  final Color onPrimary;
  final Color onSurface;
  final Color primary;
  final Color surface;

  const AppColors({
    required this.onPrimary,
    required this.onSurface,
    required this.primary,
    required this.surface,
  });

  static const light = AppColors(
    onPrimary: Color(0xFFFFFFFF),
    onSurface: Color(0xFF0F172A),
    primary: Color(0xFF2563EB),
    surface: Color(0xFFFFFFFF),
  );

  static const dark = AppColors(
    onPrimary: Color(0xFF0B1220),
    onSurface: Color(0xFFE2E8F0),
    primary: Color(0xFF60A5FA),
    surface: Color(0xFF0B1220),
  );

  @override
  AppColors copyWith({
    Color? onPrimary,
    Color? onSurface,
    Color? primary,
    Color? surface,
  }) {
    return AppColors(
      onPrimary: onPrimary ?? this.onPrimary,
      onSurface: onSurface ?? this.onSurface,
      primary: primary ?? this.primary,
      surface: surface ?? this.surface,
    );
  }

  @override
  AppColors lerp(covariant ThemeExtension<AppColors>? other, double t) {
    if (other is! AppColors) return this;
    return AppColors(
      onPrimary: Color.lerp(onPrimary, other.onPrimary, t)!,
      onSurface: Color.lerp(onSurface, other.onSurface, t)!,
      primary: Color.lerp(primary, other.primary, t)!,
      surface: Color.lerp(surface, other.surface, t)!,
    );
  }
}

abstract final class AppSpacing {
  static const double lg = 24;
  static const double md = 16;
  static const double sm = 8;
}

abstract final class AppRadius {
  static const double md = 12;
}

abstract final class AppTypography {
  static const TextStyle body = TextStyle(fontFamily: 'Inter', fontSize: 16, fontWeight: FontWeight.w400, height: 24 / 16);
  static const TextStyle headline = TextStyle(fontFamily: 'Inter', fontSize: 24, fontWeight: FontWeight.w700, height: 32 / 24);
  static const TextStyle label = TextStyle(fontFamily: 'Inter', fontSize: 16, fontWeight: FontWeight.w600, height: 24 / 16);
}
