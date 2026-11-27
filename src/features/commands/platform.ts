interface NavigatorLike {
  platform: string;
  userAgent: string;
}

export function detectMac(nav: NavigatorLike): boolean {
  return /mac/i.test(nav.platform) || /macintosh|mac os x/i.test(nav.userAgent);
}

export const isMac: boolean = typeof navigator !== "undefined" && detectMac(navigator);
