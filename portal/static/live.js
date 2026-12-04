'use strict';

// Live view: what is happening now. Uses the helpers and state of app.js.
//
// The listener measures the channel transmitter → listener; the receiver of each frame only
// separates the router's per-client beams. So the view groups links by transmitter and draws
// one line per transmitter, from the device to the listener.

Object.assign(STRINGS.en, {
  livePlanTitle: 'Plan with the links heard by the listener',
  nowLabel: 'Now',
  nowNever: 'Listener not connected', nowNeverSub: 'Start csi-view on the PC the listener is plugged into.',
  nowStale: 'No data for {age}', nowStaleSub: 'csi-view is not sending: check that it is running.',
  nowNoListener: 'Listener not on the plan', nowNoListenerSub: 'Place it in Set up to see the links.',
  nowQuiet: 'All quiet', nowQuietSub: 'No motion on {n} active lines.',
  nowMoveBetween: 'Motion between {rooms}', nowMoveIn: 'Motion in {room}', nowMoveLine: 'Motion on the {name} line',
  nowMoveCount: 'Lines with motion: {n} of {of}.',
  nowByPrints: 'Room recognised from your room walks.',
  nowByMap: 'Room estimated from the geometry of the lines: rough with one listener. Record the room walks in Set up to improve it.',
  carriedIn: '{name}: probably in {rooms} ({signal} dBm).',
  carriedBetween: '{name}: between {rooms} ({signal} dBm).',
  carriedNowhere: '{name}: heard at {signal} dBm, unlike any recorded room.',
  tableHelp: 'Motion: how much the signal on the line device → listener changed in the last 2 seconds (up to 60 for a device heard only now and then); the second number is the threshold above which the line counts as moving. Click a heading to sort.',
  colDevice: 'Device', colMotion: 'Motion', colTrend: 'Last 2 min', colSignal: 'Signal', colFps: 'Frames/s', colIp: 'IP',
  sparse: 'now and then', sparseHelp: 'Few frames arrive from this device: the values are measured over the last {s} seconds, so they react more slowly.',
  notHeardNow: 'not heard right now', detailEmpty: 'Choose a device in the table or on the plan to see its line.',
  spectrumTitleNone: 'Spectrogram',
  trendAxis: 'vertical: motion, horizontal: time', timeAxis: 'time →',
  freqLow: 'low freq.', freqHigh: 'high freq.', ampLow: 'weak', ampHigh: 'strong',
  legendHeat: 'Where the motion probably is', legendMoving: 'Line with motion', legendQuiet: 'Quiet line',
  estimateNoteCalibrated: 'Distance estimated against the quiet-house recording: typical deviation {p}. A large deviation on one device means it was moved or something covers its signal.',
  and: 'and', crosses: 'crosses {rooms}', notOnPlan: 'not on the plan',
  unknownDevice: 'Unknown device {mac}',
  estimateNote: 'Distance estimated from the signal strength: typical error {p} (model not calibrated yet).',
  details: 'Technical details',
  realDist: 'Real distance', estDist: 'Estimated', signal: 'Signal', rate: 'Frames/s', motionNow: 'Motion',
  trendTitle: 'Motion, last 2 minutes', ago2min: '2 min ago', nowShort: 'now', quietLine: 'quiet below {v}',
  spectrumTitle: 'Spectrogram of {rx}',
  spectrumHelp: 'How strongly each frequency of the Wi-Fi channel arrives (rows: the sub-carriers) over time (columns: a quarter of a second each). Still stripes: nothing moves. Stripes that change colour: something is moving across the line.',
  spectrumNone: 'No spectrogram: only the 12 busiest links send one.',
  rxLine: '→ {rx}: {family}, {fps} frames/s, {rssi} dBm',
});
Object.assign(STRINGS.it, {
  livePlanTitle: 'Pianta con i collegamenti sentiti dall\'ascoltatore',
  nowLabel: 'Adesso',
  nowNever: 'Ascoltatore non collegato', nowNeverSub: 'Avvia csi-view sul PC a cui è collegato l\'ascoltatore.',
  nowStale: 'Nessun dato da {age}', nowStaleSub: 'csi-view non sta inviando: controlla che sia acceso.',
  nowNoListener: 'Ascoltatore non sulla pianta', nowNoListenerSub: 'Posizionalo in Configura per vedere i collegamenti.',
  nowQuiet: 'Tutto fermo', nowQuietSub: 'Nessun movimento su {n} linee attive.',
  nowMoveBetween: 'Movimento tra {rooms}', nowMoveIn: 'Movimento in {room}', nowMoveLine: 'Movimento sulla linea {name}',
  nowMoveCount: 'Linee in movimento: {n} su {of}.',
  nowByPrints: 'Stanza riconosciuta dalle tue camminate di taratura.',
  nowByMap: 'Stanza stimata dalla geometria delle linee: indicativa con un solo ascoltatore. Registra le camminate in Configura per migliorarla.',
  carriedIn: '{name}: probabilmente in {rooms} ({signal} dBm).',
  carriedBetween: '{name}: tra {rooms} ({signal} dBm).',
  carriedNowhere: '{name}: sentito a {signal} dBm, diverso da ogni stanza registrata.',
  tableHelp: 'Movimento: quanto è cambiato il segnale sulla linea dispositivo → ascoltatore negli ultimi 2 secondi (fino a 60 per un dispositivo sentito a tratti); il secondo numero è la soglia oltre la quale la linea è in movimento. Clicca un\'intestazione per ordinare.',
  colDevice: 'Dispositivo', colMotion: 'Movimento', colTrend: 'Ultimi 2 min', colSignal: 'Segnale', colFps: 'Frame/s', colIp: 'IP',
  sparse: 'a tratti', sparseHelp: 'Da questo dispositivo arrivano pochi frame: i valori sono misurati sugli ultimi {s} secondi, quindi reagiscono più lentamente.',
  notHeardNow: 'non sentito in questo momento', detailEmpty: 'Scegli un dispositivo nella tabella o sulla pianta per vedere la sua linea.',
  spectrumTitleNone: 'Spettrogramma',
  trendAxis: 'verticale: movimento, orizzontale: tempo', timeAxis: 'tempo →',
  freqLow: 'freq. basse', freqHigh: 'freq. alte', ampLow: 'debole', ampHigh: 'forte',
  legendHeat: 'Dove è probabile il movimento', legendMoving: 'Linea con movimento', legendQuiet: 'Linea ferma',
  estimateNoteCalibrated: 'Distanza stimata rispetto alla registrazione a casa ferma: scarto tipico {p}. Uno scarto grande su un dispositivo indica che è stato spostato o che qualcosa copre il segnale.',
  and: 'e', crosses: 'passa da {rooms}', notOnPlan: 'non sulla pianta',
  unknownDevice: 'Dispositivo sconosciuto {mac}',
  estimateNote: 'Distanza stimata dalla potenza del segnale: errore tipico {p} (modello non ancora tarato).',
  details: 'Dettagli tecnici',
  realDist: 'Distanza reale', estDist: 'Stimata', signal: 'Segnale', rate: 'Frame/s', motionNow: 'Movimento',
  trendTitle: 'Movimento, ultimi 2 minuti', ago2min: '2 min fa', nowShort: 'adesso', quietLine: 'fermo sotto {v}',
  spectrumTitle: 'Spettrogramma verso {rx}',
  spectrumHelp: 'Quanto forte arriva ogni frequenza del canale Wi-Fi (righe: le sottoportanti) nel tempo (colonne: un quarto di secondo l\'una). Strisce ferme: niente si muove. Strisce che cambiano colore: qualcosa si muove sulla linea.',
  spectrumNone: 'Spettrogramma non disponibile: lo mandano solo i 12 collegamenti più attivi.',
  rxLine: '→ {rx}: {family}, {fps} frame/s, {rssi} dBm',
});

// Distance from signal strength: RSSI = RSSI_AT_1M - 10 * n * log10(d). These rough values
// are used until a quiet-house recording gives the house's own (see calib.js).
const RSSI_AT_1M = -40;
const PATH_LOSS_EXPONENT = 3;
// csi-view reports twice a second; asking this often costs a few bytes when nothing is new.
const LIVE_POLL_MS = 500;
const LIVE_STALE_S = 10;
// Samples taken along a line to find the rooms it crosses.
const LINE_SAMPLES = 60;
// Shape values arrive as amplitude / mean × 100; twice the mean is the top of the ramp.
const SPECTRUM_FULL = 200;

// Motion map: every cell of the plan collects the motion of the lines passing near it.
const HEAT_CELL_M = 0.25;
// How far from a line (extra path length, metres) a body still disturbs it.
const HEAT_REACH_M = 0.4;
// Weight of "no line here": cells seen by few lines stay pale instead of jumping to red.
const HEAT_FLOOR = 0.3;
// Naming rooms. From the map (mean cell score, 0–1) and from the room walks (cosine
// similarity): the best room needs at least `min`, and a second room is named with it
// only when its score is at least `share` of the best. Walk patterns of neighbouring
// rooms overlap a lot (0.8 is common), so their share is strict.
const ROOM_RULES = { map: { min: 0.2, share: 0.6 }, prints: { min: 0.6, share: 0.92 } };
// A carried device (phone) is placed in the room where its signal, recorded during the
// walks, is closest to the current one: the difference is counted in standard deviations
// (never less than CARRIED_MIN_STD_DB, RSSI wobbles by a few dB on its own). Beyond
// CARRIED_MAX_DEVIATION no room fits; a second room within CARRIED_TIE of the best is named too.
const CARRIED_MIN_STD_DB = 3;
const CARRIED_MAX_DEVIATION = 2;
const CARRIED_TIE = 0.7;
// Outside the rooms recognised from the walks the map is shown this much weaker.
const HEAT_OUTSIDE = 0.3;

const live = {
  data: null,        // last /api/live answer that had links
  sel: null,         // key of the chosen transmitter
  details: false,
  timer: null,
  polling: false,
  run: 0,            // number of the polling loop allowed to go on
  moving: new Set(), // keys of the transmitters counted as moving at the last report
  shown: null,       // {groups, selected, where} last drawn: what a zoom redraws
  headFor: '',       // language and sort the table header was built for
  spec: { key: null, next: 0, columns: [], asked: false }, // spectrogram columns fetched so far
  rows: new Map(),   // list rows by transmitter key, reused between updates
  detail: null,      // nodes of the detail card, built once per transmitter and language
  grid: null,        // cells of the motion map, rebuilt when the plan changes
  sort: storedSort(), // {key, down} chosen in the table header; null = by name
  unknown: new Map(), // transmitters not on the plan heard since the page opened: key → name
};
// Unknown transmitters remembered for the table (neighbours' devices come and go).
const UNKNOWN_KEPT = 60;

/** The sort order chosen last time, e.g. "motion:down". */
function storedSort() {
  const [key, way] = (stored('liveSort', ['name:up', 'name:down', 'motion:up', 'motion:down', 'signal:up', 'signal:down',
    'fps:up', 'fps:down', 'ip:up', 'ip:down']) ?? '').split(':');
  return key ? { key, down: way === 'down' } : null;
}

/* ---------- Geometry ---------- */

function inPolygon(x, y, poly) {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [xi, yi] = poly[i];
    const [xj, yj] = poly[j];
    if ((yi > y) !== (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi) inside = !inside;
  }
  return inside;
}

const roomAt = (x, y) => state.plan.rooms.findIndex((r) => r.polygon?.length && inPolygon(x, y, r.polygon));

/** Rooms crossed going from `a` to `b`, in order. */
function roomsCrossed(a, b) {
  const out = [];
  for (let i = 0; i <= LINE_SAMPLES; i++) {
    const index = roomAt(a.x + (b.x - a.x) * i / LINE_SAMPLES, a.y + (b.y - a.y) * i / LINE_SAMPLES);
    if (index >= 0 && !out.includes(state.plan.rooms[index])) out.push(state.plan.rooms[index]);
  }
  return out;
}

const roomName = (r) => r.name || r.id;

function joinList(items) {
  if (items.length < 2) return items.join('');
  return `${items.slice(0, -1).join(', ')} ${t('and')} ${items[items.length - 1]}`;
}

/** The cells of the motion map: a grid over the rooms, each cell knowing its room. */
function heatGrid() {
  if (live.grid?.plan === state.plan) return live.grid;
  const points = state.plan.rooms.flatMap((r) => r.polygon ?? []);
  if (!points.length) return (live.grid = { plan: state.plan, cols: 0, rows: 0 });
  const x0 = Math.min(...points.map((p) => p[0]));
  const y0 = Math.min(...points.map((p) => p[1]));
  const cols = Math.ceil((Math.max(...points.map((p) => p[0])) - x0) / HEAT_CELL_M);
  const rows = Math.ceil((Math.max(...points.map((p) => p[1])) - y0) / HEAT_CELL_M);
  const room = new Int8Array(cols * rows);
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) room[r * cols + c] = roomAt(x0 + (c + 0.5) * HEAT_CELL_M, y0 + (r + 0.5) * HEAT_CELL_M);
  }
  return (live.grid = { plan: state.plan, x0, y0, cols, rows, room, canvas: el('canvas', { width: cols, height: rows }) });
}

/* ---------- Data ---------- */

const placed = (d) => d && d.x !== null && d.y !== null;

function listenerDevice() {
  const all = state.plan.devices.filter(isListener);
  return all.find(placed) || all[0] || null;
}

function deviceByMac() {
  const map = new Map();
  for (const d of state.plan.devices) for (const m of d.macs) map.set(m, d);
  return map;
}

/** Distance from the signal strength. With a quiet-house recording the device is compared
    with itself: the estimate moves away from the plan when its signal changes. */
function estimateDistance(g) {
  const quiet = validQuiet();
  const n = quiet?.path_loss?.exponent ?? PATH_LOSS_EXPONENT;
  let at1m = quiet?.path_loss?.rssi_at_1m ?? RSSI_AT_1M;
  let reference = null;
  for (const mac of g.macs) {
    const s = quiet?.links?.[mac];
    if (s?.distance && (!reference || s.samples > reference.samples)) reference = s;
  }
  if (reference) at1m = reference.rssi + 10 * n * Math.log10(reference.distance);
  g.calibrated = !!reference;
  return 10 ** ((at1m - g.rssi) / (10 * n));
}

/** Element-wise maximum of right-aligned trends (they all end at the latest report). */
function maxTrend(trends) {
  const len = Math.max(0, ...trends.map((tr) => tr.length));
  const out = new Array(len).fill(null);
  for (const tr of trends) {
    const offset = len - tr.length;
    tr.forEach((v, i) => {
      if (v !== null && (out[offset + i] === null || v > out[offset + i])) out[offset + i] = v;
    });
  }
  return out;
}

const isFresh = () => !!live.data && live.data.age_seconds !== null && live.data.age_seconds <= LIVE_STALE_S;

/** The collector measures a link over this many seconds, or over more when few frames
    arrive (`window` in the report; absent from an older collector). */
const WINDOW_S = 2;
/** From this window on the device is marked as heard only now and then: under 2 frames a
    second, its values lag by seconds. */
const SPARSE_WINDOW_S = 5; // `SPARSE_WINDOW_SECONDS` in src/live.rs
const linkWindow = (l) => l.window ?? WINDOW_S;
/** Rates below one frame a second need a second decimal to say anything. */
const fmtRate = (fps) => (fps < 1 ? fps.toLocaleString(state.lang === 'it' ? 'it-IT' : 'en-GB', { maximumFractionDigits: 2 }) : fmt(fps));

/** One entry per transmitter, moving ones first (most motion on top), the rest by name so
    the list does not reshuffle at every update. */
function liveGroups() {
  if (!isFresh()) return [];
  const byMac = deviceByMac();
  const listener = listenerDevice();
  const groups = new Map();
  for (const l of live.data.links) {
    const dev = byMac.get(l.tx);
    if (dev && isListener(dev)) continue;
    const key = dev ? dev.id : l.tx;
    let g = groups.get(key);
    if (!g) groups.set(key, g = { key, dev, mac: l.tx, macs: dev ? dev.macs : [l.tx], links: [], fps: 0, rssiSum: 0, motion: null });
    g.links.push(l);
    g.fps += l.fps;
    g.rssiSum += l.rssi * l.fps;
    if (l.turbulence !== null) g.motion = Math.max(g.motion ?? 0, l.turbulence);
  }
  const list = [...groups.values()].map((g) => {
    g.name = g.dev ? g.dev.name : t('unknownDevice', { mac: g.mac });
    g.rssi = g.rssiSum / g.fps;
    g.est = estimateDistance(g);
    g.onPlan = placed(g.dev) && placed(listener);
    g.real = g.onPlan ? Math.hypot(g.dev.x - listener.x, g.dev.y - listener.y) : null;
    g.error = g.real ? (g.est - g.real) / g.real * 100 : null;
    g.rooms = g.onPlan ? roomsCrossed(g.dev, listener) : [];
    // A line says something only with enough frames for a motion value, and only if the
    // device stays put: a phone carried around moves its own line wherever it is.
    // A transmitter that is not on the plan (a neighbour's device, a phone not yet
    // registered) is not evidence either: nobody knows where its line runs.
    g.evidence = g.motion !== null && !!g.dev && g.dev.kind !== 'mobile';
    // Each of the device's addresses (the router has one per network) is judged against
    // its own quiet level; the device shows the one standing out most.
    g.level = 0;
    g.threshold = motionThreshold(g.macs);
    // The window the numbers come from: the one of the line shown, or the shortest when
    // no line has a motion value. Longer than the usual one: a device heard now and then.
    g.window = Math.min(...g.links.map(linkWindow));
    // A device with a line measured over the usual window is judged by that: its lines
    // heard only now and then are slower and noisier, and a busy device (the router) has
    // dozens. They count when there is nothing else. `Calibrator::record` does the same.
    const measured = g.links.filter((l) => l.turbulence !== null);
    const prompt = measured.filter((l) => linkWindow(l) < SPARSE_WINDOW_S);
    const judged = prompt.length ? prompt : measured;
    g.trend = maxTrend((judged.length ? judged : g.links).map((l) => l.trend));
    let standsOut = -Infinity;
    for (const l of judged) {
      const threshold = motionThreshold([l.tx]);
      g.level = Math.max(g.level, motionLevel(l.turbulence, threshold));
      if (l.turbulence - threshold > standsOut) {
        standsOut = l.turbulence - threshold;
        g.motion = l.turbulence;
        g.threshold = threshold;
        g.window = linkWindow(l);
      }
    }
    g.sparse = g.window >= SPARSE_WINDOW_S;
    g.moving = g.evidence && standsOut >= (live.moving.has(g.key) ? -MOTION_RELEASE : 0);
    g.links.sort((a, b) => b.fps - a.fps);
    return g;
  }).sort((a, b) => b.moving - a.moving
    || (a.moving ? b.level - a.level : a.name.localeCompare(b.name)));
  live.moving = new Set(list.filter((g) => g.moving).map((g) => g.key));
  return list;
}

/** Motion score (0–1) of every cell: the motion of the lines passing near it, moving and
    quiet alike, so a quiet line clears the cells it crosses. Null without usable lines. */
function motionMap(groups) {
  const grid = heatGrid();
  const listener = listenerDevice();
  const lines = groups.filter((g) => g.evidence && g.onPlan);
  if (!grid.cols || !lines.length) return null;
  const scores = new Float32Array(grid.cols * grid.rows);
  for (let r = 0; r < grid.rows; r++) {
    const y = grid.y0 + (r + 0.5) * HEAT_CELL_M;
    for (let c = 0; c < grid.cols; c++) {
      const cell = r * grid.cols + c;
      if (grid.room[cell] < 0) continue;
      const x = grid.x0 + (c + 0.5) * HEAT_CELL_M;
      const toListener = Math.hypot(x - listener.x, y - listener.y);
      let weighted = 0;
      let weight = HEAT_FLOOR;
      for (const g of lines) {
        const extra = Math.hypot(x - g.dev.x, y - g.dev.y) + toListener - g.real;
        const w = Math.exp(-extra / HEAT_REACH_M);
        weighted += w * g.level;
        weight += w;
      }
      scores[cell] = weighted / weight;
    }
  }
  return scores;
}

/** Rooms ranked by how much the current pattern of moving lines resembles each room's
    walk recording (cosine similarity). Null without at least two recorded rooms. */
function matchRoomPrints(groups) {
  const prints = validPrints();
  if (Object.keys(prints).length < 2) return null;
  const now = new Map(groups.filter((g) => g.evidence).map((g) => [g.key, g.level]));
  const nowNorm = Math.hypot(...now.values());
  if (!nowNorm) return null;
  const byMac = deviceByMac();
  return state.plan.rooms.filter((room) => prints[room.id]).map((room) => {
    const print = new Map();
    for (const [mac, motion] of Object.entries(prints[room.id].links)) {
      const dev = byMac.get(mac);
      const key = dev ? dev.id : mac;
      if (!now.has(key)) continue;
      print.set(key, Math.max(print.get(key) ?? 0, motionLevel(motion, motionThreshold([mac]))));
    }
    let dot = 0;
    for (const [key, level] of now) dot += level * (print.get(key) ?? 0);
    const printNorm = Math.hypot(...print.values());
    return { room, score: printNorm ? dot / (nowNorm * printNorm) : 0 };
  }).sort((a, b) => b.score - a.score);
}

/** Mobile devices heard now, each with the rooms where the walks recorded a similar signal
    (best first; empty when no recorded room fits). */
function locateCarried(groups) {
  const prints = validPrints();
  return groups.filter((g) => g.dev?.kind === 'mobile').map((g) => {
    const ranked = [];
    for (const room of state.plan.rooms) {
      // The device's address with most samples in this room's walk.
      let signal = null;
      for (const mac of g.macs) {
        const s = prints[room.id]?.signal?.[mac];
        if (s && (!signal || s.samples > signal.samples)) signal = s;
      }
      if (signal) ranked.push({ room, deviation: Math.abs(g.rssi - signal.mean) / Math.max(signal.std, CARRIED_MIN_STD_DB) });
    }
    ranked.sort((a, b) => a.deviation - b.deviation);
    const fits = ranked.length && ranked[0].deviation <= CARRIED_MAX_DEVIATION;
    const rooms = fits ? ranked.filter((r) => r.deviation <= ranked[0].deviation + CARRIED_TIE).slice(0, 2).map((r) => r.room) : [];
    return { group: g, rooms, recorded: ranked.length };
  });
}

/** Where the motion probably is: by room recordings when there are any, otherwise by the
    geometry of the lines. `rooms` is empty when nothing can be said. */
function locateMotion(groups) {
  const map = motionMap(groups);
  const none = { rooms: [], method: null, map };
  if (!groups.some((g) => g.moving)) return none;
  const pick = (ranked, method) => {
    const { min, share } = ROOM_RULES[method];
    if (!ranked.length || ranked[0].score < min) return null;
    return { rooms: ranked.filter((r) => r.score >= share * ranked[0].score).slice(0, 2).map((r) => r.room), method, map };
  };
  const byPrints = matchRoomPrints(groups);
  const fromPrints = byPrints && pick(byPrints, 'prints');
  if (fromPrints) return fromPrints;
  if (!map) return none;
  const grid = heatGrid();
  const sums = state.plan.rooms.map(() => [0, 0]);
  map.forEach((score, cell) => {
    const index = grid.room[cell];
    if (index >= 0) { sums[index][0] += score; sums[index][1] += 1; }
  });
  const ranked = state.plan.rooms.map((room, i) => ({ room, score: sums[i][1] ? sums[i][0] / sums[i][1] : 0 }))
    .sort((a, b) => b.score - a.score);
  return pick(ranked, 'map') ?? none;
}

function median(values) {
  if (!values.length) return null;
  const v = [...values].sort((a, b) => a - b);
  const mid = v.length >> 1;
  return v.length % 2 ? v[mid] : (v[mid - 1] + v[mid]) / 2;
}

function formatAge(sec) {
  if (sec < 90) return `${Math.round(sec)} s`;
  if (sec < 5400) return `${Math.round(sec / 60)} min`;
  return `${Math.round(sec / 3600)} h`;
}

const signed = (p) => (p > 0 ? '+' : p < 0 ? '−' : '') + Math.abs(Math.round(p)) + '%';
const rxName = (names, l) => (l.rx ? (names.get(l.rx)?.name || l.rx) : '?');

/* ---------- Rendering ---------- */

function renderLiveView() {
  if (!state.plan) return;
  const groups = liveGroups();
  const rows = tableRows(groups);
  // The choice stays on its device even when it falls silent; the first one is the line
  // that says most right now.
  if (!live.sel && groups.length) live.sel = groups[0].key;
  const selected = rows.find((g) => g.key === live.sel) ?? null;
  const where = locateMotion(groups);
  renderNow(groups, where);
  // While a finger or the mouse button is down on the plan its marks are left alone: a
  // touch keeps talking to the element it started on, and replacing that loses the gesture.
  live.shown = { groups, selected, where };
  if (!zoomHeld($('live-plan'))) renderLivePlan(groups, selected, where);
  renderLinkList(rows, selected);
  renderDetail(selected);
  $('live-legend').replaceChildren(listenerLegend(),
    el('li', {}, el('span', { class: 'swatch heat' }), el('span', { text: t('legendHeat') })),
    el('li', {}, el('span', { class: 'swatch motion' }), el('span', { text: t('legendMoving') })),
    el('li', {}, el('span', { class: 'swatch quiet' }), el('span', { text: t('legendQuiet') })));
}

function renderNow(groups, where) {
  const age = live.data?.age_seconds ?? null;
  let title;
  let sub;
  let tone = '';
  if (age === null) { title = t('nowNever'); sub = t('nowNeverSub'); tone = 'off'; }
  else if (age > LIVE_STALE_S) { title = t('nowStale', { age: formatAge(age) }); sub = t('nowStaleSub'); tone = 'off'; }
  else if (!placed(listenerDevice())) { title = t('nowNoListener'); sub = t('nowNoListenerSub'); tone = 'off'; }
  else {
    const moving = groups.filter((g) => g.moving);
    const lines = groups.filter((g) => g.evidence).length;
    if (!moving.length) { title = t('nowQuiet'); sub = t('nowQuietSub', { n: lines }); }
    else {
      const rooms = where.rooms.map((r) => roomName(r).toLocaleLowerCase(state.lang));
      if (rooms.length > 1) title = t('nowMoveBetween', { rooms: joinList(rooms) });
      else if (rooms.length === 1) title = t('nowMoveIn', { room: rooms[0] });
      else title = t('nowMoveLine', { name: moving[0].name });
      const counts = t('nowMoveCount', { n: moving.length, of: lines });
      sub = `${counts} ${t(where.method === 'prints' ? 'nowByPrints' : 'nowByMap')}`;
      tone = 'moving';
    }
  }
  $('now').className = 'now ' + tone;
  $('now-title').textContent = title;
  $('now-sub').textContent = sub;
  const fresh = age !== null && age <= LIVE_STALE_S;
  $('now-calib').textContent = !fresh || validQuiet() ? '' : t(calibrationStale() ? 'calibStale' : 'calibMissing');
  $('now-carried').replaceChildren(...locateCarried(groups).filter((c) => c.recorded).map((c) => {
    const signal = Math.round(c.group.rssi);
    const rooms = c.rooms.map((r) => roomName(r).toLocaleLowerCase(state.lang));
    const text = rooms.length
      ? t(rooms.length > 1 ? 'carriedBetween' : 'carriedIn', { name: c.group.name, rooms: joinList(rooms), signal })
      : t('carriedNowhere', { name: c.group.name, signal });
    return el('span', { text });
  }));
}

/** Paints the motion map into the plan as one small image, stretched and smoothed. */
function renderHeat(where) {
  const { map } = where;
  const image = $('live-heat');
  const grid = heatGrid();
  if (!map) { image.removeAttribute('href'); return; }
  // The walks say which room: keep the map strong there and weak elsewhere.
  const strong = where.method === 'prints' ? new Set(where.rooms.map((r) => state.plan.rooms.indexOf(r))) : null;
  const ctx = grid.canvas.getContext('2d');
  const pixels = ctx.createImageData(grid.cols, grid.rows);
  const rgb = cssRgb('--heat-rgb');
  map.forEach((score, cell) => {
    pixels.data.set(rgb, cell * 4);
    const share = !strong || strong.has(grid.room[cell]) ? 1 : HEAT_OUTSIDE;
    pixels.data[cell * 4 + 3] = Math.min(1, score) * share * 215;
  });
  ctx.putImageData(pixels, 0, 0);
  for (const [name, value] of Object.entries({
    x: toPx(grid.x0, 'x'), y: toPx(grid.y0, 'y'),
    width: grid.cols * HEAT_CELL_M * PX_PER_M, height: grid.rows * HEAT_CELL_M * PX_PER_M,
    href: grid.canvas.toDataURL(),
  })) image.setAttribute(name, value);
}

function renderLivePlan(groups, selected, where) {
  const listener = listenerDevice();
  const z = zoomOf($('live-plan'));
  $('live-plan').classList.toggle('no-drawing', !state.plan.drawing);
  renderHeat(where);
  const hot = new Set(where.rooms);
  $('live-rooms').replaceChildren(...state.plan.rooms.filter((r) => r.polygon?.length).flatMap((r) => [
    el('svg:polygon', { class: 'room-shape' + (hot.has(r) ? ' hot' : ''), points: r.polygon.map(([x, y]) => `${toPx(x, 'x')},${toPx(y, 'y')}`).join(' ') }),
    el('svg:text', { class: 'room-name', x: toPx(r.x, 'x'), y: toPx(r.y, 'y') + 8 / z, 'text-anchor': 'middle', text: roomName(r) }),
  ]));

  const lines = [];
  if (placed(listener)) {
    const lx = toPx(listener.x, 'x');
    const ly = toPx(listener.y, 'y');
    // Quiet lines first, so the moving ones are drawn on top.
    const shown = selected?.stale ? [selected, ...groups] : groups;
    for (const g of [...shown].reverse().filter((g) => g.onPlan)) {
      const sel = g === selected;
      if (!g.evidence && !sel) continue; // too few frames: this line says nothing
      const coords = { x1: toPx(g.dev.x, 'x'), y1: toPx(g.dev.y, 'y'), x2: lx, y2: ly };
      lines.push(el('svg:line', {
        ...coords,
        class: 'link-line' + (g.moving ? '' : ' quiet') + (g.sparse ? ' sparse' : '') + (sel ? ' sel' : ''),
        stroke: g.moving ? 'var(--motion)' : null,
        'stroke-width': ((sel ? 4 : 2) + (g.moving ? g.level * 8 : 0)) / z,
        'stroke-opacity': g.moving ? 0.45 + 0.55 * g.level : null,
      }));
      const hit = el('svg:line', { ...coords, class: 'link-hit' }, el('svg:title', { text: g.name }));
      hit.addEventListener('click', () => selectGroup(g.key));
      lines.push(hit);
    }
  }
  $('live-links').replaceChildren(...lines);

  const heard = new Set(groups.map((g) => g.dev?.id).filter(Boolean));
  const devices = state.plan.devices.filter((d) => placed(d) && d.kind !== 'mobile');
  devices.sort((a, b) => isListener(a) - isListener(b));
  $('live-pins').replaceChildren(...devices.map((d) => {
    const cx = toPx(d.x, 'x');
    const cy = toPx(d.y, 'y');
    const sel = selected?.dev === d;
    const g = el('svg:g', { class: 'live-pin' + (heard.has(d.id) || isListener(d) ? '' : ' idle') + (sel ? ' sel' : '') },
      el('svg:title', { text: d.name }),
      deviceMark(d, cx, cy, (isListener(d) ? 12 : 8) / z),
      sel || isListener(d) ? el('svg:text', { class: 'lab', x: cx + 18 / z, y: cy + 6 / z, text: d.name }) : null);
    if (!isListener(d)) g.addEventListener('click', () => selectGroup(d.id));
    return g;
  }));
}

/** Polyline point lists for a trend, split where the link was silent. */
function trendSegments(trend, width, height) {
  const top = MOTION_FULL * 1.2;
  const slots = live.data?.trend_len ?? trend.length;
  const step = width / Math.max(1, slots - 1);
  const offset = slots - trend.length;
  const segments = [];
  let current = [];
  trend.forEach((v, i) => {
    if (v === null) { if (current.length) segments.push(current); current = []; return; }
    const x = (offset + i) * step;
    const y = height - Math.min(v, top) / top * height;
    current.push(`${x.toFixed(1)},${y.toFixed(1)}`);
  });
  if (current.length) segments.push(current);
  return segments.map((pts) => pts.join(' '));
}

function setPolylines(svg, segments, className) {
  svg.querySelectorAll('polyline').forEach((n) => n.remove());
  svg.append(...segments.map((points) => el('svg:polyline', { points, class: className })));
}

// Columns of the live table: key, header text, how to read the value to sort by.
const COLUMNS = [
  { key: 'name', label: 'colDevice', value: (g) => g.name.toLowerCase() },
  { key: 'motion', label: 'colMotion', value: (g) => g.motion, right: true },
  { key: 'trend', label: 'colTrend' },
  { key: 'signal', label: 'colSignal', value: (g) => g.rssi, right: true },
  { key: 'fps', label: 'colFps', value: (g) => g.fps, right: true },
  { key: 'ip', label: 'colIp', value: (g) => ipNumber(g.ip), right: true },
];

/** 192.168.2.5 → a number that sorts like the address; null without one. */
function ipNumber(ip) {
  if (!ip || ip.includes(':')) return null;
  return ip.split('.').reduce((n, part) => n * 256 + Number(part), 0);
}

/** A row for a device that is not heard right now: same place in the table, no values. */
function silentRow(key, dev, mac, name, listener) {
  const onPlan = placed(dev) && placed(listener);
  return {
    key, dev, mac, name, macs: dev ? dev.macs : [mac], links: [], trend: [], stale: true, moving: false, evidence: false,
    motion: null, rssi: null, fps: null, est: null, error: null, level: 0, calibrated: false,
    threshold: motionThreshold(dev ? dev.macs : [mac]), onPlan,
    real: onPlan ? Math.hypot(dev.x - listener.x, dev.y - listener.y) : null,
    rooms: onPlan ? roomsCrossed(dev, listener) : [],
  };
}

/** The rows of the table: every device of the plan (not the listeners, not the ones still
    to install) and every unknown transmitter heard since the page opened. The ones not
    heard now stay where they are, grey. Sorted as the user chose, by name otherwise. */
function tableRows(groups) {
  const listener = listenerDevice();
  const heard = new Map(groups.map((g) => [g.key, g]));
  for (const g of groups) {
    if (g.dev) continue;
    live.unknown.delete(g.key); // re-inserted last: the oldest are forgotten first
    live.unknown.set(g.key, g.name);
  }
  for (const key of live.unknown.keys()) {
    if (live.unknown.size <= UNKNOWN_KEPT) break;
    if (!heard.has(key)) live.unknown.delete(key);
  }
  const rows = [];
  for (const d of state.plan.devices) {
    if (isListener(d) || d.kind === 'planned') continue;
    rows.push(heard.get(d.id) ?? silentRow(d.id, d, d.macs[0] ?? null, d.name, listener));
  }
  for (const [key, name] of live.unknown) rows.push(heard.get(key) ?? silentRow(key, null, key, name, listener));
  for (const g of rows) g.ip = g.dev ? deviceIp(g.dev) : state.hosts.get(g.mac)?.ip ?? null;

  const byName = (a, b) => a.name.localeCompare(b.name, state.lang);
  const column = live.sort && COLUMNS.find((c) => c.key === live.sort.key);
  if (!column) return rows.sort(byName);
  const sign = live.sort.down ? -1 : 1;
  return rows.sort((a, b) => {
    const [x, y] = [column.value(a), column.value(b)];
    if (x === null || y === null) return (x === null) - (y === null) || byName(a, b); // unknown values last
    return sign * (x < y ? -1 : x > y ? 1 : 0) || byName(a, b);
  });
}

/** Built again only when the language or the sort changes: replaced at every update, a
    click that began on one button and ended on its replacement was lost. */
function renderTableHead() {
  const builtFor = `${state.lang}|${live.sort?.key}|${live.sort?.down}`;
  if (live.headFor === builtFor) return;
  live.headFor = builtFor;
  $('link-head').replaceChildren(el('span'), ...COLUMNS.map((c) => {
    if (!c.value) return el('span', { class: 'c-' + c.key, text: t(c.label) });
    const active = live.sort?.key === c.key;
    const arrow = active ? (live.sort.down ? ' ▼' : ' ▲') : '';
    return el('button', {
      type: 'button', class: `c-${c.key}` + (c.right ? ' right' : ''), text: t(c.label) + arrow,
      'aria-sort': active ? (live.sort.down ? 'descending' : 'ascending') : null,
      onclick: () => {
        // First click: names A→Z, numbers largest first; second click reverses; third clears.
        const firstDown = c.key !== 'name' && c.key !== 'ip';
        if (!active) live.sort = { key: c.key, down: firstDown };
        else if (live.sort.down === firstDown) live.sort.down = !firstDown;
        else live.sort = null;
        remember('liveSort', live.sort ? `${live.sort.key}:${live.sort.down ? 'down' : 'up'}` : '');
        renderLiveView();
      },
    });
  }));
}

/** Updates the table in place: rows are reused, so focus and hover survive every update. */
function renderLinkList(rows, selected) {
  renderTableHead();
  const list = $('link-list');
  const seen = new Set();
  rows.forEach((g, i) => {
    let r = live.rows.get(g.key);
    if (!r) {
      r = {
        icon: el('span', { class: 'icon-slot' }),
        title: el('span', { class: 'title' }),
        mark: el('span', { class: 'chip mark', hidden: true }),
        meta: el('span', { class: 'meta' }),
        motion: el('span', { class: 'cell num c-motion' }),
        spark: el('svg:svg', { class: 'spark c-trend', viewBox: '0 0 96 24', 'aria-hidden': 'true' }),
        signal: el('span', { class: 'cell num c-signal' }),
        fps: el('span', { class: 'cell num c-fps' }),
        ip: el('span', { class: 'cell num c-ip' }),
        iconOf: null,
      };
      r.row = el('button', { type: 'button', class: 'lrow', onclick: () => selectGroup(g.key) },
        r.icon, el('span', { class: 'name' }, el('span', { class: 'title-line' }, r.title, r.mark), r.meta), r.motion, r.spark, r.signal, r.fps, r.ip);
      live.rows.set(g.key, r);
    }
    const iconOf = g.dev ? `${g.dev.kind}/${isListener(g.dev)}` : '';
    if (r.iconOf !== iconOf) { r.icon.replaceChildren(g.dev ? deviceIcon(g.dev) : el('span', { class: 'icon' })); r.iconOf = iconOf; }
    r.title.textContent = g.name;
    r.mark.hidden = !g.sparse;
    if (g.sparse) {
      r.mark.textContent = t('sparse');
      r.mark.title = t('sparseHelp', { s: Math.round(g.window) });
    }
    r.meta.textContent = g.stale ? t('notHeardNow')
      : g.onPlan ? (g.rooms.length ? t('crosses', { rooms: g.rooms.map(roomName).join(', ') }) : '') : t('notOnPlan');
    // "4,1 / 2,3": the motion now and the value above which this line counts as moving.
    r.motion.replaceChildren(g.motion === null ? '–' : fmt(g.motion), el('small', { text: ` / ${fmt(g.threshold)}` }));
    r.motion.classList.toggle('moving', g.moving);
    setPolylines(r.spark, trendSegments(g.trend, 96, 24), g.moving ? 'moving' : '');
    r.signal.textContent = g.rssi === null ? '–' : `${Math.round(g.rssi)} dBm`;
    r.fps.textContent = g.fps === null ? '–' : fmtRate(g.fps);
    r.ip.textContent = g.ip ?? '–';
    r.row.classList.toggle('sel', !!selected && g.key === selected.key);
    r.row.classList.toggle('stale', !!g.stale);
    if (list.children[i] !== r.row) list.insertBefore(r.row, list.children[i] ?? null);
    seen.add(g.key);
  });
  for (const [key, r] of live.rows) if (!seen.has(key)) { r.row.remove(); live.rows.delete(key); }
  const errors = rows.filter((g) => !g.stale && g.error !== null).map((g) => Math.abs(g.error));
  const note = rows.some((g) => g.calibrated) ? 'estimateNoteCalibrated' : 'estimateNote';
  $('estimate-note').textContent = errors.length ? t(note, { p: Math.round(median(errors)) + '%' }) : '';
}

function tile(label) {
  const value = el('span', { class: 'tile-value num' });
  const extra = el('span', { class: 'tile-extra num' });
  return { node: el('div', { class: 'tile' }, el('span', { class: 'tile-label', text: label }), value, extra), value, extra };
}

/** A chart with its axes: what the top and the bottom of the y axis are, and time on x. */
function chart(yTop, yBottom, body) {
  return el('div', { class: 'chart' },
    el('div', { class: 'y axis' }, el('span', { text: yTop }), el('span', { text: yBottom })),
    body,
    el('div', { class: 'x axis' }, el('span', { text: t('ago2min') }), el('span', { text: t('timeAxis') }), el('span', { text: t('nowShort') })));
}

/** Builds the detail card once; `renderDetail` then only changes its texts and curves. */
function buildDetail(box) {
  const TREND_W = 600;
  const TREND_H = 100;
  const d = {
    title: el('h2'),
    toggle: el('input', { type: 'checkbox', role: 'switch', checked: live.details }),
    crosses: el('p', { class: 'muted' }),
    tiles: { real: tile(t('realDist')), est: tile(t('estDist')), signal: tile(t('signal')), rate: tile(t('rate')), motion: tile(t('motionNow')) },
    // The SVG stretches to the card width, so its labels are HTML around it.
    trend: el('svg:svg', { class: 'trend', viewBox: `0 0 ${TREND_W} ${TREND_H}`, preserveAspectRatio: 'none', role: 'img', 'aria-label': t('trendTitle') },
      el('svg:line', { x1: 0, x2: TREND_W, class: 'quiet-line' })),
    quietLabel: el('span', { class: 'axis quiet-label' }),
    trendSize: [TREND_W, TREND_H],
    spectrumTitle: el('h3'),
    canvas: el('canvas', { class: 'spectrum', width: 1, height: 1 }),
    note: el('p', { class: 'muted small' }),
    rx: el('ul', { class: 'rx-list num' }),
  };
  d.toggle.addEventListener('change', () => { live.details = d.toggle.checked; renderLiveView(); });
  box.replaceChildren(el('div', { class: 'detail-parts' },
    el('div', {},
      el('div', { class: 'detail-head' }, d.title,
        el('label', { class: 'switch-row inline' }, el('span', { text: t('details') }), d.toggle)),
      d.crosses,
      el('div', { class: 'tiles' }, ...Object.values(d.tiles).map((x) => x.node)),
      d.rx),
    el('div', {},
      el('div', { class: 'chart-title' }, el('h3', { text: t('trendTitle') }), el('span', { class: 'axis', text: t('trendAxis') })),
      chart(fmt(MOTION_FULL * 1.2), '0', el('div', { class: 'trend-box' }, d.trend, d.quietLabel))),
    el('div', {},
      el('div', { class: 'chart-title' }, d.spectrumTitle,
        el('span', { class: 'axis ramp' }, t('ampLow'), el('i'), t('ampHigh'))),
      chart(t('freqLow'), t('freqHigh'), d.canvas),
      d.note)));
  return d;
}

function renderDetail(g) {
  const box = $('detail');
  if (!g) {
    // The card keeps its place in the page: an empty one says what it is for.
    if (live.detail !== null || !box.firstChild) box.replaceChildren(el('p', { class: 'placeholder', text: t('detailEmpty') }));
    live.detail = null;
    return;
  }
  const builtFor = `${g.key}|${state.lang}`;
  if (live.detail?.builtFor !== builtFor) live.detail = Object.assign(buildDetail(box), { builtFor });
  const d = live.detail;
  const listener = listenerDevice();
  const names = deviceByMac();

  d.title.textContent = `${g.name} → ${listener ? listener.name : t('listener')}`;
  const crosses = g.rooms.length ? t('crosses', { rooms: g.rooms.map(roomName).join(', ') }) : '';
  const heardHow = g.stale ? t('notHeardNow') : g.sparse ? t('sparseHelp', { s: Math.round(g.window) }) : '';
  d.crosses.textContent = [heardHow, crosses].filter(Boolean).join(' · ');
  d.tiles.real.value.textContent = g.real !== null ? `${fmt(g.real)} m` : '–';
  d.tiles.est.value.textContent = g.est !== null ? `${fmt(g.est)} m` : '–';
  d.tiles.est.extra.textContent = g.error !== null ? signed(g.error) : '';
  d.tiles.signal.value.textContent = g.rssi !== null ? `${Math.round(g.rssi)} dBm` : '–';
  d.tiles.rate.value.textContent = g.fps !== null ? fmtRate(g.fps) : '–';
  d.tiles.motion.value.textContent = g.motion === null ? '–' : fmt(g.motion);
  setPolylines(d.trend, trendSegments(g.trend, ...d.trendSize), 'trend-line');
  // The "quiet below" line sits at this transmitter's own threshold.
  const quietY = d.trendSize[1] * (1 - Math.min(1, g.threshold / (MOTION_FULL * 1.2)));
  const quietLine = d.trend.querySelector('.quiet-line');
  quietLine.setAttribute('y1', quietY);
  quietLine.setAttribute('y2', quietY);
  d.quietLabel.style.top = `${(quietY / d.trendSize[1] * 100).toFixed(1)}%`;
  d.quietLabel.textContent = t('quietLine', { v: fmt(g.threshold) });

  // Stay on the link already shown while it is still heard: two receivers with similar
  // traffic would otherwise swap places and restart the spectrogram.
  const shown = g.links.find((l) => l.key === live.spec.key) ?? g.links[0] ?? null;
  d.spectrumTitle.textContent = shown ? t('spectrumTitle', { rx: rxName(names, shown) }) : t('spectrumTitleNone');
  d.rx.hidden = !live.details;
  if (live.details) {
    d.rx.replaceChildren(el('li', { text: `MAC ${g.mac ?? '–'}` }), ...g.links.map((l) => {
      let line = t('rxLine', { rx: rxName(names, l), family: l.family, fps: fmt(l.fps), rssi: Math.round(l.rssi) });
      if (l.turbulence !== null) line += `, turb. ${fmt(l.turbulence)}%`;
      if (l.variation !== null) line += `, var. ${fmt(l.variation)}%`;
      return el('li', { text: line });
    }));
  }
  const key = shown?.key ?? null;
  if (live.spec.key !== key) live.spec = { key, next: 0, columns: [], asked: false };
  drawSpectrum();
}

/** Paints the fetched columns right-aligned: the newest quarter of a second is the last
    pixel column. Missing columns stay transparent and show the card background. */
function drawSpectrum() {
  const d = live.detail;
  if (!d) return;
  const { columns } = live.spec;
  const width = live.data?.columns_len ?? Math.max(1, columns.length);
  let height = 1;
  for (const c of columns) if (c && c.length > height) height = c.length;
  if (d.canvas.width !== width || d.canvas.height !== height) { d.canvas.width = width; d.canvas.height = height; }
  const ctx = d.canvas.getContext('2d');
  const image = ctx.createImageData(width, height);
  const low = cssRgb('--spec-low-rgb');
  const high = cssRgb('--spec-high-rgb');
  const offset = width - columns.length;
  let any = false;
  columns.forEach((column, i) => {
    if (!column) return;
    any = true;
    column.forEach((v, row) => {
      const level = Math.min(1, v / SPECTRUM_FULL);
      const at = (row * width + offset + i) * 4;
      for (let c = 0; c < 3; c++) image.data[at + c] = low[c] + (high[c] - low[c]) * level;
      image.data[at + 3] = 255;
    });
  });
  ctx.putImageData(image, 0, 0);
  d.note.textContent = !live.spec.key ? t('notHeardNow') : any || !live.spec.asked ? t('spectrumHelp') : t('spectrumNone');
}

function selectGroup(key) {
  live.sel = key;
  renderLiveView();
  pollSpectrum();
}

/* ---------- Polling ---------- */

/** Fetches only the spectrogram columns that arrived since the last call. */
async function pollSpectrum() {
  const spec = live.spec;
  if (!spec.key) return;
  try {
    const res = await fetch(`/api/spectrum/${spec.key}?after=${spec.next}`);
    if (live.spec !== spec) return; // another link was chosen meanwhile
    if (res.ok) {
      const body = await res.json();
      if (live.spec !== spec) return;
      if (body.next < spec.next) spec.columns = []; // the portal restarted
      spec.columns.push(...body.columns);
      spec.next = body.next;
      const keep = live.data?.columns_len ?? spec.columns.length;
      if (spec.columns.length > keep) spec.columns.splice(0, spec.columns.length - keep);
    }
    spec.asked = true; // from now on an empty answer means "this link sends no shape"
  } catch (_) {
    return; // network hiccup: the next poll retries
  }
  drawSpectrum();
}

async function pollLive() {
  let fresh = false;
  try {
    const answer = await api('GET', live.data ? `/api/live?since=${live.data.seq}` : '/api/live');
    if (answer.links) {
      live.data = answer;
      fresh = true;
    } else if (live.data && answer.seq === live.data.seq) {
      live.data.age_seconds = answer.age_seconds; // nothing new, only older
    } else {
      live.data = { ...answer, links: [] }; // no report since the portal started
      fresh = true;
    }
  } catch (e) {
    live.data = null;
    setStatus(e.message, true);
  }
  // Without new data only the "no data for…" message changes.
  if (fresh || !isFresh()) renderLiveView();
  if (fresh) await pollSpectrum();
}

/** Polls while the live view is on screen; a hidden tab asks for nothing. */
function updateLivePolling() {
  const wanted = state.view === 'live' && !document.hidden;
  if (wanted === live.polling) return;
  live.polling = wanted;
  clearTimeout(live.timer);
  if (!wanted) return;
  // A loop stopped while its request was under way must not go on beside the new one.
  const run = ++live.run;
  const loop = async () => {
    await pollLive();
    if (live.polling && run === live.run) live.timer = setTimeout(loop, LIVE_POLL_MS);
  };
  loop();
}

document.addEventListener('visibilitychange', updateLivePolling);

// A zoom or a pan redraws only the plan, from what the last report gave: computing the
// groups, the map, the table and the charts again at every step of a gesture made it drag.
makeZoomable($('live-plan'), () => {
  if (state.plan && live.shown) renderLivePlan(live.shown.groups, live.shown.selected, live.shown.where);
});
