'use strict';

// Rooms: the list with names, and the editor of a room's outline (corners in metres, drawn
// on the configuration plan). Loaded after app.js, which calls renderRooms, roomMarks and
// the pointer hooks below.

Object.assign(STRINGS.en, {
  roomsIntro: 'Name the rooms, change their outline or add new ones. The outlines tell which rooms a line crosses and where the motion map is drawn.',
  roomsDrawing: 'Show the scanned drawing behind the rooms',
  roomAdd: 'Add a room', roomOutline: 'Outline', roomOutlineTitle: 'Change the outline of {name}',
  roomNew: 'New room', roomEditTitle: 'Outline of {name}',
  roomId: 'Label (1–4 letters or digits)', roomName: 'Name',
  roomCorners: 'Corners',
  roomCornersHelp: 'Drag the points on the plan or type their position in metres (x to the right, y down, from the top-left corner of the plan). The + in the middle of a side adds a corner there.',
  roomSideHead: 'side to the next', roomRemoveCorner: 'Remove corner {n}', roomInsert: 'Add a corner here',
  roomClick: 'Add corners by clicking on the plan',
  roomAddCorner: 'New corner at', roomAddSide: 'New side from the last corner', roomLength: 'length, m', add: 'Add',
  dirRight: 'to the right →', dirDown: 'down ↓', dirLeft: '← to the left', dirUp: 'up ↑',
  roomFigures: 'Area {a} m², perimeter {p} m', roomNeedsThree: 'A room needs at least three corners.',
  roomIdTaken: 'Label {id} is already used by another room.', roomIdBad: 'The label must be 1–4 letters or digits.',
  roomBadNumber: 'Write a number of metres, e.g. 3.16.',
  roomDelete: 'Delete room',
  roomConfirmDelete: 'Delete room "{name}"? Its outline and the walk recorded in it are lost; the devices stay where they are.',
  roomArea: '{a} m²',
});
Object.assign(STRINGS.it, {
  roomsIntro: 'Dai un nome alle stanze, cambia il loro contorno o aggiungine di nuove. I contorni servono a dire quali stanze attraversa una linea e dove disegnare la mappa del movimento.',
  roomsDrawing: 'Mostra il disegno scansionato dietro le stanze',
  roomAdd: 'Aggiungi una stanza', roomOutline: 'Contorno', roomOutlineTitle: 'Cambia il contorno di {name}',
  roomNew: 'Nuova stanza', roomEditTitle: 'Contorno di {name}',
  roomId: 'Sigla (1–4 lettere o cifre)', roomName: 'Nome',
  roomCorners: 'Angoli',
  roomCornersHelp: 'Trascina i punti sulla pianta oppure scrivi la posizione in metri (x verso destra, y verso il basso, dall\'angolo in alto a sinistra della pianta). Il + a metà di un lato aggiunge un angolo in quel punto.',
  roomSideHead: 'lato fino al successivo', roomRemoveCorner: 'Togli l\'angolo {n}', roomInsert: 'Aggiungi un angolo qui',
  roomClick: 'Aggiungi angoli cliccando sulla pianta',
  roomAddCorner: 'Nuovo angolo in', roomAddSide: 'Nuovo lato dall\'ultimo angolo', roomLength: 'lunghezza, m', add: 'Aggiungi',
  dirRight: 'a destra →', dirDown: 'in basso ↓', dirLeft: '← a sinistra', dirUp: 'in alto ↑',
  roomFigures: 'Area {a} m², perimetro {p} m', roomNeedsThree: 'Servono almeno tre angoli.',
  roomIdTaken: 'La sigla {id} è già usata da un\'altra stanza.', roomIdBad: 'La sigla deve avere da 1 a 4 lettere o cifre.',
  roomBadNumber: 'Scrivi un numero di metri, per esempio 3,16.',
  roomDelete: 'Elimina stanza',
  roomConfirmDelete: 'Eliminare la stanza «{name}»? Si perdono il contorno e la camminata registrata lì; i dispositivi restano dove sono.',
  roomArea: '{a} m²',
});

// Limits checked by the server too (model.rs).
const ROOM_CORNERS_MAX = 40;
const PLAN_MAX_M = 50;
// A dragged corner lands on a 5 cm grid, or on the x or the y of another corner when it is
// this close on screen: walls shared by two rooms line up by themselves.
const SNAP_GRID_M = 0.05;
const SNAP_NEAR_PX = 8;
const DIRECTIONS = { dirRight: [1, 0], dirDown: [0, 1], dirLeft: [-1, 0], dirUp: [0, -1] };

/* ---------- Geometry ---------- */

const sideLength = (a, b) => Math.hypot(b[0] - a[0], b[1] - a[1]);

/** Area (shoelace) and perimeter of a closed outline, in m² and m. */
function outlineFigures(polygon) {
  let twice = 0;
  let perimeter = 0;
  polygon.forEach((a, i) => {
    const b = polygon[(i + 1) % polygon.length];
    twice += a[0] * b[1] - b[0] * a[1];
    perimeter += sideLength(a, b);
  });
  return { area: Math.abs(twice) / 2, perimeter };
}

/** Where the room's name goes: the centre of area, or the mean corner of a flat outline. */
function outlineCentre(polygon) {
  let twice = 0;
  let cx = 0;
  let cy = 0;
  polygon.forEach((a, i) => {
    const b = polygon[(i + 1) % polygon.length];
    const cross = a[0] * b[1] - b[0] * a[1];
    twice += cross;
    cx += (a[0] + b[0]) * cross;
    cy += (a[1] + b[1]) * cross;
  });
  if (Math.abs(twice) < 1e-6) {
    return [0, 1].map((axis) => polygon.reduce((sum, p) => sum + p[axis], 0) / polygon.length);
  }
  const centre = [cx / (3 * twice), cy / (3 * twice)];
  if (inPolygon(centre[0], centre[1], polygon)) return centre; // live.js
  // A bent room (an L, a U) has its centre of area outside, in the room next door: the
  // name goes in the middle of the widest stretch of the room at that height.
  const y = centre[1];
  const crossings = [];
  polygon.forEach((a, i) => {
    const b = polygon[(i + 1) % polygon.length];
    if ((a[1] > y) !== (b[1] > y)) crossings.push(a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
  });
  crossings.sort((p, q) => p - q);
  let widest = null;
  for (let i = 0; i + 1 < crossings.length; i += 2) {
    if (!widest || crossings[i + 1] - crossings[i] > widest[1] - widest[0]) widest = [crossings[i], crossings[i + 1]];
  }
  return widest ? [(widest[0] + widest[1]) / 2, y] : centre;
}

const clampM = (v) => Math.min(PLAN_MAX_M, Math.max(0, v));

/** Snaps a corner being moved or added (see SNAP_*). `skip` is its own index, if any. */
function snapCorner(x, y, skip = -1) {
  const edit = state.roomEdit;
  const others = [
    ...state.plan.rooms.filter((r) => r.id !== edit.id).flatMap((r) => r.polygon),
    ...edit.polygon.filter((_, i) => i !== skip),
  ];
  const near = SNAP_NEAR_PX / zoomOf($('plan')) / PX_PER_M;
  const snap = (v, axis) => {
    let best = null;
    for (const p of others) {
      const gap = Math.abs(p[axis] - v);
      if (gap <= near && (best === null || gap < Math.abs(best - v))) best = p[axis];
    }
    return round2(clampM(best ?? Math.round(v / SNAP_GRID_M) * SNAP_GRID_M));
  };
  return [snap(x, 0), snap(y, 1)];
}

/** "3,16" or "3.16" → 3.16; null when it is not a number. */
function metres(text) {
  const v = Number(String(text).trim().replace(',', '.'));
  return text !== '' && Number.isFinite(v) ? v : null;
}

const fmt2 = (v) => v.toLocaleString(state.lang === 'it' ? 'it-IT' : 'en-GB', { minimumFractionDigits: 2, maximumFractionDigits: 2 });

/* ---------- Marks on the plan ---------- */

const outlinePoints = (polygon) => polygon.map(([x, y]) => `${toPx(x, 'x')},${toPx(y, 'y')}`).join(' ');

/** What the configuration plan draws for the rooms: names, outlines (always without the
    scanned drawing, otherwise only while working on the rooms) and the outline being edited
    with its handles. */
function roomMarks() {
  const edit = state.roomEdit;
  const outlines = !state.plan.drawing || state.tab === 'rooms';
  // On the drawing the name sits above the room's centre (see ROOM_LABEL_DY).
  const dy = state.plan.drawing ? ROOM_LABEL_DY : 6;
  const marks = [];
  for (const r of state.plan.rooms) {
    if (r.id === edit?.id) continue;
    if (outlines && r.polygon.length) marks.push(el('svg:polygon', { class: 'room-outline', points: outlinePoints(r.polygon) }));
    marks.push(el('svg:text', { class: 'room-label', x: toPx(r.x, 'x'), y: toPx(r.y, 'y') + dy, 'text-anchor': 'middle', text: r.name ? `${r.id} ${r.name}` : r.id }));
  }
  return edit ? [...marks, ...editMarks(edit)] : marks;
}

function editMarks(edit) {
  const z = zoomOf($('plan'));
  const px = edit.polygon.map(([x, y]) => [toPx(x, 'x'), toPx(y, 'y')]);
  const n = px.length;
  const centre = [0, 1].map((axis) => px.reduce((sum, p) => sum + p[axis], 0) / Math.max(1, n));
  const marks = [];
  if (n >= 2) marks.push(el(n >= 3 ? 'svg:polygon' : 'svg:polyline', { class: 'room-edit', points: px.map((p) => p.join(',')).join(' ') }));
  // Every side shows its length (to check against the measures on a drawing) and a + that
  // splits it. An outline of two corners has one side, not two.
  for (let i = 0; i < (n >= 3 ? n : n - 1); i++) {
    const j = (i + 1) % n;
    const mx = (px[i][0] + px[j][0]) / 2;
    const my = (px[i][1] + px[j][1]) / 2;
    // The length is written beside the side, on the outside of the room.
    const along = Math.hypot(px[j][0] - px[i][0], px[j][1] - px[i][1]) || 1;
    let nx = -(px[j][1] - px[i][1]) / along;
    let ny = (px[j][0] - px[i][0]) / along;
    if ((mx - centre[0]) * nx + (my - centre[1]) * ny < 0) { nx = -nx; ny = -ny; }
    marks.push(el('svg:text', { class: 'side-length num', x: mx + nx * 26 / z, y: my + ny * 18 / z, 'text-anchor': 'middle', 'dominant-baseline': 'central',
      text: `${fmt2(sideLength(edit.polygon[i], edit.polygon[j]))} m` }));
    if (n >= ROOM_CORNERS_MAX) continue;
    const arm = 4 / z;
    const plus = el('svg:g', { class: 'corner-add', role: 'button', tabindex: 0, 'aria-label': t('roomInsert') },
      el('svg:title', { text: t('roomInsert') }),
      el('svg:circle', { cx: mx, cy: my, r: 8 / z }),
      el('svg:path', { d: `M${mx - arm} ${my}H${mx + arm}M${mx} ${my - arm}V${my + arm}` }));
    const insert = (evt) => {
      evt.stopPropagation();
      edit.polygon.splice(i + 1, 0, [0, 1].map((axis) => round2((edit.polygon[i][axis] + edit.polygon[j][axis]) / 2)));
      renderRoomEdit();
    };
    plus.addEventListener('pointerdown', (evt) => evt.stopPropagation()); // not the start of a pan
    plus.addEventListener('click', insert);
    plus.addEventListener('keydown', (evt) => { if (evt.key === 'Enter' || evt.key === ' ') { evt.preventDefault(); insert(evt); } });
    marks.push(plus);
  }
  px.forEach(([cx, cy], i) => {
    const corner = el('svg:g', { class: 'corner' },
      el('svg:circle', { class: 'hit', cx, cy, r: 20 / z }),
      el('svg:circle', { class: 'dot', cx, cy, r: 7 / z }),
      el('svg:text', { class: 'corner-n num', x: cx + 11 / z, y: cy - 9 / z, text: String(i + 1) }));
    corner.addEventListener('pointerdown', (evt) => startCornerDrag(evt, i));
    marks.push(corner);
  });
  return marks;
}

/* ---------- Dragging a corner, clicking new ones (hooks called by app.js) ---------- */

let cornerDrag = null; // index of the corner being dragged

function startCornerDrag(evt, index) {
  evt.stopPropagation(); // the plan must not start panning
  cornerDrag = index;
  $('plan').dataset.busy = '1';
  $('plan').setPointerCapture(evt.pointerId);
}

/** Pointer moved on the plan: returns whether a corner took the movement. */
function cornerDragMove(evt) {
  if (cornerDrag === null) return false;
  const p = svgPoint(evt);
  state.roomEdit.polygon[cornerDrag] = snapCorner(toM(p.x, 'x'), toM(p.y, 'y'), cornerDrag);
  renderRoomEdit();
  return true;
}

function cornerDragEnd() {
  if (cornerDrag === null) return false;
  cornerDrag = null;
  delete $('plan').dataset.busy;
  return true;
}

/** Click on the plan while corners are being added by clicking. */
function roomPlanClick(evt) {
  const edit = state.roomEdit;
  if (!edit?.click || edit.polygon.length >= ROOM_CORNERS_MAX) return false;
  const p = svgPoint(evt);
  edit.polygon.push(snapCorner(toM(p.x, 'x'), toM(p.y, 'y')));
  renderRoomEdit();
  return true;
}

/* ---------- Panel ---------- */

function renderRooms() {
  const edit = state.roomEdit;
  $('room-browse').hidden = !!edit;
  $('room-editor').hidden = !edit;
  if (edit) { renderRoomEditor(); return; }
  $('rooms-drawing').checked = state.plan.drawing;
  $('room-list').replaceChildren(...state.plan.rooms.map((r) => {
    const input = el('input', { value: r.name, maxlength: 40, placeholder: t('roomPlaceholder'), 'aria-label': `${t('roomName')} ${r.id}` });
    input.addEventListener('change', async () => {
      if (await save('PUT', `/api/rooms/${encodeURIComponent(r.id)}`, { ...r, name: input.value.trim() })) renderAll();
    });
    const label = r.name || r.id;
    return el('div', { class: 'room-row' },
      el('span', { class: 'letter', text: r.id }), input,
      el('span', { class: 'area num', text: r.polygon.length >= 3 ? t('roomArea', { a: fmt(outlineFigures(r.polygon).area) }) : '' }),
      el('button', { type: 'button', class: 'btn small', text: t('roomOutline'), title: t('roomOutlineTitle', { name: label }), onclick: () => editRoom(r) }));
  }));
}

function editRoom(room) {
  state.roomEdit = { id: room.id, name: room.name, polygon: room.polygon.map((p) => [...p]), isNew: false, click: false };
  renderRoomEdit();
}

function newRoom() {
  const used = new Set(state.plan.rooms.map((r) => r.id));
  const id = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'].find((letter) => !used.has(letter)) ?? '';
  state.roomEdit = { id, name: '', polygon: [], isNew: true, click: true };
  renderRoomEdit();
}

function closeRoomEdit() {
  state.roomEdit = null;
  cornerDrag = null;
  delete $('plan').dataset.busy;
  renderAll();
}

/** Redraws the plan and the editor after the outline changed. */
function renderRoomEdit() {
  renderPlan();
  renderRooms();
}

/** The form is rebuilt when corners are added, removed or dragged; typing a coordinate only
    refreshes the lengths, so the field being typed in keeps the focus. */
function renderRoomEditor() {
  const edit = state.roomEdit;
  const box = $('room-editor');
  const err = el('p', { class: 'form-error', role: 'alert' });
  const figures = el('p', { class: 'muted num room-figures' });
  const sideCells = [];

  const refreshFigures = () => {
    const n = edit.polygon.length;
    sideCells.forEach((cell, i) => {
      const closes = n >= 3 || i < n - 1;
      cell.textContent = closes ? `${fmt2(sideLength(edit.polygon[i], edit.polygon[(i + 1) % n]))} m` : '';
    });
    const f = n >= 3 ? outlineFigures(edit.polygon) : null;
    figures.textContent = f ? t('roomFigures', { a: fmt(f.area), p: fmt(f.perimeter) }) : t('roomNeedsThree');
    saveButton.disabled = n < 3;
  };

  const number = (value, label, onValue) => {
    const input = el('input', { class: 'num', inputmode: 'decimal', value: value === null ? '' : fmt2(value), 'aria-label': label });
    input.addEventListener('change', () => {
      const v = metres(input.value);
      input.classList.toggle('bad', v === null);
      err.textContent = v === null ? t('roomBadNumber') : '';
      if (v !== null) onValue(v, input);
    });
    return input;
  };

  const rows = edit.polygon.map((point, i) => {
    const coordinate = (axis) => number(point[axis], `${'xy'[axis]} ${i + 1}`, (v, input) => {
      edit.polygon[i][axis] = round2(clampM(v));
      input.value = fmt2(edit.polygon[i][axis]);
      renderPlan();
      refreshFigures();
    });
    const side = el('span', { class: 'side num' });
    sideCells.push(side);
    return el('div', { class: 'corner-row' },
      el('span', { class: 'n num', text: String(i + 1) }), coordinate(0), coordinate(1), side,
      el('button', { type: 'button', class: 'btn ghost small icon-btn', text: '✕', title: t('roomRemoveCorner', { n: i + 1 }), 'aria-label': t('roomRemoveCorner', { n: i + 1 }),
        onclick: () => { edit.polygon.splice(i, 1); renderRoomEdit(); } }));
  });

  // Two ways to add a corner by its measures: at a position, or at the end of a side of a
  // given length that starts from the last corner.
  const full = edit.polygon.length >= ROOM_CORNERS_MAX;
  const last = edit.polygon[edit.polygon.length - 1] ?? null;
  const atX = number(null, 'x', () => {});
  const atY = number(null, 'y', () => {});
  const addCorner = el('button', { type: 'button', class: 'btn small', text: t('add'), disabled: full, onclick: () => {
    const [x, y] = [metres(atX.value), metres(atY.value)];
    if (x === null || y === null) { err.textContent = t('roomBadNumber'); return; }
    edit.polygon.push([round2(clampM(x)), round2(clampM(y))]);
    renderRoomEdit();
  } });
  const direction = el('select', { 'aria-label': t('roomAddSide') }, ...Object.keys(DIRECTIONS).map((key) =>
    el('option', { value: key, text: t(key), selected: key === edit.direction })));
  const length = number(null, t('roomLength'), () => {});
  length.placeholder = t('roomLength');
  const addSide = el('button', { type: 'button', class: 'btn small', text: t('add'), disabled: full, onclick: () => {
    const l = metres(length.value);
    if (l === null || l <= 0) { err.textContent = t('roomBadNumber'); return; }
    const [dx, dy] = DIRECTIONS[direction.value];
    edit.direction = direction.value; // the next side usually turns from here: keep the choice visible
    edit.polygon.push([round2(clampM(last[0] + dx * l)), round2(clampM(last[1] + dy * l))]);
    renderRoomEdit();
  } });

  const id = el('input', { value: edit.id, maxlength: 4, autocapitalize: 'characters' });
  id.addEventListener('input', () => { edit.id = id.value.trim(); });
  const name = el('input', { value: edit.name, maxlength: 40, placeholder: t('roomPlaceholder') });
  name.addEventListener('input', () => { edit.name = name.value; });
  const click = el('input', { type: 'checkbox', role: 'switch', checked: edit.click });
  click.addEventListener('change', () => { edit.click = click.checked; renderPlan(); });

  const saveButton = el('button', { type: 'button', class: 'btn primary', text: t('save'), onclick: async () => {
    if (!/^[A-Za-z0-9]{1,4}$/.test(edit.id)) { err.textContent = t('roomIdBad'); return; }
    if (edit.isNew && state.plan.rooms.some((r) => r.id === edit.id)) { err.textContent = t('roomIdTaken', { id: edit.id }); return; }
    const [x, y] = outlineCentre(edit.polygon).map((v) => round2(clampM(v)));
    const room = { id: edit.id, name: edit.name.trim(), x, y, polygon: edit.polygon };
    if (await save('PUT', `/api/rooms/${encodeURIComponent(room.id)}`, room)) closeRoomEdit();
    else err.textContent = $('status').textContent;
  } });

  const title = edit.isNew ? t('roomNew') : t('roomEditTitle', { name: edit.name || edit.id });
  box.replaceChildren(
    el('div', { class: 'editor-head' }, el('h2', { text: title }),
      el('button', { type: 'button', class: 'btn ghost small', text: t('cancel'), onclick: closeRoomEdit })),
    el('div', { class: 'two' }, edit.isNew ? field(t('roomId'), id) : null, field(t('roomName'), name)),
    el('h3', { class: 'section-title', text: t('roomCorners') }),
    el('p', { class: 'muted small', text: t('roomCornersHelp') }),
    el('label', { class: 'switch-row' }, el('span', { text: t('roomClick') }), click),
    rows.length ? el('div', { class: 'corner-row head' }, el('span'), el('span', { text: 'x, m' }), el('span', { text: 'y, m' }), el('span', { text: t('roomSideHead') }), el('span')) : null,
    ...rows,
    el('div', { class: 'corner-add-row' }, el('span', { class: 'label', text: t('roomAddCorner') }), atX, atY, addCorner),
    last ? el('div', { class: 'corner-add-row' }, el('span', { class: 'label', text: t('roomAddSide') }), direction, length, addSide) : null,
    figures, err,
    el('div', { class: 'editor-actions' },
      edit.isNew ? el('span') : el('button', { type: 'button', class: 'btn danger', text: t('roomDelete'), onclick: () => deleteRoom(edit) }),
      saveButton));
  atX.placeholder = 'x';
  atY.placeholder = 'y';
  refreshFigures();
}

async function deleteRoom(edit) {
  if (!confirm(t('roomConfirmDelete', { name: edit.name || edit.id }))) return;
  if (!(await save('DELETE', `/api/rooms/${encodeURIComponent(edit.id)}`))) return;
  closeRoomEdit();
  loadCalibration(); // the walk recorded in that room went with it (calib.js)
}

$('room-add').addEventListener('click', newRoom);
$('rooms-drawing').addEventListener('change', async (evt) => {
  await save('PUT', '/api/settings', { drawing: evt.target.checked });
  renderAll();
});
