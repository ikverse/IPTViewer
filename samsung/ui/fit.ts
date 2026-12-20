// The stage's size on any screen shape, as the PC app does it: 1080 design pixels high, and
// 1920 wide on a 16:9 (or narrower) screen, wider on a wider one (2580 on 21:9, 3840 on 32:9),
// so rows and grids get the extra room instead of black bands. Then scaled to the window.

/** The stage's design width for a screen of this shape (width / height). */
export function stageWidth(aspect: number): number {
  return Math.max(1920, Math.round(1080 * aspect));
}

/** Gives the stage its width for `aspect` and scales it to `windowWidth`. */
export function fitStage(stage: HTMLElement, aspect: number, windowWidth: number): void {
  const w = stageWidth(aspect);
  stage.style.width = w + 'px';
  const k = windowWidth / w;
  stage.style.transform = Math.abs(k - 1) > 0.001 ? `scale(${k})` : '';
}

/** The stage's width in design pixels (1920 on a 16:9 screen). */
export function designWidth(stage: HTMLElement | null): number {
  return (stage && stage.offsetWidth) || 1920;
}
