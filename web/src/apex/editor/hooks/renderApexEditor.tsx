import { EmbedShell } from '../../../shell/EmbedShell'
import { EditorShell, paintsharpMenus, ColorField, DockArea, type CtxItem } from '../../../ui'
import { Star, MousePointer, Spline, PenTool, Pencil, Brush, Type, Minus, Pipette, Search, RotateCw, Hand, Magnet, Grid3x3, Ruler, ZoomIn, ZoomOut, Plus } from 'lucide-react'
import { MenuDropdown, RangeSlider, type MenuDropdownPos } from '@ui'
import { apexApi, type SymmetryElement, type VectorPageData, type VectorProject, type VectorElement, type VectorPage, type PathPoint } from '../../../api'
import { type NavigateFunction } from 'react-router-dom'
import { type TFunction } from 'i18next'
import { type UseMutationResult, type QueryClient } from '@tanstack/react-query'
import { type AxiosResponse } from 'axios'
import { type Dispatch, type SetStateAction, type RefObject, type ReactNode, type MouseEvent } from 'react'
import { C, CanvasState, NoneSwatchFace, PenProgress, SHAPES_MENU, ShapeEntry, Tool, noneTool } from '../common'
import { ApexOptionsBar } from '../widgets'
import { toCanvas } from '../render'
import { ApexExportDialog } from '../ApexExportDialog'
import { TRACE_PRESETS, TraceOpts } from '../trace'
import { AngleStrat } from '../geometry'
import { ApexEmbed } from '../embed'
import { BoolOp, DistortFx } from '../pathOps'
import { AnchorType } from '../pathEdit'

export interface RenderApexEditorParams {
  activeAnchorType: AnchorType | null
  align: (mode: "left" | "hcenter" | "right" | "top" | "vcenter" | "bottom") => void
  angleDlg: { srcId: string; ptIndex: number; value: number; strat: AngleStrat; base: PathPoint[]; } | null
  apexPanels: { layers: { label: string; render: () => React.JSX.Element; }; properties: { label: string; render: () => React.JSX.Element; }; }
  applyCornerAngle: (srcId: string, ptIndex: number, deg: number, strat: AngleStrat, base: PathPoint[]) => void
  applyDistort: (fx: DistortFx, amount: number, detail: number) => void
  applyGrid: () => void
  applyMirror: (copy: boolean) => void
  applyRadial: () => void
  applyTrace: () => Promise<void>
  barContext: ReactNode
  canvasRef: RefObject<HTMLCanvasElement | null>
  centerArtboard: (data: VectorPageData) => void
  clearGuides: () => void
  commitTitle: () => void
  convertToPath: () => void
  copyForKubuno: () => void
  copySel: () => void
  createSymmetry: (mode: "v" | "h" | "vh" | "radial", count: number) => void
  cs: CanvasState
  csRef: RefObject<CanvasState>
  ctx: { open: (e: { preventDefault: () => void; clientX: number; clientY: number; }, items: CtxItem[]) => void; close: () => void; menu: React.JSX.Element | null; }
  curFill: string
  currentPageIdx: number
  curShape: ShapeEntry
  cursor: "copy" | "default" | "crosshair" | "grab" | "grabbing" | "zoom-in"
  curStroke: string
  cutSel: () => void
  deleteSel: () => void
  distortBaseRef: RefObject<VectorElement | null>
  distortDlg: { fx: DistortFx; amount: number; detail: number; } | null
  distribute: (axis: "h" | "v") => void
  duplicateSel: () => void
  embed: ApexEmbed | undefined
  embedded: boolean
  exportDlg: boolean
  fitPreview: () => void
  flip: (axis: "h" | "v") => void
  flushSave: () => void
  gridCols: number
  gridDlg: boolean
  gridGapX: number
  gridGapY: number
  gridOn: boolean
  gridRows: number
  groupSel: () => void
  guidesLocked: boolean
  guidesOn: boolean
  hideSel: () => void
  importImageFiles: (files: FileList | File[], at?: { x: number; y: number; }) => void
  importImageFromPicker: () => Promise<void>
  importSvgFiles: (files: FileList | File[], at?: { x: number; y: number; }) => void
  lockSel: () => void
  makeClipMask: () => void
  mergeSel: () => void
  mirrorAngle: number
  mirrorAxis: "h" | "v" | "angle"
  mirrorDlg: boolean
  mirrorRepeatSel: () => void
  navigate: NavigateFunction
  nodeSel: number[]
  offsetSel: (d: number) => void
  onCanvasContextMenu: (e: React.MouseEvent) => void
  onCanvasDoubleClick: (e: React.MouseEvent) => void
  onMouseDown: (e: React.MouseEvent) => void
  onMouseMove: (e: React.MouseEvent) => void
  onMouseUp: (e: React.MouseEvent) => void
  optToolLabel: string
  outlineMode: boolean
  outlineStrokeSel: () => void
  pageData: VectorPageData
  pageDataRef: RefObject<VectorPageData>
  pageId: string | null
  pages: VectorPage[]
  pagesRes: NoInfer<{ pages: VectorPage[]; }> | undefined
  past: RefObject<VectorPageData[]>
  pasteSmart: (inPlace?: boolean) => Promise<void>
  patchTrace: (p: Partial<TraceOpts>) => void
  pathfinder: (op: BoolOp) => void
  penProgress: PenProgress | null
  pickShape: (entry: ShapeEntry) => void
  PREV_BOX: { w: number; h: number; }
  prevView: { z: number; x: number; y: number; }
  project: NoInfer<VectorProject> | undefined
  projectId: string | undefined
  qc: QueryClient
  radialCount: number
  radialDlg: boolean
  radialRadius: number
  redo: () => void
  releaseClipMask: () => void
  releaseSym: (ids?: string[]) => void
  reorder: (mode: "front" | "back" | "forward" | "backward") => void
  rotate90: (dir: 1 | -1) => void
  rulersOn: boolean
  selectAll: () => void
  selectedEl: VectorElement | null
  selectedIds: string[]
  setAnchorType: (type: AnchorType) => void
  setAngleDlg: Dispatch<SetStateAction<{ srcId: string; ptIndex: number; value: number; strat: AngleStrat; base: PathPoint[]; } | null>>
  setCs: Dispatch<SetStateAction<CanvasState>>
  setCurFill: Dispatch<SetStateAction<string>>
  setCurrentPageIdx: Dispatch<SetStateAction<number>>
  setCurStroke: Dispatch<SetStateAction<string>>
  setDistortDlg: Dispatch<SetStateAction<{ fx: DistortFx; amount: number; detail: number; } | null>>
  setExportDlg: Dispatch<SetStateAction<boolean>>
  setGridCols: Dispatch<SetStateAction<number>>
  setGridDlg: Dispatch<SetStateAction<boolean>>
  setGridGapX: Dispatch<SetStateAction<number>>
  setGridGapY: Dispatch<SetStateAction<number>>
  setGridOn: Dispatch<SetStateAction<boolean>>
  setGridRows: Dispatch<SetStateAction<number>>
  setGuidesLocked: Dispatch<SetStateAction<boolean>>
  setGuidesOn: Dispatch<SetStateAction<boolean>>
  setMirrorAngle: Dispatch<SetStateAction<number>>
  setMirrorAxis: Dispatch<SetStateAction<"h" | "v" | "angle">>
  setMirrorDlg: Dispatch<SetStateAction<boolean>>
  setOutlineMode: Dispatch<SetStateAction<boolean>>
  setPageData: Dispatch<SetStateAction<VectorPageData>>
  setPenProgress: (p: PenProgress | null) => void
  setPrevView: Dispatch<SetStateAction<{ z: number; x: number; y: number; }>>
  setRadialCount: Dispatch<SetStateAction<number>>
  setRadialDlg: Dispatch<SetStateAction<boolean>>
  setRadialRadius: Dispatch<SetStateAction<number>>
  setRulersOn: Dispatch<SetStateAction<boolean>>
  setShapeMenuPos: Dispatch<SetStateAction<MenuDropdownPos | null>>
  setSnapOn: Dispatch<SetStateAction<boolean>>
  setSymCount: Dispatch<SetStateAction<number>>
  setSymDlg: Dispatch<SetStateAction<boolean>>
  setSymLive: Dispatch<SetStateAction<"radial" | "h" | "v" | "vh" | "off">>
  setTitleDraft: Dispatch<SetStateAction<string>>
  setTool: Dispatch<SetStateAction<Tool>>
  setTraceDlg: Dispatch<SetStateAction<string | null>>
  setTraceOcr: Dispatch<SetStateAction<boolean>>
  shapeMenuPos: MenuDropdownPos | null
  showAll: () => void
  simplifySel: (eps?: number) => void
  smoothSel: () => void
  snapOn: boolean
  starMut: UseMutationResult<AxiosResponse<any, any, {}>, Error, boolean, unknown>
  symCount: number
  symDlg: boolean
  symLive: "radial" | "h" | "v" | "vh" | "off"
  t: TFunction<"paintsharp", undefined>
  titleDraft: string
  tool: Tool
  traceBusy: boolean
  traceCount: { before: number; after: number; } | null
  traceDlg: string | null
  traceErr: string | null
  traceOcr: boolean
  traceOpts: TraceOpts
  tracePayloadRef: RefObject<{ id: string; url: string; w: number; h: number; } | null>
  tracePrev: string | null
  tracePrevBusy: boolean
  trashMut: UseMutationResult<AxiosResponse<any, any, {}>, Error, void, unknown>
  undo: () => void
  ungroupSel: () => void
  unlockAll: () => void
  updateSelected: (patch: Partial<VectorElement>) => void
  updateSym: (id: string, patch: Partial<SymmetryElement>) => void
  zoom100: () => void
  zoomToSel: () => void
}

export function renderApexEditor(p: RenderApexEditorParams) {
  const {
    activeAnchorType, align, angleDlg, apexPanels, applyCornerAngle, applyDistort, applyGrid, applyMirror,
    applyRadial, applyTrace, barContext, canvasRef, centerArtboard, clearGuides, commitTitle, convertToPath,
    copyForKubuno, copySel, createSymmetry, cs, csRef, ctx, curFill, currentPageIdx, curShape, cursor,
    curStroke, cutSel, deleteSel, distortBaseRef, distortDlg, distribute, duplicateSel, embed, embedded,
    exportDlg, fitPreview, flip, flushSave, gridCols, gridDlg, gridGapX, gridGapY, gridOn, gridRows, groupSel,
    guidesLocked, guidesOn, hideSel, importImageFiles, importImageFromPicker, importSvgFiles, lockSel,
    makeClipMask, mergeSel, mirrorAngle, mirrorAxis, mirrorDlg, mirrorRepeatSel, navigate, nodeSel, offsetSel,
    onCanvasContextMenu, onCanvasDoubleClick, onMouseDown, onMouseMove, onMouseUp, optToolLabel, outlineMode,
    outlineStrokeSel, pageData, pageDataRef, pageId, pages, pagesRes, past, pasteSmart, patchTrace,
    pathfinder, penProgress, pickShape, PREV_BOX, prevView, project, projectId, qc, radialCount, radialDlg,
    radialRadius, redo, releaseClipMask, releaseSym, reorder, rotate90, rulersOn, selectAll, selectedEl,
    selectedIds, setAnchorType, setAngleDlg, setCs, setCurFill, setCurrentPageIdx, setCurStroke,
    setDistortDlg, setExportDlg, setGridCols, setGridDlg, setGridGapX, setGridGapY, setGridOn, setGridRows,
    setGuidesLocked, setGuidesOn, setMirrorAngle, setMirrorAxis, setMirrorDlg, setOutlineMode, setPageData,
    setPenProgress, setPrevView, setRadialCount, setRadialDlg, setRadialRadius, setRulersOn, setShapeMenuPos,
    setSnapOn, setSymCount, setSymDlg, setSymLive, setTitleDraft, setTool, setTraceDlg, setTraceOcr,
    shapeMenuPos, showAll, simplifySel, smoothSel, snapOn, starMut, symCount, symDlg, symLive, t, titleDraft,
    tool, traceBusy, traceCount, traceDlg, traceErr, traceOcr, traceOpts, tracePayloadRef, tracePrev,
    tracePrevBusy, trashMut, undo, ungroupSel, unlockAll, updateSelected, updateSym, zoom100, zoomToSel,
  } = p


  // Embedded inside another editor → swap the (non-nestable) WorkspaceShell for a
  // bare shell that takes the same props. All tools/panels stay identical.
  const Shell = (embedded ? EmbedShell : EditorShell) as typeof EditorShell

  return (
    <Shell theme={C}
      chromeless
      topbarHeight={64}
      optionsBarHeight={40}
      onBack={embedded ? () => { flushSave(); embed!.onClose() } : () => { if (projectId && pageId) flushSave(); navigate('/paintsharp/apex') }}
      title={embedded ? (embed!.title ?? 'Frame') : titleDraft}
      onTitleChange={embedded ? undefined : setTitleDraft}
      onTitleCommit={embedded ? undefined : commitTitle}
      titlePlaceholder={t('common_untitled', { defaultValue: 'Sans titre' })}
      subtitle="Apex"
      docInfo={pageData.artboards[0] ? `${pageData.artboards[0].width}×${pageData.artboards[0].height}` : undefined}
      titleActions={embedded ? undefined : (
        <button
          onClick={() => starMut.mutate(!project?.is_starred)}
          title={project?.is_starred ? t('apex_unstar', { defaultValue: 'Retirer des favoris' }) : t('apex_star', { defaultValue: 'Ajouter aux favoris' })}
          className="p-1.5 rounded hover:bg-white/10 flex-shrink-0 transition-colors"
          style={{ color: project?.is_starred ? '#f9ab00' : C.textDim }}>
          <Star size={15} fill={project?.is_starred ? 'currentColor' : 'none'} />
        </button>
      )}
      onDelete={embedded ? undefined : () => trashMut.mutate()}
      deleteTitle={t('apex_move_to_trash', { defaultValue: 'Mettre à la corbeille' })}
      deleteConfirm={{
        title: t('apex_delete_confirm_title', { defaultValue: 'Supprimer ce projet ?' }),
        message: t('apex_delete_confirm_msg', { defaultValue: 'Le projet sera déplacé dans la corbeille.' }),
        confirmLabel: t('common_delete', { defaultValue: 'Supprimer' }),
        variant: 'danger',
      }}
      menus={paintsharpMenus(t, {
        onSave:  () => { if (projectId && pageId) flushSave() },
        onClose: () => { if (projectId && pageId) flushSave(); navigate('/paintsharp/apex') },
        onExport: () => setExportDlg(true),
        exportLabel: t('apex_export_dialog'),
        fileExtra: [
          { label: t('apex_import_image'), onClick: () => { void importImageFromPicker() } },
          {
            // Writes the SVG back into the Drive (overwriting the source .svg
            // when the project was opened from one) - distinct from Export.
            label: t('apex_export_svg', { defaultValue: 'Enregistrer en SVG' }),
            onClick: () => {
              if (!projectId) return
              import('../../apexSvgIO').then(({ saveApexAsSvg }) =>
                saveApexAsSvg(projectId, pageDataRef.current, 'dessin').catch(() => {}))
            },
          },
        ],
        onUndo: undo, onRedo: redo,
        editExtra: [
          { label: t('apex_ctx_cut'),   onClick: cutSel,   shortcut: 'Ctrl+X' },
          { label: t('apex_ctx_copy'),  onClick: copySel,  shortcut: 'Ctrl+C' },
          { label: t('apex_copy_kubuno', { defaultValue: 'Copier pour Kubuno' }), onClick: copyForKubuno },
          { label: t('apex_ctx_paste'), onClick: () => { void pasteSmart() }, shortcut: 'Ctrl+V' },
          { label: t('apex_paste_in_place'), onClick: () => { void pasteSmart(true) }, shortcut: 'Ctrl+Shift+V' },
          { label: t('apex_duplicate'), onClick: duplicateSel, shortcut: 'Ctrl+D' },
          'sep',
          { label: t('apex_ctx_select_all'), onClick: selectAll, shortcut: 'Ctrl+A' },
          { label: t('apex_delete_element'), onClick: deleteSel, shortcut: 'Suppr' },
        ],
        extraMenus: [{
          label: t('apex_menu_object'),
          items: [
            { label: t('apex_group'),    onClick: groupSel,   shortcut: 'Ctrl+G' },
            { label: t('apex_ungroup'),  onClick: ungroupSel, shortcut: 'Ctrl+Shift+G' },
            'sep',
            { label: t('apex_clip_make'),    onClick: makeClipMask,    shortcut: 'Ctrl+7' },
            { label: t('apex_clip_release'), onClick: releaseClipMask, shortcut: 'Ctrl+Alt+7' },
            'sep',
            { label: t('apex_convert_to_path'), onClick: convertToPath },
            'sep',
            { label: t('apex_bring_front'), onClick: () => reorder('front') },
            { label: t('apex_send_back'),   onClick: () => reorder('back') },
            'sep',
            { label: t('apex_flip_h'), onClick: () => flip('h') },
            { label: t('apex_flip_v'), onClick: () => flip('v') },
            { label: t('apex_rotate_cw'),  onClick: () => rotate90(1) },
            { label: t('apex_rotate_ccw'), onClick: () => rotate90(-1) },
            'sep',
            { label: t('apex_mirror'),        onClick: () => setMirrorDlg(true), disabled: !selectedIds.length },
            { label: t('apex_radial_repeat'), onClick: () => setRadialDlg(true), disabled: !selectedIds.length },
            { label: t('apex_grid_repeat'),   onClick: () => setGridDlg(true),   disabled: !selectedIds.length },
            { label: t('apex_mirror_repeat'), onClick: mirrorRepeatSel,          disabled: !selectedIds.length },
            { label: t('apex_sym_create'),    onClick: () => setSymDlg(true),    disabled: !selectedIds.length },
            'sep',
            { label: t('apex_lock_selection'), onClick: lockSel,   shortcut: 'Ctrl+2' },
            { label: t('apex_unlock_all'),     onClick: unlockAll, shortcut: 'Ctrl+Alt+2' },
            { label: t('apex_hide_selection'), onClick: hideSel,   shortcut: 'Ctrl+3' },
            { label: t('apex_show_all'),       onClick: showAll,   shortcut: 'Ctrl+Alt+3' },
          ],
        }, {
          label: t('apex_menu_path'),
          items: [
            { label: t('apex_pf_union'),     onClick: () => pathfinder('union') },
            { label: t('apex_pf_subtract'),  onClick: () => pathfinder('subtract') },
            { label: t('apex_pf_intersect'), onClick: () => pathfinder('intersect') },
            { label: t('apex_pf_exclude'),   onClick: () => pathfinder('exclude') },
            'sep',
            { label: t('apex_merge'),          onClick: mergeSel },
            { label: t('apex_path_simplify'),  onClick: () => simplifySel() },
            { label: t('apex_path_smooth'),    onClick: smoothSel },
            { label: t('apex_path_outline'),   onClick: outlineStrokeSel },
            'sep',
            { label: t('apex_path_offset_out'), onClick: () => offsetSel(5) },
            { label: t('apex_path_offset_in'),  onClick: () => offsetSel(-5) },
          ],
        }],
        onZoomIn:  () => setCs(prev => { const nz=Math.min(20,prev.zoom*1.2); const c=canvasRef.current; if(!c) return {...prev,zoom:nz}; const r=c.getBoundingClientRect(); return {zoom:nz,panX:r.width/2-(r.width/2-prev.panX)*(nz/prev.zoom),panY:r.height/2-(r.height/2-prev.panY)*(nz/prev.zoom)} }),
        onZoomOut: () => setCs(prev => { const nz=Math.max(0.02,prev.zoom*0.8); const c=canvasRef.current; if(!c) return {...prev,zoom:nz}; const r=c.getBoundingClientRect(); return {zoom:nz,panX:r.width/2-(r.width/2-prev.panX)*(nz/prev.zoom),panY:r.height/2-(r.height/2-prev.panY)*(nz/prev.zoom)} }),
        onFit:     () => centerArtboard(pageData),
        viewExtra: [
          { label: t('apex_zoom_100'),       onClick: zoom100,   shortcut: 'Ctrl+1' },
          { label: t('apex_zoom_selection'), onClick: zoomToSel, disabled: !selectedIds.length },
          'sep',
          { label: snapOn ? t('apex_snap_off') : t('apex_snap_on'), onClick: () => setSnapOn(v => !v) },
          { label: gridOn ? t('apex_grid_off') : t('apex_grid_on'), onClick: () => setGridOn(v => !v) },
          'sep',
          { label: `${rulersOn ? '✓ ' : ''}${t('apex_toggle_rulers')}`,  onClick: () => setRulersOn(v => !v), shortcut: 'Ctrl+R' },
          { label: `${guidesOn ? '✓ ' : ''}${t('apex_toggle_guides')}`,  onClick: () => setGuidesOn(v => !v) },
          { label: `${guidesLocked ? '✓ ' : ''}${t('apex_lock_guides')}`, onClick: () => setGuidesLocked(v => !v) },
          { label: t('apex_clear_guides'), onClick: clearGuides, disabled: !(pageData.guides?.length) },
          'sep',
          { label: `${outlineMode ? '✓ ' : ''}${t('apex_outline_mode')}`, onClick: () => setOutlineMode(v => !v) },
          'sep',
          { label: t('apex_reset_rotation'), onClick: () => setCs(prev => ({ ...prev, rot: 0 })) },
        ],
      })}
      topbarActions={<>
        {penProgress && <span className="text-xs" style={{ color: C.accent }}>{t('apex_pen_progress', { count: penProgress.points.length })}</span>}
        <button onClick={() => { if (projectId && pageId) flushSave() }} className="px-3 py-1 rounded text-xs" style={{ background: C.accent, color: '#fff' }}>{t('common_save')}</button>
      </>}
      optionsBar={<ApexOptionsBar
        tool={tool} selCount={selectedIds.length}
        nodeMode={tool === 'node' && selectedIds.length === 1 && pageData.elements.find(e => e.id === selectedIds[0])?.type === 'path'}
        nodeSelCount={nodeSel.length} activeAnchorType={activeAnchorType} setAnchorType={setAnchorType}
        toolLabel={optToolLabel} align={align} distribute={distribute} flip={flip}
        reorder={reorder} rotate90={rotate90} duplicateSel={duplicateSel}
        groupSel={groupSel} ungroupSel={ungroupSel} t={t} context={barContext} />}
      toolRailWidth={72}
      toolRail={<>
          {/* Two-column tool palette, Illustrator style (shortcut in parentheses) */}
          <div className="grid grid-cols-2 gap-0.5">
          {([
            { id: 'select',  icon: MousePointer, label: t('apex_tool_select'),      sc: 'V' },
            { id: 'node',    icon: Spline,       label: t('apex_tool_node'),        sc: 'A' },
            { id: 'pen',     icon: PenTool,      label: t('apex_tool_pen'),         sc: 'P' },
            { id: 'pencil',  icon: Pencil,       label: t('apex_tool_pencil'),      sc: 'N' },
            { id: 'brush',   icon: Brush,        label: t('apex_tool_brush'),       sc: 'B' },
            { id: 'text',    icon: Type,         label: t('apex_tool_text'),        sc: 'T' },
          ] as { id: Tool; icon: React.ComponentType<{size?:number;style?:React.CSSProperties}>; label: string; sc: string }[]).map(({ id, icon: Icon, label, sc }) => (
            <button
              key={id}
              title={sc ? `${label} (${sc})` : label}
              onClick={() => { if (id !== 'pen') setPenProgress(null); setTool(id) }}
              className="w-8 h-8 rounded flex items-center justify-center transition-colors"
              style={{
                background: tool === id ? C.accent + '30' : 'transparent',
                color: tool === id ? C.accent : C.textDim,
              }}
            >
              <Icon size={16} />
            </button>
          ))}

          {/* Grouped preset shapes (Affinity style): the button icon =
              dernière forme choisie ; re-clic (ou clic droit) = ouvrir la grille. */}
          {(() => {
            const shapeToolActive = tool === 'rect' || tool === 'ellipse' || tool === 'shape'
            const openMenu = (el: HTMLElement) => {
              const r = el.getBoundingClientRect()
              setShapeMenuPos({ top: r.top - 4, left: r.right + 10 })
            }
            const CurIcon = curShape.icon
            return (
              <button
                title={`${t(curShape.nameKey)} - ${t('apex_shapes_group')}`}
                onClick={e => { if (shapeToolActive) openMenu(e.currentTarget) ; else pickShape(curShape) }}
                onContextMenu={e => { e.preventDefault(); openMenu(e.currentTarget as HTMLElement) }}
                className="w-8 h-8 rounded flex items-center justify-center transition-colors relative"
                style={{
                  background: shapeToolActive ? C.accent + '30' : 'transparent',
                  color: shapeToolActive ? C.accent : C.textDim,
                }}
              >
                <CurIcon size={16} />
                {/* Flyout affordance (bottom-right corner tick) */}
                <span className="absolute pointer-events-none" style={{ right: 1, bottom: 1, width: 0, height: 0,
                  borderLeft: '4px solid transparent', borderBottom: `4px solid ${shapeToolActive ? C.accent : C.textDim}` }} />
              </button>
            )
          })()}

          {([
            { id: 'line',    icon: Minus,        label: t('apex_tool_line'),        sc: '\\' },
            { id: 'eyedropper', icon: Pipette,   label: t('apex_tool_eyedropper'),  sc: 'I' },
            { id: 'zoom',    icon: Search,       label: t('apex_tool_zoom'),        sc: 'Z' },
            { id: 'rotateview', icon: RotateCw,  label: t('apex_tool_rotate_view'), sc: '' },
            { id: 'hand',    icon: Hand,         label: t('apex_tool_hand'),        sc: 'H' },
          ] as { id: Tool; icon: React.ComponentType<{size?:number;style?:React.CSSProperties}>; label: string; sc: string }[]).map(({ id, icon: Icon, label, sc }) => (
            <button
              key={id}
              title={sc ? `${label} (${sc})` : label}
              onClick={() => { if (id !== 'pen') setPenProgress(null); setTool(id) }}
              className="w-8 h-8 rounded flex items-center justify-center transition-colors"
              style={{
                background: tool === id ? C.accent + '30' : 'transparent',
                color: tool === id ? C.accent : C.textDim,
              }}
            >
              <Icon size={16} />
            </button>
          ))}
          </div>

          {/* Preset shapes grid */}
          {shapeMenuPos && (
            <MenuDropdown theme="dark" pos={shapeMenuPos} minWidth={152} onClose={() => setShapeMenuPos(null)}
              items={[{ type: 'custom', render: close => (
                <div className="grid grid-cols-4 gap-0.5 p-1" style={{ width: 152 }}>
                  {SHAPES_MENU.map(entry => {
                    const EIcon = entry.icon
                    const active = curShape.id === entry.id
                    return (
                      <button key={entry.id} title={t(entry.nameKey)}
                        onClick={() => { pickShape(entry); close() }}
                        className="w-8 h-8 rounded flex items-center justify-center hover:bg-white/10 transition-colors"
                        style={{ background: active ? C.accent + '30' : 'transparent', color: active ? C.accent : C.text }}>
                        <EIcon size={15} />
                      </button>
                    )
                  })}
                </div>
              ) }]} />
          )}

          {/* Fill / Stroke block, Illustrator style. The two swatches drive the
              PEINTURE ACTIVE (couleurs par défaut des nouvelles formes) et, s'il y a
              une sélection, l'appliquent aussi à l'objet sélectionné. */}
          <div className="h-px w-full my-1.5" style={{ background: C.border }} />
          {(() => {
            const fillSwatch   = selectedEl && selectedEl.fill.type === 'solid' ? selectedEl.fill.color : curFill
            const strokeSwatch = selectedEl?.stroke?.color ?? curStroke
            const setFillPaint = (hex: string) => {
              setCurFill(hex)
              if (selectedEl) updateSelected({ fill: { type: 'solid', color: hex, opacity: selectedEl.fill.type === 'solid' ? selectedEl.fill.opacity : 100 } })
            }
            const setStrokePaint = (hex: string) => {
              setCurStroke(hex)
              if (selectedEl) updateSelected({ stroke: { ...(selectedEl.stroke ?? { opacity: 100, width: 2, dashArray: [] }), color: hex } })
            }
            return (
              <div className="relative" style={{ width: 48, height: 48 }} title={t('apex_fill_stroke')}>
                {/* Stroke: large ROUND clickable swatch in the background, rendered as
                    DONUT creux (trou = fond du rail) → lecture « anneau » comme le contour. */}
                <ColorField t={t} C={C} width={32} height={32} className="absolute" style={{ right: 0, bottom: 0, borderRadius: '50%', overflow: 'hidden' }}
                  color={strokeSwatch} onChange={setStrokePaint}
                  leftTools={selectedEl ? [noneTool(t('apex_fill_none'), !selectedEl.stroke, () => updateSelected({ stroke: null }))] : undefined} />
                {/* No border → replace the stroke colour with the "none" face. */}
                {selectedEl && !selectedEl.stroke && <NoneSwatchFace style={{ right: 0, bottom: 0 }} />}
                <div className="absolute pointer-events-none" style={{ right: 0, bottom: 0, width: 32, height: 32, borderRadius: '50%', boxShadow: 'inset 0 0 0 1px rgba(0,0,0,0.35)' }} />
                <div className="absolute pointer-events-none" style={{ right: 9, bottom: 9, width: 14, height: 14, borderRadius: '50%', background: C.panel, boxShadow: 'inset 0 0 0 1px rgba(0,0,0,0.3)' }} />
                {/* Fill: large solid ROUND swatch in the foreground, overlapping the
                    contour, cerclée d'un liseré blanc (aspect concentrique de la référence). */}
                <ColorField t={t} C={C} width={32} height={32} className="absolute" style={{ left: 0, top: 0, borderRadius: '50%', overflow: 'hidden' }}
                  color={fillSwatch} onChange={setFillPaint}
                  leftTools={selectedEl ? [noneTool(t('apex_fill_none'), selectedEl.fill.type === 'none', () => updateSelected({ fill: { type: 'none' } }))] : undefined} />
                {/* No fill → replace the fill colour with the "none" face. */}
                {selectedEl?.fill.type === 'none' && <NoneSwatchFace style={{ left: 0, top: 0 }} />}
                <div className="absolute pointer-events-none" style={{ left: 0, top: 0, width: 32, height: 32, borderRadius: '50%', boxShadow: 'inset 0 0 0 2.5px #fff, 0 0 0 1px rgba(0,0,0,0.45)' }} />
              </div>
            )
          })()}
          {/* Swap fill/stroke */}
          <div className="flex gap-0.5 mt-0.5">
            <button title={t('apex_fill_stroke_swap')} onClick={() => {
              if (!selectedEl) return
              const fillColor = selectedEl.fill.type === 'solid' ? selectedEl.fill.color : '#000000'
              const strokeColor = selectedEl.stroke?.color ?? '#000000'
              updateSelected({
                fill: { type: 'solid', color: strokeColor, opacity: selectedEl.fill.type === 'solid' ? selectedEl.fill.opacity : 100 },
                stroke: { ...(selectedEl.stroke ?? { opacity: 100, width: 1, dashArray: [] }), color: fillColor },
              })
            }} className="flex items-center justify-center hover:bg-white/10"
              style={{ width: 28, height: 24, borderRadius: 8, boxSizing: 'border-box', color: 'rgb(142, 142, 142)', fontFamily: 'var(--font-family-sans)' }}>
              <svg width="18" height="18" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" style={{ transform: 'scaleY(-1)' }}>
                <path d="M3.5 7 Q8 2.5 12.5 7" />
                <path d="M3.5 7 l0.4 -2.1 M3.5 7 l2.1 0.4" />
                <path d="M12.5 7 l-0.4 -2.1 M12.5 7 l-2.1 0.4" />
              </svg>
            </button>
          </div>

          {/* Snapping & grid */}
          <div className="h-px w-full my-1.5" style={{ background: C.border }} />
          <div className="flex flex-wrap gap-0.5">
            <button title={t('apex_snap_toggle')} onClick={() => setSnapOn(v => !v)}
              className="w-8 h-7 rounded flex items-center justify-center transition-colors"
              style={{ background: snapOn ? C.accent + '30' : 'transparent', color: snapOn ? C.accent : C.textDim }}>
              <Magnet size={14} />
            </button>
            <button title={t('apex_grid_toggle')} onClick={() => setGridOn(v => !v)}
              className="w-8 h-7 rounded flex items-center justify-center transition-colors"
              style={{ background: gridOn ? C.accent + '30' : 'transparent', color: gridOn ? C.accent : C.textDim }}>
              <Grid3x3 size={14} />
            </button>
            <button title={t('apex_toggle_rulers')} onClick={() => setRulersOn(v => !v)}
              className="w-8 h-7 rounded flex items-center justify-center transition-colors"
              style={{ background: rulersOn ? C.accent + '30' : 'transparent', color: rulersOn ? C.accent : C.textDim }}>
              <Ruler size={14} />
            </button>
            {/* Live symmetry (drawing mode + attach to selection) - full dialog. */}
            <button title={t('apex_symmetry')}
              onClick={() => setSymDlg(true)}
              className="w-8 h-7 rounded flex items-center justify-center transition-colors"
              style={{ background: symLive !== 'off' ? C.accent + '30' : 'transparent', color: symLive !== 'off' ? C.accent : C.textDim }}>
              <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round">
                <line x1="8" y1="1.5" x2="8" y2="14.5" strokeDasharray="2 1.6" />
                <path d="M6.5 4 L2.5 8 L6.5 12" fill="currentColor" stroke="none" />
                <path d="M9.5 4 L13.5 8 L9.5 12" fill="none" />
              </svg>
            </button>
          </div>

          <div style={{ flex: 1 }} />
          {/* Zoom controls */}
          <button
            title={t('apex_zoom_in')}
            onClick={() => setCs(prev => {
              const nz = Math.min(20, prev.zoom * 1.2)
              const canvas = canvasRef.current
              if (!canvas) return { ...prev, zoom: nz }
              const { width: cw, height: ch } = canvas.getBoundingClientRect()
              return { zoom: nz, panX: cw/2-(cw/2-prev.panX)*(nz/prev.zoom), panY: ch/2-(ch/2-prev.panY)*(nz/prev.zoom) }
            })}
            className="w-8 h-7 rounded flex items-center justify-center hover:bg-white/10"
            style={{ color: C.textDim }}
          >
            <ZoomIn size={13} />
          </button>
          <span className="text-[10px] text-center" style={{ color: C.textDim }}>
            {Math.round(cs.zoom * 100)}%
          </span>
          <button
            title={t('apex_zoom_out')}
            onClick={() => setCs(prev => {
              const nz = Math.max(0.02, prev.zoom * 0.8)
              const canvas = canvasRef.current
              if (!canvas) return { ...prev, zoom: nz }
              const { width: cw, height: ch } = canvas.getBoundingClientRect()
              return { zoom: nz, panX: cw/2-(cw/2-prev.panX)*(nz/prev.zoom), panY: ch/2-(ch/2-prev.panY)*(nz/prev.zoom) }
            })}
            className="w-8 h-7 rounded flex items-center justify-center hover:bg-white/10"
            style={{ color: C.textDim }}
          >
            <ZoomOut size={13} />
          </button>
          <button
            title={t('apex_fit_to_screen')}
            onClick={() => centerArtboard(pageData)}
            className="w-8 h-7 rounded flex items-center justify-center hover:bg-white/10 text-[10px]"
            style={{ color: C.textDim }}
          >
            {t('apex_fit')}
          </button></>}
      bottomBar={
        <div className="flex items-center gap-1 px-2 flex-shrink-0 overflow-x-auto"
             style={{ height: 32, background: C.header, borderTop: `1px solid ${C.border}` }}>
        {pages.map((p, i) => (
          <button
            key={p.id}
            onClick={() => setCurrentPageIdx(i)}
            className="px-3 py-0.5 rounded text-xs flex-shrink-0 transition-colors"
            style={{
              background: i === currentPageIdx ? C.accent + '25' : 'transparent',
              color:      i === currentPageIdx ? C.accent : C.textDim,
              border:     `1px solid ${i === currentPageIdx ? C.accent + '60' : 'transparent'}`,
            }}
          >
            {p.name}
          </button>
        ))}
        <button
          onClick={async () => {
            if (!projectId) return
            const r = await apexApi.createPage(projectId, { name: t('apex_page_name', { number: pages.length + 1 }) })
            qc.invalidateQueries({ queryKey: ['apex-pages', projectId] })
            setCurrentPageIdx(pages.length)
            void r
          }}
          className="flex items-center justify-center w-6 h-6 rounded transition-colors ml-1"
          style={{ color: C.textDim }}
          title={t('apex_add_page')}
        >
          <Plus size={12} />
        </button>
        </div>
      }>
      <DockArea theme={C} storageKey="kubuno:paintsharp:apexDockLayout" viewportBg={C.bg}
        defaultArrangement={{ left: [['layers']], right: [['properties']] }}
        panels={apexPanels}>
        {/* Pointer events (NOT mouse events, which would double-fire): full
            stylus support - pressure, pointer capture, palm rejection.
            touchAction none stops the browser panning/zooming mid-stroke. */}
        <canvas ref={canvasRef} className="block w-full h-full" style={{ cursor, touchAction: 'none' }}
                onPointerDown={onMouseDown} onPointerMove={onMouseMove} onPointerUp={onMouseUp}
                onPointerCancel={onMouseUp} onPointerLeave={onMouseUp}
                onDoubleClick={onCanvasDoubleClick}
                onContextMenu={onCanvasContextMenu}
                onDragOver={e => { if (e.dataTransfer.types.includes('Files')) e.preventDefault() }}
                onDrop={e => {
                  // Drop files from the OS explorer: SVG → editable vector shapes,
                  // other images → placed bitmaps.
                  e.preventDefault()
                  const files = e.dataTransfer.files
                  if (!files?.length || !canvasRef.current) return
                  const pt = toCanvas(e, canvasRef.current.getBoundingClientRect(), csRef.current)
                  const isSvg = (f: File) => f.type === 'image/svg+xml' || /\.svg$/i.test(f.name)
                  const svgs = [...files].filter(isSvg), rasters = [...files].filter(f => !isSvg(f))
                  if (svgs.length) importSvgFiles(svgs, pt)
                  if (rasters.length) importImageFiles(rasters, pt)
                }} />
      </DockArea>
      {/* "Image trace" dialog (edge threshold + curve tolerance), Affinity-style. */}
      {exportDlg && (
        <ApexExportDialog
          t={t}
          pageData={pageData}
          selectedIds={selectedIds}
          pages={pagesRes?.pages ?? []}
          currentPageIdx={currentPageIdx}
          projectId={projectId ?? null}
          title={titleDraft}
          onClose={() => setExportDlg(false)}
        />
      )}
      {traceDlg && (() => {
        // Segmented two/three-way switch (cluster mode, hierarchy, curve fitting).
        const seg = <K extends string>(value: K, opts: [K, string][], set: (v: K) => void) => (
          <div className="flex rounded overflow-hidden" style={{ border: `1px solid ${C.border}` }}>
            {opts.map(([v, label]) => (
              <button key={v} onClick={() => set(v)}
                className="flex-1 px-2 py-1 text-[11px] transition-colors"
                style={{ background: value === v ? C.accent + '30' : 'transparent', color: value === v ? C.accent : C.textDim }}>
                {label}
              </button>
            ))}
          </div>
        )
        const slider = (label: string, key: keyof TraceOpts, mn: number, mx: number, step = 1) => (
          <div className="flex flex-col gap-1">
            <span className="text-[11px]" style={{ color: C.textDim }}>{label}</span>
            <div className="flex items-center gap-2">
              <RangeSlider min={mn} max={mx} step={step} className="flex-1" value={traceOpts[key] as number}
                onChange={v => patchTrace({ [key]: v })}
                accent={C.accent} trackColor="rgba(255,255,255,0.15)" aria-label={label} />
              <input type="number" min={mn} max={mx} step={step} value={traceOpts[key] as number}
                onChange={e => patchTrace({ [key]: Math.max(mn, Math.min(mx, Number(e.target.value))) })}
                className="w-12 px-1.5 py-0.5 rounded bg-transparent outline-none text-right text-xs"
                style={{ color: C.text, background: '#2c2c2c', border: `1px solid ${C.border}` }} />
            </div>
          </div>
        )
        const isBinary = traceOpts.clusterMode === 'binary'
        // Wheel-zoom anchored on the pointer; drag to pan.
        const onPrevWheel = (e: React.WheelEvent) => {
          const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
          const mx = e.clientX - box.left, my = e.clientY - box.top
          setPrevView(v => {
            const z = Math.min(16, Math.max(0.05, v.z * (e.deltaY < 0 ? 1.2 : 1 / 1.2)))
            return { z, x: mx - (mx - v.x) * (z / v.z), y: my - (my - v.y) * (z / v.z) }
          })
        }
        const onPrevDown = (e: React.PointerEvent) => {
          const start = { px: e.clientX, py: e.clientY }
          const v0 = prevView
          const el = e.currentTarget as HTMLElement
          el.setPointerCapture(e.pointerId)
          const move = (ev: PointerEvent) => setPrevView({ ...v0, x: v0.x + ev.clientX - start.px, y: v0.y + ev.clientY - start.py })
          const up = () => { el.removeEventListener('pointermove', move); el.removeEventListener('pointerup', up) }
          el.addEventListener('pointermove', move)
          el.addEventListener('pointerup', up)
        }
        return (
        <div className="fixed inset-0 z-50 flex items-center justify-center" style={{ background: 'rgba(0,0,0,0.45)' }}
          onClick={() => setTraceDlg(null)}>
          <div className="rounded-xl shadow-2xl" style={{ background: C.panel, border: `1px solid ${C.border}`, width: 980, maxWidth: 'calc(100vw - 40px)' }}
            onClick={e => e.stopPropagation()}>
            <div className="flex items-center px-4 py-2.5" style={{ borderBottom: `1px solid ${C.border}` }}>
              <span className="flex-1 text-center text-xs font-semibold" style={{ color: C.text }}>{t('apex_trace_image')}</span>
              <button onClick={() => setTraceDlg(null)} className="w-6 h-6 rounded flex items-center justify-center hover:bg-white/10" style={{ color: C.textDim }}>✕</button>
            </div>
            <div className="flex items-stretch">
            <div className="px-4 py-3 flex flex-col gap-3" style={{ width: 500, flexShrink: 0 }}>
              {/* Presets (VTracer's bw / poster / photo) */}
              <div className="flex items-center gap-2">
                <span className="text-[11px]" style={{ color: C.textDim }}>{t('apex_trace_preset')}</span>
                {(['bw', 'poster', 'photo'] as const).map(p => (
                  <button key={p} onClick={() => patchTrace(TRACE_PRESETS[p])}
                    className="px-2.5 py-1 rounded-md text-[11px] hover:brightness-110"
                    style={{ background: C.toolbar, color: C.text, border: `1px solid ${C.border}` }}>
                    {t(`apex_trace_preset_${p}`)}
                  </button>
                ))}
              </div>
              {/* Clustering */}
              <div className="grid grid-cols-2 gap-3">
                <div className="flex flex-col gap-1">
                  <span className="text-[11px]" style={{ color: C.textDim }}>{t('apex_trace_clusters')}</span>
                  {seg(traceOpts.clusterMode, [['color', t('apex_trace_mode_color')], ['binary', t('apex_trace_mode_binary')]],
                       v => patchTrace({ clusterMode: v }))}
                </div>
                <div className="flex flex-col gap-1" style={{ opacity: isBinary ? 0.45 : 1, pointerEvents: isBinary ? 'none' : undefined }}>
                  <span className="text-[11px]" style={{ color: C.textDim }}>{t('apex_trace_hierarchy')}</span>
                  {seg(traceOpts.hierarchical, [['stacked', t('apex_trace_stacked')], ['cutout', t('apex_trace_cutout')]],
                       v => patchTrace({ hierarchical: v }))}
                </div>
              </div>
              {slider(t('apex_trace_speckle'), 'filterSpeckle', 0, 16)}
              {!isBinary && slider(t('apex_trace_color_precision'), 'colorPrecision', 1, 8)}
              {!isBinary && slider(t('apex_trace_gradient_step'), 'gradientStep', 0, 128)}
              {/* Curve fitting */}
              <div className="flex flex-col gap-1">
                <span className="text-[11px]" style={{ color: C.textDim }}>{t('apex_trace_curve')}</span>
                {seg(traceOpts.curveMode,
                     [['spline', t('apex_trace_curve_spline')], ['polygon', t('apex_trace_curve_polygon')], ['pixel', t('apex_trace_curve_pixel')]],
                     v => patchTrace({ curveMode: v }))}
              </div>
              {traceOpts.curveMode === 'spline' && (
                <div className="grid grid-cols-2 gap-3">
                  {slider(t('apex_trace_corner'), 'cornerThreshold', 0, 180)}
                  {slider(t('apex_trace_splice'), 'spliceThreshold', 0, 180)}
                </div>
              )}
              {traceOpts.curveMode !== 'pixel' && slider(t('apex_trace_segment'), 'segmentLength', 3.5, 10, 0.5)}
              {slider(t('apex_trace_simplify'), 'simplify', 0, 10, 0.5)}
              {/* OCR: recognized text lines become REAL editable text elements. */}
              <label className="flex items-center gap-2 cursor-pointer select-none">
                <input type="checkbox" checked={traceOcr} onChange={e => setTraceOcr(e.target.checked)}
                  style={{ accentColor: C.accent }} />
                <span className="text-xs" style={{ color: C.text }}>{t('apex_trace_ocr')}</span>
              </label>
              {traceErr && <div className="text-xs" style={{ color: '#f87171' }}>{traceErr}</div>}
            </div>
            {/* Live result preview: re-traced on every option change, wheel-zoomable. */}
            <div className="flex flex-col gap-2 px-4 py-3" style={{ borderLeft: `1px solid ${C.border}`, flex: 1, minWidth: 0 }}>
              <div className="flex items-center gap-2">
                <span className="flex-1 text-[11px]" style={{ color: C.textDim }}>
                  {t('apex_trace_preview')}
                  {traceCount && (
                    <span className="ml-2 tabular-nums" style={{ color: C.textDim, opacity: 0.8 }}>
                      {traceCount.before === traceCount.after
                        ? `${traceCount.after} pts`
                        : `${traceCount.before} → ${traceCount.after} pts`}
                    </span>
                  )}
                </span>
                <button onClick={() => setPrevView(v => ({ ...v, z: Math.max(0.05, v.z / 1.2) }))} title="−"
                  className="w-6 h-6 rounded hover:bg-white/10 text-xs" style={{ color: C.textDim }}>−</button>
                <span className="text-[11px] tabular-nums w-10 text-center" style={{ color: C.textDim }}>{Math.round(prevView.z * 100)}%</span>
                <button onClick={() => setPrevView(v => ({ ...v, z: Math.min(16, v.z * 1.2) }))} title="+"
                  className="w-6 h-6 rounded hover:bg-white/10 text-xs" style={{ color: C.textDim }}>+</button>
                <button onClick={fitPreview}
                  className="px-2 h-6 rounded text-[11px] hover:bg-white/10" style={{ color: C.textDim, border: `1px solid ${C.border}` }}>
                  {t('apex_fit')}
                </button>
              </div>
              <div className="relative rounded overflow-hidden select-none" onWheel={onPrevWheel} onPointerDown={onPrevDown}
                style={{
                  width: PREV_BOX.w, height: PREV_BOX.h, cursor: 'grab', touchAction: 'none',
                  // Checkerboard so keyed-out transparency reads as transparent.
                  backgroundImage: 'conic-gradient(#3a3a3a 0 25%, #2e2e2e 0 50%, #3a3a3a 0 75%, #2e2e2e 0)',
                  backgroundSize: '16px 16px', border: `1px solid ${C.border}`,
                }}>
                {tracePrev && (
                  <img src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(tracePrev)}`} alt=""
                    draggable={false}
                    style={{
                      position: 'absolute', left: 0, top: 0,
                      width: tracePayloadRef.current?.w, height: tracePayloadRef.current?.h,
                      transform: `translate(${prevView.x}px, ${prevView.y}px) scale(${prevView.z})`,
                      transformOrigin: '0 0', imageRendering: prevView.z > 3 ? 'pixelated' : undefined,
                      maxWidth: 'none',
                    }} />
                )}
                {tracePrevBusy && (
                  <div className="absolute inset-0 flex items-center justify-center" style={{ background: 'rgba(0,0,0,0.25)' }}>
                    <div className="w-6 h-6 rounded-full border-2 border-t-transparent animate-spin" style={{ borderColor: C.accent, borderTopColor: 'transparent' }} />
                  </div>
                )}
              </div>
            </div>
            </div>
            <div className="flex items-center gap-2 px-4 py-2.5" style={{ borderTop: `1px solid ${C.border}` }}>
              <div style={{ flex: 1 }} />
              <button onClick={() => { void applyTrace() }} disabled={traceBusy}
                className="h-8 px-4 rounded text-xs font-medium hover:brightness-110 disabled:opacity-60"
                style={{ background: C.accent, color: '#fff' }}>
                {traceBusy ? '…' : t('filt_apply')}
              </button>
              <button onClick={() => setTraceDlg(null)} className="h-8 px-4 rounded text-xs hover:brightness-110"
                style={{ background: C.toolbar, color: C.text, border: `1px solid ${C.border}` }}>{t('common_cancel')}</button>
            </div>
          </div>
        </div>
        )
      })()}
      {/* Corner angle editor: set the interior angle of the double-clicked / right-clicked
          vertex via a boxed slider (editable field). Live preview; Cancel pops the undo
          step pushed on open. */}
      {angleDlg && (() => {
        const cancel = () => { const pre = past.current.pop(); if (pre) setPageData(pre); setAngleDlg(null) }
        return (
        <div className="fixed inset-0 z-50 flex items-center justify-center" style={{ background: 'rgba(0,0,0,0.45)' }} onClick={cancel}>
          <div className="rounded-xl shadow-2xl" style={{ background: C.panel, border: `1px solid ${C.border}`, width: 320 }} onClick={e => e.stopPropagation()}>
            <div className="flex items-center px-4 py-2.5" style={{ borderBottom: `1px solid ${C.border}` }}>
              <span className="text-xs font-medium" style={{ color: C.text }}>{t('apex_edit_angle')}</span>
            </div>
            <div className="px-4 py-4 flex flex-col gap-3.5">
              <RangeSlider variant="boxed" min={1} max={179} step={0.5}
                value={angleDlg.value}
                format={v => `${Number.isInteger(v) ? v : v.toFixed(1)}°`}
                minLabel="1°" maxLabel="179°" accent={C.accent}
                onChange={v => { setAngleDlg(d => d && { ...d, value: v }); applyCornerAngle(angleDlg.srcId, angleDlg.ptIndex, v, angleDlg.strat, angleDlg.base) }}
                aria-label={t('apex_edit_angle')} />
              {/* Which neighbour absorbs the induced cascade. */}
              <div className="flex flex-col gap-1.5">
                <span className="text-[11px]" style={{ color: C.textDim }}>{t('apex_angle_propagate')}</span>
                <div className="flex gap-1">
                  {([['out', t('apex_angle_out')], ['in', t('apex_angle_in')], ['split', t('apex_angle_split')]] as [AngleStrat, string][]).map(([s, label]) => (
                    <button key={s} onClick={() => { setAngleDlg(d => d && { ...d, strat: s }); applyCornerAngle(angleDlg.srcId, angleDlg.ptIndex, angleDlg.value, s, angleDlg.base) }}
                      className="flex-1 h-7 rounded text-[11px] hover:brightness-110"
                      style={angleDlg.strat === s
                        ? { background: C.accent, color: '#fff', border: `1px solid ${C.accent}` }
                        : { background: C.toolbar, color: C.text, border: `1px solid ${C.border}` }}>{label}</button>
                  ))}
                </div>
              </div>
            </div>
            <div className="flex items-center justify-end gap-2 px-4 py-2.5" style={{ borderTop: `1px solid ${C.border}` }}>
              <button onClick={cancel} className="h-8 px-4 rounded text-xs hover:brightness-110"
                style={{ background: C.toolbar, color: C.text, border: `1px solid ${C.border}` }}>{t('common_cancel')}</button>
              <button onClick={() => setAngleDlg(null)} className="h-8 px-4 rounded text-xs font-medium hover:brightness-110"
                style={{ background: C.accent, color: '#fff' }}>{t('common_confirm')}</button>
            </div>
          </div>
        </div>
        )
      })()}
      {distortDlg && (() => {
        const cancel = () => { const pre = past.current.pop(); if (pre) setPageData(pre); setDistortDlg(null); distortBaseRef.current = null }
        const fx = distortDlg.fx
        const jitter = fx === 'roughen' || fx === 'zigzag'
        const rng = fx === 'twist' ? { min: -360, max: 360, u: '°' } : fx === 'pucker' ? { min: -100, max: 100, u: '%' } : { min: 0, max: 100, u: '%' }
        return (
        <div className="fixed inset-0 z-50 flex items-center justify-center" style={{ background: 'rgba(0,0,0,0.45)' }} onClick={cancel}>
          <div className="rounded-xl shadow-2xl" style={{ background: C.panel, border: `1px solid ${C.border}`, width: 320 }} onClick={e => e.stopPropagation()}>
            <div className="flex items-center px-4 py-2.5" style={{ borderBottom: `1px solid ${C.border}` }}>
              <span className="text-xs font-medium" style={{ color: C.text }}>{t(`apex_fx_${fx}` as 'apex_fx_twist')}</span>
            </div>
            <div className="px-4 py-4 flex flex-col gap-3.5">
              <div className="flex flex-col gap-1.5">
                <span className="text-[11px]" style={{ color: C.textDim }}>{t('apex_fx_amount')}</span>
                <RangeSlider variant="boxed" min={rng.min} max={rng.max} step={1}
                  value={distortDlg.amount} format={v => `${Math.round(v)}${rng.u}`}
                  minLabel={`${rng.min}${rng.u}`} maxLabel={`${rng.max}${rng.u}`} accent={C.accent}
                  onChange={v => { setDistortDlg(d => d && { ...d, amount: v }); applyDistort(fx, v, distortDlg.detail) }}
                  aria-label={t('apex_fx_amount')} />
              </div>
              {jitter && (
                <div className="flex flex-col gap-1.5">
                  <span className="text-[11px]" style={{ color: C.textDim }}>{t('apex_fx_detail')}</span>
                  <RangeSlider variant="boxed" min={1} max={20} step={1}
                    value={distortDlg.detail} format={v => `${Math.round(v)}`}
                    minLabel="1" maxLabel="20" accent={C.accent}
                    onChange={v => { setDistortDlg(d => d && { ...d, detail: v }); applyDistort(fx, distortDlg.amount, v) }}
                    aria-label={t('apex_fx_detail')} />
                </div>
              )}
            </div>
            <div className="flex items-center justify-end gap-2 px-4 py-2.5" style={{ borderTop: `1px solid ${C.border}` }}>
              <button onClick={cancel} className="h-8 px-4 rounded text-xs hover:brightness-110"
                style={{ background: C.toolbar, color: C.text, border: `1px solid ${C.border}` }}>{t('common_cancel')}</button>
              <button onClick={() => { setDistortDlg(null); distortBaseRef.current = null }} className="h-8 px-4 rounded text-xs font-medium hover:brightness-110"
                style={{ background: C.accent, color: '#fff' }}>{t('common_confirm')}</button>
            </div>
          </div>
        </div>
        )
      })()}
      {/* Symmetry dialog: EDIT a selected symmetry container, or CREATE one from
          the selection / set the drawing mode. Radial count is free (2-72); the
          container centre is a draggable handle on the canvas. */}
      {symDlg && (() => {
        const selCont = pageData.elements.find(e => e.type === 'symmetry' && selectedIds.includes(e.id)) as SymmetryElement | undefined
        const curMode = selCont ? selCont.symMode : (symLive === 'off' ? 'v' : symLive)
        const curCount = selCont ? selCont.symCount : symCount
        const setMode = (m: 'off' | 'v' | 'h' | 'vh' | 'radial') => selCont ? (m !== 'off' && updateSym(selCont.id, { symMode: m })) : setSymLive(m)
        const setCount = (n: number) => selCont ? updateSym(selCont.id, { symCount: n }) : setSymCount(n)
        return (
        <div className="fixed inset-0 z-50 flex items-center justify-center" style={{ background: 'rgba(0,0,0,0.45)' }} onClick={() => setSymDlg(false)}>
          <div className="rounded-xl shadow-2xl" style={{ background: C.panel, border: `1px solid ${C.border}`, width: 440 }} onClick={e => e.stopPropagation()}>
            <div className="flex items-center px-4 py-2.5" style={{ borderBottom: `1px solid ${C.border}` }}>
              <span className="flex-1 text-center text-xs font-semibold" style={{ color: C.text }}>{selCont ? t('apex_symmetry_obj') : t('apex_live_sym_title')}</span>
              <button onClick={() => setSymDlg(false)} className="w-6 h-6 rounded flex items-center justify-center hover:bg-white/10" style={{ color: C.textDim }}>✕</button>
            </div>
            <div className="px-4 py-3 flex flex-col gap-3">
              <div className="flex items-center gap-1.5 flex-wrap">
                {([...(selCont ? [] : [['off', t('apex_sym_off')]]), ['v', t('apex_sym_v')], ['h', t('apex_sym_h')], ['vh', t('apex_sym_vh')], ['radial', t('apex_sym_radial')]] as ['off' | 'v' | 'h' | 'vh' | 'radial', string][]).map(([m, label]) => {
                  const active = selCont ? curMode === m : symLive === m
                  return (
                  <button key={m} onClick={() => setMode(m)}
                    className="h-7 px-2.5 rounded text-xs transition-colors"
                    style={{ background: active ? C.accent : C.toolbar, color: active ? '#fff' : C.text }}>
                    {label}
                  </button>
                )})}
              </div>
              {curMode === 'radial' && (
                <div className="flex items-center gap-2">
                  <span className="text-xs flex-1" style={{ color: C.text }}>{t('apex_radial_count')}</span>
                  <RangeSlider min={2} max={72} step={1} value={curCount} onChange={setCount}
                    accent={C.accent} trackColor="rgba(255,255,255,0.15)" aria-label={t('apex_radial_count')} className="w-44" />
                  <input type="number" min={2} max={72} value={curCount}
                    onChange={e => setCount(Math.max(2, Math.min(72, Number(e.target.value))))}
                    className="w-14 px-1.5 py-1 rounded text-right text-xs outline-none"
                    style={{ background: '#2c2c2c', border: `1px solid ${C.border}`, color: C.text }} />
                </div>
              )}
              <span className="text-[11px]" style={{ color: C.textDim }}>
                {selCont ? t('apex_sym_hint_edit') : t('apex_sym_hint_create')}
              </span>
            </div>
            <div className="flex items-center gap-2 px-4 py-2.5" style={{ borderTop: `1px solid ${C.border}` }}>
              {selCont ? (
                <button onClick={() => { releaseSym([selCont.id]); setSymDlg(false) }}
                  className="h-8 px-3 rounded text-xs hover:brightness-110"
                  style={{ background: C.toolbar, color: C.text, border: `1px solid ${C.border}` }}>{t('apex_sym_release')}</button>
              ) : (
                <button onClick={() => { createSymmetry(curMode, curCount); setSymDlg(false) }}
                  disabled={!selectedIds.length}
                  className="h-8 px-3 rounded text-xs font-medium hover:brightness-110 disabled:opacity-50"
                  style={{ background: C.accent, color: '#fff' }}>{t('apex_sym_create')}</button>
              )}
              <div style={{ flex: 1 }} />
              <button onClick={() => setSymDlg(false)} className="h-8 px-4 rounded text-xs hover:brightness-110"
                style={{ background: C.toolbar, color: C.text, border: `1px solid ${C.border}` }}>{selCont ? t('filt_apply') : t('common_cancel')}</button>
            </div>
          </div>
        </div>
        )
      })()}
      {/* Symmetry tool dialogs (Mirror / Radial repeat / Grid repeat). */}
      {(mirrorDlg || radialDlg || gridDlg) && (() => {
        const title = mirrorDlg ? t('apex_mirror_title') : radialDlg ? t('apex_radial_title') : t('apex_grid_title')
        const close = () => { setMirrorDlg(false); setRadialDlg(false); setGridDlg(false) }
        const numRow = (label: string, val: number, set: (v: number) => void, min: number, max: number) => (
          <div key={label} className="flex items-center gap-2">
            <span className="text-xs flex-1" style={{ color: C.text }}>{label}</span>
            <RangeSlider min={min} max={max} step={1} value={val} onChange={set}
              accent={C.accent} trackColor="rgba(255,255,255,0.15)" aria-label={label} className="w-44" />
            <input type="number" min={min} max={max} value={Math.round(val)}
              onChange={e => set(Math.max(min, Math.min(max, Number(e.target.value))))}
              className="w-14 px-1.5 py-1 rounded text-right text-xs outline-none"
              style={{ background: '#2c2c2c', border: `1px solid ${C.border}`, color: C.text }} />
          </div>
        )
        const btn = (label: string, cb: () => void, primary = false) => (
          <button key={label} onClick={cb} className="h-8 px-4 rounded text-xs hover:brightness-110"
            style={{ background: primary ? C.accent : C.toolbar, color: primary ? '#fff' : C.text, border: `1px solid ${C.border}`, fontWeight: primary ? 600 : 400 }}>
            {label}
          </button>
        )
        return (
          <div className="fixed inset-0 z-50 flex items-center justify-center" style={{ background: 'rgba(0,0,0,0.45)' }} onClick={close}>
            <div className="rounded-xl shadow-2xl" style={{ background: C.panel, border: `1px solid ${C.border}`, width: 420 }} onClick={e => e.stopPropagation()}>
              <div className="flex items-center px-4 py-2.5" style={{ borderBottom: `1px solid ${C.border}` }}>
                <span className="flex-1 text-center text-xs font-semibold" style={{ color: C.text }}>{title}</span>
                <button onClick={close} className="w-6 h-6 rounded flex items-center justify-center hover:bg-white/10" style={{ color: C.textDim }}>✕</button>
              </div>
              <div className="px-4 py-3 flex flex-col gap-3">
                {mirrorDlg && <>
                  <div className="flex items-center gap-1.5">
                    {([['v', t('apex_axis_v')], ['h', t('apex_axis_h')], ['angle', t('apex_axis_angle')]] as ['v' | 'h' | 'angle', string][]).map(([m, label]) => (
                      <button key={m} onClick={() => setMirrorAxis(m)}
                        className="h-7 px-2.5 rounded text-xs transition-colors"
                        style={{ background: mirrorAxis === m ? C.accent : C.toolbar, color: mirrorAxis === m ? '#fff' : C.text }}>
                        {label}
                      </button>
                    ))}
                  </div>
                  {mirrorAxis === 'angle' && numRow(t('apex_angle'), mirrorAngle, setMirrorAngle, -90, 90)}
                </>}
                {radialDlg && <>
                  {numRow(t('apex_radial_count'), radialCount, setRadialCount, 2, 72)}
                  {numRow(t('apex_radial_radius'), radialRadius, setRadialRadius, 0, 800)}
                </>}
                {gridDlg && <>
                  {numRow(t('apex_grid_rows'), gridRows, setGridRows, 1, 40)}
                  {numRow(t('apex_grid_cols'), gridCols, setGridCols, 1, 40)}
                  {numRow(t('apex_grid_gap_h'), gridGapX, setGridGapX, 0, 400)}
                  {numRow(t('apex_grid_gap_v'), gridGapY, setGridGapY, 0, 400)}
                </>}
              </div>
              <div className="flex items-center justify-end gap-2 px-4 py-2.5" style={{ borderTop: `1px solid ${C.border}` }}>
                {mirrorDlg && btn(t('apex_ctx_copy'), () => applyMirror(true), true)}
                {mirrorDlg && btn(t('filt_apply'), () => applyMirror(false))}
                {radialDlg && btn(t('filt_apply'), applyRadial, true)}
                {gridDlg && btn(t('filt_apply'), applyGrid, true)}
                {btn(t('common_cancel'), close)}
              </div>
            </div>
          </div>
        )
      })()}
      {ctx.menu}
    </Shell>
  )}
