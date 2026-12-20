// Aplica tokens de tema e escala de UI separada do zoom nativo da janela.
export type ThemePreset = "oled" | "graphite" | "midnight" | "light";
export type UiScaleOption = "auto" | "100" | "125" | "150";

export interface UiAppearanceConfig {
  theme: ThemePreset;
  accentHex: string;
  uiScale: UiScaleOption;
  deviceWidthPx?: number;
}

function getContrastText(hex: string): string {
  const clean = hex.replace("#", "");
  if (clean.length !== 6) return "#FFFFFF";
  const r = parseInt(clean.slice(0, 2), 16) / 255;
  const g = parseInt(clean.slice(2, 4), 16) / 255;
  const b = parseInt(clean.slice(4, 6), 16) / 255;
  const toLin = (c: number) => (c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4));
  const lum = 0.2126 * toLin(r) + 0.7152 * toLin(g) + 0.0722 * toLin(b);
  return lum > 0.45 ? "#000000" : "#FFFFFF";
}

export function resolveUiScale(option: UiScaleOption, deviceWidthPx = 1920): "100" | "125" | "150" {
  if (option !== "auto") return option;
  if (deviceWidthPx <= 1366) return "125";
  return "100";
}

export function applyUiAppearance(config: UiAppearanceConfig, root: HTMLElement = document.documentElement): void {
  const resolvedScale = resolveUiScale(config.uiScale, config.deviceWidthPx);
  root.setAttribute("data-theme", config.theme);
  root.setAttribute("data-ui-scale", resolvedScale);
  root.style.setProperty("--accent", config.accentHex);
  root.style.setProperty("--accent-contrast", getContrastText(config.accentHex));
}
