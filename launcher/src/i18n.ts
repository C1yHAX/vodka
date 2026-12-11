import { controlsLocales } from './locales/controls'
import { extraLocales, zhCNExtra } from './locales/extra'
import { zhCN } from './locales/zh-CN'
import type { Language } from './types'

export const LAUNCHER_LANGUAGES: readonly [Language, string][] = [
  ['en', 'English'],
  ['zh-CN', '简体中文'],
  ['zh-TW', '繁體中文'],
  ['es', 'Español'],
  ['pt-BR', 'Português (Brasil)'],
  ['fr', 'Français'],
  ['de', 'Deutsch'],
  ['ru', 'Русский'],
  ['it', 'Italiano'],
  ['pl', 'Polski'],
  ['tr', 'Türkçe'],
  ['ko', '한국어'],
]

const SUPPORTED = new Set<string>(LAUNCHER_LANGUAGES.map(([code]) => code))
const ZH_CN_MERGED: Record<string, string> = { ...zhCN, ...zhCNExtra }

let language: Language = 'en'

export function setLanguage(value: unknown): Language {
  language = typeof value === 'string' && SUPPORTED.has(value) ? (value as Language) : 'en'
  document.documentElement.lang = language
  return language
}

export function getLanguage(): Language {
  return language
}

function lookup(source: string): string {
  if (language === 'en') return source
  const table = language === 'zh-CN' ? ZH_CN_MERGED : extraLocales[language]
  if (table && Object.hasOwn(table, source)) return table[source]
  // Controls tab texts the tables above lack (cnf-steuerung, see locales/controls.ts).
  const controls = controlsLocales[language]
  return controls && Object.hasOwn(controls, source) ? controls[source] : source
}

/** Translates `source` into the active launcher language, falling back to English. */
export function t(source: string, ...args: (string | number)[]): string {
  const text = lookup(source)
  return args.length ? text.replace(/\{(\d+)\}/g, (key, index) => String(args[Number(index)] ?? key)) : text
}
