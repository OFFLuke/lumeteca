// Altezza delle barre in pixel: le viste virtualizzate la usano nei calcoli.
export const insets = $state({ head: 52, bottom: 50, safeTop: 0, safeBottom: 0 });

/** Misura i margini sicuri dello schermo, che esistono solo in CSS. */
export function watchInsets(probe: HTMLElement) {
  const read = () => {
    const s = getComputedStyle(probe);
    insets.safeTop = parseFloat(s.paddingTop) || 0;
    insets.safeBottom = parseFloat(s.paddingBottom) || 0;
    insets.head = 52 + insets.safeTop;
    insets.bottom = 50 + insets.safeBottom;
  };
  read();
  window.addEventListener("resize", read);
  return { destroy: () => window.removeEventListener("resize", read) };
}
