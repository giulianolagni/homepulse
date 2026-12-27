"use strict";

// HomePulse web UI. All server strings are inserted with textContent only.

const SVG_NS = "http://www.w3.org/2000/svg";
const KEYS = { read: "homepulse.readToken", action: "homepulse.actionToken" };
const CHARTS = [
  { key: "cpu_pct", title: "CPU %", unit: "%", color: "var(--series-cpu)", max: 100 },
  { key: "ram_pct", title: "RAM %", unit: "%", color: "var(--series-ram)", max: 100 },
  { key: "temp_max_c", title: "Temperature °C", unit: " °C", color: "var(--series-temp)", max: null },
];
const SPANS = { "1h": 3600, "24h": 86400, "7d": 604800 };

const $ = (id) => document.getElementById(id);

const state = {
  snapshot: null,
  history: [],
  window: "1h",
  stream: null,
  generation: 0,
  pollTimer: null,
  pending: new Set(),
  actionsSignature: "",
};

function el(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (key === "class") node.className = value;
    else if (key === "text") node.textContent = value;
    else if (key === "onclick") node.addEventListener("click", value);
    else node.setAttribute(key, value);
  }
  node.append(...children);
  return node;
}

function svg(tag, attrs = {}) {
  const node = document.createElementNS(SVG_NS, tag);
  for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, value);
  return node;
}

const status = (level, text) => el("span", { class: `status ${level}`, text });

// ---------- tokens and requests ----------

const readToken = () =>
  localStorage.getItem(KEYS.read) || localStorage.getItem(KEYS.action) || "";
const actionToken = () => localStorage.getItem(KEYS.action) || "";

class ApiError extends Error {
  constructor(code, message) {
    super(message);
    this.code = code;
  }
}

async function api(path, { method = "GET", token = readToken(), headers = {}, body } = {}) {
  const response = await fetch(path, {
    method,
    cache: "no-store",
    headers: {
      ...(token ? { Authorization: `Bearer ${token}` } : {}),
      ...(body ? { "Content-Type": "application/json" } : {}),
      ...headers,
    },
    body: body ? JSON.stringify(body) : undefined,
  });
  const data = await response.json().catch(() => ({}));
  if (!response.ok) {
    throw new ApiError(response.status, data.error || data.message || `HTTP ${response.status}`);
  }
  return data;
}

function toast(message, level) {
  const node = el("div", { class: "toast" }, status(level, message));
  $("toasts").append(node);
  setTimeout(() => node.remove(), 6000);
}

function notice(message) {
  $("notice").textContent = message;
  $("notice").hidden = !message;
}

function connection(level, text) {
  const node = $("connection");
  node.className = `status ${level}`;
  node.textContent = text;
}

// ---------- formatting ----------

const fixed = (value) => Number(value || 0).toFixed(1);

function bitRate(bps) {
  if (bps >= 1e9) return `${(bps / 1e9).toFixed(1)} Gbit/s`;
  if (bps >= 1e6) return `${(bps / 1e6).toFixed(1)} Mbit/s`;
  if (bps >= 1e3) return `${(bps / 1e3).toFixed(1)} kbit/s`;
  return `${bps} bit/s`;
}

function duration(secs) {
  const days = Math.floor(secs / 86400);
  const hours = Math.floor((secs % 86400) / 3600);
  const minutes = Math.floor((secs % 3600) / 60);
  return days ? `${days}d ${hours}h` : `${hours}h ${minutes}m`;
}

function timeLabel(epoch, withDay) {
  const date = new Date(epoch * 1000);
  const time = date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  if (!withDay) return time;
  return `${date.toLocaleDateString([], { month: "short", day: "numeric" })} ${time}`;
}

// ---------- snapshot ----------

function card(label, value, sub) {
  return el(
    "div",
    { class: "card" },
    el("div", { class: "label", text: label }),
    el("div", { class: "value", text: value }),
    el("div", { class: "sub" }, sub),
  );
}

function renderCards(snap) {
  const { host, thermal, storage, docker, probes } = snap;
  const failing = probes.checks.filter((c) => !c.ok).length;
  const hasTailscale = probes.checks.some((c) => c.kind === "tailscale");
  const tailscale = probes.tailscale_online
    ? "Tailscale online"
    : hasTailscale ? "Tailscale offline" : "Tailscale not configured";
  const smart = !storage.smart_available
    ? "SMART unavailable"
    : storage.smart_healthy && storage.smart_reallocated_sectors === 0
      ? "SMART healthy"
      : "SMART degraded";

  $("cards").replaceChildren(
    card("CPU", `${fixed(host.cpu_pct)}%`,
      `load ${host.load_1m} / ${host.load_5m} / ${host.load_15m}`),
    card("RAM", `${fixed(host.ram_pct)}%`,
      `${host.ram_used_mb} of ${host.ram_total_mb} MB · swap ${fixed(host.swap_pct)}%`),
    card("Temperature", thermal.available ? `${fixed(thermal.max_temp_c)} °C` : "n/a",
      thermal.available
        ? thermal.sensors.map((s) => `${s.label} ${fixed(s.temp_c)}`).join(" · ")
        : "no sensors"),
    card("Disk", `${fixed(storage.max_disk_pct)}%`,
      `${storage.partitions.map((p) => `${p.mount} ${fixed(p.used_pct)}%`).join(" · ")} · ${smart}`),
    card("Network in / out", bitRate(host.net_rx_bps), `out ${bitRate(host.net_tx_bps)}`),
    card("Containers", docker.available ? `${docker.running} up` : "n/a",
      docker.available ? `${docker.stopped} stopped` : "Docker unavailable"),
    card("Probes", failing ? `${failing} failing` : `${probes.checks.length} ok`, tailscale),
    card("Uptime", duration(host.uptime_secs), `updated ${timeLabel(snap.updated_at_epoch)}`),
  );
}

function renderContainers(docker) {
  const rows = docker.containers.map((c) => {
    const name = el("td", { text: c.name });
    if (c.protected) name.append(" ", el("span", { class: "badge", text: "protected" }));
    return el(
      "tr",
      {},
      name,
      el("td", {}, status(c.state === "running" ? "good" : "warning", c.state)),
      el("td", { class: "muted", text: c.status }),
    );
  });
  const total = docker.running + docker.stopped;
  if (!docker.available || total > rows.length) {
    const text = docker.available
      ? `${total - rows.length} more not shown`
      : "Docker unavailable";
    rows.push(el("tr", {}, el("td", { colspan: "3", class: "muted", text })));
  }
  $("containers").replaceChildren(...rows);
}

function renderProbes(probes) {
  const items = probes.checks.map((c) =>
    el(
      "li",
      {},
      el("span", { class: "grow" },
        status(c.ok ? "good" : "critical", `${c.name} · ${c.ok ? "ok" : "down"}`)),
      el("span", { class: "muted", text: `${c.kind} · ${c.detail} · ${c.latency_ms} ms` }),
    ));
  if (!items.length) items.push(el("li", { class: "muted", text: "No probes configured" }));
  $("probes").replaceChildren(...items);
}

function renderActions(actions) {
  const canRun = Boolean(actionToken());
  // Rebuild only on change, so live updates do not steal keyboard focus.
  const signature = JSON.stringify([actions, canRun, [...state.pending]]);
  if (signature === state.actionsSignature) return;
  state.actionsSignature = signature;
  const items = actions.map((action) => {
    const button = el("button", { type: "button", text: "Run", onclick: () => confirmAction(action) });
    button.disabled = !canRun || state.pending.has(action.id);
    return el(
      "li",
      {},
      el("span", { class: "grow" },
        el("div", { text: action.label }),
        el("div", { class: "muted", text: `${action.kind} · ${action.target}` })),
      button,
    );
  });
  if (!canRun && actions.length) {
    items.push(el("li", { class: "muted", text: "Add an action token to run actions." }));
  }
  if (!items.length) items.push(el("li", { class: "muted", text: "No actions configured" }));
  $("actions").replaceChildren(...items);
}

function renderSnapshot(snap) {
  state.snapshot = snap;
  $("host-name").textContent = snap.host_name;
  $("mock-badge").hidden = !snap.mock_mode;
  const severity = $("severity");
  const level = snap.overall_severity === "ok" ? "good" : snap.overall_severity;
  severity.className = `status ${level}`;
  severity.textContent = snap.overall_severity;
  renderCards(snap);
  renderContainers(snap.docker);
  renderProbes(snap.probes);
  renderActions(snap.quick_actions);
}

// ---------- alerts ----------

function alertItem(alert, withSnooze) {
  const resolved = alert.state === "resolved";
  let meta = `${alert.severity} · since ${timeLabel(alert.started_at_epoch, true)}`;
  if (alert.snoozed_until_epoch) meta += ` · snoozed until ${timeLabel(alert.snoozed_until_epoch, true)}`;
  if (alert.resolved_at_epoch) meta += ` · resolved ${timeLabel(alert.resolved_at_epoch, true)}`;
  const node = el(
    "li",
    {},
    el("span", { class: "grow" },
      status(resolved ? "good" : alert.severity, alert.title),
      el("div", { text: alert.message }),
      el("div", { class: "muted", text: meta })),
  );
  if (withSnooze) {
    const buttons = ["15m", "1h", "8h"].map((length) => {
      const button = el("button", {
        type: "button",
        text: length,
        title: `Snooze for ${length}`,
        "aria-label": `Snooze ${alert.title} for ${length}`,
        onclick: () => snooze(alert.id, length),
      });
      button.disabled = !actionToken();
      return button;
    });
    node.append(el("span", { class: "buttons" }, el("span", { class: "muted", text: "Snooze" }), ...buttons));
  }
  return node;
}

async function refreshAlerts() {
  const data = await api("/api/v1/alerts");
  const active = data.active.map((a) => alertItem(a, true));
  if (!active.length) active.push(el("li", {}, status("good", "No active alerts")));
  $("active-alerts").replaceChildren(...active);
  const recent = data.recent.map((a) => alertItem(a, false));
  if (!recent.length) recent.push(el("li", { class: "muted", text: "Nothing yet" }));
  $("recent-alerts").replaceChildren(...recent);
}

async function snooze(id, length) {
  try {
    await api(`/api/v1/alerts/${encodeURIComponent(id)}/snooze`, {
      method: "POST",
      token: actionToken(),
      body: { duration: length },
    });
    toast(`Alert snoozed for ${length}`, "good");
    await refreshAlerts();
  } catch (error) {
    toast(`Snooze failed: ${error.message}`, "critical");
  }
}

// ---------- actions ----------

// crypto.randomUUID needs HTTPS; getRandomValues also works over plain HTTP.
function newNonce() {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

function confirmAction(action) {
  const dialog = $("confirm-dialog");
  $("confirm-text").textContent = `${action.label} (${action.kind}: ${action.target})?`;
  dialog.returnValue = "cancel";
  dialog.onclose = () => {
    if (dialog.returnValue === "run") runAction(action);
  };
  dialog.showModal();
}

async function runAction(action) {
  state.pending.add(action.id);
  if (state.snapshot) renderActions(state.snapshot.quick_actions);
  const nonce = newNonce();
  const send = () =>
    api(`/api/v1/actions/${encodeURIComponent(action.id)}`, {
      method: "POST",
      token: actionToken(),
      headers: { "X-Action-Nonce": nonce },
      body: { source: "web" },
    });
  try {
    let result;
    try {
      result = await send();
    } catch (error) {
      // A network failure is safe to retry: the same nonce never runs twice.
      if (error instanceof ApiError) throw error;
      result = await send();
    }
    toast(`${action.label}: ${result.message}`, result.ok ? "good" : "critical");
  } catch (error) {
    toast(`${action.label}: ${error.message}`, "critical");
  } finally {
    state.pending.delete(action.id);
    if (state.snapshot) renderActions(state.snapshot.quick_actions);
  }
}

// ---------- charts ----------

function drawChart(container, spec) {
  const points = state.history;
  const span = SPANS[state.window];
  const width = Math.max(container.clientWidth, 260);
  const height = 170;
  const pad = { left: 34, right: 10, top: 8, bottom: 20 };
  const innerW = width - pad.left - pad.right;
  const innerH = height - pad.top - pad.bottom;

  const peak = Math.max(0, ...points.map((p) => p[spec.key]));
  const yMax = spec.max || Math.max(60, Math.ceil(peak / 20) * 20);
  const end = state.snapshot ? state.snapshot.updated_at_epoch : Math.floor(Date.now() / 1000);
  const start = end - span;
  const x = (ts) => pad.left + (Math.min(Math.max(ts - start, 0), span) / span) * innerW;
  const y = (v) => pad.top + innerH - (Math.min(v, yMax) / yMax) * innerH;

  const last = points.length ? points[points.length - 1][spec.key] : null;
  const chart = svg("svg", {
    viewBox: `0 0 ${width} ${height}`,
    role: "img",
    tabindex: "0",
    "aria-label": `${spec.title}, last ${state.window}${last === null ? "" : `, latest ${fixed(last)}`}`,
  });

  for (const tick of [0, 0.25, 0.5, 0.75, 1]) {
    const value = yMax * tick;
    chart.append(svg("line", {
      class: tick === 0 ? "baseline" : "gridline",
      x1: pad.left, x2: width - pad.right, y1: y(value), y2: y(value),
    }));
    const label = svg("text", { x: pad.left - 6, y: y(value) + 4, "text-anchor": "end" });
    label.textContent = Math.round(value);
    chart.append(label);
  }
  [[start, "start"], [start + span / 2, "middle"], [end, "end"]].forEach(([ts, anchor]) => {
    const label = svg("text", { x: x(ts), y: height - 4, "text-anchor": anchor });
    label.textContent = timeLabel(ts, state.window === "7d");
    chart.append(label);
  });

  // Break the line across gaps instead of inventing data.
  const maxGap = { "1h": 150, "24h": 900, "7d": 7200 }[state.window];
  let path = "";
  points.forEach((point, i) => {
    const gap = i === 0 || point.ts_epoch - points[i - 1].ts_epoch > maxGap;
    path += `${gap ? "M" : "L"}${x(point.ts_epoch).toFixed(1)},${y(point[spec.key]).toFixed(1)}`;
    if (gap) path += "h0.1";
  });
  const line = svg("path", { class: "line", d: path });
  line.style.stroke = spec.color;
  chart.append(line);

  const crosshair = svg("line", { class: "crosshair", y1: pad.top, y2: pad.top + innerH });
  const marker = svg("circle", { class: "marker", r: 4 });
  marker.style.fill = spec.color;
  crosshair.style.display = marker.style.display = "none";
  chart.append(crosshair, marker);

  const tooltip = el("div", { class: "tooltip" });
  tooltip.hidden = true;
  let index = points.length - 1;

  const show = (i) => {
    if (!points.length) return;
    index = Math.min(Math.max(i, 0), points.length - 1);
    const point = points[index];
    const px = x(point.ts_epoch);
    crosshair.setAttribute("x1", px);
    crosshair.setAttribute("x2", px);
    marker.setAttribute("cx", px);
    marker.setAttribute("cy", y(point[spec.key]));
    crosshair.style.display = marker.style.display = "";
    tooltip.textContent = `${timeLabel(point.ts_epoch, state.window !== "1h")} · ${fixed(point[spec.key])}${spec.unit}`;
    tooltip.hidden = false;
    const scale = chart.clientWidth / width || 1;
    const left = px * scale + 8;
    tooltip.style.left = `${left + tooltip.offsetWidth > chart.clientWidth ? left - tooltip.offsetWidth - 16 : left}px`;
  };
  const hide = () => {
    crosshair.style.display = marker.style.display = "none";
    tooltip.hidden = true;
  };

  chart.addEventListener("pointermove", (event) => {
    const box = chart.getBoundingClientRect();
    const px = ((event.clientX - box.left) / box.width) * width;
    let nearest = 0;
    points.forEach((point, i) => {
      if (Math.abs(x(point.ts_epoch) - px) < Math.abs(x(points[nearest].ts_epoch) - px)) nearest = i;
    });
    show(nearest);
  });
  chart.addEventListener("pointerleave", hide);
  chart.addEventListener("focus", () => show(index));
  chart.addEventListener("blur", hide);
  chart.addEventListener("keydown", (event) => {
    if (event.key === "ArrowLeft") show(index - 1);
    else if (event.key === "ArrowRight") show(index + 1);
    else return;
    event.preventDefault();
  });

  container.append(el("h3", { text: spec.title }), chart, tooltip);
}

function renderHistory() {
  const charts = $("charts");
  // Do not rebuild under an active pointer or keyboard focus (first draw excepted).
  const inUse = charts.matches(":hover") || charts.contains(document.activeElement);
  if (charts.childElementCount && inUse) return;
  const holders = CHARTS.map(() => el("div", { class: "chart" }));
  charts.replaceChildren(...holders);
  holders.forEach((holder, i) => drawChart(holder, CHARTS[i]));

  const head = el("tr", {}, el("th", { text: "Time" }),
    ...CHARTS.map((c) => el("th", { text: c.title })));
  const rows = [...state.history].reverse().map((p) =>
    el("tr", {}, el("td", { text: timeLabel(p.ts_epoch, true) }),
      ...CHARTS.map((c) => el("td", { text: fixed(p[c.key]) }))));
  $("history-table").replaceChildren(
    el("table", {}, el("thead", {}, head), el("tbody", {}, ...rows)));
}

async function refreshHistory() {
  const requested = state.window;
  const data = await api(`/api/v1/history?window=${requested}`);
  if (requested !== state.window) return;
  state.history = data.points;
  renderHistory();
}

// ---------- live updates ----------

function handleEvent(name, data) {
  if (name === "snapshot") renderSnapshot(JSON.parse(data));
  else if (name === "alert") refreshAlerts().catch(() => {});
}

// EventSource cannot send an Authorization header, so parse the stream by hand.
async function readStream(signal, onOpen) {
  const response = await fetch("/api/v1/stream", {
    headers: { Authorization: `Bearer ${readToken()}` },
    cache: "no-store",
    signal,
  });
  if (!response.ok || !response.body) throw new ApiError(response.status, "stream refused");
  connection("good", "Live (SSE)");
  stopPolling();
  onOpen();

  const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
  let buffer = "";
  for (;;) {
    const { value, done } = await reader.read();
    if (done) return;
    buffer += value.replace(/\r/g, "");
    let boundary;
    while ((boundary = buffer.indexOf("\n\n")) >= 0) {
      const block = buffer.slice(0, boundary);
      buffer = buffer.slice(boundary + 2);
      let name = "message";
      const data = [];
      for (const line of block.split("\n")) {
        if (line.startsWith("event:")) name = line.slice(6).trim();
        else if (line.startsWith("data:")) data.push(line.slice(5).replace(/^ /, ""));
      }
      if (data.length) handleEvent(name, data.join("\n"));
    }
  }
}

async function poll() {
  try {
    renderSnapshot(await api("/api/v1/snapshot"));
    await refreshAlerts();
    connection("warning", "Polling");
  } catch (error) {
    connection("critical", "Offline");
    if (error.code === 401) unauthorized();
  }
}

function startPolling() {
  if (!state.pollTimer) {
    poll();
    state.pollTimer = setInterval(poll, 5000);
  }
}

function stopPolling() {
  clearInterval(state.pollTimer);
  state.pollTimer = null;
}

function disconnect() {
  state.generation += 1;
  if (state.stream) state.stream.abort();
  state.stream = null;
  stopPolling();
}

function unauthorized() {
  disconnect();
  connection("critical", "Unauthorized");
  notice("The token was rejected. Open Tokens to update it.");
}

async function connect() {
  disconnect();
  const generation = state.generation;
  notice("");
  if (!readToken()) {
    connection("warning", "No token");
    notice("Enter an API token to see data.");
    openTokens();
    return;
  }
  connection("warning", "Connecting");
  Promise.all([refreshAlerts(), refreshHistory()]).catch(() => {});

  let delay = 1000;
  while (generation === state.generation) {
    state.stream = new AbortController();
    try {
      await readStream(state.stream.signal, () => {
        delay = 1000;
      });
    } catch (error) {
      if (generation !== state.generation) return;
      if (error.code === 401) {
        unauthorized();
        return;
      }
      delay = Math.min(delay * 2, 30000);
    }
    if (generation !== state.generation) return;
    startPolling();
    await new Promise((resolve) => setTimeout(resolve, delay));
  }
}

// ---------- setup ----------

function openTokens() {
  const dialog = $("token-dialog");
  if (dialog.open) return;
  $("read-token").value = localStorage.getItem(KEYS.read) || "";
  $("action-token").value = actionToken();
  dialog.returnValue = "cancel";
  dialog.showModal();
}

function setup() {
  $("open-tokens").addEventListener("click", openTokens);
  $("token-dialog").addEventListener("close", () => {
    if ($("token-dialog").returnValue !== "save") return;
    for (const [key, id] of [[KEYS.read, "read-token"], [KEYS.action, "action-token"]]) {
      const value = $(id).value.trim();
      if (value) localStorage.setItem(key, value);
      else localStorage.removeItem(key);
    }
    connect();
  });
  // Not a submit button, so that Enter in a field triggers Save.
  $("cancel-tokens").addEventListener("click", () => $("token-dialog").close("cancel"));
  $("clear-tokens").addEventListener("click", () => {
    localStorage.removeItem(KEYS.read);
    localStorage.removeItem(KEYS.action);
    $("read-token").value = "";
    $("action-token").value = "";
  });
  $("mock-tokens").addEventListener("click", () => {
    $("read-token").value = "mock-read-token";
    $("action-token").value = "mock-action-token";
  });

  $("windows").addEventListener("click", (event) => {
    const button = event.target.closest("button[data-window]");
    if (!button) return;
    state.window = button.dataset.window;
    for (const other of $("windows").querySelectorAll("button")) {
      other.setAttribute("aria-pressed", String(other === button));
    }
    state.history = [];
    $("charts").replaceChildren();
    button.focus();
    refreshHistory().catch((error) => toast(`History: ${error.message}`, "critical"));
  });
  $("toggle-table").addEventListener("click", () => {
    const table = $("history-table");
    table.hidden = !table.hidden;
    $("charts").hidden = !table.hidden;
    $("toggle-table").setAttribute("aria-pressed", String(!table.hidden));
    if (table.hidden) renderHistory();
  });

  window.addEventListener("resize", renderHistory);
  setInterval(() => {
    if (readToken()) refreshHistory().catch(() => {});
  }, 30000);

  // Public endpoint: reveals whether to offer the mock token shortcut.
  api("/api/v1/health", { token: "" })
    .then((health) => {
      $("mock-tokens").hidden = !health.mock_mode;
      $("mock-badge").hidden = !health.mock_mode;
    })
    .catch(() => {});

  connect();
}

setup();
