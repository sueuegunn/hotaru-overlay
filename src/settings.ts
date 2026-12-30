// The settings window. It keeps nothing: every control calls Rust, and Rust's
// `settings-changed` makes the page read everything again.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

import type { Stage } from "./api";
import type { HostLayout } from "./keycodes";

type Settings = {
  enabled: boolean;
  opacity: number;
  position: string;
  host_layout: HostLayout;
  debug_layer: number | null;
  layers: number;
  keyboards: { file: string; name: string; current: boolean }[];
  adding: { name: string; stage: Stage } | null;
  autostart: boolean;
};

/** Reading order. The ids are state.rs's Position. */
const POSITIONS = [
  ["top_left", "左上"],
  ["top", "上"],
  ["top_right", "右上"],
  ["left", "左"],
  ["center", "中央"],
  ["right", "右"],
  ["bottom_left", "左下"],
  ["bottom", "下"],
  ["bottom_right", "右下"],
] as const;

const el = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const keyboards = el<HTMLSelectElement>("keyboards");
const add = el<HTMLButtonElement>("add");
const adding = el<HTMLDivElement>("adding");
const start = el<HTMLButtonElement>("start");
const cancel = el<HTMLButtonElement>("cancel");
const enabled = el<HTMLInputElement>("enabled");
const opacity = el<HTMLInputElement>("opacity");
const opacityValue = el<HTMLOutputElement>("opacity-value");
const position = el<HTMLDivElement>("position");
const hostLayout = el<HTMLSelectElement>("host-layout");
const layer = el<HTMLSelectElement>("layer");
const autostart = el<HTMLInputElement>("autostart");

const ADDING: Record<Stage, string> = {
  hold: "オーバーレイの黄色のキーを、全部同時に約2秒、長押ししてください。",
  confirm:
    "オーバーレイの黄色のキーを、全部同時に約7秒、長押しして追加します。「開始」を押すと、長押しが終わるまでこのキーボードでは文字を打てません。始めたあとにやめるには、USB を抜きます。",
  unlock:
    "オーバーレイの黄色のキーを、全部同時に約7秒、長押ししてください。終わるまで、このキーボードでは文字を打てません。やめるときは USB を抜いてください。",
};

/** While the slider is held, an answer to an earlier step must not move it. */
let dragging = false;

function radio(name: string, value: string, label: string, onPick: () => void): HTMLLabelElement {
  const input = document.createElement("input");
  input.type = "radio";
  input.name = name;
  input.value = value;
  input.addEventListener("change", onPick);
  const text = document.createElement("span");
  text.textContent = label;
  const wrap = document.createElement("label");
  wrap.append(input, text);
  return wrap;
}

function check(group: HTMLElement, value: string | undefined) {
  for (const i of group.querySelectorAll("input")) i.checked = i.value === value;
}

/** Remake a control's children only when they differ, so focus stays put. */
function fill(parent: HTMLElement, key: string, make: () => Node[]) {
  if (parent.dataset.key === key) return;
  parent.dataset.key = key;
  parent.replaceChildren(...make());
}

function render(s: Settings) {
  fill(keyboards, JSON.stringify(s.keyboards.map((k) => [k.file, k.name])), () =>
    s.keyboards.length ? s.keyboards.map((k) => new Option(k.name, k.file)) : [new Option("未登録", "")],
  );
  keyboards.disabled = !s.keyboards.length;
  keyboards.value = s.keyboards.find((k) => k.current)?.file ?? "";

  adding.hidden = !s.adding;
  el("main").inert = !!s.adding;
  if (s.adding) {
    el("adding-title").textContent = `${s.adding.name} を追加`;
    el("adding-text").textContent = ADDING[s.adding.stage];
    start.hidden = s.adding.stage !== "confirm";
    cancel.hidden = s.adding.stage === "unlock";
  }

  enabled.checked = s.enabled;
  if (!dragging) {
    opacity.value = String(Math.round(s.opacity * 100));
    opacityValue.textContent = `${opacity.value}%`;
  }
  check(position, s.position);

  hostLayout.value = s.host_layout;
  fill(layer, String(s.layers), () => [
    new Option("現在のレイヤーに追従", ""),
    ...Array.from({ length: s.layers }, (_, n) => new Option(`Layer ${n} に固定`, String(n))),
  ]);
  layer.value = s.debug_layer === null ? "" : String(s.debug_layer);

  autostart.checked = s.autostart;
}

async function refresh() {
  render(await invoke<Settings>("get_settings"));
}

position.append(...POSITIONS.map(([id, label]) => radio("position", id, label, () => invoke("set_position", { position: id }))));
keyboards.addEventListener("change", () => invoke("use_keyboard", { file: keyboards.value }));
add.addEventListener("click", () => invoke("add_keyboard"));
start.addEventListener("click", () => invoke("start_unlock"));
cancel.addEventListener("click", () => invoke("cancel_add"));
// The keys to hold still type while Rust watches them; Enter or Space among
// them must not press a button.
for (const type of ["keydown", "keyup"] as const) {
  window.addEventListener(type, (e) => adding.hidden || e.preventDefault(), true);
}
enabled.addEventListener("change", () => invoke("set_enabled", { enabled: enabled.checked }));
opacity.addEventListener("input", () => {
  dragging = true;
  opacityValue.textContent = `${opacity.value}%`;
  invoke("set_opacity", { opacity: Number(opacity.value) / 100 });
});
opacity.addEventListener("change", () => {
  dragging = false;
});
hostLayout.addEventListener("change", () => invoke("set_host_layout", { hostLayout: hostLayout.value }));
layer.addEventListener("change", () => invoke("set_debug_layer", { layer: layer.value === "" ? null : Number(layer.value) }));
autostart.addEventListener("change", () => invoke("set_autostart", { on: autostart.checked }));

/** The title bar, on Windows, where the window comes without one. */
async function drawBar() {
  const win = getCurrentWindow();
  const bar = el("bar");
  bar.hidden = false;
  bar.addEventListener("mousedown", (e) => {
    if (e.button === 0 && !(e.target as Element).closest("button")) win.startDragging();
  });
  el("minimize").addEventListener("click", () => win.minimize());
  el("close").addEventListener("click", () => win.close());
  window.addEventListener("focus", () => bar.classList.remove("away"));
  window.addEventListener("blur", () => bar.classList.add("away"));
  el("title").textContent = await win.title();
}

if (navigator.userAgent.includes("Windows")) drawBar();
listen("settings-changed", refresh).then(refresh);
