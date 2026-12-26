import 'package:material_ui/material_ui.dart';

import 'theme/protodactyl_tokens.dart';

ThemeData buildTheme() {
  return ThemeData(
    fontFamily: 'Inter',
    scaffoldBackgroundColor: AppColors.light.surface,
    colorScheme: ColorScheme.light(
      primary: AppColors.light.primary,
      onPrimary: AppColors.light.onPrimary,
      surface: AppColors.light.surface,
      onSurface: AppColors.light.onSurface,
    ),
  );
}

Widget buildApp(Widget home) {
  return MaterialApp(
    debugShowCheckedModeBanner: false,
    theme: buildTheme(),
    home: home,
  );
}
