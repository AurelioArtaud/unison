# Unison website

Marketing site for **Unison** (Android music player with shared listening, plus a desktop app) and the
landing page for Supabase account emails. Served at **https://unison.lthb.fr**.

## Stack

- Astro 7 (static output), Tailwind CSS 4 (`@tailwindcss/vite`), GSAP 3 (ScrollTrigger, SplitText), Lenis.
- Package manager: **bun**. Never mix in npm/pnpm lockfiles.
- i18n: French is the default locale at `/`, English lives at `/en/`. Every user-facing string goes through
  `src/i18n/{fr,en}.ts`; never hard-code copy in components.

## Commands

```sh
bun install
bun run dev       # http://localhost:4321
bun run check     # astro check (types), must pass before any PR
bun run build     # static build in dist/
bun run preview
bun run covers    # re-downloads album covers into src/assets/covers (rarely needed)
```

## Layout

```
src/
  components/        Nav, Loader, Atmosphere, HeroWall, Rings (logo), Phone (CSS mockup)
  components/sections/  one file per page section
  data/              covers.json (generated), wall.ts, release.ts (latest APK, fetched at build time)
  i18n/              fr.ts, en.ts, index.ts
  layouts/Base.astro head, SEO, JSON-LD, motion bootstrap
  pages/             index.astro, en/index.astro, confidentialite.astro, en/privacy.astro,
                     auth/confirm.astro, auth/reset.astro, 404.astro
  data/privacy.ts    privacy policy text (GDPR), both languages; bump `updated` on any change
  scripts/motion.ts  all GSAP/Lenis code
  styles/global.css  design tokens
public/.well-known/assetlinks.json   Android App Links (package fr.lulu.unison)
.htaccess            deployed next to dist/ on o2switch
```

## Rules

- Code, comments, commit messages and this file are written in **English**. Site copy is French + English.
- Never push to `main`: create a branch and open a PR (`gh pr create`). `main` is the deployed state.
- Secrets: the Supabase **publishable** key may appear in client code (it is meant to be public). Never commit a
  `service_role`/secret key, an access token, a keystore or a password.
- Images: covers and screenshots live in `src/assets/` and go through `astro:assets` (`<Image>`), never raw `<img>`
  pointing at a remote URL. The site makes no third-party request at runtime except the Supabase Auth call on
  `/auth/confirm`.
- Accessibility floor: keyboard focus visible, `prefers-reduced-motion` respected (the `js-motion` class on `<html>`
  is only set when motion is allowed, and hidden-before-reveal styles are scoped to it), text contrast AA, every
  decorative element `aria-hidden`.
- Keep comments short and only where the why is not obvious.

## Design system

Grounded in the app icon (two interlocking rings, pink→violet and cyan→white, on a deep violet night).

| Token | Value | Use |
| --- | --- | --- |
| `--color-night` | `#140B2A` | page background (a real violet, not tinted black) |
| `--color-plum` | `#22143F` | raised surfaces |
| `--color-rose` | `#FF6FB5` | left ring, karaoke fill start |
| `--color-sky` | `#7FD8FF` | right ring, karaoke fill end |
| `--color-lilac` | `#C9A5FF` | the app's accent: links, focus, small highlights |
| `--color-paper` | `#F7F2FF` | text |

- Type: **Bricolage Grotesque Variable** only (weight, width and optical size axes). No monospace labels, no
  ALL-CAPS eyebrows, no `→` glued to buttons.
- Headlines (`.mega`, `.title`) are wide and heavy: weight 800, width 100%, tight tracking. The hero and the closing
  call are two short lines, the second one sung (karaoke fill).
- The memorable thing is the hero: a tilted 3D wall of album covers, and a headline that lights up word by word like
  the app's synced lyrics. Everything else stays quiet: left-aligned editorial sections, no card grids, no fade-up on
  every block.
- Features read like lyrics: on desktop the list stays put while you scroll, the feature in view lights up and its demo
  shows on the right. Each demo glows in the colour of the album it shows, computed at build time from the cover
  (`src/data/tint.ts`), like the app tints the player from the artwork. Pick the album, never hand-pick the colour.
- The rose→sky gradient is reserved for "in sync" moments (karaoke fill, the rings, sync progress). Never as a
  background wash.
- Motion: one orchestrated page-load sequence; everything after that is user-driven (scroll scrub, press feedback).
  UI transitions stay under 300 ms with `--ease-out: cubic-bezier(0.23, 1, 0.32, 1)`; buttons scale to 0.97 on
  `:active`; hover effects are gated behind `(hover: hover) and (pointer: fine)`.

## Project skills (`.claude/skills/`)

Read the matching `SKILL.md` before working on that area:

| Skill | When |
| --- | --- |
| `frontend-design` | any new section, layout or visual change (two-pass: token plan, then build, then critique with screenshots) |
| `gsap-core`, `gsap-timeline`, `gsap-scrolltrigger` | anything in `src/scripts/motion.ts` (use `gsap.matchMedia()` for breakpoints and reduced motion, ScrollTrigger only on top-level tweens/timelines) |
| `emil-design-eng` | buttons, hovers, transitions, micro-interactions |
| `supabase` | anything touching `/auth/confirm` or the Supabase project (check the changelog and docs first; never rely on memory) |

## Auth email pages (`/auth/confirm`, `/auth/reset`)

- Supabase project ref `oyoweptpwkgniigkcdbh`, custom SMTP `unison@lthb.fr` (o2switch). Templates ("Confirm signup",
  "Reset password") are bilingual and use `{{ .ConfirmationURL }}`: Supabase verifies the token itself and redirects
  to `redirect_to` (or the Site URL) with the session in the URL **fragment**
  (`#access_token=…&refresh_token=…&expires_in=…&type=signup|recovery`) or an error (`#error=…&error_code=otp_expired&…`).
- Auth settings: Site URL `https://unison.lthb.fr`, redirect allow-list `https://unison.lthb.fr/auth/**`.
  The home page forwards any auth fragment to `/auth/confirm/` (or `/auth/reset/` for `type=recovery`), so links
  that fall back to the Site URL still land on the right page.
- `/auth/confirm/` never stores the tokens. On Android it offers "Open Unison", a package-targeted
  `intent://auth/callback?…` that hands the session to the app, which signs the user in. The same page is the
  App Link target (`assetlinks.json`), so the app may open directly.
- `/auth/reset/` sets a new password with `PUT /auth/v1/user` using the recovery session, kept in memory only.
- Never log or send the fragment anywhere; clear it from the address bar with `history.replaceState` once read.
- `/confidentialite/` and `/en/privacy/` are the privacy policy the app links to before sign-up. Keep them true to
  what the app and the database actually do.

## Deploy (o2switch, behind Cloudflare)

Always ask before deploying.

```sh
bun run build
ssh -i ~/.ssh/o2switch_ed25519 -o IdentitiesOnly=yes sc1gxow3724@109.234.160.155 \
  'tar czf ~/backup-unison.lthb.fr-$(date +%Y%m%d-%H%M).tgz -C ~ unison.lthb.fr'
rsync -az --delete --exclude cgi-bin --exclude '.well-known/acme-challenge' \
  -e 'ssh -i ~/.ssh/o2switch_ed25519 -o IdentitiesOnly=yes' dist/ .htaccess \
  sc1gxow3724@109.234.160.155:unison.lthb.fr/
```

- Document root: `~/unison.lthb.fr`. SSH only works from whitelisted IPs: on a timeout, ask the user to allow their
  current public IP in cPanel > "Autorisation SSH".
- DNS (Cloudflare zone `lthb.fr`): `unison` A record proxied, `www.unison` DNS-only (Universal SSL does not cover
  two-level subdomains); `.htaccess` redirects www to the apex.
- After deploying, check `https://unison.lthb.fr/.well-known/assetlinks.json` is served as `application/json`.
