import * as Linking from 'expo-linking';

/**
 * Opens a page the server named, only when it is a web page over HTTPS: an address
 * that came over the network must not start another app or dial a number.
 */
export function openWebPage(url: string): void {
  if (url.startsWith('https://')) void Linking.openURL(url);
}
