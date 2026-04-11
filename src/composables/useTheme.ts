import {
  cycleTheme,
  effectiveDark,
  effectiveIsDark,
  initTheme,
  preference,
  setPreference,
  type ThemePreference,
} from "../theme/themeStore";

export type { ThemePreference };
export { effectiveIsDark };

export function useTheme() {
  return {
    preference,
    effectiveDark,
    setPreference,
    cycleTheme,
    initTheme,
  };
}
