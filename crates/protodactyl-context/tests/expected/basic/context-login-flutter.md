# Log in (login)

## Header

- Device: `pixel-8` (412×915, density 2.625, android)
- Mode: `light`
- States: `error`, `loading`
- Notes: Shown on first launch and after logout.

## Flows

- Outgoing: `submit` on `tap` → navigate to `home` (push, 250 ms)

## Layout

```
`root`  frame  fill(412)×fill(915)  layout column gap 16 (space.md) pad 24,24,24,24 align stretch justify start  fill #FFFFFF (color.surface → AppColors.surface)  [tag]
  `title`  text role=heading  hug(364)×hug(32)  fill #0F172A (color.on-surface → AppColors.onSurface)  text "Welcome back" (type.headline → AppTypography.headline)  text-align left  [tag]
  `email`  frame  fill(364)×hug(112)  component text-field  variant error=false, obscured=false  props label="Email"  layout column gap 8 (space.sm) pad 0,0,0,0 align stretch justify start  [tag]
    `email.label`  text  hug(364)×hug(24)  fill #0F172A (color.on-surface → AppColors.onSurface)  text "Email" (type.body → AppTypography.body)  text-align left  [tag]
    `email.input`  frame  fill(364)×fixed(48)  stroke 1 #0F172A inside (color.on-surface → AppColors.onSurface)  radius 12 (radius.md → AppRadius.md)
    `email.helper`  text  hug(364)×hug(24)  fill #0F172A (color.on-surface → AppColors.onSurface)  text "" (type.body → AppTypography.body)  text-align left  [tag]
  `password`  frame  fill(364)×hug(112)  component text-field  variant error=false, obscured=true  props label="Password"  layout column gap 8 (space.sm) pad 0,0,0,0 align stretch justify start  [tag]
    `password.label`  text  hug(364)×hug(24)  fill #0F172A (color.on-surface → AppColors.onSurface)  text "Password" (type.body → AppTypography.body)  text-align left  [tag]
    `password.input`  frame  fill(364)×fixed(48)  stroke 1 #0F172A inside (color.on-surface → AppColors.onSurface)  radius 12 (radius.md → AppRadius.md)
    `password.helper`  text  hug(364)×hug(24)  fill #0F172A (color.on-surface → AppColors.onSurface)  text "" (type.body → AppTypography.body)  text-align left  [tag]
  `spacer`  frame  fill(364)×fill(499)
  `submit`  frame role=button  fill(364)×fixed(48)  component button  variant disabled=false, kind=primary, loading=false  props label="Sign in"  layout row gap 8 (space.sm) pad 12,20,12,20 align center justify center  fill #2563EB (color.primary → AppColors.primary)  radius 12 (radius.md → AppRadius.md)  [tag]
    `submit.label`  text  hug(52.41)×hug(24)  fill #FFFFFF (color.on-primary → AppColors.onPrimary)  text "Sign in" (type.label → AppTypography.label)  text-align left  [tag]
```

## Components

- `button` used by `submit` (variant disabled=false, kind=primary, loading=false; props label="Sign in") — `protodactyl context --component button --target flutter`
- `text-field` used by `email` (variant error=false, obscured=false; props label="Email"), `password` (variant error=false, obscured=true; props label="Password") — `protodactyl context --component text-field --target flutter`

## Tokens

| Token | Light | Dark | Flutter name |
| --- | --- | --- | --- |
| `color.on-primary` | #FFFFFF | #0B1220 | `AppColors.onPrimary` |
| `color.on-surface` | #0F172A | #E2E8F0 | `AppColors.onSurface` |
| `color.primary` | #2563EB | #60A5FA | `AppColors.primary` |
| `color.surface` | #FFFFFF | #0B1220 | `AppColors.surface` |
| `radius.md` | 12 | 12 | `AppRadius.md` |
| `space.md` | 16 | 16 | `AppSpacing.md` |
| `space.sm` | 8 | 8 | `AppSpacing.sm` |
| `type.body` | Inter 16/400/24 | Inter 16/400/24 | `AppTypography.body` |
| `type.headline` | Inter 24/700/32 | Inter 24/700/32 | `AppTypography.headline` |
| `type.label` | Inter 16/600/24 | Inter 16/600/24 | `AppTypography.label` |

Access: Colors are fields of a ThemeExtension, not static: `final colors = Theme.of(context).extension<AppColors>()!;` then `colors.primary`. Spacing, radius, dimens and typography are static: `AppSpacing.md`, `AppTypography.body`.

## Annotations

- `submit`: Disabled until both fields are non-empty.

## Tagging

- Target: `flutter`
- Pattern: `key: const ValueKey('<id>')`
- Alternative: `Semantics(identifier: '<id>')`
- Nodes: `root`, `title`, `email`, `email.label`, `email.helper`, `password`, `password.label`, `password.helper`, `submit`, `submit.label`

## States

### error

- `email` props.helper: "" → "Enter a valid email"
- `email` variant.error: false → true
- `email.helper` text: "" → "Enter a valid email"

### loading

- `submit` variant.loading: false → true
