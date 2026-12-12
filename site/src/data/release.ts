import { links } from './site';

export interface Release {
  version: string;
  apk: string;
}

const FALLBACK: Release = { version: '2.16.0', apk: links.latest };

let cached: Promise<Release> | undefined;

/**
 * Latest Android release, read once at build time from the GitHub API.
 * The APK name carries the version, so /releases/latest/download/<name> cannot be hard-coded.
 */
export function latestRelease(): Promise<Release> {
  cached ??= (async () => {
    try {
      const res = await fetch('https://api.github.com/repos/LuckyTheCookie/unison/releases/latest', {
        headers: { Accept: 'application/vnd.github+json', 'User-Agent': 'unison-site-build' },
        signal: AbortSignal.timeout(8000),
      });
      if (!res.ok) return FALLBACK;
      const data = (await res.json()) as { tag_name: string; assets: { name: string; browser_download_url: string }[] };
      const apk = data.assets.find((a) => a.name.endsWith('.apk'));
      return { version: data.tag_name.replace(/^v/, ''), apk: apk?.browser_download_url ?? links.latest };
    } catch {
      return FALLBACK;
    }
  })();
  return cached;
}
