import { useColorScheme } from 'react-native';

const light = {
  background: '#F7F1F8',
  surface: '#FFFFFF',
  field: '#FFFFFF',
  border: '#E3D0E6',
  divider: '#EFE3F1',
  text: '#44164A',
  muted: '#7A5580',
  faint: '#A58BAA',
  accent: '#A23B6C',
  /** Accent used for text and icons: the plain accent is too dark to read on dark surfaces. */
  accentText: '#A23B6C',
  onAccent: '#FFFFFF',
  success: '#17703A',
  successBackground: '#E6F4EC',
  danger: '#A1261D',
  dangerBackground: '#FBEAE8',
  warning: '#7A5200',
  warningBackground: '#FFF6E0',
  warningBorder: '#E2C98A',
  logo: '#A23B6C',
  onLogo: '#FFFFFF',
};

export type Colors = typeof light;

const dark: Colors = {
  background: '#1C1420',
  surface: '#261B2B',
  field: '#130D16',
  border: '#3D2C43',
  divider: '#32243A',
  text: '#F3E9F5',
  muted: '#B79FBC',
  faint: '#8E7594',
  accent: '#B5477A',
  accentText: '#E07AA8',
  onAccent: '#FFFFFF',
  success: '#7FD9A8',
  successBackground: '#1E3A2C',
  danger: '#F2867E',
  dangerBackground: '#3D1F1C',
  warning: '#F0C674',
  warningBackground: '#3A2E14',
  warningBorder: '#6B5420',
  logo: '#C24E84',
  onLogo: '#F3E9F5',
};

/**
 * Font families, one per weight: React Native picks a font by family name, not by
 * weight. Bricolage Grotesque for titles, Instrument Sans for text, JetBrains Mono for
 * codes, addresses and paths.
 */
export const fonts = {
  regular: 'InstrumentSans_400Regular',
  medium: 'InstrumentSans_500Medium',
  semibold: 'InstrumentSans_600SemiBold',
  bold: 'InstrumentSans_700Bold',
  title: 'BricolageGrotesque_700Bold',
  titleSemibold: 'BricolageGrotesque_600SemiBold',
  mono: 'JetBrainsMono_400Regular',
  monoMedium: 'JetBrainsMono_500Medium',
} as const;

export const spacing = { xs: 4, s: 8, m: 12, l: 16, xl: 24 } as const;
export const radius = { card: 12, control: 10 } as const;

/** Colours for the phone's current appearance. */
export function useColors(): Colors {
  return useColorScheme() === 'dark' ? dark : light;
}
