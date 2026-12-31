// SPDX-License-Identifier: AGPL-3.0-only
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { CodeXml, Languages, Moon, Palette, Sun } from 'lucide-react';
import { useUIStore } from '@/stores/uiStore';
import { chooseLanguage } from '@/i18n';
import { Button } from '@/components/ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';

export function SourceLink() {
  const { t } = useTranslation();
  return (
    <a className="air-source" href="./air-source.zip" download>
      <CodeXml size={15} aria-hidden />
      {t('air.source')}
    </a>
  );
}

export function AirTools() {
  const { t, i18n } = useTranslation();
  const theme = useUIStore((s) => s.theme);
  const toggleTheme = useUIStore((s) => s.toggleTheme);
  const [palette, setPalette] = useState(() => document.documentElement.dataset.palette ?? 'air');
  const zh = i18n.language === 'zh';
  function updatePalette(next: string) {
    document.documentElement.dataset.palette = next;
    setPalette(next);
    try {
      localStorage.setItem('air.palette', next);
    } catch {
      /* ephemeral session */
    }
  }
  return (
    <div className="air-tools">
      <Button
        type="button"
        variant="ghost"
        size="icon"
        aria-label={zh ? 'English' : '简体中文'}
        title={zh ? 'English' : '简体中文'}
        onClick={() => chooseLanguage(zh ? 'en' : 'zh')}
      >
        <Languages aria-hidden />
      </Button>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button type="button" variant="ghost" size="icon" aria-label={t('air.palette')} title={t('air.palette')}>
            <Palette aria-hidden />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuLabel>{t('air.palette')}</DropdownMenuLabel>
          <DropdownMenuRadioGroup value={palette} onValueChange={updatePalette}>
            {['air', 'lagoon'].map((name) => (
              <DropdownMenuRadioItem value={name} key={name}>
                {t('air.' + name)}
              </DropdownMenuRadioItem>
            ))}
          </DropdownMenuRadioGroup>
        </DropdownMenuContent>
      </DropdownMenu>
      <Button
        type="button"
        variant="ghost"
        size="icon"
        onClick={toggleTheme}
        aria-label={t(theme === 'light' ? 'air.dark' : 'air.light')}
        title={t('toggleTheme')}
      >
        {theme === 'light' ? <Moon aria-hidden /> : <Sun aria-hidden />}
      </Button>
    </div>
  );
}
