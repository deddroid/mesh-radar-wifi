'use strict';

// Calibration: recorded by the portal (src/calib.rs), started from the Set up view, used by
// the live view. This file holds its state, the helpers both views share and the panel.

Object.assign(STRINGS.en, {
  tabCalib: 'Calibrate',
  calIntro: 'Two recordings teach the portal what "quiet" looks like in this house and how each room looks when someone walks in it. The listener must be connected.',
  calQuietTitle: '1. Quiet house', calQuietText: 'Nobody moving for one minute: stand still or step out. Sets the motion threshold of each line and the distance model.',
  calQuietStart: 'Start (60 s)', calQuietRedo: 'Redo (60 s)',
  calQuietDone: 'Done on {date}: {n} lines measured.', calQuietNone: 'Not done yet.',
  calRoomsTitle: '2. Walk in each room', calRoomsText: 'Start a room, then walk around inside it for 30 seconds, phone in hand. Do the quiet house first. If the phone is on the 2.4 GHz network its signal is recorded too, and later tells which room it is in.',
  calRoomStart: 'Start (30 s)', calRoomRedo: 'Redo',
  calRoomDone: '{date}: {n} lines react.', calRoomBlind: '{date}: no line reacts, the listener does not see motion here.', calRoomNone: 'not done', calRoomStale: '{date}: made with the listener elsewhere, redo it.',
  calQuietStale: 'Done on {date} with the listener in another position: it is not used any more. Redo it.',
  calibStale: 'The calibration was made with the listener in another position and is not used: redo it in Set up → Calibrate. Until then the thresholds are generic.',
  calibMissing: 'No calibration for this listener position: thresholds are generic and motion may be missed. Record the quiet house in Set up → Calibrate.', calRoomCarried: '{name} at {signal} dBm.',
  calRecQuiet: 'Quiet house: nobody move', calRecRoom: 'Walk around in {room}', calRemaining: '{s} s left', calCancel: 'Cancel',
  calSaved: 'Calibration saved', calFailed: 'Nothing saved: {e}',
  calStimTitle: 'Make quiet devices transmit', calStimText: 'csi-view sends one tiny packet five times a second to each placed device, so plugs that rarely talk become usable lines. A little extra Wi-Fi traffic on the IoT network.',
  calClear: 'Delete calibration', calClearConfirm: 'Delete the quiet-house recording and all room walks?',
});
Object.assign(STRINGS.it, {
  tabCalib: 'Taratura',
  calIntro: 'Due registrazioni insegnano al portale com\'è la casa quando è ferma e come appare ogni stanza quando qualcuno ci cammina. L\'ascoltatore deve essere collegato.',
  calQuietTitle: '1. Casa ferma', calQuietText: 'Nessuno si muove per un minuto: resta fermo oppure esci. Fissa la soglia di movimento di ogni linea e il modello della distanza.',
  calQuietStart: 'Avvia (60 s)', calQuietRedo: 'Rifai (60 s)',
  calQuietDone: 'Fatta il {date}: {n} linee misurate.', calQuietNone: 'Non ancora fatta.',
  calRoomsTitle: '2. Camminata per stanza', calRoomsText: 'Avvia una stanza, poi cammina lì dentro per 30 secondi con il telefono in mano. Fai prima la casa ferma. Se il telefono è sulla rete a 2,4 GHz viene registrato anche il suo segnale, che poi indica in quale stanza si trova.',
  calRoomStart: 'Avvia (30 s)', calRoomRedo: 'Rifai',
  calRoomDone: '{date}: reagiscono {n} linee.', calRoomBlind: '{date}: nessuna linea reagisce, da qui l\'ascoltatore non vede il movimento.', calRoomNone: 'da fare', calRoomStale: '{date}: fatta con l\'ascoltatore altrove, da rifare.',
  calQuietStale: 'Fatta il {date} con l\'ascoltatore in un\'altra posizione: non viene più usata. Rifalla.',
  calibStale: 'La taratura è stata fatta con l\'ascoltatore in un\'altra posizione e non viene usata: rifalla in Configura → Taratura. Intanto le soglie sono generiche.',
  calibMissing: 'Nessuna taratura per questa posizione dell\'ascoltatore: le soglie sono generiche e il movimento può sfuggire. Registra la casa ferma in Configura → Taratura.', calRoomCarried: '{name} a {signal} dBm.',
  calRecQuiet: 'Casa ferma: nessuno si muova', calRecRoom: 'Cammina in {room}', calRemaining: 'ancora {s} s', calCancel: 'Annulla',
  calSaved: 'Taratura salvata', calFailed: 'Niente di salvato: {e}',
  calStimTitle: 'Fai trasmettere i dispositivi silenziosi', calStimText: 'csi-view manda un pacchetto minuscolo cinque volte al secondo a ogni dispositivo posizionato, così le prese che parlano poco diventano linee utili. Un po\' di traffico Wi-Fi in più sulla rete IoT.',
  calClear: 'Cancella taratura', calClearConfirm: 'Cancellare la registrazione a casa ferma e tutte le camminate?',
});

// Motion measure (turbulence std, %) without calibration: about 4 with nobody moving,
// 13 with a person walking across the line.
const MOTION_QUIET = 6;
const MOTION_FULL = 15;
// With a quiet-house recording a line moves above mean + this many standard deviations,
// and never less than this much above its mean.
const QUIET_SIGMAS = 3;
const QUIET_MARGIN = 1.5;
// A line counted as moving stays so until it is this far below its threshold: a value
// sitting right at the threshold would otherwise flip twenty times a minute.
const MOTION_RELEASE = 0.5;
const CALIB_POLL_MS = 500;

// A recording made with the listener more than this far (metres, on the plan) from where
// it is now describes other lines and is not used.
const LISTENER_MOVED_M = 0.5;

const calib = { data: null, timer: null, wasRecording: false };

function listenerSpot() {
  const d = state.plan.devices.find((x) => x.id.startsWith('listener') && x.x !== null);
  return d ? [d.x, d.y] : null;
}

function sameSpot(at) {
  const now = listenerSpot();
  return !!now && Math.hypot(now[0] - at[0], now[1] - at[1]) <= LISTENER_MOVED_M;
}

/** The quiet-house recording, if it was made with the listener where it is now. */
function validQuiet() {
  const quiet = calib.data?.quiet;
  if (!quiet) return null;
  if (quiet.listener_at) return sameSpot(quiet.listener_at) ? quiet : null;
  // Recordings older than `listener_at`: compare the distances saved then with the plan.
  const spot = listenerSpot();
  if (!spot) return null;
  const shifts = [];
  for (const d of state.plan.devices) {
    if (d.x === null) continue;
    for (const mac of d.macs) {
      const was = quiet.links[mac]?.distance;
      if (was) shifts.push(Math.abs(Math.hypot(d.x - spot[0], d.y - spot[1]) - was));
    }
  }
  shifts.sort((a, b) => a - b);
  return !shifts.length || shifts[shifts.length >> 1] <= LISTENER_MOVED_M ? quiet : null;
}

/** Whether a room walk was made with the listener where it is now. */
function printValid(print) {
  if (print.listener_at) return sameSpot(print.listener_at);
  // Older walks carry no position: they belong to the quiet recording they followed.
  const quiet = validQuiet();
  return !!quiet && !quiet.listener_at && print.taken_at >= quiet.taken_at - 3600;
}

/** Room walks still usable, by room id. */
function validPrints() {
  return Object.fromEntries(Object.entries(calib.data?.rooms ?? {}).filter(([, p]) => printValid(p)));
}

/** True when something was recorded with the listener somewhere else. */
function calibrationStale() {
  const c = calib.data;
  if (!c) return false;
  return (!!c.quiet && !validQuiet()) || Object.values(c.rooms).some((p) => !printValid(p));
}

/** Motion value above which a line counts as moving: the highest among `macs`. */
function motionThreshold(macs) {
  const links = validQuiet()?.links;
  let threshold = null;
  for (const mac of macs) {
    const s = links?.[mac];
    if (s) threshold = Math.max(threshold ?? 0, s.level + Math.max(QUIET_SIGMAS * s.spread, QUIET_MARGIN));
  }
  return threshold ?? MOTION_QUIET;
}

/** 0 at the threshold, 1 a full "person walking" step above it. */
function motionLevel(motion, threshold) {
  return Math.min(1, Math.max(0, ((motion ?? 0) - threshold) / (MOTION_FULL - MOTION_QUIET)));
}

function formatDate(unixSeconds) {
  return new Date(unixSeconds * 1000).toLocaleString(state.lang === 'it' ? 'it-IT' : 'en-GB',
    { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
}

async function loadCalibration() {
  try {
    calib.data = await api('GET', '/api/calibration');
  } catch (e) {
    setStatus(e.message, true);
    return;
  }
  const recording = !!calib.data.recording;
  if (calib.wasRecording && !recording) {
    // A recording just ended: say how it went, and buzz the phone in the user's hand.
    if (calib.data.last_error) setStatus(t('calFailed', { e: calib.data.last_error }), true);
    else setStatus(t('calSaved'));
    navigator.vibrate?.(300);
  }
  calib.wasRecording = recording;
  clearTimeout(calib.timer);
  if (recording) calib.timer = setTimeout(loadCalibration, CALIB_POLL_MS);
  renderCalibration();
}

async function calibrationAction(method, path, body) {
  try {
    calib.data = await api(method, path, body);
    calib.wasRecording = !!calib.data.recording;
  } catch (e) {
    setStatus(e.message, true);
  }
  clearTimeout(calib.timer);
  if (calib.data?.recording) calib.timer = setTimeout(loadCalibration, CALIB_POLL_MS);
  renderCalibration();
}

/** Transmitters of a room walk that rose above their quiet threshold, by device. */
function reactingLines(print) {
  const byMac = new Map();
  for (const d of state.plan.devices) for (const m of d.macs) byMac.set(m, d);
  const reacting = new Set();
  for (const [mac, motion] of Object.entries(print.links)) {
    const dev = byMac.get(mac);
    if (dev?.kind === 'mobile') continue; // a carried phone moves its own line everywhere
    if (motion > motionThreshold([mac])) reacting.add(dev ? dev.id : mac);
  }
  return reacting.size;
}

function renderCalibration() {
  const panel = $('panel-calib');
  if (!state.plan) return;
  const c = calib.data;
  if (!c) { panel.replaceChildren(el('p', { class: 'muted', text: t('calIntro') })); return; }
  const start = (body) => calibrationAction('POST', '/api/calibration/start', body);
  const nodes = [el('p', { class: 'muted', text: t('calIntro') })];

  if (c.recording) {
    const r = c.recording;
    const room = state.plan.rooms.find((x) => x.id === r.room);
    const done = 1 - r.remaining_seconds / r.total_seconds;
    nodes.push(el('div', { class: 'recording', role: 'status' },
      el('strong', { text: r.kind === 'quiet' ? t('calRecQuiet') : t('calRecRoom', { room: room?.name || r.room }) }),
      el('span', { class: 'num', text: t('calRemaining', { s: Math.ceil(r.remaining_seconds) }) }),
      el('span', { class: 'progress' }, el('span', { style: `width:${(done * 100).toFixed(0)}%` })),
      el('button', { type: 'button', class: 'btn ghost small', text: t('calCancel'), onclick: () => calibrationAction('POST', '/api/calibration/cancel', {}) })));
  }

  const quiet = c.quiet;
  nodes.push(
    el('h3', { class: 'group-title', text: t('calQuietTitle') }),
    el('div', { class: 'cal-card' },
      el('p', { text: t('calQuietText') }),
      el('p', { class: quiet && !validQuiet() ? 'form-error' : 'muted', text: !quiet ? t('calQuietNone')
        : validQuiet() ? t('calQuietDone', { date: formatDate(quiet.taken_at), n: Object.keys(quiet.links).length })
          : t('calQuietStale', { date: formatDate(quiet.taken_at) }) }),
      c.recording ? null : el('button', { type: 'button', class: 'btn ' + (validQuiet() ? '' : 'primary'), text: quiet ? t('calQuietRedo') : t('calQuietStart'), onclick: () => start({ kind: 'quiet' }) })),
    el('h3', { class: 'group-title', text: t('calRoomsTitle') }),
    el('p', { class: 'muted', text: t('calRoomsText') }),
    el('div', { class: 'group' }, ...state.plan.rooms.map((room) => {
      const print = c.rooms[room.id];
      let meta = t('calRoomNone');
      if (print && !printValid(print)) {
        meta = t('calRoomStale', { date: formatDate(print.taken_at) });
      } else if (print) {
        const n = reactingLines(print);
        meta = t(n ? 'calRoomDone' : 'calRoomBlind', { date: formatDate(print.taken_at), n });
        // Phones carried during the walk: their signal is what locates them later.
        for (const d of state.plan.devices.filter((x) => x.kind === 'mobile')) {
          const signal = d.macs.map((m) => print.signal?.[m]).find(Boolean);
          if (signal) meta += ' ' + t('calRoomCarried', { name: d.name, signal: Math.round(signal.mean) });
        }
      }
      return el('div', { class: 'row cand' },
        el('span', { class: 'text' },
          el('span', { class: 'title', text: room.name || room.id }),
          el('span', { class: 'meta', text: meta })),
        c.recording ? null : el('span', { class: 'actions' },
          el('button', { type: 'button', class: 'btn small', text: print ? t('calRoomRedo') : t('calRoomStart'), onclick: () => start({ kind: 'room', room: room.id }) })));
    })));

  const stim = el('input', { type: 'checkbox', role: 'switch', checked: state.plan.stimulate });
  stim.addEventListener('change', async () => {
    if (!(await save('PUT', '/api/settings', { stimulate: stim.checked }))) stim.checked = state.plan.stimulate;
  });
  nodes.push(
    el('label', { class: 'switch-row cal-switch' }, el('span', { text: t('calStimTitle') }), stim),
    el('p', { class: 'muted small', text: t('calStimText') }));

  if (quiet || Object.keys(c.rooms).length) {
    nodes.push(el('button', { type: 'button', class: 'btn danger', text: t('calClear'), onclick: () => {
      if (confirm(t('calClearConfirm'))) calibrationAction('DELETE', '/api/calibration');
    } }));
  }
  panel.replaceChildren(...nodes.filter(Boolean));
}
