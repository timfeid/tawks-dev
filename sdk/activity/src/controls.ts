/**
 * The controls sheet for a game in an activity frame: one list of what the
 * player can do, with the keyboard keys, controller buttons and touch buttons
 * for each. Every game shows the same sheet, so players learn it once.
 *
 * It is plain DOM with its own styles, so it works in any framework. It opens
 * as a modal `<dialog>`: focus moves in and stays in, Escape or a click on
 * the backdrop closes it, and focus returns to whatever opened it.
 *
 * Given the game's `Bindings`, the keyboard column can be changed in place:
 * select a key, then press the one to use instead.
 */

import { MAX_KEYS, bindable, keyLabel, keyName, type Bindings } from './bindings.ts';

export type ControlAction = {
  label: string;
  /** Key names as printed on the keys, such as `Space` or `A`. Several are alternatives. */
  keyboard?: string[];
  /**
   * The action in the sheet's `bindings` whose keys this row shows and
   * changes, or several of them shown as one group, such as left and right
   * under Walk. Used in place of `keyboard`.
   */
  bind?: string | { id: string; label: string }[];
  /** Actions held together, such as down and jump. The row follows their first keys and is not changed itself. */
  combo?: string[];
  /** Controller buttons or sticks, such as `A` or `Left stick`. */
  controller?: string[];
  /** The on-screen button or gesture, in a few words. */
  touch?: string;
};

export type ControlsSheet = {
  title?: string;
  /** A line under the title, such as how to open the sheet again. */
  note?: string;
  actions: ControlAction[];
  /** The game's key bindings, for rows that name them with `bind` or `combo`. */
  bindings?: Bindings;
  /** Which column to mark as the one in use. */
  device?: 'keyboard' | 'controller' | 'touch';
  onClose?: () => void;
};

const STYLE_ID = 'tawks-controls-style';
const CSS = `
.tawks-controls{border:1px solid rgba(255,255,255,.14);border-radius:16px;padding:0;background:#141722;color:#f2f0ea;width:min(44rem,calc(100vw - 24px));max-height:calc(100vh - 24px);font:500 14px/1.4 ui-sans-serif,system-ui,-apple-system,"Segoe UI",sans-serif;box-shadow:0 24px 64px rgba(0,0,0,.55);overflow:hidden}
.tawks-controls::backdrop{background:rgba(5,7,12,.66);backdrop-filter:blur(3px)}
.tawks-controls-body{display:flex;flex-direction:column;max-height:calc(100vh - 24px)}
.tawks-controls header{display:flex;align-items:flex-start;gap:12px;padding:16px 16px 12px 20px;border-bottom:1px solid rgba(255,255,255,.08)}
.tawks-controls h2{margin:0;font-size:17px;font-weight:700;letter-spacing:.01em}
.tawks-controls header p{margin:2px 0 0;color:rgba(242,240,234,.6);font-size:13px}
.tawks-controls-close{margin-left:auto;flex:none;width:32px;height:32px;border-radius:9px;border:1px solid rgba(255,255,255,.14);background:rgba(255,255,255,.05);color:inherit;cursor:pointer;display:grid;place-items:center}
.tawks-controls-close:hover{background:rgba(255,255,255,.12)}
.tawks-controls button:focus-visible{outline:2px solid #ffd27a;outline-offset:2px}
.tawks-controls-scroll{overflow-y:auto;padding:4px 20px 16px}
.tawks-controls table{width:100%;border-collapse:collapse}
.tawks-controls th{text-align:left;font-size:11px;font-weight:700;letter-spacing:.12em;text-transform:uppercase;color:rgba(242,240,234,.45);padding:12px 8px 8px 0}
.tawks-controls th[data-current]{color:#ffd27a}
.tawks-controls td{padding:8px 8px 8px 0;border-top:1px solid rgba(255,255,255,.06);vertical-align:middle}
.tawks-controls td:first-child{font-weight:600}
.tawks-controls td.tawks-controls-touch{color:rgba(242,240,234,.75);font-size:13px}
.tawks-controls kbd{display:inline-flex;align-items:center;justify-content:center;min-width:24px;height:24px;padding:0 7px;margin:2px 4px 2px 0;border-radius:6px;border:1px solid rgba(255,255,255,.2);background:rgba(255,255,255,.07);box-shadow:inset 0 -1px 0 rgba(255,255,255,.1);font:600 12px/1 ui-monospace,SFMono-Regular,Menlo,monospace;color:#f2f0ea;white-space:nowrap}
.tawks-controls kbd.tawks-controls-pad{border-radius:12px;font-family:inherit}
.tawks-controls td[data-keys]{min-width:15.5rem}
.tawks-controls-keys{display:flex;flex-wrap:wrap;align-items:center;gap:4px;margin:2px 0}
.tawks-controls-keys kbd{margin:0;height:28px}
.tawks-controls-part{min-width:4.4em;margin-right:2px;color:rgba(242,240,234,.6);font-size:12px;font-weight:600}
.tawks-controls-key,.tawks-controls-add{display:inline-flex;align-items:center;justify-content:center;min-width:28px;height:28px;padding:0 8px;border-radius:7px;border:1px solid rgba(255,255,255,.28);background:rgba(255,255,255,.1);box-shadow:inset 0 -2px 0 rgba(255,255,255,.1);font:600 12px/1 ui-monospace,SFMono-Regular,Menlo,monospace;color:#f2f0ea;white-space:nowrap;cursor:pointer}
.tawks-controls-key:hover,.tawks-controls-add:hover{background:rgba(255,255,255,.18);border-color:rgba(255,255,255,.45)}
.tawks-controls-add{padding:0;border-style:dashed;box-shadow:none;background:transparent;color:rgba(242,240,234,.6)}
.tawks-controls-key[data-capturing],.tawks-controls-add[data-capturing]{padding:0 8px;border:1px solid #ffd27a;background:rgba(255,210,122,.16);color:#ffd27a;font-family:inherit;box-shadow:none}
.tawks-controls-plus{color:rgba(242,240,234,.5);font-weight:700}
.tawks-controls-unset{color:#ffb86b;font-size:12px;font-weight:600}
.tawks-controls-foot{display:flex;flex-wrap:wrap;align-items:center;gap:8px 12px;padding:12px 16px 12px 20px;border-top:1px solid rgba(255,255,255,.08);background:rgba(255,255,255,.03)}
.tawks-controls-foot p{flex:1 1 14rem;margin:0;color:rgba(242,240,234,.7);font-size:13px}
.tawks-controls-foot p[data-tone=done]{color:#f2f0ea}
.tawks-controls-foot p[data-tone=warn]{color:#ffb86b}
.tawks-controls-tools{display:flex;gap:8px;margin-left:auto}
.tawks-controls-tool{height:32px;padding:0 12px;border-radius:9px;border:1px solid rgba(255,255,255,.14);background:rgba(255,255,255,.05);color:inherit;font:600 13px/1 ui-sans-serif,system-ui,-apple-system,"Segoe UI",sans-serif;cursor:pointer;white-space:nowrap}
.tawks-controls-tool:hover:not(:disabled){background:rgba(255,255,255,.12)}
.tawks-controls-tool:disabled{opacity:.4;cursor:default}
@media (pointer:coarse){.tawks-controls-key,.tawks-controls-add{min-width:40px;height:40px}.tawks-controls-keys kbd{height:40px}.tawks-controls-keys{gap:6px}.tawks-controls-tool{height:40px}}
@media (max-width:520px){.tawks-controls td[data-keys]{min-width:0}.tawks-controls thead{display:none}.tawks-controls tr{display:grid;grid-template-columns:1fr;padding:10px 0;border-top:1px solid rgba(255,255,255,.06)}.tawks-controls td{border:0;padding:2px 0}.tawks-controls td[data-label]:not(:empty)::before{content:attr(data-label) " ";font-size:11px;letter-spacing:.1em;text-transform:uppercase;color:rgba(242,240,234,.45);margin-right:6px}}
`;

function element<K extends keyof HTMLElementTagNameMap>(tag: K, className = '', text = ''): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text) node.textContent = text;
  return node;
}

const parts = (action: ControlAction) => (typeof action.bind === 'string' ? [{ id: action.bind, label: '' }] : (action.bind ?? []));

/**
 * The rows of the sheet as plain data, with empty bindings dropped. Rows that
 * name actions take their keys from `bindings`. Split out so it can be tested
 * without a page.
 */
export function controlRows(actions: ControlAction[], bindings?: Bindings) {
  return actions.map((action) => {
    let keyboard = action.keyboard ?? [];
    if (bindings && action.bind) keyboard = parts(action).flatMap((part) => bindings.labels(part.id));
    else if (bindings && action.combo) keyboard = [bindings.combo(action.combo)];
    return {
      label: action.label,
      keyboard: keyboard.filter(Boolean),
      controller: (action.controller ?? []).filter(Boolean),
      touch: action.touch?.trim() ?? '',
    };
  });
}

const PLUS = '<svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 1.5v9M1.5 6h9"/></svg>';
const HELP = 'Select a key to change it. Delete removes the selected key.';

type Target = { id: string; code?: string };

/** Opens the sheet over the game. Returns a function that closes it. */
export function openControls(sheet: ControlsSheet): () => void {
  if (!document.getElementById(STYLE_ID)) {
    const style = element('style');
    style.id = STYLE_ID;
    style.textContent = CSS;
    document.head.append(style);
  }
  const bindings = sheet.bindings;
  const live = (action: ControlAction) => !!bindings && !!(action.bind || action.combo);
  const editable = !!bindings && sheet.actions.some((action) => action.bind);
  const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const dialog = element('dialog', 'tawks-controls');
  dialog.setAttribute('aria-label', sheet.title ?? 'Controls');
  const body = element('div', 'tawks-controls-body');
  const header = element('header');
  const heading = element('div');
  heading.append(element('h2', '', sheet.title ?? 'Controls'));
  if (sheet.note) heading.append(element('p', '', sheet.note));
  const close = element('button', 'tawks-controls-close');
  close.type = 'button';
  close.setAttribute('aria-label', 'Close');
  close.innerHTML = '<svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M2 2l10 10M12 2L2 12"/></svg>';
  header.append(heading, close);

  const rows = controlRows(sheet.actions, bindings);
  const columns = (['keyboard', 'controller', 'touch'] as const).filter((column) => rows.some((row, i) => row[column].length > 0 || (column === 'keyboard' && live(sheet.actions[i]))));
  const table = element('table');
  const head = element('tr');
  head.append(element('th', '', 'Action'));
  const names = { keyboard: 'Keyboard', controller: 'Controller', touch: 'Touch' };
  for (const column of columns) {
    const th = element('th', '', names[column]);
    if (sheet.device === column) th.setAttribute('data-current', '');
    head.append(th);
  }
  const thead = element('thead');
  thead.append(head);
  const tbody = element('tbody');
  const keyCells: [HTMLTableCellElement, ControlAction][] = [];
  rows.forEach((row, i) => {
    const tr = element('tr');
    tr.append(element('td', '', row.label));
    for (const column of columns) {
      const td = element('td', column === 'touch' ? 'tawks-controls-touch' : '');
      const changes = column === 'keyboard' && live(sheet.actions[i]);
      td.setAttribute('data-label', names[column]);
      if (column === 'touch') td.textContent = row.touch;
      else if (changes) {
        td.setAttribute('data-keys', '');
        keyCells.push([td, sheet.actions[i]]);
      }
      else for (const key of row[column]) td.append(element('kbd', column === 'controller' ? 'tawks-controls-pad' : '', key));
      if (!td.childNodes.length && !changes) td.removeAttribute('data-label');
      tr.append(td);
    }
    tbody.append(tr);
  });
  table.append(thead, tbody);
  const scroll = element('div', 'tawks-controls-scroll');
  scroll.append(table);
  body.append(header, scroll);

  /** The key being changed: one of an action's keys, or a new one when `code` is missing. */
  let capture: Target | null = null;
  let note: { text: string; tone: 'done' | 'warn' } | null = null;
  let escapeTaken = false;
  const status = element('p');
  status.setAttribute('role', 'status');
  status.setAttribute('aria-live', 'polite');
  const tools = element('div', 'tawks-controls-tools');
  const tool = (text: string, does: string) => {
    const button = element('button', 'tawks-controls-tool', text);
    button.type = 'button';
    button.dataset.tool = does;
    return button;
  };

  function keyLine(part: { id: string; label: string }) {
    const line = element('div', 'tawks-controls-keys');
    const action = bindings!.find(part.id);
    if (!action) return line;
    if (part.label) line.append(element('span', 'tawks-controls-part', part.label));
    const codes = bindings!.keys(part.id);
    for (const code of codes) {
      if (bindings!.locked(part.id, code)) {
        const fixed = element('kbd', '', keyLabel(code));
        fixed.title = `${keyName(code)} always ${action.does}.`;
        line.append(fixed);
        continue;
      }
      const capturing = capture?.id === part.id && capture.code === code;
      const key = element('button', 'tawks-controls-key', capturing ? 'Press a key' : keyLabel(code));
      key.type = 'button';
      key.dataset.action = part.id;
      key.dataset.code = code;
      if (capturing) key.dataset.capturing = '';
      key.setAttribute('aria-label', capturing ? `Press a key for ${action.name}` : `${action.name}: ${keyName(code)}. Change this key`);
      line.append(key);
    }
    if (!codes.length) line.append(element('span', 'tawks-controls-unset', 'No key'));
    if (codes.length < MAX_KEYS) {
      const capturing = capture?.id === part.id && capture.code === undefined;
      const add = element('button', 'tawks-controls-add');
      add.type = 'button';
      add.dataset.action = part.id;
      if (capturing) {
        add.dataset.capturing = '';
        add.textContent = 'Press a key';
      } else add.innerHTML = PLUS;
      add.setAttribute('aria-label', capturing ? `Press a key for ${action.name}` : `Add a key for ${action.name}`);
      line.append(add);
    }
    return line;
  }

  function draw(focus?: Target) {
    if (!bindings) return;
    for (const [td, action] of keyCells) {
      td.replaceChildren();
      if (action.bind) for (const part of parts(action)) td.append(keyLine(part));
      else if (action.combo) {
        const label = bindings.combo(action.combo);
        td.dataset.combo = label;
        const line = element('div', 'tawks-controls-keys');
        const missing = action.combo.filter((id) => !bindings.keys(id).length).map((id) => bindings.find(id)?.name ?? id);
        if (!label) line.append(element('span', 'tawks-controls-unset', `Needs a key for ${missing.join(' and ')}`));
        else
          label.split(' + ').forEach((key, i) => {
            if (i) line.append(element('span', 'tawks-controls-plus', '+'));
            line.append(element('kbd', '', key));
          });
        td.append(line);
      }
    }
    if (editable) {
      const held = capture && bindings.find(capture.id);
      status.textContent = held ? `Press a key for ${held.name}. Esc cancels.` : (note?.text ?? HELP);
      status.dataset.tone = held ? 'done' : (note?.tone ?? '');
      tools.replaceChildren();
      if (capture) {
        if (capture.code) tools.append(tool('Remove this key', 'remove'));
        tools.append(tool('Cancel', 'cancel'));
      } else {
        const reset = tool('Reset to defaults', 'reset');
        reset.disabled = bindings.isDefault();
        tools.append(reset);
      }
    }
    if (!focus) return;
    const chips = Array.from(dialog.querySelectorAll<HTMLElement>(`[data-action="${focus.id}"]`));
    (chips.find((chip) => chip.dataset.code === focus.code) ?? chips[0] ?? close).focus();
  }

  function finish(result: { ok: boolean; note: string }, focus: Target) {
    capture = null;
    note = { text: result.note, tone: result.ok ? 'done' : 'warn' };
    draw(focus);
  }

  if (editable) {
    const foot = element('div', 'tawks-controls-foot');
    foot.append(status, tools);
    body.append(foot);
  }
  dialog.append(body);
  document.body.append(dialog);
  draw();

  const onCaptureKey = (event: KeyboardEvent) => {
    if (!capture || !bindings) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    if (event.repeat) return;
    const held = capture;
    if (event.code === 'Escape') {
      escapeTaken = true;
      capture = null;
      draw(held);
      return;
    }
    const result = bindings.bind(held.id, event.code, held.code);
    if (!result.ok && !bindable(event.code)) {
      status.textContent = `${result.note} Press another key, or Esc to cancel.`;
      status.dataset.tone = 'warn';
      return;
    }
    finish(result, { id: held.id, code: result.ok ? event.code : held.code });
  };
  const onCaptureKeyUp = () => {
    escapeTaken = false;
  };
  const onBlur = () => {
    if (!capture) return;
    capture = null;
    draw();
  };
  const stopWatching = bindings?.subscribe(() => {
    if (!capture) draw();
  });

  let closed = false;
  const shut = () => {
    if (closed) return;
    closed = true;
    window.removeEventListener('keydown', onCaptureKey, true);
    window.removeEventListener('keyup', onCaptureKeyUp, true);
    window.removeEventListener('blur', onBlur);
    stopWatching?.();
    if (dialog.open) dialog.close();
    dialog.remove();
    opener?.focus();
    sheet.onClose?.();
  };
  // Ahead of the game and of the dialog itself, so the key being bound does nothing else.
  window.addEventListener('keydown', onCaptureKey, true);
  window.addEventListener('keyup', onCaptureKeyUp, true);
  window.addEventListener('blur', onBlur);
  close.addEventListener('click', shut);
  dialog.addEventListener('close', shut);
  dialog.addEventListener('cancel', (event) => {
    if (escapeTaken) event.preventDefault();
    escapeTaken = false;
  });
  dialog.addEventListener('click', (event) => {
    if (event.target === dialog) return shut();
    if (!bindings || !(event.target instanceof Element)) return;
    const chip = event.target.closest<HTMLElement>('.tawks-controls-key, .tawks-controls-add');
    const pressed = event.target.closest<HTMLElement>('[data-tool]')?.dataset.tool;
    if (chip?.dataset.action) {
      const next = { id: chip.dataset.action, code: chip.dataset.code };
      const again = capture?.id === next.id && capture.code === next.code;
      capture = again ? null : next;
      note = null;
      draw(next);
    } else if (pressed === 'remove' && capture?.code) {
      finish(bindings.remove(capture.id, capture.code), { id: capture.id });
    } else if (pressed === 'reset') {
      finish(bindings.reset(), { id: '' });
    } else if (capture) {
      const held = capture;
      capture = null;
      draw(pressed === 'cancel' ? held : undefined);
    }
  });
  dialog.addEventListener('keydown', (event) => {
    // Keys pressed while the sheet is open are not moves in the game underneath.
    event.stopPropagation();
    const chip = event.target instanceof HTMLElement && event.target.classList.contains('tawks-controls-key') ? event.target : null;
    if (!bindings || !chip?.dataset.action || !chip.dataset.code || (event.code !== 'Delete' && event.code !== 'Backspace')) return;
    event.preventDefault();
    finish(bindings.remove(chip.dataset.action, chip.dataset.code), { id: chip.dataset.action });
  });
  dialog.showModal();
  close.focus();
  return shut;
}
