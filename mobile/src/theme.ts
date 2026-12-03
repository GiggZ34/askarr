import { useColorScheme } from 'react-native';

const light = {
  background: '#F2F2F7',
  surface: '#FFFFFF',
  text: '#111114',
  textSecondary: '#5F6068',
  border: '#D9D9E0',
  accent: '#3B4CCA',
  onAccent: '#FFFFFF',
  danger: '#B3261E',
  success: '#1B7F3B',
  warning: '#9A6700',
  field: '#FFFFFF',
};

export type Colors = typeof light;

const dark: Colors = {
  background: '#000000',
  surface: '#1C1C1E',
  text: '#F4F4F6',
  textSecondary: '#A3A3AD',
  border: '#34343A',
  accent: '#93A0FF',
  onAccent: '#10122B',
  danger: '#FF8A80',
  success: '#5BD489',
  warning: '#F2C14E',
  field: '#2A2A2E',
};

export const spacing = { xs: 4, s: 8, m: 12, l: 16, xl: 24 } as const;
export const radius = 12;

/** Colours for the phone's current appearance. */
export function useColors(): Colors {
  return useColorScheme() === 'dark' ? dark : light;
}
