import 'package:material_ui/material_ui.dart';

import 'theme/protodactyl_tokens.dart';

class HomeScreen extends StatelessWidget {
  const HomeScreen({super.key});

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: Container(
        key: const ValueKey('root'),
        width: double.infinity,
        color: AppColors.light.surface,
        padding: const EdgeInsets.all(24),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: AppSpacing.md,
          children: [
            Semantics(
              header: true,
              child: Text(
                'Hi, Sam',
                key: const ValueKey('greeting'),
                style: AppTypography.headline.copyWith(
                  color: AppColors.light.onSurface,
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
