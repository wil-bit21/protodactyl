import 'package:material_ui/material_ui.dart';

import 'theme/protodactyl_tokens.dart';

class PromoBanner extends StatelessWidget {
  const PromoBanner({super.key});

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: Container(
        key: const ValueKey('banner'),
        width: double.infinity,
        color: AppColors.light.primary,
        padding: const EdgeInsets.all(AppSpacing.lg),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: AppSpacing.sm,
          children: [
            Text(
              'Spring sale',
              key: const ValueKey('headline'),
              style: AppTypography.headline.copyWith(
                color: AppColors.light.onPrimary,
              ),
            ),
            Text(
              'Twenty percent off every plan',
              key: const ValueKey('detail'),
              style: AppTypography.body.copyWith(
                color: AppColors.light.onPrimary,
              ),
            ),
          ],
        ),
      ),
    );
  }
}
