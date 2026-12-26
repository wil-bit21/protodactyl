import 'package:material_ui/material_ui.dart';

import 'home.dart';
import 'theme/protodactyl_tokens.dart';

class LoginScreen extends StatelessWidget {
  const LoginScreen({super.key, this.emailHelper = ''});

  final String emailHelper;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: Container(
        key: const ValueKey('root'),
        color: AppColors.light.surface,
        padding: const EdgeInsets.all(AppSpacing.lg),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: AppSpacing.md,
          children: [
            Semantics(
              header: true,
              child: Text(
                'Welcome back',
                key: const ValueKey('title'),
                style: AppTypography.headline.copyWith(
                  color: AppColors.light.onSurface,
                ),
              ),
            ),
            _Field(id: 'email', label: 'Email', helper: emailHelper),
            const _Field(id: 'password', label: 'Password', helper: ''),
            const Expanded(child: SizedBox(key: ValueKey('spacer'))),
            FilledButton(
              key: const ValueKey('submit'),
              onPressed: () => Navigator.of(context).push(
                MaterialPageRoute<void>(builder: (_) => const HomeScreen()),
              ),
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
                'Sign in',
                key: const ValueKey('submit.label'),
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

class _Field extends StatelessWidget {
  const _Field({required this.id, required this.label, required this.helper});

  final String id;
  final String label;
  final String helper;

  @override
  Widget build(BuildContext context) {
    final style = AppTypography.body.copyWith(color: AppColors.light.onSurface);
    return Column(
      key: ValueKey(id),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: AppSpacing.sm,
      children: [
        Text(label, key: ValueKey('$id.label'), style: style),
        Container(
          key: ValueKey('$id.input'),
          height: 48,
          decoration: BoxDecoration(
            border: Border.all(color: AppColors.light.onSurface),
            borderRadius: BorderRadius.circular(AppRadius.md),
          ),
        ),
        Text(helper, key: ValueKey('$id.helper'), style: style),
      ],
    );
  }
}
