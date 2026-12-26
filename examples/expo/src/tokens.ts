import { useColorScheme } from 'react-native';

export const lightColors = {
  onPrimary: '#FFFFFF',
  onSurface: '#0F172A',
  primary: '#2563EB',
  surface: '#FFFFFF',
} as const;

export const darkColors = {
  onPrimary: '#0B1220',
  onSurface: '#E2E8F0',
  primary: '#60A5FA',
  surface: '#0B1220',
} as const;

export function useColors() {
  return useColorScheme() === 'dark' ? darkColors : lightColors;
}

export const spacing = {
  lg: 24,
  md: 16,
  sm: 8,
} as const;

export const radius = {
  md: 12,
} as const;

export const typography = {
  body: { fontFamily: 'Inter', fontSize: 16, fontWeight: '400', lineHeight: 24 },
  headline: { fontFamily: 'Inter', fontSize: 24, fontWeight: '700', lineHeight: 32 },
  label: { fontFamily: 'Inter', fontSize: 16, fontWeight: '600', lineHeight: 24 },
} as const;
