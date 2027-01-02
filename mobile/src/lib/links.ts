import * as Linking from 'expo-linking';

/**
 * Opens a page of a service of the person's own installation, such as their Jellyfin:
 * at home it is often served over plain HTTP. Still a web page, and nothing else.
 */
export function openHomePage(url: string): void {
  if (/^https?:\/\//.test(url)) void Linking.openURL(url);
}

/**
 * Opens a page the server named, only when it is a web page over HTTPS: an address
 * that came over the network must not start another app or dial a number.
 */
export function openWebPage(url: string): void {
  if (url.startsWith('https://')) void Linking.openURL(url);
}
