/*
 * SPDX-FileCopyrightText: 2020 Stalwart Labs LLC <hello@stalw.art>
 *
 * Modified by Air contributors on 2026-12-31.
 * SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-SEL
 */

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useBrand } from '@/data/branding';

export function DefaultLogo() {
  return (
    <span className="air-wordmark" role="img" aria-label="Air Mail">
      <svg viewBox="0 0 64 64" aria-hidden="true">
        <rect x="1" y="1" width="62" height="62" rx="16" fill="var(--primary)" />
        <path
          fill="var(--primary-foreground)"
          d="m32 10 10 10-10 10-10-10zm-12 12 10 10-10 10-10-10zm24 0 10 10-10 10-10-10zM32 34l10 10-10 10-10-10z"
        />
      </svg>
      <span>Air Mail</span>
    </span>
  );
}

export default function Logo() {
  const { t } = useTranslation();
  const { brand, loading } = useBrand();
  const [failed, setFailed] = useState<string | null>(null);
  const logo = brand?.logo;

  if (logo && failed !== logo) {
    const alt = brand.displayName ?? t('logo.alt', 'Logo');
    const imgClass = 'h-7 w-auto max-w-[220px] object-contain';
    const onError = () => setFailed(logo);
    return brand.logoDark ? (
      <>
        <img src={logo} alt={alt} className={`${imgClass} dark:hidden`} onError={onError} />
        <img src={brand.logoDark} alt={alt} className={`${imgClass} hidden dark:block`} onError={onError} />
      </>
    ) : (
      <img src={logo} alt={alt} className={imgClass} onError={onError} />
    );
  }

  if (loading) {
    return <span className="block h-7 w-[140px]" aria-hidden="true" />;
  }

  if (brand?.displayName) {
    return (
      <span className="block max-w-[220px] truncate font-display text-xl font-bold leading-7 tracking-tight">
        {brand.displayName}
      </span>
    );
  }

  return <DefaultLogo />;
}
