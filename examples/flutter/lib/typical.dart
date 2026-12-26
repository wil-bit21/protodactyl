import 'package:material_ui/material_ui.dart';

import 'theme/protodactyl_tokens.dart';

class TypicalScreen extends StatelessWidget {
  const TypicalScreen({super.key});

  @override
  Widget build(BuildContext context) {
    final body = AppTypography.body.copyWith(color: AppColors.light.onSurface);
    return Scaffold(
      appBar: AppBar(
        key: const ValueKey('appbar'),
        backgroundColor: AppColors.light.surface,
        surfaceTintColor: const Color(0x00000000),
        elevation: 0,
        scrolledUnderElevation: 0,
        title: Text(
          'Account',
          key: const ValueKey('appbar-title'),
          style: AppTypography.label.copyWith(color: AppColors.light.onSurface),
        ),
      ),
      body: Container(
        key: const ValueKey('body'),
        width: double.infinity,
        color: AppColors.light.surface,
        padding: const EdgeInsets.all(AppSpacing.lg),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: AppSpacing.md,
          children: [
            Align(
              alignment: Alignment.centerLeft,
              child: Image.asset(
                'assets/images/avatar.png',
                key: const ValueKey('avatar'),
              ),
            ),
            TextField(
              key: const ValueKey('email'),
              style: body,
              decoration: InputDecoration(
                labelText: 'Email',
                errorText: 'Enter a valid email',
                border: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(AppRadius.md),
                ),
              ),
            ),
            ListTile(
              key: const ValueKey('plan'),
              contentPadding: EdgeInsets.zero,
              title: Text('Pro plan', key: const ValueKey('plan-title'), style: body),
              subtitle: Text(
                'Renews on 1 January',
                key: const ValueKey('plan-subtitle'),
                style: body,
              ),
            ),
            Text(
              'Typeset in Inter',
              key: const ValueKey('footnote'),
              style: body.copyWith(
                fontFamily: 'Inter_regular',
                fontFamilyFallback: const ['Inter'],
              ),
            ),
            const Expanded(child: SizedBox(key: ValueKey('spacer'))),
            FilledButton(
              key: const ValueKey('save'),
              onPressed: () {},
              style: FilledButton.styleFrom(
                minimumSize: const Size.fromHeight(48),
                maximumSize: const Size.fromHeight(48),
                padding: const EdgeInsets.symmetric(horizontal: 20),
                backgroundColor: AppColors.light.primary,
                foregroundColor: AppColors.light.onPrimary,
                tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                shape: RoundedRectangleBorder(
                  borderRadius: BorderRadius.circular(AppRadius.md),
                ),
              ),
              child: Text(
                'Save changes',
                key: const ValueKey('save.label'),
                style: AppTypography.label.copyWith(
                  color: AppColors.light.onPrimary,
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
