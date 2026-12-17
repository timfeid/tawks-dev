const ACTIVITY = ['pointermove', 'pointerdown', 'keydown', 'wheel'] as const;

export function watchIdle(node: EventTarget, onchange: (idle: boolean) => void, ms = 3000) {
  let idle = false;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const set = (next: boolean) => {
    if (next === idle) return;
    idle = next;
    onchange(next);
  };
  const wake = () => {
    set(false);
    clearTimeout(timer);
    timer = setTimeout(() => set(true), ms);
  };

  for (const type of ACTIVITY) node.addEventListener(type, wake, { passive: true });
  wake();

  return () => {
    clearTimeout(timer);
    for (const type of ACTIVITY) node.removeEventListener(type, wake);
  };
}
