import { createI18n } from "vue-i18n";
import el from "./locales/el.json";
import en from "./locales/en.json";

export type MessageSchema = typeof en;

export const i18n = createI18n<[MessageSchema], "en" | "el">({
  legacy: false,
  locale: "en",
  fallbackLocale: "en",
  messages: {
    en,
    el,
  },
});
