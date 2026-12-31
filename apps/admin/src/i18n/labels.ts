// SPDX-License-Identifier: AGPL-3.0-only
import type { Schema, LayoutSubItem } from '@/types/schema';
import translations from '../../../../packages/i18n/schema.zh.json' with { type: 'json' };

const words: Record<string, string> = translations;
export function display(text: string, locale = document.documentElement.lang) {
  return locale.startsWith('zh') && Object.hasOwn(words, text) ? words[text] : text;
}

// Translate only presentation fields. Never walk through defaults, submitted data,
// permission names, section routes, enum identifiers or action payloads.
export function localizedSchema(source: Schema, language: string): Schema {
  if (!language.startsWith('zh')) return source;
  const t = (text: string) => display(text, language);
  const schema = structuredClone(source);
  function visit(item: LayoutSubItem) {
    item.name = t(item.name);
    if (item.type === 'container') item.items.forEach(visit);
  }
  for (const section of schema.layouts) {
    for (const item of section.items) {
      if ('link' in item) item.link.name = t(item.link.name);
      else {
        item.container.name = t(item.container.name);
        item.container.items.forEach(visit);
      }
    }
  }
  for (const list of Object.values(schema.lists)) {
    for (const key of ['title', 'subtitle', 'pluralName', 'singularName'] as const) {
      if (list[key]) list[key] = t(list[key]);
    }
    for (const entry of [
      ...list.columns,
      ...(list.filters ?? []),
      ...(list.massActions ?? []),
      ...(list.itemActions ?? []),
    ]) {
      if ('label' in entry) entry.label = t(entry.label);
    }
  }
  for (const form of Object.values(schema.forms)) {
    if (form.title) form.title = t(form.title);
    if (form.subtitle) form.subtitle = t(form.subtitle);
    for (const section of form.sections) {
      if (section.title) section.title = t(section.title);
      for (const field of section.fields) {
        field.label = t(field.label);
        if (field.valueLabel) field.valueLabel = t(field.valueLabel);
        if (field.keyLabel) field.keyLabel = t(field.keyLabel);
      }
    }
  }
  for (const definition of Object.values(schema.schemas)) {
    if (definition.type === 'multiple') for (const variant of definition.variants) variant.label = t(variant.label);
  }
  const localeNames = new Intl.DisplayNames(['zh-CN'], {
    type: 'language',
    fallback: 'none',
    languageDisplay: 'standard',
  });
  for (const [key, variants] of Object.entries(schema.enums)) {
    for (const option of variants) {
      if (key === 'Locale' && !Object.hasOwn(words, option.label)) {
        try {
          option.label = localeNames.of(option.name) ?? option.label;
        } catch {
          // Keep the server's label when a locale tag is not known to this browser.
        }
      } else {
        option.label = t(option.label);
      }
    }
  }
  for (const group of Object.values(schema.fields)) {
    for (const field of Object.values(group.properties)) {
      if (field.description) field.description = t(field.description);
    }
  }
  return schema;
}
