// The Rust side owns the state; the overlay page only reads it. The settings
// page has its own calls in settings.ts.
import { invoke } from "@tauri-apps/api/core";

import type { HostLayout } from "./keycodes";

export type Link =
  | { kind: "down" }
  | { kind: "up" }
  | { kind: "locked" }
  | { kind: "too_large" };

/** state.rs's Stage: watching for the hold, asking before an unlock, unlocking. */
export type Stage = "hold" | "confirm" | "unlock";

export type StatePayload = {
  enabled: boolean;
  opacity: number;
  /** Which layout the legends are read in. */
  host_layout: HostLayout;
  /** The layer on top, whose legends are drawn. */
  layer: number;
  /** Bit n = layer n is on. KC_TRNS falls through these. */
  active: number;
  debug_layer: number | null;
  link: Link;
  /** One bitmask per matrix row, bit = column. */
  pressed: number[];
  /** Encoder 0. Bit 0: turned CCW since the last ask, bit 1: CW. */
  knob: number;
  /** While a keyboard is being added: where that stands. */
  adding: Stage | null;
  /** How long its keys have been held, 0 to 1. */
  progress: number;
};

/** A KLE key in key units, turned `r` degrees clockwise about (rx, ry). */
export type Place = { x: number; y: number; w: number; h: number; r: number; rx: number; ry: number };

export type LayoutKey = Place & { row: number; col: number };

/** `dir` 0 CCW, 1 CW; null is one key drawn with both halves. */
export type Encoder = Place & { index: number; dir: 0 | 1 | null };

export type Layout = {
  name: string;
  rows: number;
  cols: number;
  bounds: { x: number; y: number; w: number; h: number };
  keys: LayoutKey[];
  encoders: Encoder[];
};

export type Keymap = {
  /** layers[l][row * cols + col] */
  layers: string[][];
  /** encoders[e][l] = [ccw, cw] */
  encoders: [string, string][][];
};

/** The shown keyboard as last read; `problem` is shown instead of the board. */
export type Files = {
  layout: Layout | null;
  keymap: Keymap | null;
  problem: string | null;
  /** [row, col] of the keys to hold to unlock. */
  hold: [number, number][];
};

export const getState = () => invoke<StatePayload>("get_state");
export const getFiles = () => invoke<Files>("get_files");
