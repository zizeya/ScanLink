import { createRoot } from "react-dom/client";
import App from "./App";
import "./base.css";

// Also cover the first navigation before WebView2 applies its browser settings.
window.addEventListener("contextmenu", (event) => event.preventDefault(), true);
window.addEventListener("keydown", (event) => {
  if (
    ["F3", "F5", "F7", "F11", "F12", "BrowserBack", "BrowserForward", "BrowserRefresh"].includes(event.key) ||
    (event.altKey && ["ArrowLeft", "ArrowRight", "Home"].includes(event.key)) ||
    (event.ctrlKey && /^(Key[DFGHJLNOPRSTUW]|Digit0|Equal|Minus|NumpadAdd|NumpadSubtract)$/.test(event.code)) ||
    (event.ctrlKey && event.shiftKey && ["KeyC", "KeyI"].includes(event.code))
  ) event.preventDefault();
}, true);

createRoot(document.getElementById("root")!).render(<App />);
