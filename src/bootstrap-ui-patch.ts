import "./styles/tokens.css";
import "./styles/layout-fixes.css";
import { applyUiAppearance } from "./components/uiScale";

applyUiAppearance({
  theme: "oled",
  accentHex: "#f43f5e",
  uiScale: "100",
  deviceWidthPx: typeof window !== "undefined" ? window.innerWidth : 1920,
});
