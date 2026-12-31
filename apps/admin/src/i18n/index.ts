/*
 * SPDX-FileCopyrightText: 2020 Stalwart Labs LLC <hello@stalw.art>
 *
 * Modified by Air contributors on 2026-12-31.
 * SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-SEL
 */

import i18n from 'i18next';
import { initReactI18next } from 'react-i18next';
import en from './en.json';

import zh from '../../../../packages/i18n/zh.json';

type Choice = 'zh' | 'en';
const preferenceKey = 'air.language';

function preferred(): Choice {
  try {
    return localStorage.getItem(preferenceKey) === 'en' ? 'en' : 'zh';
  } catch {
    return 'zh';
  }
}

const language = preferred();
function reflect(next: string) {
  document.documentElement.lang = next === 'zh' ? 'zh-CN' : 'en';
  document.documentElement.dir = 'ltr';
}
reflect(language);
i18n.on('languageChanged', reflect);
i18n.use(initReactI18next).init({
  resources: { en: { translation: en }, zh: { translation: zh } },
  lng: language,
  fallbackLng: 'en',
  interpolation: { escapeValue: false },
});

export function chooseLanguage(next: Choice) {
  try {
    localStorage.setItem(preferenceKey, next);
  } catch {
    /* session only */
  }
  void i18n.changeLanguage(next);
}

export default i18n;
