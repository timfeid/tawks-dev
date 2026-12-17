/**
 * Sizes a table HUD to the part of the stage that is on screen. The stage can
 * be taller than the box the lobby clips it to, and anything laid out against
 * the full stage then has its bottom cut off.
 */
export function fitVisible(node: HTMLElement) {
  const host = node.parentElement;
  if (!host) return {};
  let frame = 0;

  const measure = () => {
    frame = 0;
    const rect = host.getBoundingClientRect();
    let top = Math.max(rect.top, 0);
    let bottom = Math.min(rect.bottom, window.innerHeight);
    // Expanded or fullscreen, the stage is laid out against the window and nothing above clips it.
    const free = getComputedStyle(host).position === 'fixed' || document.fullscreenElement === host;
    for (let el = free ? null : host.parentElement; el; el = el.parentElement) {
      const style = getComputedStyle(el);
      if (style.overflowY === 'visible') continue;
      const box = el.getBoundingClientRect();
      top = Math.max(top, box.top + el.clientTop);
      bottom = Math.min(bottom, box.top + el.clientTop + el.clientHeight);
    }
    node.style.top = `${Math.max(0, top - rect.top)}px`;
    node.style.height = `${Math.max(0, bottom - top)}px`;
  };
  const queue = () => {
    if (!frame) frame = requestAnimationFrame(measure);
  };

  measure();
  const sizes = new ResizeObserver(queue);
  sizes.observe(host);
  sizes.observe(document.documentElement);
  window.addEventListener('resize', queue);
  window.addEventListener('scroll', queue, true);
  // A sibling above the stage appearing moves it without resizing anything observed.
  const settle = setInterval(queue, 750);

  return {
    destroy() {
      if (frame) cancelAnimationFrame(frame);
      sizes.disconnect();
      window.removeEventListener('resize', queue);
      window.removeEventListener('scroll', queue, true);
      clearInterval(settle);
    },
  };
}
