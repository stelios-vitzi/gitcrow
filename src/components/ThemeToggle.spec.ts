import { mount } from "@vue/test-utils";
import { createI18n } from "vue-i18n";
import { describe, expect, it } from "vitest";
import el from "../locales/el.json";
import en from "../locales/en.json";
import ThemeToggle from "./ThemeToggle.vue";

describe("ThemeToggle", () => {
  it("renders a theme control", () => {
    const i18n = createI18n({
      legacy: false,
      locale: "en",
      messages: { en, el },
    });
    const w = mount(ThemeToggle, {
      global: { plugins: [i18n] },
    });
    expect(w.find("button").exists()).toBe(true);
  });
});
