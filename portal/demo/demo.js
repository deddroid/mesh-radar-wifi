'use strict';

// Public demo: the portal's own pages with a simulated back end instead of radar-portal.
//
// There is no listener and no house here. A person stands on the example plan and can be
// dragged around; every line "device → listener" gets a motion value from geometry alone:
// the closer the moving body is to the line, the higher the value. No walls, no weak
// devices, no noise of a real home. The pages cannot tell: they ask the same /api/ paths
// they ask radar-portal (see ../README.md), and this file answers them.
//
// Loaded before app.js, so the first request already finds the simulator.

(() => {
  const REPORT_MS = 500;        // csi-view reports twice a second
  const TREND_LEN = 240;        // reports kept per link (2 minutes), as in src/live.rs
  const COLUMNS_LEN = 480;      // spectrogram columns kept per link
  const COLUMNS_PER_REPORT = 2; // one column per quarter of a second
  const SUBCARRIERS = 56;
  // How far from a line (extra path length, metres) a body still disturbs it: the reach
  // the motion map of the page assumes (HEAT_REACH_M in live.js).
  const REACH_M = 0.4;
  // Motion measure (turbulence std, %): about 4 with nobody moving, 13 and more with a
  // person walking across the line (the experiment in the project's README).
  const QUIET = [2.6, 4.4];
  const WALKING = 16;
  const QUIET_SPREAD = 0.25;    // how much a still line wobbles
  // The measure is taken over the last 2 seconds: it follows the body with that delay.
  const WINDOW_MS = 2000;
  const FOLLOW = 0.45;          // share of the way to the new value covered at each report
  const RSSI_AT_1M = -40;
  const PATH_LOSS_EXPONENT = 3;
  const STEP_M = 0.25;          // one press of an arrow key
  const PERSON_BODY_PX = 12;    // radius of the person on screen
  const PERSON_REACH_PX = 24;   // radius of the area that takes the finger
  const REPOSITORY = 'https://github.com/deddroid/mesh-radar-wifi';

  const TEXT = {
    en: {
      demoChip: 'Simulation',
      demoText: 'Drag the person on the plan. A line reacts when a moving body is near it, by geometry alone: no walls, no weak devices, none of the noise of a real home.',
      demoMoving: 'The person is moving',
      demoPerson: 'Person: drag, or use the arrow keys',
      demoRepo: 'The project on GitHub',
      demoNoListener: 'this is a simulation, there is no listener',
      demoUnavailable: 'Not available in the demo: there is no real listener to record from.',
    },
    it: {
      demoChip: 'Simulazione',
      demoText: 'Trascina la persona sulla pianta. Una linea reagisce quando un corpo in movimento le passa vicino, solo per geometria: senza muri, dispositivi deboli o i disturbi di una casa vera.',
      demoMoving: 'La persona si muove',
      demoPerson: 'Persona: trascina, o usa i tasti freccia',
      demoRepo: 'Il progetto su GitHub',
      demoNoListener: 'questa è una simulazione, non c\'è un ascoltatore',
      demoUnavailable: 'Non disponibile nella demo: non c\'è un vero ascoltatore da cui registrare.',
    },
  };
  const say = (key) => (TEXT[document.documentElement.lang === 'it' ? 'it' : 'en'])[key];

  const sim = {
    plan: null,                  // loaded from plan.json at the first request
    person: { x: 4.5, y: 4.4 },  // metres; on the line "TV plug → listener" of the example
    moving: true,
    lastMoved: 0,                // when the person was last dragged
    seq: 0,
    reportedAt: 0,
    links: new Map(),            // key → simulated link
    quiet: null,                 // the quiet-house recording of the example house
    fit: null,                   // keeps the person at its size on screen (set by addPerson)
  };

  /* ---------- Simulation ---------- */

  /** A number in 0..1 that is always the same for the same text. */
  function steady(text, salt = 0) {
    let h = 2166136261 ^ salt;
    for (const c of text) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
    return ((h >>> 0) % 10000) / 10000;
  }

  const noise = (size) => (Math.random() - 0.5) * 2 * size;
  const distance = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);
  const isPlaced = (d) => d.x !== null && d.y !== null;
  const isListenerDevice = (d) => d.id.startsWith('listener');

  /** 1 while the body moves, fading to 0 over the measure window once it stands still. */
  function activity(now) {
    if (sim.moving) return 1;
    return Math.max(0, 1 - (now - sim.lastMoved) / WINDOW_MS);
  }

  /** How much of a moving body the line from `device` to `listener` feels: 1 on the line,
      fading with the extra length of the path that goes through the body. */
  function nearness(device, listener) {
    const extra = distance(sim.person, device) + distance(sim.person, listener) - distance(device, listener);
    return Math.exp(-Math.max(0, extra) / REACH_M);
  }

  /** The frequency response of a still channel: a few slow ripples, different per device. */
  function stillShape(mac) {
    const a = 1 + 2 * steady(mac, 1);
    const b = 3 + 3 * steady(mac, 2);
    const phase = 6.28 * steady(mac, 3);
    return Array.from({ length: SUBCARRIERS }, (_, k) => {
      const f = k / SUBCARRIERS * 6.28;
      return 100 * (1 + 0.32 * Math.sin(a * f + phase) + 0.16 * Math.sin(b * f + 2 * phase));
    });
  }

  function linkFor(device, router) {
    const tx = device.macs[0];
    const rx = device === router ? null : router?.macs[0] ?? null;
    const key = `${tx}/${rx ?? '-'}/HT`;
    let link = sim.links.get(key);
    if (!link) {
      link = {
        key, tx, rx,
        quiet: QUIET[0] + (QUIET[1] - QUIET[0]) * steady(tx),
        fps: device === router ? 40 : 5, // the router talks all the time, a plug when asked
        shape: stillShape(tx),
        turbulence: null, variation: null, rssi: 0,
        trend: [], columns: [], columnsTotal: 0,
      };
      sim.links.set(key, link);
    }
    return link;
  }

  /** The quiet-house recording a real installation makes from Set up → Calibrate: here the
      still value of every line, as if recorded when the page was opened. Moving the
      listener on the plan makes it stale, exactly as it would at home. */
  function quietRecording(plan) {
    const listener = plan.devices.find((d) => isListenerDevice(d) && isPlaced(d));
    if (!listener) return null;
    const router = plan.devices.find((d) => d.id === 'router');
    const links = {};
    for (const device of plan.devices) {
      if (isListenerDevice(device) || !isPlaced(device) || device.kind === 'mobile' || !device.macs.length) continue;
      const far = distance(device, listener);
      links[device.macs[0]] = {
        level: linkFor(device, router).quiet, spread: QUIET_SPREAD, samples: 120,
        rssi: RSSI_AT_1M - 10 * PATH_LOSS_EXPONENT * Math.log10(Math.max(0.5, far)), distance: far,
      };
    }
    return {
      taken_at: Math.floor(Date.now() / 1000), listener_at: [listener.x, listener.y], links,
      path_loss: { rssi_at_1m: RSSI_AT_1M, exponent: PATH_LOSS_EXPONENT },
    };
  }

  /** One report, as csi-view would send it: every placed device gets its line measured. */
  function report() {
    const now = Date.now();
    const plan = sim.plan;
    if (!plan) return;
    const listener = plan.devices.find((d) => isListenerDevice(d) && isPlaced(d));
    const router = plan.devices.find((d) => d.id === 'router');
    const heard = new Set();
    const lively = activity(now);
    for (const device of plan.devices) {
      if (!listener || isListenerDevice(device) || !isPlaced(device) || device.kind === 'mobile' || !device.macs.length) continue;
      const link = linkFor(device, router);
      heard.add(link.key);
      const disturbed = nearness(device, listener) * lively;
      const target = link.quiet + (WALKING - link.quiet) * disturbed + noise(0.35);
      link.turbulence = link.turbulence === null ? target : link.turbulence + FOLLOW * (target - link.turbulence);
      link.variation = 1.9 * link.turbulence + noise(0.5);
      link.rssi = RSSI_AT_1M - 10 * PATH_LOSS_EXPONENT * Math.log10(Math.max(0.5, distance(device, listener)))
        + noise(1) - 4 * disturbed * Math.random(); // a body in the way also takes some signal
      link.trend.push(Math.round(link.turbulence * 100) / 100);
      if (link.trend.length > TREND_LEN) link.trend.shift();
      for (let c = 0; c < COLUMNS_PER_REPORT; c++) {
        const t = (link.columnsTotal + c) * 0.9;
        link.columns.push(link.shape.map((v, k) => {
          const ripple = disturbed * 0.45 * Math.sin(k / SUBCARRIERS * 9 + t + 6.28 * steady(link.tx, 4));
          return Math.max(0, Math.min(255, Math.round(v * (1 + ripple) + noise(3))));
        }));
      }
      link.columnsTotal += COLUMNS_PER_REPORT;
      if (link.columns.length > COLUMNS_LEN) link.columns.splice(0, link.columns.length - COLUMNS_LEN);
    }
    // A device taken off the plan stops being heard, like one that was unplugged.
    for (const key of [...sim.links.keys()]) if (!heard.has(key)) sim.links.delete(key);
    sim.seq += 1;
    sim.reportedAt = now;
    sim.fit?.();
  }

  /* ---------- The /api/ paths the pages use ---------- */

  const original = window.fetch.bind(window);

  async function loadPlan() {
    if (!sim.plan) {
      const seed = await (await original('plan.json')).json();
      sim.plan = { stimulate: true, drawing: true, ignored_macs: [], ...seed };
      sim.quiet = quietRecording(sim.plan);
      report();
      setInterval(report, REPORT_MS);
    }
    return sim.plan;
  }

  const refused = () => [400, { error: say('demoUnavailable') }];

  function liveAnswer(since) {
    const links = since === String(sim.seq) ? undefined : [...sim.links.values()].map((l) => ({
      tx: l.tx, rx: l.rx, family: 'HT', fps: l.fps + noise(0.4), rssi: l.rssi,
      turbulence: l.turbulence, variation: l.variation, window: WINDOW_MS / 1000,
      key: l.key, trend: l.trend,
    }));
    return {
      age_seconds: sim.reportedAt ? (Date.now() - sim.reportedAt) / 1000 : null,
      seq: sim.seq, trend_len: TREND_LEN, columns_len: COLUMNS_LEN, links,
    };
  }

  function spectrumAnswer(key, after) {
    const link = sim.links.get(key);
    if (!link) return [404, { error: 'no such link' }];
    const first = link.columnsTotal - link.columns.length;
    const skip = after > link.columnsTotal ? 0 : Math.max(0, after - first);
    return [200, { next: link.columnsTotal, columns: link.columns.slice(skip) }];
  }

  /** Changes to the plan are kept in memory: they last until the page is reloaded. */
  function changePlan(method, [kind, id], body) {
    const plan = structuredClone(sim.plan);
    if (kind === 'devices' || kind === 'rooms') {
      const list = plan[kind];
      const at = list.findIndex((item) => item.id === id);
      if (method === 'DELETE') {
        if (at >= 0) list.splice(at, 1);
      } else if (at >= 0) {
        list[at] = body;
      } else {
        list.push(body);
      }
    } else if (kind === 'settings') {
      for (const key of ['stimulate', 'drawing']) if (typeof body[key] === 'boolean') plan[key] = body[key];
    } else if (kind === 'ignore') {
      plan.ignored_macs.push(body.mac);
    }
    sim.plan = plan;
    return [200, plan];
  }

  async function answer(method, path, query, body) {
    const plan = await loadPlan();
    const parts = path.split('/').slice(2).map(decodeURIComponent); // after "/api/"
    const [first, second] = parts;
    if (method === 'GET') {
      if (first === 'plan') return [200, plan];
      if (first === 'live') return [200, liveAnswer(query.get('since'))];
      if (first === 'spectrum') return spectrumAnswer(parts.slice(1).join('/'), Number(query.get('after') ?? 0));
      if (first === 'calibration') return [200, { recording: null, last_error: null, quiet: sim.quiet, rooms: {} }];
      if (first === 'hosts') {
        return [200, plan.devices.filter((d) => d.macs.length).map((d, i) => ({ mac: d.macs[0], ip: `192.168.1.${20 + i}`, name: d.short }))];
      }
      if (first === 'discover') return [200, { candidates: [], errors: [] }];
      if (first === 'listener') return [200, { configured: true, host: 'csi-listener', error: say('demoNoListener') }];
      return [404, { error: 'not found' }];
    }
    if (first === 'calibration' || first === 'listener') return refused();
    if (['devices', 'rooms', 'settings', 'ignore'].includes(first)) return changePlan(method, [first, second], body);
    return [404, { error: 'not found' }];
  }

  window.fetch = async (input, init = {}) => {
    const url = new URL(typeof input === 'string' ? input : input.url, location.href);
    if (!url.pathname.startsWith('/api/')) return original(input, init);
    let body = null;
    try { body = typeof init.body === 'string' ? JSON.parse(init.body) : null; } catch (_) { /* not JSON: no body */ }
    const [status, data] = await answer((init.method ?? 'GET').toUpperCase(), url.pathname, url.searchParams, body);
    return new Response(JSON.stringify(data), { status, headers: { 'Content-Type': 'application/json' } });
  };

  /* ---------- The person on the live plan ---------- */

  const SVG = 'http://www.w3.org/2000/svg';

  function node(tag, attrs = {}, ...children) {
    const element = tag.startsWith('svg:') ? document.createElementNS(SVG, tag.slice(4)) : document.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) element.setAttribute(name, value);
    element.append(...children);
    return element;
  }

  function addPerson() {
    // toPx, toM, pointIn, PLAN_W, PLAN_H and ORIGIN are the page's own (app.js).
    const svg = document.getElementById('live-plan');
    const person = node('svg:g', { id: 'demo-person', class: 'demo-person', tabindex: '0', role: 'img', 'data-t-title': 'demoPerson' },
      node('svg:circle', { class: 'reach' }),
      node('svg:circle', { class: 'body' }),
      node('svg:path', { class: 'figure', d: 'M0 -5.2a2.3 2.3 0 1 0 0.01 0zM-4 5.6c0-3.4 1.8-5 4-5s4 1.6 4 5z' }));
    svg.append(person);
    const limit = { x: toM(PLAN_W, 'x'), y: toM(PLAN_H, 'y') };
    const place = (x, y) => {
      sim.person = { x: Math.min(limit.x, Math.max(0, x)), y: Math.min(limit.y, Math.max(0, y)) };
      sim.lastMoved = Date.now();
      person.setAttribute('transform', `translate(${toPx(sim.person.x, 'x')} ${toPx(sim.person.y, 'y')})`);
    };
    place(sim.person.x, sim.person.y);

    // The same size on screen whatever the width of the page and the zoom of the plan: a
    // finger needs a target of 48 px, and on a phone the plan is drawn at a third of its size.
    const [reach, body, figure] = person.children;
    const fit = () => {
      const scale = svg.getScreenCTM()?.a;
      if (!scale) return; // the live view is not on screen
      reach.setAttribute('r', PERSON_REACH_PX / scale);
      body.setAttribute('r', PERSON_BODY_PX / scale);
      figure.setAttribute('transform', `scale(${PERSON_BODY_PX / 11 / scale})`);
    };
    fit();
    new ResizeObserver(fit).observe(svg);
    // A zoom changes the scale without changing the size of the plan on the page.
    new MutationObserver(fit).observe(svg, { attributes: true, attributeFilter: ['viewBox'] });
    // And at every report, for whatever the two above did not see (a view shown again).
    sim.fit = fit;

    let held = false;
    person.addEventListener('pointerdown', (evt) => {
      evt.stopPropagation(); // the plan under it would start panning
      evt.preventDefault();
      held = true;
      person.classList.add('held');
      // Captured, the person keeps receiving the movement when the pointer runs ahead of it.
      try { person.setPointerCapture(evt.pointerId); } catch (_) { /* pointer already gone */ }
    });
    person.addEventListener('pointermove', (evt) => {
      if (!held) return;
      const p = pointIn(svg, evt);
      place(toM(p.x, 'x'), toM(p.y, 'y'));
    });
    const release = () => { held = false; person.classList.remove('held'); };
    person.addEventListener('pointerup', release);
    person.addEventListener('pointercancel', release);
    person.addEventListener('click', (evt) => evt.stopPropagation());
    person.addEventListener('keydown', (evt) => {
      const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[evt.key];
      if (!step) return;
      evt.preventDefault();
      place(sim.person.x + step[0] * STEP_M, sim.person.y + step[1] * STEP_M);
    });
  }

  function addControls() {
    const moving = node('input', { type: 'checkbox', role: 'switch', id: 'demo-moving' });
    moving.checked = sim.moving;
    moving.addEventListener('change', () => { sim.moving = moving.checked; sim.lastMoved = Date.now(); });
    const bar = node('div', { class: 'demo-bar' },
      node('span', { class: 'chip demo-chip', 'data-t': 'demoChip' }),
      node('p', { class: 'demo-text', 'data-t': 'demoText' }),
      node('label', { class: 'switch-row inline' }, node('span', { 'data-t': 'demoMoving' }), moving));
    document.querySelector('#view-live .plan-bar').after(bar);
    document.querySelector('.brand').append(
      node('span', { class: 'chip demo-chip', 'data-t': 'demoChip' }),
      node('a', { class: 'demo-repo', href: REPOSITORY, 'data-t': 'demoRepo' }));
  }

  // Registered before app.js registers its own start: the texts and the controls are in
  // place when the page is drawn for the first time.
  document.addEventListener('DOMContentLoaded', () => {
    Object.assign(STRINGS.en, TEXT.en);
    Object.assign(STRINGS.it, TEXT.it);
    addControls();
    addPerson();
  });
})();
