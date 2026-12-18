// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
// The language of the UI in the browser (K0129): the 20 languages, the one the browser's preferred languages name (the same rule as ibis-office-base's `Language::from_tag`;
// www/test/language-tags.tsv is read by the tests of both), and the fetch of a language's table (`i18n/<code>.tsv`, made by scripts/build-web.sh) that the program does not hold.

/** The 20 languages, in the order of crates/ibis-office-base/i18n/languages.tsv. */
export const LANGUAGES = ['en', 'ja', 'id', 'de', 'es', 'fr', 'it', 'nl', 'pl', 'pt', 'ru', 'vi', 'tr', 'he', 'ar', 'hi', 'th', 'zh-Hans', 'zh-Hant', 'ko'] as const;

export type LanguageCode = (typeof LANGUAGES)[number];

/** The languages whose tables are in the program itself (the others are fetched). */
const EMBEDDED: readonly LanguageCode[] = ['en', 'ja'];

const BY_SUBTAG: Record<string, LanguageCode> = {
  ja: 'ja', en: 'en', id: 'id', in: 'id', de: 'de', es: 'es', fr: 'fr', it: 'it', nl: 'nl', pl: 'pl', pt: 'pt', ru: 'ru', vi: 'vi', tr: 'tr', he: 'he', iw: 'he', ar: 'ar', hi: 'hi', th: 'th', ko: 'ko',
};

/** The language a BCP 47 tag names (the language subtag; for Chinese the script Hant or a traditional region TW, HK, MO), or null for a language with no tables. */
export function languageOfTag(tag: string): LanguageCode | null {
  const parts = tag.trim().split(/[.@]/)[0]!.split(/[-_]/).map((p) => p.toLowerCase());
  const language = parts[0] ?? '';
  if (language === 'zh') {
    return parts.slice(1).some((p) => p === 'hant' || p === 'tw' || p === 'hk' || p === 'mo') ? 'zh-Hant' : 'zh-Hans';
  }
  return BY_SUBTAG[language] ?? null;
}

/** The first of the preferred languages that is one of the 20, else English. */
export function languageCode(tags: readonly string[]): LanguageCode {
  for (const tag of tags) {
    const code = languageOfTag(tag);
    if (code) {
      return code;
    }
  }
  return 'en';
}

/** Whether a value is the code of one of the 20 (what a host's `locale` may be besides `auto`). */
export function isLanguageCode(value: unknown): value is LanguageCode {
  return typeof value === 'string' && (LANGUAGES as readonly string[]).includes(value);
}

/** Whether the program holds the language's table (English's and Japanese's), so that nothing is fetched. */
export function isEmbedded(code: string): boolean {
  return (EMBEDDED as readonly string[]).includes(code);
}

/** Where the table of a language is: `i18n/<code>.tsv`, next to the page. */
export function tableUrl(code: LanguageCode, base: URL | string): URL {
  return new URL(`i18n/${code}.tsv`, base);
}

export interface TableEnv {
  fetch: (input: URL | string, init?: RequestInit) => Promise<Response>;
  /** Called when a table could not be had (the words stay English's). */
  warn?: (message: string) => void;
}

/**
 * The tables the page has asked for, by code: one fetch for a language however many times it is asked for. A table that could not be had is null (English's words are shown, and
 * it is not asked for again).
 */
export class TableLoader {
  private readonly asked = new Map<string, Promise<string | null>>();
  private readonly env: TableEnv;
  private readonly base: URL | string;

  constructor(env: TableEnv, base: URL | string) {
    this.env = env;
    this.base = base;
  }

  /** The table's text, or null for a language the program holds or a table that could not be fetched. */
  load(code: string): Promise<string | null> {
    if (!isLanguageCode(code) || isEmbedded(code)) {
      return Promise.resolve(null);
    }
    let promise = this.asked.get(code);
    if (!promise) {
      promise = this.fetchTable(code);
      this.asked.set(code, promise);
    }
    return promise;
  }

  /** Every table asked for has arrived (or failed). */
  async settled(): Promise<void> {
    await Promise.all([...this.asked.values()]);
  }

  private async fetchTable(code: LanguageCode): Promise<string | null> {
    try {
      const response = await this.env.fetch(tableUrl(code, this.base));
      if (!response.ok) {
        this.env.warn?.(`the table of ${code} could not be fetched (${response.status}): English is shown`);
        return null;
      }
      const text = await response.text();
      return text.length > 0 ? text : null;
    } catch (error) {
      this.env.warn?.(`the table of ${code} could not be fetched (${String(error)}): English is shown`);
      return null;
    }
  }
}
