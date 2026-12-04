'use strict';

// Listener view: the board itself. The portal asks the listener (src/listener.rs) and holds
// its token, so nothing secret passes through this page except a Wi-Fi password the user
// types to change network.

Object.assign(STRINGS.en, {
  lsNotConfigured: 'The portal was started without a listener address (--listener).',
  lsOnline: 'online', lsOffline: 'not reachable', lsSetup: 'set-up mode',
  lsUnreachable: 'The listener does not answer at {host}: {e}. If it only listens (no Wi-Fi) this is normal.',
  lsGroupState: 'State', lsGroupNetwork: 'Network', lsGroupBoard: 'Board', lsGroupMemory: 'Memory', lsGroupFirmware: 'Firmware',
  lsAddress: 'Address', lsChip: 'Chip', lsCores: '{n} core, {mhz} MHz', lsTempHot: 'high: the chip is rated to about 85 °C around it',
  lsRam: 'RAM free', lsFreeOf: 'of', lsRamUsed: '{p} in use', lsRamMin: 'Lowest RAM free since start', lsRamBlock: 'largest free block {kb}',
  lsFlash: 'Flash memory', lsFirmwareSize: 'Firmware size', lsSlotUsed: '{p} of its slot; two slots, one spare for updates', lsBuilt: 'Built on', lsIdf: 'ESP-IDF',
  lsVersion: 'Version', lsNetworkNow: 'Network', lsSignal: 'Wi-Fi signal', lsTemp: 'Chip temperature', lsCpu: 'CPU load',
  lsMem: 'Free memory', lsFps: 'Frames per second', lsUptime: 'Up for', lsReset: 'Last restart', lsReader: 'Reader connected',
  lsChannel: 'Channel', lsBackupNet: 'Backup network', lsNone: 'none', lsLost: 'records lost: {n}', lsOf: 'of {total} KB, lowest {min} KB', lsSlot: 'slot {slot}',
  yes: 'yes', no: 'no',
  lsUpdateTitle: 'Firmware update', lsUpdateText: 'Choose firmware/csi-listener/build/csi-listener.bin. The listener restarts into the new version and goes back to the old one by itself if the new one does not join the Wi-Fi.',
  lsUpdate: 'Update', lsChoose: 'Choose the firmware file first.', lsUpdating: 'Sending {kb} KB…', lsUpdated: 'Update sent: the listener is restarting.',
  lsWifiTitle: 'Wi-Fi network', lsWifiText: '2.4 GHz networks only. The backup network is tried when the main one cannot be joined. The listener restarts after saving.',
  lsWhich: 'Which network', lsMain: 'Main', lsBackup: 'Backup', lsNetwork: 'Network name', lsPassword: 'Password', lsWifiSave: 'Save and restart',
  lsWifiConfirm: 'Change the {which} network of the listener to "{ssid}"? With a wrong name or password it stays unreachable until it finds the other network or you hold its BOOT button for 3 seconds.',
  lsWifiRemove: 'Remove the backup network?', lsWifiNeedsName: 'The main network needs a name.', lsWifiSaved: 'Saved: the listener is restarting.',
  lsRestartTitle: 'Restart', lsRestart: 'Restart the listener', lsRestartConfirm: 'Restart the listener? Live data stops for about ten seconds.', lsRestarted: 'Restarting…',
});
Object.assign(STRINGS.it, {
  lsNotConfigured: 'Il portale è stato avviato senza l\'indirizzo dell\'ascoltatore (--listener).',
  lsOnline: 'in rete', lsOffline: 'non raggiungibile', lsSetup: 'in configurazione',
  lsUnreachable: 'L\'ascoltatore non risponde a {host}: {e}. Se è in solo ascolto (senza Wi-Fi) è normale.',
  lsGroupState: 'Stato', lsGroupNetwork: 'Rete', lsGroupBoard: 'Scheda', lsGroupMemory: 'Memoria', lsGroupFirmware: 'Firmware',
  lsAddress: 'Indirizzo', lsChip: 'Chip', lsCores: '{n} core, {mhz} MHz', lsTempHot: 'alta: il chip regge circa 85 °C intorno a sé',
  lsRam: 'RAM libera', lsFreeOf: 'su', lsRamUsed: 'in uso il {p}', lsRamMin: 'RAM libera minima dall\'avvio', lsRamBlock: 'blocco libero più grande {kb}',
  lsFlash: 'Memoria flash', lsFirmwareSize: 'Dimensione del firmware', lsSlotUsed: '{p} del suo slot; due slot, uno di scorta per gli aggiornamenti', lsBuilt: 'Compilato il', lsIdf: 'ESP-IDF',
  lsVersion: 'Versione', lsNetworkNow: 'Rete', lsSignal: 'Segnale Wi-Fi', lsTemp: 'Temperatura del chip', lsCpu: 'Carico CPU',
  lsMem: 'Memoria libera', lsFps: 'Frame al secondo', lsUptime: 'Acceso da', lsReset: 'Ultimo riavvio', lsReader: 'Lettore collegato',
  lsChannel: 'Canale', lsBackupNet: 'Rete di riserva', lsNone: 'nessuna', lsLost: 'record persi: {n}', lsOf: 'su {total} KB, minimo {min} KB', lsSlot: 'slot {slot}',
  yes: 'sì', no: 'no',
  lsUpdateTitle: 'Aggiornamento del firmware', lsUpdateText: 'Scegli firmware/csi-listener/build/csi-listener.bin. L\'ascoltatore si riavvia nella nuova versione e torna da solo alla precedente se la nuova non si collega al Wi-Fi.',
  lsUpdate: 'Aggiorna', lsChoose: 'Scegli prima il file del firmware.', lsUpdating: 'Invio di {kb} KB…', lsUpdated: 'Aggiornamento inviato: l\'ascoltatore si sta riavviando.',
  lsWifiTitle: 'Rete Wi-Fi', lsWifiText: 'Solo reti a 2,4 GHz. La rete di riserva viene provata quando la principale non si trova. Dopo il salvataggio l\'ascoltatore si riavvia.',
  lsWhich: 'Quale rete', lsMain: 'Principale', lsBackup: 'Di riserva', lsNetwork: 'Nome della rete', lsPassword: 'Password', lsWifiSave: 'Salva e riavvia',
  lsWifiConfirm: 'Cambiare la rete {which} dell\'ascoltatore in "{ssid}"? Con nome o password sbagliati resta irraggiungibile finché non trova l\'altra rete o non tieni premuto il suo tasto BOOT per 3 secondi.',
  lsWifiRemove: 'Togliere la rete di riserva?', lsWifiNeedsName: 'La rete principale deve avere un nome.', lsWifiSaved: 'Salvato: l\'ascoltatore si sta riavviando.',
  lsRestartTitle: 'Riavvio', lsRestart: 'Riavvia l\'ascoltatore', lsRestartConfirm: 'Riavviare l\'ascoltatore? I dati dal vivo si fermano per una decina di secondi.', lsRestarted: 'Riavvio in corso…',
});

const LISTENER_POLL_MS = 2000;
// The ESP32-C6 is rated to 85 °C around it; the chip itself runs hotter than the air.
const TEMPERATURE_WARN_C = 80;

// The firmware names the reason of its last restart in English.
const RESET_REASONS_IT = {
  'power on': 'accensione', 'restart requested': 'riavvio richiesto', crash: 'errore del firmware',
  watchdog: 'blocco (watchdog)', 'power dip': 'calo di tensione', USB: 'USB', 'reset pin': 'tasto di reset', other: 'altro',
};

const listenerView = { data: null, timer: null, polling: false, run: 0 };

function upFor(seconds) {
  if (seconds < 120) return `${seconds} s`;
  if (seconds < 7200) return `${Math.round(seconds / 60)} min`;
  if (seconds < 172800) return `${Math.round(seconds / 3600)} h`;
  return `${Math.round(seconds / 86400)} d`;
}

/** One subject: a title and its label / value rows. A row is [label, value, note, warn]. */
function infoGroup(title, rows) {
  const list = el('dl');
  for (const [label, value, note, warn] of rows) {
    list.append(el('dt', { text: label }),
      el('dd', { class: warn ? 'warn' : null }, value, note ? el('small', { text: note }) : null));
  }
  return el('section', { class: 'info-group' }, el('h3', { text: title }), list);
}

const kb = (bytes) => `${Math.round(bytes / 1024)} KB`;
const mb = (bytes) => `${fmt(bytes / 1048576)} MB`;
const percent = (part, whole) => `${Math.round(part / whole * 100)}%`;

function renderListener() {
  const d = listenerView.data;
  const s = d?.status;
  $('listener-title').textContent = d?.host ?? t('listener');
  const chip = $('listener-state');
  chip.className = 'chip' + (s ? ' ok' : d ? ' bad' : '');
  chip.textContent = !d ? '' : s ? t(s.setup ? 'lsSetup' : 'lsOnline') : t('lsOffline');
  $('listener-note').textContent = !d ? '' : !d.configured ? t('lsNotConfigured') : s ? '' : t('lsUnreachable', { host: d.host, e: d.error });
  $('listener-actions').hidden = !s;
  if (!s) { $('listener-groups').replaceChildren(); return; }
  const reason = state.lang === 'it' ? RESET_REASONS_IT[s.reset_reason] ?? s.reset_reason : s.reset_reason;
  const hot = s.temperature_c !== null && s.temperature_c >= TEMPERATURE_WARN_C;
  // Fields added by later firmware versions are shown only when the listener sends them.
  const has = (key) => s[key] !== undefined;
  $('listener-groups').replaceChildren(
    infoGroup(t('lsGroupState'), [
      [t('lsUptime'), upFor(s.uptime_s)],
      [t('lsReset'), reason],
      [t('lsFps'), String(s.frames_per_second)],
      [t('lsReader'), s.client ? t('yes') : t('no'), s.dropped ? t('lsLost', { n: s.dropped }) : null],
    ]),
    infoGroup(t('lsGroupNetwork'), [
      [t('lsNetworkNow'), s.ssid || t('lsNone')],
      [t('lsAddress'), s.ip || '–', has('mac') ? `MAC ${s.mac}` : null],
      [t('lsSignal'), s.rssi ? `${s.rssi} dBm` : '–'],
      [t('lsChannel'), String(s.channel)],
      [t('lsBackupNet'), s.backup || t('lsNone')],
    ]),
    infoGroup(t('lsGroupBoard'), [
      ...(has('chip') ? [[t('lsChip'), s.chip, t('lsCores', { n: s.cores, mhz: s.cpu_mhz })]] : []),
      [t('lsTemp'), s.temperature_c === null ? '–' : `${fmt(s.temperature_c)} °C`, hot ? t('lsTempHot') : null, hot],
      [t('lsCpu'), `${s.cpu_percent}%`],
    ]),
    infoGroup(t('lsGroupMemory'), [
      [t('lsRam'), `${kb(s.free_heap)} ${t('lsFreeOf')} ${kb(s.heap_total)}`, t('lsRamUsed', { p: percent(s.heap_total - s.free_heap, s.heap_total) })],
      [t('lsRamMin'), kb(s.heap_min), has('heap_largest') ? t('lsRamBlock', { kb: kb(s.heap_largest) }) : null],
      ...(has('flash_bytes') ? [
        [t('lsFlash'), mb(s.flash_bytes)],
        [t('lsFirmwareSize'), `${mb(s.app_bytes)} ${t('lsFreeOf')} ${mb(s.slot_bytes)}`, t('lsSlotUsed', { p: percent(s.app_bytes, s.slot_bytes) })],
      ] : []),
    ]),
    infoGroup(t('lsGroupFirmware'), [
      [t('lsVersion'), s.version, t('lsSlot', { slot: s.slot })],
      ...(has('built') ? [[t('lsBuilt'), s.built], [t('lsIdf'), s.idf]] : []),
    ]));
}

async function pollListener() {
  try {
    listenerView.data = await api('GET', '/api/listener');
  } catch (e) {
    listenerView.data = { configured: true, host: '', error: e.message };
  }
  renderListener();
}

function updateListenerPolling() {
  const wanted = state.view === 'listener' && !document.hidden;
  if (wanted === listenerView.polling) return;
  listenerView.polling = wanted;
  clearTimeout(listenerView.timer);
  if (!wanted) return;
  // A loop stopped while its request was under way must not go on beside the new one.
  const run = ++listenerView.run;
  const loop = async () => {
    await pollListener();
    if (listenerView.polling && run === listenerView.run) listenerView.timer = setTimeout(loop, LISTENER_POLL_MS);
  };
  loop();
}

async function listenerAction(path, options, doneText) {
  try {
    const res = await fetch(path, options);
    const body = await res.json().catch(() => ({}));
    if (!res.ok) throw new Error(body.error || res.statusText);
    setStatus(doneText);
  } catch (e) {
    setStatus(e.message, true);
  }
}

$('listener-update').addEventListener('click', async () => {
  const file = $('listener-image').files[0];
  if (!file) { setStatus(t('lsChoose'), true); return; }
  setStatus(t('lsUpdating', { kb: Math.round(file.size / 1024) }));
  await listenerAction('/api/listener/firmware',
    { method: 'POST', headers: { 'Content-Type': 'application/octet-stream' }, body: file }, t('lsUpdated'));
});

$('listener-wifi').addEventListener('submit', async (e) => {
  e.preventDefault();
  const form = e.target;
  const backup = form.slot.value === 'backup';
  const ssid = form.ssid.value.trim();
  if (!ssid && !backup) { setStatus(t('lsWifiNeedsName'), true); return; }
  const question = ssid ? t('lsWifiConfirm', { which: t(backup ? 'lsBackup' : 'lsMain').toLowerCase(), ssid }) : t('lsWifiRemove');
  if (!confirm(question)) return;
  await listenerAction('/api/listener/wifi', {
    method: 'POST', headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ backup, ssid, password: form.password.value }),
  }, t('lsWifiSaved'));
  form.password.value = '';
});

$('listener-reboot').addEventListener('click', async () => {
  if (!confirm(t('lsRestartConfirm'))) return;
  await listenerAction('/api/listener/reboot',
    { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}' }, t('lsRestarted'));
});

document.addEventListener('visibilitychange', updateListenerPolling);
