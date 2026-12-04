'use strict';

// Geometry of the plan drawing (README, "Your own plan"): a 1050 × 810 px sheet at 59.06 px
// per metre (1:100 at 150 dpi), with the origin of the metres at pixel (53, 40).
const PX_PER_M = 59.06;
const ORIGIN = { x: 53, y: 40 };
const SVG_NS = 'http://www.w3.org/2000/svg';
const KINDS = ['fixed', 'movable', 'planned', 'mobile'];
// Distances shown in the editor are measured from these devices.
const REFERENCES = ['router', 'listener'];
const DRAG_THRESHOLD_PX = 4;
// On a drawing the room names sit above the room's centre, where plans often print text.
const ROOM_LABEL_DY = -40;

const STRINGS = {
  en: {
    subtitle: 'Motion on the floor plan', planTitle: 'House plan with Wi-Fi devices',
    viewLive: 'Live', viewConfig: 'Set up', viewListener: 'Listener', listener: 'Listener',
    theme_auto: 'Theme: auto', theme_light: 'Theme: light', theme_dark: 'Theme: dark',
    zoomIn: 'Zoom in', zoomOut: 'Zoom out', zoomReset: 'Whole plan',
    searchDevices: 'Search by name, IP or MAC', kindAll: 'All', noMatch: 'No device matches.',
    tabDevices: 'Devices', tabDiscover: 'New', tabRooms: 'Rooms',
    kind_fixed: 'Fixed', kind_movable: 'Movable', kind_planned: 'Planned', kind_mobile: 'Mobile',
    kindHelp_fixed: 'never moves', kindHelp_movable: 'may be moved one day', kindHelp_planned: 'not installed yet', kindHelp_mobile: 'moves all the time, no position',
    hint: 'Drag a device from the list onto the plan, or a point to move it. Click to edit. Wheel or pinch to zoom, drag the plan to move it.',
    dragHandle: 'Drag onto the plan',
    notPlaced: 'not on the plan', mobileNoPos: 'mobile, no position',
    placingText: 'Click on the plan where {name} is.', cancel: 'Cancel',
    name: 'Name', short: 'Short name (display)', kind: 'Type', macs: 'MAC addresses, one per line', notes: 'Notes',
    place: 'Place on plan', move: 'Move on plan', unplace: 'Remove from plan',
    save: 'Save', delete: 'Delete', close: 'Close',
    confirmDelete: 'Delete "{name}" from the plan? Its position and notes are lost.',
    distFrom: 'From {ref}: {d} m', position: 'x {x} m, y {y} m',
    saved: 'Saved', saving: 'Saving…', loadError: 'Cannot load the plan: {e}', saveError: 'Not saved: {e}',
    discoverIntro: 'Looks for Wi-Fi devices known to the router or to Home Assistant that are not on the plan yet.',
    discoverRun: 'Search for new devices', discovering: 'Searching…',
    discoverNone: 'No new devices: everything known is already on the plan or hidden.',
    discoverFound: '{n} devices not on the plan',
    add: 'Add', hide: 'Hide', randomMac: 'private MAC', unnamed: 'No name',
    roomPlaceholder: 'e.g. Living room',
    emptyList: 'No devices yet.',
  },
  it: {
    subtitle: 'Movimento sulla pianta di casa', planTitle: 'Pianta della casa con i dispositivi Wi-Fi',
    viewLive: 'Dal vivo', viewConfig: 'Configura', viewListener: 'Ascoltatore', listener: 'Ascoltatore',
    theme_auto: 'Tema: automatico', theme_light: 'Tema: chiaro', theme_dark: 'Tema: scuro',
    zoomIn: 'Ingrandisci', zoomOut: 'Riduci', zoomReset: 'Tutta la pianta',
    searchDevices: 'Cerca per nome, IP o MAC', kindAll: 'Tutti', noMatch: 'Nessun dispositivo corrisponde.',
    tabDevices: 'Dispositivi', tabDiscover: 'Nuovi', tabRooms: 'Stanze',
    kind_fixed: 'Fissi', kind_movable: 'Spostabili', kind_planned: 'In futuro', kind_mobile: 'Mobili',
    kindHelp_fixed: 'non si spostano', kindHelp_movable: 'potrebbero spostarsi', kindHelp_planned: 'non ancora installati', kindHelp_mobile: 'si muovono sempre, senza posizione',
    hint: 'Trascina un dispositivo dall\'elenco sulla pianta, o un punto per spostarlo. Clicca per modificare. Rotella o due dita per ingrandire, trascina la pianta per spostarla.',
    dragHandle: 'Trascina sulla pianta',
    notPlaced: 'non sulla pianta', mobileNoPos: 'mobile, senza posizione',
    placingText: 'Clicca sulla pianta dove si trova {name}.', cancel: 'Annulla',
    name: 'Nome', short: 'Nome corto (display)', kind: 'Tipo', macs: 'Indirizzi MAC, uno per riga', notes: 'Note',
    place: 'Posiziona sulla pianta', move: 'Sposta sulla pianta', unplace: 'Togli dalla pianta',
    save: 'Salva', delete: 'Elimina', close: 'Chiudi',
    confirmDelete: 'Eliminare "{name}" dalla pianta? Posizione e note vanno perse.',
    distFrom: 'Da {ref}: {d} m', position: 'x {x} m, y {y} m',
    saved: 'Salvato', saving: 'Salvataggio…', loadError: 'Non riesco a caricare la pianta: {e}', saveError: 'Non salvato: {e}',
    discoverIntro: 'Cerca i dispositivi Wi-Fi noti al router o a Home Assistant che non sono ancora sulla pianta.',
    discoverRun: 'Cerca nuovi dispositivi', discovering: 'Ricerca in corso…',
    discoverNone: 'Nessun dispositivo nuovo: tutto ciò che è noto è già sulla pianta o nascosto.',
    discoverFound: '{n} dispositivi non sulla pianta',
    add: 'Aggiungi', hide: 'Nascondi', randomMac: 'MAC privato', unnamed: 'Senza nome',
    roomPlaceholder: 'es. Soggiorno',
    emptyList: 'Ancora nessun dispositivo.',
  },
};
// Singular kind names for the type menu.
const KIND_ONE = {
  en: { fixed: 'Fixed', movable: 'Movable', planned: 'Planned', mobile: 'Mobile' },
  it: { fixed: 'Fisso', movable: 'Spostabile', planned: 'In futuro', mobile: 'Mobile' },
};

const state = {
  plan: null,
  view: viewFromHash(),
  selected: null,
  placing: null,
  tab: 'devices',
  lang: pickLanguage(),
  theme: stored('theme', ['auto', 'light', 'dark']) ?? 'auto',
  discovered: null,
  hosts: new Map(),      // MAC → {ip, name} from the router's leases (via csi-view)
  search: '',
  kindFilter: null,      // one of KINDS, or null for all
  collapsed: new Set(),  // kinds whose group is folded
  roomEdit: null,        // outline being edited (rooms.js): {id, name, polygon, isNew, click}
};

/** A value saved in the browser, if it is one of `allowed`. */
function stored(key, allowed) {
  try {
    const value = localStorage.getItem(key);
    return allowed.includes(value) ? value : null;
  } catch (_) {
    return null; // storage blocked: use the default
  }
}

function remember(key, value) {
  try { localStorage.setItem(key, value); } catch (_) { /* not remembered: harmless */ }
}

/* ---------- Theme ---------- */

const systemDark = matchMedia('(prefers-color-scheme: dark)');
const isDark = () => document.documentElement.dataset.theme === 'dark';

/** "R G B" custom property → [r, g, b], for the scripts that paint canvases. */
function cssRgb(name) {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim().split(/\s+/).map(Number);
}

function applyTheme() {
  const dark = state.theme === 'dark' || (state.theme === 'auto' && systemDark.matches);
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
}
applyTheme();
systemDark.addEventListener('change', () => { applyTheme(); if (state.plan) renderAll(); });

function viewFromHash() {
  const view = location.hash.slice(1);
  return ['config', 'listener'].includes(view) ? view : 'live';
}

const $ = (id) => document.getElementById(id);

function pickLanguage() {
  return stored('lang', ['it', 'en']) ?? ((navigator.language || '').toLowerCase().startsWith('it') ? 'it' : 'en');
}

function t(key, vars = {}) {
  const s = STRINGS[state.lang][key] ?? STRINGS.en[key] ?? key;
  return s.replace(/\{(\w+)\}/g, (_, k) => vars[k] ?? '');
}

function fmt(n) {
  return n.toLocaleString(state.lang === 'it' ? 'it-IT' : 'en-GB', { minimumFractionDigits: 1, maximumFractionDigits: 1 });
}

// Small DOM helper: el('div', {class: 'x', onclick}, child, 'text', ...)
function el(tag, attrs = {}, ...children) {
  const node = tag.startsWith('svg:') ? document.createElementNS(SVG_NS, tag.slice(4)) : document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === undefined || v === null || v === false) continue;
    if (k.startsWith('on')) node.addEventListener(k.slice(2), v);
    else if (k === 'text') node.textContent = v;
    else node.setAttribute(k, v === true ? '' : v);
  }
  for (const c of children) if (c !== null && c !== undefined) node.append(c);
  return node;
}

/** A form field: its label above the input. */
const field = (label, input) => el('label', { class: 'field' }, el('span', { text: label }), input);

/* ---------- API ---------- */

async function api(method, path, body) {
  const res = await fetch(path, {
    method,
    headers: body ? { 'Content-Type': 'application/json' } : {},
    body: body ? JSON.stringify(body) : undefined,
  });
  const data = await res.json().catch(() => ({ error: res.statusText }));
  if (!res.ok) throw new Error(data.error || res.statusText);
  return data;
}

function setStatus(text, isError = false) {
  const s = $('status');
  s.textContent = text;
  s.classList.toggle('error', isError);
  clearTimeout(setStatus.timer);
  if (!isError && text) setStatus.timer = setTimeout(() => { s.textContent = ''; }, 2500);
}

/** Sends a change; on success the server's plan replaces ours. Returns false on error. */
async function save(method, path, body) {
  setStatus(t('saving'));
  try {
    state.plan = await api(method, path, body);
    setStatus(t('saved'));
    return true;
  } catch (e) {
    setStatus(t('saveError', { e: e.message }), true);
    return false;
  }
}

function device(id) {
  return state.plan.devices.find((d) => d.id === id);
}

function saveDevice(d) {
  return save('PUT', `/api/devices/${encodeURIComponent(d.id)}`, d);
}

/* ---------- Shapes (kind is shown by colour and by shape) ---------- */

function kindMark(kind, cx, cy, r) {
  const fill = `var(--k-${kind})`;
  switch (kind) {
    case 'movable':
      return el('svg:rect', { class: 'mark', x: cx - r, y: cy - r, width: 2 * r, height: 2 * r, rx: r * 0.35, fill });
    case 'planned':
      return el('svg:circle', { class: 'mark', cx, cy, r, fill: 'var(--halo)', stroke: fill, 'stroke-width': 3, 'stroke-dasharray': '4 3', style: `stroke:${fill}` });
    case 'mobile':
      return el('svg:path', { class: 'mark', d: `M${cx} ${cy - r * 1.2}L${cx + r * 1.1} ${cy + r * 0.8}H${cx - r * 1.1}Z`, fill });
    default:
      return el('svg:circle', { class: 'mark', cx, cy, r, fill });
  }
}

function kindIcon(kind) {
  return el('svg:svg', { class: 'icon', viewBox: '0 0 20 20', 'aria-hidden': 'true' }, kindMark(kind, 10, 10, 6));
}

/** Listeners (ids starting with "listener") are the eyes of the system: drawn apart from
    every device kind, as a blue ring with a dot. */
const isListener = (d) => d.id.startsWith('listener');

function listenerMark(cx, cy, r) {
  return el('svg:g', { class: 'mark listener-mark' },
    el('svg:circle', { cx, cy, r: r * 1.5, fill: 'var(--halo)', stroke: 'var(--listener)', 'stroke-width': r * 0.35 }),
    el('svg:circle', { cx, cy, r: r * 0.65, fill: 'var(--listener)' }));
}

function deviceMark(d, cx, cy, r) {
  return isListener(d) ? listenerMark(cx, cy, r) : kindMark(d.kind, cx, cy, r);
}

function deviceIcon(d) {
  return el('svg:svg', { class: 'icon', viewBox: '0 0 20 20', 'aria-hidden': 'true' }, deviceMark(d, 10, 10, 5));
}

function listenerLegend() {
  return el('li', {}, el('svg:svg', { class: 'icon', viewBox: '0 0 20 20', 'aria-hidden': 'true' }, listenerMark(10, 10, 5)), el('span', { text: t('listener') }));
}

/* ---------- Plan ---------- */

const toPx = (m, axis) => ORIGIN[axis] + m * PX_PER_M;
const toM = (px, axis) => Math.max(0, (px - ORIGIN[axis]) / PX_PER_M);

function svgPoint(evt) {
  const svg = $('plan');
  const p = svg.createSVGPoint();
  p.x = evt.clientX;
  p.y = evt.clientY;
  return p.matrixTransform(svg.getScreenCTM().inverse());
}

/* ---------- Zoom and pan (both plans) ---------- */

const PLAN_W = 1050;
const PLAN_H = 810;
const ZOOM_MAX = 8;
const ZOOM_STEP = 1.4;
// Wheel zoom is e^(−pixels × gain): one notch of a mouse wheel (about 100 px) is ×1.15.
const WHEEL_GAIN = 0.0014;
const WHEEL_PINCH_GAIN = 0.01;
const WHEEL_LINE_PX = 16; // for the browsers that count the wheel in lines
const zooms = new Map(); // svg id → {scale, x, y, redraw}

const zoomOf = (svg) => zooms.get(svg.id)?.scale ?? 1;
/** Whether a finger or a mouse button is down on the plan right now. */
const zoomHeld = (svg) => (zooms.get(svg.id)?.pointers.size ?? 0) > 0;

function applyZoom(svg) {
  const z = zooms.get(svg.id);
  const w = PLAN_W / z.scale;
  const h = PLAN_H / z.scale;
  z.x = Math.min(Math.max(z.x, 0), PLAN_W - w);
  z.y = Math.min(Math.max(z.y, 0), PLAN_H - h);
  svg.setAttribute('viewBox', `${z.x} ${z.y} ${w} ${h}`);
  svg.style.setProperty('--z', z.scale);
  const level = document.querySelector(`.zoom[data-zoom="${svg.id}"] .level`);
  if (level) level.textContent = `${Math.round(z.scale * 100)}%`;
  z.redraw();
}

/** Zooms by `factor` keeping the plan point (px, py) where it is on screen. */
function zoomAt(svg, factor, px, py) {
  const z = zooms.get(svg.id);
  const scale = Math.min(ZOOM_MAX, Math.max(1, z.scale * factor));
  // The point keeps its share of the view: x + (px - x) * old / new.
  z.x = px - (px - z.x) * z.scale / scale;
  z.y = py - (py - z.y) * z.scale / scale;
  z.scale = scale;
  applyZoom(svg);
}

function pointIn(svg, evt) {
  const p = svg.createSVGPoint();
  p.x = evt.clientX;
  p.y = evt.clientY;
  return p.matrixTransform(svg.getScreenCTM().inverse());
}

/** Wheel and pinch zoom, drag to pan, and the + / − / whole-plan buttons. `redraw` repaints
    the plan after each change (marks keep their size on screen). Returns a function that
    tells whether the last pointer gesture moved the plan, so a click can be ignored. */
function makeZoomable(svg, redraw) {
  const pointers = new Map();
  zooms.set(svg.id, { scale: 1, x: 0, y: 0, redraw, pointers });
  // Once a gesture moves the plan, the plan itself receives the rest of it: the marks under
  // the fingers are redrawn at every step and would take the gesture away with them.
  const capture = () => { for (const id of pointers.keys()) { try { svg.setPointerCapture(id); } catch (_) { /* pointer already gone */ } } };
  const centre = () => { const z = zooms.get(svg.id); return [z.x + PLAN_W / z.scale / 2, z.y + PLAN_H / z.scale / 2]; };
  const bar = document.querySelector(`.zoom[data-zoom="${svg.id}"]`);
  const button = (label, key, action) => el('button', { type: 'button', text: label, 'data-t-title': key, onclick: action });
  bar.replaceChildren(
    button('−', 'zoomOut', () => zoomAt(svg, 1 / ZOOM_STEP, ...centre())),
    el('span', { class: 'level num', text: '100%' }),
    button('+', 'zoomIn', () => zoomAt(svg, ZOOM_STEP, ...centre())),
    button('⤢', 'zoomReset', () => { Object.assign(zooms.get(svg.id), { scale: 1, x: 0, y: 0 }); applyZoom(svg); }));

  svg.addEventListener('wheel', (evt) => {
    evt.preventDefault();
    const p = pointIn(svg, evt);
    // In proportion to the movement: a mouse wheel sends one event of about 100 px per
    // notch, a touchpad sixty small ones a second (a fixed step per event took it from
    // 1× to 8× in a quarter of a second). A pinch on a touchpad arrives as a wheel with
    // Ctrl and small deltas, so it counts for more.
    const pixels = evt.deltaY * (evt.deltaMode === 1 ? WHEEL_LINE_PX : 1);
    const step = Math.exp(-pixels * (evt.ctrlKey ? WHEEL_PINCH_GAIN : WHEEL_GAIN));
    zoomAt(svg, Math.min(ZOOM_STEP, Math.max(1 / ZOOM_STEP, step)), p.x, p.y);
  }, { passive: false });

  let pan = null;      // {x, y} client position of the last move while panning
  let pinch = 0;       // distance between two fingers at the last move
  let moved = false;
  svg.addEventListener('pointerdown', (evt) => {
    pointers.set(evt.pointerId, evt);
    moved = false;
    if (pointers.size === 1) pan = { x: evt.clientX, y: evt.clientY };
    if (pointers.size === 2) { const [a, b] = [...pointers.values()]; pinch = Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY); pan = null; capture(); }
  });
  svg.addEventListener('pointermove', (evt) => {
    if (!pointers.has(evt.pointerId) || svg.dataset.busy) return; // busy: a pin is being dragged
    pointers.set(evt.pointerId, evt);
    const z = zooms.get(svg.id);
    if (pointers.size === 2) {
      const [a, b] = [...pointers.values()];
      const distance = Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY);
      const mid = pointIn(svg, { clientX: (a.clientX + b.clientX) / 2, clientY: (a.clientY + b.clientY) / 2 });
      if (pinch > 0) zoomAt(svg, distance / pinch, mid.x, mid.y);
      pinch = distance;
      moved = true;
    } else if (pan && z.scale > 1) {
      const dx = evt.clientX - pan.x;
      const dy = evt.clientY - pan.y;
      if (!moved && Math.hypot(dx, dy) < DRAG_THRESHOLD_PX) return;
      if (!moved) capture();
      moved = true;
      svg.classList.add('panning');
      // Plan units per screen pixel as drawn: the plan can be narrower than its box (it
      // keeps its proportions), and then the box width would make it lag the pointer.
      const perPx = 1 / svg.getScreenCTM().a;
      z.x -= dx * perPx;
      z.y -= dy * perPx;
      pan = { x: evt.clientX, y: evt.clientY };
      applyZoom(svg);
    }
  });
  const end = (evt) => { pointers.delete(evt.pointerId); pan = null; pinch = 0; svg.classList.remove('panning'); };
  // On the window: a button released outside the plan must not leave the plan "held".
  window.addEventListener('pointerup', end, true);
  window.addEventListener('pointercancel', end, true);
  return () => moved;
}

function renderPlan() {
  const svg = $('plan');
  svg.classList.toggle('no-drawing', !state.plan.drawing);
  svg.classList.toggle('editing-room', !!state.roomEdit);
  svg.classList.toggle('adding-corners', !!state.roomEdit?.click);
  $('rooms').replaceChildren(...roomMarks()); // rooms.js

  const pins = $('pins');
  const placed = state.plan.devices.filter((d) => d.x !== null && d.y !== null && d.kind !== 'mobile');
  // Selected last, so it is drawn on top.
  placed.sort((a, b) => (a.id === state.selected) - (b.id === state.selected));
  pins.replaceChildren(...placed.map(pin));
  svg.classList.toggle('placing', !!state.placing);
}

function pin(d) {
  const z = zoomOf($('plan'));
  const cx = toPx(d.x, 'x');
  const cy = toPx(d.y, 'y');
  const g = el('svg:g', {
    class: 'pin' + (d.id === state.selected ? ' sel' : ''),
    tabindex: 0, role: 'button', 'aria-label': d.name, 'data-id': d.id,
  },
  el('svg:circle', { class: 'hit', cx, cy, r: 22 / z }),
  deviceMark(d, cx, cy, 9 / z),
  el('svg:text', { class: 'lab', x: cx + 14 / z, y: cy + 5 / z, text: d.name }));
  g.addEventListener('pointerdown', (e) => startDrag(e, d.id));
  g.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); select(d.id); } });
  return g;
}

let drag = null;

function startDrag(evt, id) {
  if (state.placing) return;
  evt.stopPropagation();
  const d = device(id);
  drag = { id, startX: evt.clientX, startY: evt.clientY, moved: false, orig: { x: d.x, y: d.y } };
  $('plan').dataset.busy = '1';
  $('plan').setPointerCapture(evt.pointerId);
}

$('plan').addEventListener('pointermove', (evt) => {
  if (cornerDragMove(evt)) return; // rooms.js
  if (!drag) return;
  if (!drag.moved && Math.hypot(evt.clientX - drag.startX, evt.clientY - drag.startY) < DRAG_THRESHOLD_PX) return;
  drag.moved = true;
  const p = svgPoint(evt);
  const d = device(drag.id);
  d.x = round2(toM(p.x, 'x'));
  d.y = round2(toM(p.y, 'y'));
  renderPlan();
  if (state.selected === d.id) renderPosition();
});

$('plan').addEventListener('pointerup', async () => {
  if (cornerDragEnd()) return; // rooms.js
  if (!drag) return;
  const { id, moved, orig } = drag;
  drag = null;
  delete $('plan').dataset.busy;
  if (!moved) { select(id); return; }
  if (!(await saveDevice(device(id)))) Object.assign(device(id), orig);
  renderAll();
});

const planPanned = makeZoomable($('plan'), () => { if (state.plan) renderPlan(); });

$('plan').addEventListener('click', async (evt) => {
  if (planPanned()) return;
  if (!state.placing) { roomPlanClick(evt); return; } // rooms.js
  const d = { ...device(state.placing) };
  const p = svgPoint(evt);
  d.x = round2(toM(p.x, 'x'));
  d.y = round2(toM(p.y, 'y'));
  state.placing = null;
  await saveDevice(d);
  state.selected = d.id;
  renderAll();
});

const round2 = (v) => Math.round(v * 100) / 100;

/* ---------- Device list ---------- */

function renderLegend() {
  $('legend').replaceChildren(listenerLegend(), ...KINDS.filter((k) => k !== 'mobile').map((k) =>
    el('li', {}, kindIcon(k), el('span', { text: KIND_ONE[state.lang][k] }))));
  $('hint').textContent = t('hint');
}

/** First known IP of a device, from the router's leases. */
function deviceIp(d) {
  for (const mac of d.macs) {
    const ip = state.hosts.get(mac)?.ip;
    if (ip) return ip;
  }
  return null;
}

/** True if every word of the search is in the device's name, addresses or notes. */
function matchesSearch(d) {
  const words = state.search.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return true;
  const text = [d.name, d.short, d.notes, ...d.macs, ...d.macs.map((m) => state.hosts.get(m)?.ip ?? ''),
    ...d.macs.map((m) => state.hosts.get(m)?.name ?? '')].join(' ').toLowerCase();
  return words.every((w) => text.includes(w));
}

function renderFilter() {
  $('device-search').placeholder = t('searchDevices');
  const chip = (kind, label) => el('button', {
    type: 'button', text: label, 'aria-pressed': String(state.kindFilter === kind),
    onclick: () => { state.kindFilter = kind; renderFilter(); renderList(); },
  });
  $('device-kinds').replaceChildren(chip(null, t('kindAll')), ...KINDS.map((k) => chip(k, t('kind_' + k))));
}

function renderList() {
  const list = $('device-list');
  if (!state.plan.devices.length) {
    list.replaceChildren(el('p', { class: 'empty', text: t('emptyList') }));
    return;
  }
  const blocks = [];
  for (const kind of KINDS) {
    if (state.kindFilter && state.kindFilter !== kind) continue;
    const items = state.plan.devices.filter((d) => d.kind === kind && matchesSearch(d)).sort((a, b) => a.name.localeCompare(b.name));
    if (!items.length) continue;
    // A search opens every group: what was looked for must not stay folded away.
    const open = !!state.search || !state.collapsed.has(kind);
    const group = el('details', { class: 'kind', open },
      el('summary', { class: 'group-title' }, kindIcon(kind), `${t('kind_' + kind)} (${items.length})`),
      el('div', { class: 'group' }, ...items.map(deviceRow)));
    group.addEventListener('toggle', () => {
      if (state.search) return;
      if (group.open) state.collapsed.delete(kind); else state.collapsed.add(kind);
    });
    blocks.push(group);
  }
  list.replaceChildren(...(blocks.length ? blocks : [el('p', { class: 'empty', text: t('noMatch') })]));
}

function deviceRow(d) {
  let meta;
  if (d.kind === 'mobile') meta = t('mobileNoPos');
  else if (d.x === null) meta = t('notPlaced');
  else meta = t('position', { x: fmt(d.x), y: fmt(d.y) });
  const ip = deviceIp(d);
  if (ip) meta = `${ip}, ${meta}`;
  const draggable = d.kind !== 'mobile';
  const row = el('button', { type: 'button', class: 'row' + (d.id === state.selected ? ' sel' : '') + (draggable ? ' draggable' : ''), onclick: () => { if (!listDrag.justDropped) select(d.id); } },
    el('span', { class: draggable ? 'grip' : 'grip off', title: draggable ? t('dragHandle') : null, 'aria-hidden': 'true' }, deviceIcon(d)),
    el('span', { class: 'text' },
      el('span', { class: 'title', text: d.name }),
      el('span', { class: 'meta num', text: meta })));
  if (draggable) row.addEventListener('pointerdown', (e) => startListDrag(e, d.id));
  return row;
}

/* Drag from the list onto the plan. With a mouse the whole row drags; on touch only the
   handle does, so the list still scrolls with a finger. */
const listDrag = { id: null, x0: 0, y0: 0, ghost: null, justDropped: false };

function startListDrag(evt, id) {
  if (evt.button !== 0 || state.placing) return;
  if (evt.pointerType !== 'mouse' && !evt.target.closest('.grip')) return;
  Object.assign(listDrag, { id, x0: evt.clientX, y0: evt.clientY, ghost: null });
  document.addEventListener('pointermove', moveListDrag);
  document.addEventListener('pointerup', endListDrag, { once: true });
  document.addEventListener('pointercancel', cancelListDrag, { once: true });
}

function overPlan(evt) {
  const r = $('plan').getBoundingClientRect();
  return evt.clientX >= r.left && evt.clientX <= r.right && evt.clientY >= r.top && evt.clientY <= r.bottom;
}

function moveListDrag(evt) {
  if (!listDrag.ghost) {
    if (Math.hypot(evt.clientX - listDrag.x0, evt.clientY - listDrag.y0) < DRAG_THRESHOLD_PX) return;
    const d = device(listDrag.id);
    listDrag.ghost = el('div', { class: 'drag-ghost' }, deviceIcon(d), el('span', { text: d.name }));
    document.body.append(listDrag.ghost);
    document.body.classList.add('dragging');
  }
  evt.preventDefault();
  listDrag.ghost.style.transform = `translate(${evt.clientX}px, ${evt.clientY}px)`;
  $('plan').parentElement.classList.toggle('drop', overPlan(evt));
}

function cancelListDrag() {
  document.removeEventListener('pointermove', moveListDrag);
  document.removeEventListener('pointerup', endListDrag);
  if (listDrag.ghost) listDrag.ghost.remove();
  listDrag.ghost = null;
  document.body.classList.remove('dragging');
  $('plan').parentElement.classList.remove('drop');
}

async function endListDrag(evt) {
  const dragged = !!listDrag.ghost;
  const id = listDrag.id;
  cancelListDrag();
  if (!dragged) return;
  // The click that follows a drag must not toggle the selection.
  listDrag.justDropped = true;
  setTimeout(() => { listDrag.justDropped = false; }, 0);
  if (!overPlan(evt)) return;
  const p = svgPoint(evt);
  const d = { ...device(id), x: round2(toM(p.x, 'x')), y: round2(toM(p.y, 'y')) };
  if (await saveDevice(d)) state.selected = id;
  renderAll();
}

function select(id) {
  state.selected = state.selected === id ? null : id;
  state.placing = null;
  if (state.selected) state.tab = 'devices';
  renderAll();
  if (state.selected) $('editor').scrollIntoView({ block: 'nearest', behavior: 'smooth' });
}

/* ---------- Editor ---------- */

function renderEditor() {
  const form = $('editor');
  const d = state.selected && device(state.selected);
  if (!d) { form.hidden = true; form.replaceChildren(); return; }
  form.hidden = false;
  const err = el('p', { class: 'form-error', role: 'alert' });
  const name = el('input', { name: 'name', value: d.name, maxlength: 60, required: true });
  const short = el('input', { name: 'short', value: d.short, maxlength: 8 });
  const kind = el('select', { name: 'kind' }, ...KINDS.map((k) => el('option', { value: k, selected: k === d.kind, text: `${KIND_ONE[state.lang][k]} (${t('kindHelp_' + k)})` })));
  const macs = el('textarea', { name: 'macs', rows: Math.max(2, d.macs.length), spellcheck: 'false' });
  macs.value = d.macs.join('\n');
  const notes = el('textarea', { name: 'notes', class: 'prose', rows: 2 });
  notes.value = d.notes;

  form.replaceChildren(
    el('div', { class: 'editor-head' },
      el('h2', { text: d.name }),
      el('button', { type: 'button', class: 'btn ghost small', text: t('close'), onclick: () => select(d.id) })),
    el('div', { class: 'two' }, field(t('name'), name), field(t('short'), short)),
    field(t('kind'), kind),
    el('div', { id: 'position' }),
    field(t('macs'), macs),
    field(t('notes'), notes),
    err,
    el('div', { class: 'editor-actions' },
      el('button', { type: 'button', class: 'btn danger', text: t('delete'), onclick: () => removeDevice(d) }),
      el('button', { type: 'submit', class: 'btn primary', text: t('save') })),
  );
  form.onsubmit = async (e) => {
    e.preventDefault();
    const updated = {
      ...d,
      name: name.value.trim(),
      short: short.value.trim(),
      kind: kind.value,
      macs: macs.value.split(/[\s,;]+/).map((m) => m.trim().toLowerCase().replace(/-/g, ':')).filter(Boolean),
      notes: notes.value.trim(),
    };
    if (updated.kind === 'mobile') { updated.x = null; updated.y = null; }
    if (await saveDevice(updated)) { err.textContent = ''; renderAll(); } else err.textContent = $('status').textContent;
  };
  renderPosition();
}

function renderPosition() {
  const box = $('position');
  const d = device(state.selected);
  if (!box || !d) return;
  if (d.kind === 'mobile') { box.replaceChildren(); return; }
  const placed = d.x !== null;
  const dists = REFERENCES
    .filter((ref) => ref !== d.id)
    .map(device)
    .filter((r) => r && r.x !== null && placed)
    .map((r) => t('distFrom', { ref: r.name, d: fmt(Math.hypot(r.x - d.x, r.y - d.y)) }));
  box.replaceChildren(el('div', { class: 'pos' },
    el('span', { class: 'num', text: placed ? t('position', { x: fmt(d.x), y: fmt(d.y) }) : t('notPlaced') }),
    el('span', { class: 'actions' },
      el('button', { type: 'button', class: 'btn small', text: placed ? t('move') : t('place'), onclick: () => startPlacing(d.id) }),
      placed ? el('button', { type: 'button', class: 'btn ghost small', text: t('unplace'), onclick: () => unplace(d) }) : null),
    dists.length ? el('span', { class: 'dist num', text: dists.join('   ') }) : null));
}

function startPlacing(id) {
  state.placing = id;
  renderAll();
  $('plan').scrollIntoView({ block: 'nearest', behavior: 'smooth' });
}

async function unplace(d) {
  await saveDevice({ ...d, x: null, y: null });
  renderAll();
}

async function removeDevice(d) {
  if (!confirm(t('confirmDelete', { name: d.name }))) return;
  if (await save('DELETE', `/api/devices/${encodeURIComponent(d.id)}`)) {
    state.selected = null;
    renderAll();
  }
}

/* ---------- Discovery ---------- */

async function runDiscover() {
  const btn = $('discover-run');
  btn.disabled = true;
  btn.textContent = t('discovering');
  try {
    state.discovered = await api('GET', '/api/discover');
  } catch (e) {
    state.discovered = { candidates: [], errors: [e.message] };
  }
  btn.disabled = false;
  renderDiscover();
}

function candidateTitle(c) {
  return c.ha_name || c.hostname || t('unnamed');
}

function renderDiscover() {
  $('discover-run').textContent = t('discoverRun');
  const r = state.discovered;
  if (!r) { $('discover-list').replaceChildren(); $('discover-errors').replaceChildren(); return; }
  $('discover-errors').replaceChildren(...r.errors.map((e) => el('p', { class: 'error-box', text: e })));
  const known = new Set(state.plan.devices.flatMap((d) => d.macs).concat(state.plan.ignored_macs));
  const items = r.candidates.filter((c) => !known.has(c.mac));
  if (!items.length) {
    $('discover-list').replaceChildren(el('p', { class: 'empty', text: t('discoverNone') }));
    return;
  }
  $('discover-list').replaceChildren(
    el('h3', { class: 'group-title', text: t('discoverFound', { n: items.length }) }),
    el('div', { class: 'group' }, ...items.map((c) => {
      const meta = [c.mac, c.ip, c.ha_area, c.ha_model, c.hostname && c.ha_name ? c.hostname : null].filter(Boolean).join(', ');
      return el('div', { class: 'row cand' },
        el('span', { class: 'text' },
          el('span', { class: 'title' }, candidateTitle(c), c.random_mac ? el('span', { class: 'badge', text: t('randomMac') }) : null),
          el('span', { class: 'meta num', text: meta })),
        el('span', { class: 'actions' },
          el('button', { type: 'button', class: 'btn small', text: t('add'), onclick: () => addCandidate(c) }),
          el('button', { type: 'button', class: 'btn ghost small', text: t('hide'), onclick: () => hideCandidate(c) })));
    })));
}

function slug(text) {
  return text.toLowerCase().normalize('NFD').replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 32) || 'device';
}

async function addCandidate(c) {
  const base = slug(c.ha_name || c.hostname || c.mac.replace(/:/g, ''));
  let id = base;
  for (let n = 2; device(id); n++) id = `${base}-${n}`;
  const d = {
    id,
    name: candidateTitle(c) === t('unnamed') ? c.mac : candidateTitle(c),
    short: base.replace(/-/g, '').slice(0, 8),
    kind: c.random_mac ? 'mobile' : 'movable',
    macs: [c.mac],
    x: null, y: null,
    notes: [c.ha_area && `HA: ${c.ha_area}`, c.ha_model, c.ip].filter(Boolean).join(', '),
  };
  if (!(await saveDevice(d))) return;
  state.selected = id;
  state.tab = 'devices';
  state.placing = d.kind === 'mobile' ? null : id;
  renderAll();
}

async function hideCandidate(c) {
  if (await save('POST', '/api/ignore', { mac: c.mac })) renderDiscover();
}

/* ---------- Shell ---------- */

function renderChrome() {
  document.documentElement.lang = state.lang;
  for (const node of document.querySelectorAll('[data-t]')) node.textContent = t(node.dataset.t);
  for (const node of document.querySelectorAll('[data-t-title]')) {
    node.title = t(node.dataset.tTitle);
    node.setAttribute('aria-label', node.title);
  }
  $('theme').textContent = t('theme_' + state.theme);
  for (const b of document.querySelectorAll('[data-lang]')) b.setAttribute('aria-pressed', String(b.dataset.lang === state.lang));
  for (const b of document.querySelectorAll('[data-tab]')) b.setAttribute('aria-selected', String(b.dataset.tab === state.tab));
  for (const name of ['devices', 'discover', 'rooms', 'calib']) $('panel-' + name).hidden = state.tab !== name;
  for (const view of ['live', 'config', 'listener']) $('view-' + view).hidden = state.view !== view;
  for (const a of document.querySelectorAll('[data-view]')) {
    if (a.dataset.view === state.view) a.setAttribute('aria-current', 'page');
    else a.removeAttribute('aria-current');
  }
  const placing = state.placing && device(state.placing);
  $('placing').hidden = !placing;
  if (placing) $('placing-text').textContent = t('placingText', { name: placing.name });
}

function renderAll() {
  renderChrome();
  renderLegend();
  renderPlan();
  renderFilter();
  renderList();
  renderEditor();
  renderRooms();
  renderDiscover();
  renderCalibration(); // calib.js
  renderLiveView(); // live.js
  renderListener(); // listener.js
}

document.querySelectorAll('[data-lang]').forEach((b) => b.addEventListener('click', () => {
  state.lang = b.dataset.lang;
  remember('lang', state.lang);
  renderAll();
}));
$('theme').addEventListener('click', () => {
  state.theme = { auto: 'light', light: 'dark', dark: 'auto' }[state.theme];
  remember('theme', state.theme);
  applyTheme();
  renderAll();
});
$('device-search').addEventListener('input', (e) => { state.search = e.target.value; renderList(); });

/** IPs and host names, refreshed now and then: csi-view sends them every few minutes. */
async function loadHosts() {
  try {
    const hosts = await api('GET', '/api/hosts');
    state.hosts = new Map(hosts.map((h) => [h.mac, h]));
    if (state.plan) { renderList(); renderLiveView(); }
  } catch (_) { /* no addresses: the pages work without them */ }
}
setInterval(loadHosts, 60000);
document.querySelectorAll('[data-tab]').forEach((b) => b.addEventListener('click', () => {
  state.tab = b.dataset.tab;
  renderChrome();
  renderPlan(); // the room outlines show while working on the rooms
  if (state.tab === 'calib') loadCalibration(); // calib.js
}));
window.addEventListener('hashchange', () => {
  state.view = viewFromHash();
  renderChrome();
  if (state.view === 'live') loadCalibration(); // the live view uses the latest calibration
  updateLivePolling(); // live.js
  updateListenerPolling(); // listener.js
});
$('placing-cancel').addEventListener('click', () => { state.placing = null; renderAll(); });
$('discover-run').addEventListener('click', runDiscover);
document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && state.placing) { state.placing = null; renderAll(); } });
// Leaving the page with an outline half drawn would lose it without a word.
window.addEventListener('beforeunload', (e) => { if (state.roomEdit) e.preventDefault(); });

// Starts once every script is loaded: the plan can arrive before rooms.js and live.js,
// which the first rendering needs (seen on a first visit, with nothing in the cache).
document.addEventListener('DOMContentLoaded', async () => {
  try {
    state.plan = await api('GET', '/api/plan');
    renderAll();
    loadCalibration();
    loadHosts();
    updateLivePolling();
    updateListenerPolling();
  } catch (e) {
    renderChrome();
    setStatus(t('loadError', { e: e.message }), true);
  }
});
