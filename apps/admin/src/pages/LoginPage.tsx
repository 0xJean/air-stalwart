/*
 * SPDX-FileCopyrightText: 2020 Stalwart Labs LLC <hello@stalw.art>
 *
 * Modified by Air contributors on 2026-12-31.
 * SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-SEL
 */

import { type FormEvent, useState } from 'react';
import { useLocation, useSearchParams } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { ArrowRight, Loader2 } from 'lucide-react';

import { AirTools, SourceLink } from '@/components/common/AirTools';
import { getBasePath } from '@/lib/basePath';
import Logo from '@/components/common/Logo';
import { useDocumentTitle } from '@/hooks/useDocumentTitle';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { startAuthFlow } from '@/services/auth/oauth';
import { errorMessage } from '@/lib/jmapErrors';
import { LOGIN_HINT_PARAM, parseLoginHint } from '@/lib/loginHint';
import { useAuthStore } from '@/stores/authStore';

export default function LoginPage() {
  const { t } = useTranslation();
  const location = useLocation();
  const originalPath = (location.state as { from?: string } | null)?.from ?? null;
  const [searchParams] = useSearchParams();
  const [hint] = useState(() => parseLoginHint(searchParams.get(LOGIN_HINT_PARAM)));
  const [username, setUsername] = useState(hint);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const sessionExpired = useAuthStore((s) => s.sessionExpired);

  useDocumentTitle(t('login.title', 'Sign in'));

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    const trimmed = username.trim();
    if (!trimmed) return;

    setError(null);
    setLoading(true);

    try {
      await startAuthFlow(trimmed, originalPath);
    } catch (err) {
      setError(errorMessage(err, t('login.error', 'An unexpected error occurred')));
      setLoading(false);
    }
  }

  const personal = getBasePath().split('/').at(-1) === 'account';
  return (
    <div className="air-signin">
      <AirTools />
      <aside className="air-cover" aria-hidden="true">
        <span>{personal ? 'MY ACCOUNT' : 'ADMINISTRATION'}</span>
        <strong>Air Mail</strong>
      </aside>
      <main className="air-login-panel">
        <Logo />
        <form onSubmit={handleSubmit} aria-busy={loading}>
          <h1>{t('air.welcome')}</h1>
          <p>{t(personal ? 'air.account' : 'air.admin')}</p>
          <label htmlFor="username">{t('air.name')}</label>
          <Input
            id="username"
            type="text"
            inputMode="email"
            autoComplete="username"
            autoFocus={!hint}
            autoCapitalize="none"
            spellCheck={false}
            required
            placeholder={t('login.usernamePlaceholder')}
            value={username}
            onChange={(e) => setUsername(e.target.value)}
            disabled={loading}
          />
          {error && <p role="alert">{error}</p>}
          {!error && sessionExpired && <p role="status">{t('errors.sessionExpired')}</p>}
          <Button type="submit" size="lg" autoFocus={!!hint} disabled={loading || !username.trim()}>
            {loading ? (
              <>
                <Loader2 className="animate-spin" />
                {t('common.loading')}
              </>
            ) : (
              <>
                {t('login.continue')}
                <ArrowRight aria-hidden />
              </>
            )}
          </Button>
        </form>
        <SourceLink />
      </main>
    </div>
  );
}
