/*
 * SPDX-FileCopyrightText: 2020 Stalwart Labs LLC <hello@stalw.art>
 *
 * Modified by Air contributors on 2026-12-31.
 * SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-SEL
 */

import type { ReactNode } from 'react';

export function FloatingActionBar({ label, children }: { label?: string; children: ReactNode }) {
  return (
    <div className="air-actionbar sticky bottom-0 z-20 flex justify-end pt-4">
      <div
        role={label ? 'group' : undefined}
        aria-label={label}
        className="flex w-full flex-wrap items-center justify-end gap-2 border-t border-border bg-card p-3 text-foreground"
      >
        {children}
      </div>
    </div>
  );
}

export function FloatingActionDivider() {
  return <span className="mx-0.5 h-5 w-px bg-border" aria-hidden="true" />;
}

export function FloatingActionDot() {
  return <span className="h-2 w-2 shrink-0 rounded-full bg-primary" aria-hidden="true" />;
}
