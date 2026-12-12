// Vertex editor: palette, shared types and constants.
import { C as SHELL_C } from '../../ui'
import { type BrushBase, type BrushSettings } from '../vertexSculpt'

// ── Palette (shared Paintsharp theme, mapped to Vertex's legacy key names) ───────────
export const C = { ...SHELL_C, bgPanel: SHELL_C.panel, bgToolbar: SHELL_C.toolbar, selected: SHELL_C.accent + '33' }

// ── Types ─────────────────────────────────────────────────────────────────────
export type TransformMode = 'translate' | 'rotate' | 'scale'
// Blender-style interaction modes.
export type Mode = 'object' | 'edit' | 'sculpt' | 'vertex_paint' | 'weight_paint' | 'texture_paint'
export type PrimType     = 'box' | 'sphere' | 'cylinder' | 'torus' | 'cone' | 'plane' | 'icosphere' | 'capsule' | 'torusknot' | 'custom' | 'container'
// Resolved sculpt brush handed to the viewport: identity + effective settings.
export interface ActiveBrush { id: string; base: BrushBase; settings: BrushSettings }
export type SymAxes     = { x: boolean; y: boolean; z: boolean }
export type DyntopoOpts = { enabled: boolean; detail: number }
// Camera view presets (Blender numpad-style).
export type ViewKind     = 'front' | 'right' | 'top' | 'iso'
// Edit Mode selection element (Blender's vertex / edge / face select modes).
export type EditElem     = 'vertex' | 'edge' | 'face'
// Highlighted Edit-Mode selection: vertex indices (move target) + derived edges/faces (display).
export interface EditSel { v: number[]; e: number[]; f: number[] }
export const EMPTY_SEL: EditSel = { v: [], e: [], f: [] }

// Modes that paint/deform on drag (LMB) → orbit disabled, brush cursor shown.
export const PAINT_MODES: Mode[] = ['sculpt', 'vertex_paint', 'weight_paint', 'texture_paint', 'edit']

// Pleasant, bright object colours that read well on the dark viewport (#1e1e1e).
// New objects cycle through these instead of a single dull slate.
export const OBJECT_PALETTE = ['#6ea8e6', '#57c7b0', '#e6ab52', '#e0785f', '#9a86e6', '#7bc86c', '#54b8d4', '#e084ab']
export const DEFAULT_OBJECT_COLOR = '#9fbfe6'   // fallback for legacy objects with no colour
