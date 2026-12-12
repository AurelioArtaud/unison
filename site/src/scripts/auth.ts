// Supabase email-confirmation landing. The default (non-customisable on our plan) email link goes through
// <project>/auth/v1/verify, which redirects here with the session or an error in the URL fragment.

export const SUPABASE_URL = 'https://oyoweptpwkgniigkcdbh.supabase.co';
// Publishable key: meant to be public, the database rules protect the data.
export const SUPABASE_KEY = 'sb_publishable_u46OHm0s-qYBXXLep1ih-g_TJ1EPFyc';
export const APP_PACKAGE = 'fr.lulu.unison';

export interface CallbackSession {
  access_token: string;
  refresh_token: string;
  expires_in: string;
  expires_at: string;
  token_type: string;
  type: string;
}

export type CallbackResult =
  | { kind: 'empty' }
  | { kind: 'error'; code: string; description: string }
  | { kind: 'session'; session: CallbackSession };

/** Parses what Supabase put in the fragment (or, for some errors, in the query string). */
export function readCallback(loc: { hash: string; search: string }): CallbackResult {
  const hash = new URLSearchParams(loc.hash.replace(/^#/, ''));
  const query = new URLSearchParams(loc.search);
  const error = hash.get('error') ?? query.get('error');
  if (error) {
    return {
      kind: 'error',
      code: hash.get('error_code') ?? query.get('error_code') ?? error,
      description: (hash.get('error_description') ?? query.get('error_description') ?? '').replace(/\+/g, ' '),
    };
  }
  const access = hash.get('access_token');
  const refresh = hash.get('refresh_token');
  if (!access || !refresh) return { kind: 'empty' };
  return {
    kind: 'session',
    session: {
      access_token: access,
      refresh_token: refresh,
      expires_in: hash.get('expires_in') ?? '3600',
      expires_at: hash.get('expires_at') ?? '',
      token_type: hash.get('token_type') ?? 'bearer',
      type: hash.get('type') ?? 'signup',
    },
  };
}

/**
 * Checks the token with Supabase and returns the user. 'invalid' when Supabase rejects it,
 * null when Supabase cannot be reached (the redirect itself already proves the email was confirmed).
 */
export async function sessionUser(accessToken: string): Promise<{ id: string; email?: string } | 'invalid' | null> {
  try {
    const res = await fetch(`${SUPABASE_URL}/auth/v1/user`, {
      headers: { apikey: SUPABASE_KEY, Authorization: `Bearer ${accessToken}` },
      signal: AbortSignal.timeout(8000),
    });
    if (res.status === 401 || res.status === 403) return 'invalid';
    if (!res.ok) return null;
    return (await res.json()) as { id: string; email?: string };
  } catch {
    return null;
  }
}

/**
 * Android intent that can only be delivered to the Unison app (package-targeted), carrying the session
 * so the app signs in without asking for the password again. Without the app, Chrome opens the fallback.
 */
export function appIntent(session: CallbackSession, fallback: string): string {
  const query = new URLSearchParams({ ...session }).toString();
  return `intent://auth/callback?${query}#Intent;scheme=unison;package=${APP_PACKAGE};S.browser_fallback_url=${encodeURIComponent(fallback)};end`;
}

export type PasswordResult = 'ok' | 'weak' | 'same' | 'expired' | 'failed';

/** Sets a new password with the recovery session from the reset email. */
export async function setPassword(accessToken: string, password: string): Promise<PasswordResult> {
  try {
    const res = await fetch(`${SUPABASE_URL}/auth/v1/user`, {
      method: 'PUT',
      headers: { apikey: SUPABASE_KEY, Authorization: `Bearer ${accessToken}`, 'Content-Type': 'application/json' },
      body: JSON.stringify({ password }),
      signal: AbortSignal.timeout(10000),
    });
    if (res.ok) return 'ok';
    if (res.status === 401 || res.status === 403) return 'expired';
    const body = (await res.json().catch(() => ({}))) as { error_code?: string };
    if (body.error_code === 'weak_password') return 'weak';
    if (body.error_code === 'same_password') return 'same';
    return 'failed';
  } catch {
    return 'failed';
  }
}
