// The desktop's accessibility settings as the host sends them (`a11y`, on
// every surface once it says it is ready, and again on each change), Task
// 31: high contrast sets `data-hc` on <html> (hc.css), reduced motion
// `data-reduce-motion` (every transition and animation lasts 0s), and the
// text scale is the root font size: every font size is in rem, so text
// grows with it. WebKit's own zoom is undone by the host, so the text is
// scaled once, here.
import type { Event } from "../gen/Event";

type A11y = Extract<Event, { event: "a11y" }>["data"];

/** GNOME's range for text-scaling-factor (the host clamps it too). */
const MIN_SCALE = 0.5;
const MAX_SCALE = 3;

export function applyA11y(d: A11y) {
  const root = document.documentElement;
  root.toggleAttribute("data-hc", d.high_contrast);
  root.toggleAttribute("data-reduce-motion", d.reduce_motion);
  const scale = Number.isFinite(d.text_scale) ? Math.min(MAX_SCALE, Math.max(MIN_SCALE, d.text_scale)) : 1;
  root.style.setProperty("--text-scale", String(scale));
}

/** For an app's page, which is sent no `a11y` event: high contrast when the system asks for it, or
 * when the host says so with the result (WebKitGTK's GTK 4 build never matches the query). Its text
 * grows with WebKit's own zoom, and app.css stops what moves. */
export function followContrast(): (high: boolean) => void {
  const more = window.matchMedia("(prefers-contrast: more)");
  let told = false;
  const set = () => document.documentElement.toggleAttribute("data-hc", told || more.matches);
  more.addEventListener("change", set);
  set();
  return (high) => {
    told = high;
    set();
  };
}
