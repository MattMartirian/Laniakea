/** The app's version, read from package.json at build time. */
export const APP_VERSION: string = __APP_VERSION__;

/** "0.1.3" becomes "v0.1", for places with no room. */
export const SHORT_VERSION = `v${APP_VERSION.split('.').slice(0, 2).join('.')}`;
