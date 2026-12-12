import type { FontProject } from '../../api'
import type { UseMutationResult } from '@tanstack/react-query'
import type { TFunction } from 'i18next'
import type { Dispatch, SetStateAction, RefObject } from 'react'
import type { NavigateFunction } from 'react-router-dom'
import {
  MousePointer, Spline, PenTool, Square, Circle, Hand, Search, Star, Trash2, Magnet, Grid3x3,
  PaintBucket, ZoomIn, ZoomOut, FlipHorizontal, FlipVertical, X, Grid2x2, Pencil,
} from 'lucide-react'
import { ConfirmDialog } from '@ui'
import { type FontData, type FontGlyphPoint } from '../../api'
import type { FontFileFormat } from '../fontFormats'
import { EditorShell, DockArea, paintsharpMenus, type CtxItem } from '../../ui'
import { countDrawnGlyphs, type PathfinderOp } from '../fontGeometry'
import { C, Tool, CanvasState, IMPORT_ACCEPT, SECTIONS, charLabel, MetricKey, EXPORT_FORMATS } from './constants'
import { GlyphCell } from './GlyphCell'

export interface RenderFontEditorProps {
  flushSave: () => void
  navigate: NavigateFunction
  titleDraft: string
  setTitleDraft: Dispatch<SetStateAction<string>>
  commitTitle: () => void
  t: TFunction<"paintsharp", undefined>
  font: FontData
  starMut: UseMutationResult<unknown, Error, boolean, unknown>
  project: FontProject | undefined
  trashMut: UseMutationResult<unknown, Error, void, unknown>
  saveNow: () => void
  importInputRef: RefObject<HTMLInputElement | null>
  doExport: (fmt: FontFileFormat) => void
  undo: () => void
  redo: () => void
  cutSel: () => void
  copySel: () => void
  pasteSel: () => void
  duplicateSel: () => void
  selectAll: () => void
  deleteSel: () => void
  flipSel: (axis: "h" | "v") => void
  cp: number | null
  rotateSel: (dir: 1 | -1) => void
  reverseSel: () => void
  clearGlyph: () => void
  pathfinderSel: (op: PathfinderOp) => void
  simplifySel: () => void
  smoothSel: () => void
  offsetSel: (d: number) => void
  canvasRef: RefObject<HTMLCanvasElement | null>
  zoomAt: (sx: number, sy: number, factor: number) => void
  centerGlyph: (adv: number) => void
  advance: number
  showFill: boolean
  setShowFill: Dispatch<SetStateAction<boolean>>
  showGrid: boolean
  setShowGrid: Dispatch<SetStateAction<boolean>>
  snapOn: boolean
  setSnapOn: Dispatch<SetStateAction<boolean>>
  exportNote: string | null
  penPts: FontGlyphPoint[] | null
  toolHint: string
  setPenPts: Dispatch<SetStateAction<FontGlyphPoint[] | null>>
  setPenMouse: Dispatch<SetStateAction<[number, number] | null>>
  setPencilPts: Dispatch<SetStateAction<[number, number][] | null>>
  setTool: Dispatch<SetStateAction<Tool>>
  tool: Tool
  cs: CanvasState
  setView: Dispatch<SetStateAction<number | "grid">>
  view: number | "grid"
  openTabs: number[]
  onTabContextMenu: (e: React.MouseEvent, code: number) => void
  openGlyph: (code: number) => void
  closeTab: (code: number) => void
  fontPanels: { glyphs: { label: string; render: () => React.JSX.Element; }; properties: { label: string; render: () => React.JSX.Element; }; preview: { label: string; render: () => React.JSX.Element; }; kerning: { label: string; render: () => React.JSX.Element; }; }
  onGlyphCellContextMenu: (e: React.MouseEvent, code: number) => void
  cursor: "grab" | "zoom-in" | "crosshair" | "ew-resize" | "ns-resize" | "default"
  onPointerDown: (e: React.PointerEvent<HTMLCanvasElement>) => void
  onPointerMove: (e: React.PointerEvent<HTMLCanvasElement>) => void
  onPointerUp: () => void
  onDoubleClick: (e: React.MouseEvent<HTMLCanvasElement>) => void
  setHotGuide: Dispatch<SetStateAction<MetricKey | "advance" | null>>
  onCanvasContextMenu: (e: React.MouseEvent<HTMLCanvasElement>) => void
  ctxMenu: { open: (e: { preventDefault: () => void; clientX: number; clientY: number; }, items: CtxItem[]) => void; close: () => void; menu: React.JSX.Element | null; }
  onImportFile: (f: File) => void
  pendingImport: FontData | null
  applyImport: (imported: FontData) => void
  setPendingImport: Dispatch<SetStateAction<FontData | null>>
}

export function renderFontEditor(p: RenderFontEditorProps) {
  const { flushSave, navigate, titleDraft, setTitleDraft, commitTitle, t, font, starMut, project, trashMut, saveNow, importInputRef, doExport, undo, redo, cutSel, copySel, pasteSel, duplicateSel, selectAll, deleteSel, flipSel, cp, rotateSel, reverseSel, clearGlyph, pathfinderSel, simplifySel, smoothSel, offsetSel, canvasRef, zoomAt, centerGlyph, advance, showFill, setShowFill, showGrid, setShowGrid, snapOn, setSnapOn, exportNote, penPts, toolHint, setPenPts, setPenMouse, setPencilPts, setTool, tool, cs, setView, view, openTabs, onTabContextMenu, openGlyph, closeTab, fontPanels, onGlyphCellContextMenu, cursor, onPointerDown, onPointerMove, onPointerUp, onDoubleClick, setHotGuide, onCanvasContextMenu, ctxMenu, onImportFile, pendingImport, applyImport, setPendingImport } = p
return (
    <EditorShell theme={C}
      chromeless
      topbarHeight={64}
      optionsBarHeight={40}
      onBack={() => { flushSave(); navigate('/paintsharp/fonteditor') }}
      title={titleDraft}
      onTitleChange={setTitleDraft}
      onTitleCommit={commitTitle}
      titlePlaceholder={t('common_untitled', { defaultValue: 'Sans titre' })}
      subtitle="FontEditor"
      docInfo={`${font.unitsPerEm} upm · ${t('fontproj_glyph_count', { count: countDrawnGlyphs(font) })}`}
      titleActions={
        <button
          onClick={() => starMut.mutate(!project?.is_starred)}
          title={project?.is_starred ? t('fontproj_unstar') : t('fontproj_star')}
          className="p-1.5 rounded hover:bg-white/10 flex-shrink-0 transition-colors"
          style={{ color: project?.is_starred ? '#f9ab00' : C.textDim }}>
          <Star size={15} fill={project?.is_starred ? 'currentColor' : 'none'} />
        </button>
      }
      onDelete={() => trashMut.mutate()}
      deleteTitle={t('font_move_to_trash')}
      deleteConfirm={{
        title: t('font_delete_confirm_title'),
        message: t('font_delete_confirm_msg'),
        confirmLabel: t('common_delete', { defaultValue: 'Supprimer' }),
        variant: 'danger',
      }}
      menus={paintsharpMenus(t, {
        onSave: saveNow,
        onClose: () => { flushSave(); navigate('/paintsharp/fonteditor') },
        fileExtra: [
          { label: t('font_import_font'), onClick: () => importInputRef.current?.click() },
          'sep',
          ...EXPORT_FORMATS.map(fmt => ({
            label: t('font_export_fmt', { fmt: fmt.toUpperCase() }),
            onClick: () => doExport(fmt),
          })),
        ],
        onUndo: undo, onRedo: redo,
        editExtra: [
          { label: t('apex_ctx_cut'),     onClick: cutSel,   shortcut: 'Ctrl+X' },
          { label: t('font_glyph_copy'),  onClick: copySel,  shortcut: 'Ctrl+C' },
          { label: t('font_glyph_paste'), onClick: pasteSel, shortcut: 'Ctrl+V' },
          { label: t('apex_duplicate'),   onClick: duplicateSel, shortcut: 'Ctrl+D' },
          'sep',
          { label: t('font_select_all'), onClick: selectAll, shortcut: 'Ctrl+A' },
          { label: t('font_delete_selection'), onClick: deleteSel, shortcut: 'Suppr' },
        ],
        extraMenus: [{
          label: t('font_menu_glyph'),
          items: [
            { label: t('font_flip_h'), onClick: () => flipSel('h'), disabled: cp == null },
            { label: t('font_flip_v'), onClick: () => flipSel('v'), disabled: cp == null },
            { label: t('apex_rotate_cw'),  onClick: () => rotateSel(1),  disabled: cp == null },
            { label: t('apex_rotate_ccw'), onClick: () => rotateSel(-1), disabled: cp == null },
            { label: t('font_reverse_contours'), onClick: reverseSel, disabled: cp == null },
            'sep',
            { label: t('font_glyph_clear'), onClick: clearGlyph, disabled: cp == null },
          ],
        }, {
          label: t('apex_menu_path'),
          items: [
            { label: t('apex_pf_union'),     onClick: () => pathfinderSel('union'),     disabled: cp == null },
            { label: t('apex_pf_subtract'),  onClick: () => pathfinderSel('subtract'),  disabled: cp == null },
            { label: t('apex_pf_intersect'), onClick: () => pathfinderSel('intersect'), disabled: cp == null },
            { label: t('apex_pf_exclude'),   onClick: () => pathfinderSel('exclude'),   disabled: cp == null },
            'sep',
            { label: t('apex_path_simplify'), onClick: simplifySel, disabled: cp == null },
            { label: t('apex_path_smooth'),   onClick: smoothSel,   disabled: cp == null },
            'sep',
            { label: t('apex_path_offset_out'), onClick: () => offsetSel(10),  disabled: cp == null },
            { label: t('apex_path_offset_in'),  onClick: () => offsetSel(-10), disabled: cp == null },
          ],
        }],
        onZoomIn:  () => { const c = canvasRef.current; if (c) zoomAt(c.clientWidth / 2, c.clientHeight / 2, 1.25) },
        onZoomOut: () => { const c = canvasRef.current; if (c) zoomAt(c.clientWidth / 2, c.clientHeight / 2, 1 / 1.25) },
        onFit:     () => centerGlyph(advance),
        viewExtra: [
          { label: `${showFill ? '✓ ' : ''}${t('font_toggle_fill')}`, onClick: () => setShowFill(v => !v) },
          { label: `${showGrid ? '✓ ' : ''}${t('font_toggle_grid')}`, onClick: () => setShowGrid(v => !v) },
          { label: `${snapOn ? '✓ ' : ''}${t('font_snap_toggle')}`,  onClick: () => setSnapOn(v => !v) },
        ],
      })}
      topbarActions={<>
        {exportNote && <span className="text-xs max-w-72 truncate" style={{ color: C.accent }}>{exportNote}</span>}
        {penPts && <span className="text-xs" style={{ color: C.accent }}>{t('font_pen_hint')}</span>}
        <button onClick={saveNow} className="px-3 py-1 rounded text-xs" style={{ background: C.accent, color: '#fff' }}>
          {t('common_save')}
        </button>
      </>}
      optionsBar={
        <div className="flex items-center gap-2 h-full px-3 overflow-x-auto">
          <span className="text-[11px] font-medium flex-shrink-0" style={{ color: C.text }}>
            {cp != null ? `${t('font_glyph')} ${charLabel(cp)} · U+${cp.toString(16).toUpperCase().padStart(4, '0')}` : t('font_tab_overview')}
          </span>
          <div className="h-4 w-px flex-shrink-0" style={{ background: C.border }} />
          {cp != null && (
            <>
              {[
                { title: t('font_flip_h'), icon: FlipHorizontal, fn: () => flipSel('h') },
                { title: t('font_flip_v'), icon: FlipVertical,   fn: () => flipSel('v') },
                { title: t('font_delete_selection'), icon: Trash2, fn: deleteSel },
              ].map(({ title, icon: Icon, fn }) => (
                <button key={title} title={title} onClick={fn}
                  className="w-7 h-7 rounded flex items-center justify-center flex-shrink-0 hover:bg-white/10"
                  style={{ color: C.textDim }}>
                  <Icon size={14} />
                </button>
              ))}
              <div className="h-4 w-px flex-shrink-0" style={{ background: C.border }} />
              <span className="text-[11px] truncate" style={{ color: C.textDim }}>
                {toolHint}
              </span>
            </>
          )}
          {cp == null && (
            <span className="text-[11px]" style={{ color: C.textDim }}>{t('font_grid_hint')}</span>
          )}
        </div>
      }
      toolRailWidth={72}
      toolRail={<>
        <div className="grid grid-cols-2 gap-0.5">
          {([
            { id: 'select',  icon: MousePointer, label: t('font_tool_select') },
            { id: 'node',    icon: Spline,       label: t('font_tool_node') },
            { id: 'pen',     icon: PenTool,      label: t('font_tool_pen') },
            { id: 'pencil',  icon: Pencil,       label: t('apex_tool_pencil') },
            { id: 'rect',    icon: Square,       label: t('font_tool_rect') },
            { id: 'ellipse', icon: Circle,       label: t('font_tool_ellipse') },
            { id: 'zoom',    icon: Search,       label: t('font_tool_zoom') },
            { id: 'hand',    icon: Hand,         label: t('font_tool_hand') },
          ] as { id: Tool; icon: React.ComponentType<{ size?: number }>; label: string }[]).map(({ id, icon: Icon, label }) => (
            <button key={id} title={label}
              onClick={() => { if (id !== 'pen') { setPenPts(null); setPenMouse(null) } setPencilPts(null); setTool(id) }}
              className="w-8 h-8 rounded flex items-center justify-center transition-colors"
              style={{
                background: tool === id ? C.accent + '30' : 'transparent',
                color: tool === id ? C.accent : C.textDim,
              }}>
              <Icon size={16} />
            </button>
          ))}
        </div>

        <div className="h-px w-full my-1.5" style={{ background: C.border }} />
        <div className="flex flex-wrap gap-0.5">
          <button title={t('font_toggle_fill')} onClick={() => setShowFill(v => !v)}
            className="w-8 h-7 rounded flex items-center justify-center transition-colors"
            style={{ background: showFill ? C.accent + '30' : 'transparent', color: showFill ? C.accent : C.textDim }}>
            <PaintBucket size={14} />
          </button>
          <button title={t('font_snap_toggle')} onClick={() => setSnapOn(v => !v)}
            className="w-8 h-7 rounded flex items-center justify-center transition-colors"
            style={{ background: snapOn ? C.accent + '30' : 'transparent', color: snapOn ? C.accent : C.textDim }}>
            <Magnet size={14} />
          </button>
          <button title={t('font_toggle_grid')} onClick={() => setShowGrid(v => !v)}
            className="w-8 h-7 rounded flex items-center justify-center transition-colors"
            style={{ background: showGrid ? C.accent + '30' : 'transparent', color: showGrid ? C.accent : C.textDim }}>
            <Grid3x3 size={14} />
          </button>
        </div>

        <div style={{ flex: 1 }} />
        <button title={t('font_zoom_in')}
          onClick={() => { const c = canvasRef.current; if (c) zoomAt(c.clientWidth / 2, c.clientHeight / 2, 1.25) }}
          className="w-8 h-7 rounded flex items-center justify-center hover:bg-white/10"
          style={{ color: C.textDim }}>
          <ZoomIn size={13} />
        </button>
        <span className="text-[10px] text-center" style={{ color: C.textDim }}>{Math.round(cs.zoom * 100)}%</span>
        <button title={t('font_zoom_out')}
          onClick={() => { const c = canvasRef.current; if (c) zoomAt(c.clientWidth / 2, c.clientHeight / 2, 1 / 1.25) }}
          className="w-8 h-7 rounded flex items-center justify-center hover:bg-white/10"
          style={{ color: C.textDim }}>
          <ZoomOut size={13} />
        </button>
        <button title={t('font_fit')}
          onClick={() => centerGlyph(advance)}
          className="w-8 h-7 rounded flex items-center justify-center hover:bg-white/10 text-[10px]"
          style={{ color: C.textDim }}>
          {t('font_fit')}
        </button>
      </>}
      bottomBar={
        <div className="flex items-center gap-1 px-2 flex-shrink-0 overflow-x-auto"
             style={{ height: 32, background: C.header, borderTop: `1px solid ${C.border}` }}>
          <button
            onClick={() => setView('grid')}
            className="px-3 py-0.5 rounded text-xs flex-shrink-0 transition-colors flex items-center gap-1.5"
            style={{
              background: view === 'grid' ? C.accent + '25' : 'transparent',
              color:      view === 'grid' ? C.accent : C.textDim,
              border:     `1px solid ${view === 'grid' ? C.accent + '60' : 'transparent'}`,
            }}>
            <Grid2x2 size={12} /> {t('font_tab_overview')}
          </button>
          {openTabs.map(code => (
            <span key={code} className="flex items-center flex-shrink-0 rounded"
                  onContextMenu={e => onTabContextMenu(e, code)}
                  style={{
                    background: view === code ? C.accent + '25' : 'transparent',
                    border: `1px solid ${view === code ? C.accent + '60' : 'transparent'}`,
                  }}>
              <button onClick={() => openGlyph(code)}
                      className="pl-2.5 pr-1 py-0.5 text-xs"
                      style={{ color: view === code ? C.accent : C.textDim }}>
                {charLabel(code)}
              </button>
              <button onClick={() => closeTab(code)}
                      className="w-4 h-4 mr-1 rounded flex items-center justify-center hover:bg-white/10"
                      style={{ color: C.textDim }}>
                <X size={9} />
              </button>
            </span>
          ))}
        </div>
      }>
      <DockArea theme={C} storageKey="kubuno:paintsharp:fontDockLayout" viewportBg={C.bg}
        defaultArrangement={{ left: [['glyphs']], right: [['properties'], ['preview', 'kerning']] }}
        panels={fontPanels}>
        {view === 'grid' ? (
          <div className="w-full h-full overflow-y-auto p-5" style={{ background: C.bg }}>
            {SECTIONS.map(sec => (
              <div key={sec.key} className="mb-5">
                <div className="text-[11px] uppercase tracking-wide pb-2" style={{ color: C.textDim }}>
                  {t(sec.key)}
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {sec.cps.map(code => (
                    <GlyphCell key={code} font={font} cp={code} size={62} showLabel
                               active={false} onOpen={openGlyph}
                               onContextMenu={onGlyphCellContextMenu} />
                  ))}
                </div>
              </div>
            ))}
          </div>
        ) : (
          <canvas ref={canvasRef} className="block w-full h-full" style={{ cursor, touchAction: 'none' }}
                  onPointerDown={onPointerDown} onPointerMove={onPointerMove} onPointerUp={onPointerUp}
                  onPointerCancel={onPointerUp} onDoubleClick={onDoubleClick}
                  onPointerLeave={() => setHotGuide(null)}
                  onContextMenu={onCanvasContextMenu} />
        )}
      </DockArea>
      {ctxMenu.menu}
      {/* Hidden picker for Fichier → Importer une police… */}
      <input ref={importInputRef} type="file" accept={IMPORT_ACCEPT} style={{ display: 'none' }}
             onChange={e => {
               const f = e.target.files?.[0]
               if (f) onImportFile(f)
               e.target.value = ''
             }} />
      {pendingImport && (
        <ConfirmDialog
          title={t('font_import_confirm_title')}
          message={t('font_import_confirm_msg')}
          confirmLabel={t('font_import_confirm_ok')}
          variant="warning"
          onConfirm={() => { applyImport(pendingImport); setPendingImport(null) }}
          onCancel={() => setPendingImport(null)}
        />
      )}
    </EditorShell>
  )
}
