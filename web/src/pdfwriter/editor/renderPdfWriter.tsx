import { useConfirm } from '@kubuno/sdk'
import type { PdfDocument, PdfSignature } from '../../api'
import type { UseMutationResult } from '@tanstack/react-query'
import type { TFunction } from 'i18next'
import type { Dispatch, SetStateAction, RefObject } from 'react'
import type { NavigateFunction } from 'react-router-dom'
import type { PDFDocumentProxy } from 'pdfjs-dist'
import {
  Save, Download, ZoomIn, ZoomOut, Trash2, ChevronLeft, ChevronRight, MousePointer2, Type,
  Highlighter, Underline, Strikethrough, MessageSquare, Pen, Square, Circle, Minus, MoveRight,
  Stamp, PenLine, TextCursorInput, CheckSquare, Loader2, X, Star, Image as ImageIcon, Wand2, Undo2,
  Redo2, Copy, ArrowUp, ArrowDown, Hand, Maximize2, Check, ScanText, Printer, Scissors,
  ClipboardPaste, AlignStartVertical, AlignCenterVertical, AlignEndVertical, AlignStartHorizontal,
  AlignCenterHorizontal, AlignEndHorizontal, AlignHorizontalSpaceBetween,
  AlignVerticalSpaceBetween,
} from 'lucide-react'
import { type Annotation } from '../../api'
import { ConfirmDialog } from '@ui'
import { Button, MenuDropdown, type MenuItem } from '@ui'
import { C, EditorShell, DockArea, ColorField, paintsharpMenus } from '../../ui'
import { type OcrLang } from '../pdfOcr'
import { PdfSignatureDialog, type PlacedSignature } from '../PdfSignatureDialog'
import { Tool, STAMP_TYPES, AlignKind } from './constants'

export interface RenderPdfWriterProps {
  navigate: NavigateFunction
  titleDraft: string
  setTitleDraft: Dispatch<SetStateAction<string>>
  commitTitle: () => void
  t: TFunction<"paintsharp", undefined>
  currentPage: number
  totalPages: number
  starMut: UseMutationResult<unknown, Error, boolean, unknown>
  docData: PdfDocument | undefined
  trashMut: UseMutationResult<unknown, Error, void, unknown>
  handleSave: () => void
  handleExport: () => Promise<void>
  handlePrint: () => Promise<void>
  undo: () => void
  redo: () => void
  canUndo: boolean
  canRedo: boolean
  cutSelection: () => void
  selectedIds: string[]
  copySelection: () => void
  pasteClipboard: () => void
  clipCount: number
  selectedId: string | null
  duplicateAnn: (aid: string) => void
  setSelectedIds: Dispatch<SetStateAction<string[]>>
  annotations: Annotation[]
  deleteSelected: () => void
  setActiveTool: Dispatch<SetStateAction<Tool>>
  addImageFromPicker: () => Promise<void>
  setShowStampPicker: Dispatch<SetStateAction<boolean>>
  setShowSigPanel: Dispatch<SetStateAction<boolean>>
  addPageMut: UseMutationResult<unknown, Error, number, unknown>
  deletePageMut: UseMutationResult<unknown, Error, number, unknown>
  rotatePagePlus90: (n: number) => Promise<void>
  setCurrentPage: Dispatch<SetStateAction<number>>
  setOcrDialog: Dispatch<SetStateAction<boolean>>
  pdfDoc: PDFDocumentProxy | null
  ocrRunning: boolean
  editMode: boolean
  enableEditMode: () => Promise<void>
  converting: boolean
  zoomBy: (factor: number) => void
  fitToPage: () => void
  fitToWidth: () => void
  zoomTo: (next: number, cx?: number, cy?: number) => void
  setZoomMenu: Dispatch<SetStateAction<{ x: number; y: number; } | null>>
  scale: number
  printing: boolean
  exporting: boolean
  saving: boolean
  dirty: boolean
  setHandTool: Dispatch<SetStateAction<boolean>>
  handTool: boolean
  activeTool: Tool
  pdfPanels: { pages: { label: string; render: () => React.JSX.Element; }; properties: { label: string; render: () => React.JSX.Element; }; }
  scrollRef: RefObject<HTMLDivElement | null>
  panActive: boolean
  panning: boolean
  startPan: (clientX: number, clientY: number) => void
  loading: boolean
  canvasRef: RefObject<HTMLCanvasElement | null>
  drawCanvasRef: RefObject<HTMLCanvasElement | null>
  overlayRef: RefObject<SVGSVGElement | null>
  canvasCursor: "text" | "copy" | "grabbing" | "grab" | "crosshair" | "default"
  handleCanvasMouseDown: (e: React.MouseEvent) => void
  handleCanvasMouseMove: (e: React.MouseEvent) => void
  elDragRef: RefObject<{ id: string; mode: "move" | "resize" | "rotate"; handle?: string; startX: number; startY: number; orig: { x: number; y: number; width: number; height: number; }; origRot?: number; center?: { x: number; y: number; }; startAngle?: number; group?: { id: string; x: number; y: number; }[]; moved?: boolean; } | null>
  marqueeStartRef: RefObject<{ x: number; y: number; } | null>
  coordsFromEvent: (e: React.MouseEvent) => { x: number; y: number; }
  pxToPoint: (px: number) => number
  hitTestR: (a: Annotation, pt: { x: number; y: number; }) => boolean
  handleCanvasMouseUp: (e: React.MouseEvent) => void
  selectOnly: (id: string | null) => void
  snapshot: () => void
  setEditingTextId: Dispatch<SetStateAction<string | null>>
  updateAnn: (aid: string, patch: Record<string, unknown>) => void
  setCtxMenu: Dispatch<SetStateAction<{ x: number; y: number; id: string; } | null>>
  renderAnnotations: () => (React.JSX.Element | null)[]
  renderResizeHandles: () => React.JSX.Element | null
  renderShapeDraft: () => React.JSX.Element | null
  renderGuides: () => React.JSX.Element | null
  renderMarquee: () => React.JSX.Element | null
  editingTextId: string | null
  ctxMenu: { x: number; y: number; id: string; } | null
  alignSelected: (kind: AlignKind) => void
  distributeSelected: (axis: "h" | "v") => void
  reorderAnn: (aid: string, mode: "front" | "back" | "forward" | "backward") => void
  zoomMenu: { x: number; y: number; } | null
  ocrDialog: boolean
  ocrLang: OcrLang
  setOcrLang: Dispatch<SetStateAction<OcrLang>>
  ocrScope: "page" | "doc"
  setOcrScope: Dispatch<SetStateAction<"page" | "doc">>
  ocrMode: "invisible" | "editable"
  setOcrMode: Dispatch<SetStateAction<"invisible" | "editable">>
  runOcr: (opts: { lang: OcrLang; scope: "page" | "doc"; mode: "editable" | "invisible"; }) => Promise<void>
  ocrResultMsg: string | null
  setOcrResultMsg: Dispatch<SetStateAction<string | null>>
  ocrStatus: string
  ocrPct: number
  showStampPicker: boolean
  setActiveStamp: Dispatch<SetStateAction<string>>
  activeStamp: string
  customStampText: string
  setCustomStampText: Dispatch<SetStateAction<string>>
  customStampColor: string
  setCustomStampColor: Dispatch<SetStateAction<string>>
  showSigPanel: boolean
  sigsData: PdfSignature[] | undefined
  createSigMut: UseMutationResult<unknown, Error, { name: string; sig_type: string; data: string; }, unknown>
  startSigPlacement: (sig: PlacedSignature) => void
  deleteSigMut: UseMutationResult<unknown, Error, string, unknown>
  confirmState: ReturnType<typeof useConfirm>['confirmState']
  handleConfirm: () => void
  handleCancel: () => void
}

export function renderPdfWriter(p: RenderPdfWriterProps) {
  const { navigate, titleDraft, setTitleDraft, commitTitle, t, currentPage, totalPages, starMut, docData, trashMut, handleSave, handleExport, handlePrint, undo, redo, canUndo, canRedo, cutSelection, selectedIds, copySelection, pasteClipboard, clipCount, selectedId, duplicateAnn, setSelectedIds, annotations, deleteSelected, setActiveTool, addImageFromPicker, setShowStampPicker, setShowSigPanel, addPageMut, deletePageMut, rotatePagePlus90, setCurrentPage, setOcrDialog, pdfDoc, ocrRunning, editMode, enableEditMode, converting, zoomBy, fitToPage, fitToWidth, zoomTo, setZoomMenu, scale, printing, exporting, saving, dirty, setHandTool, handTool, activeTool, pdfPanels, scrollRef, panActive, panning, startPan, loading, canvasRef, drawCanvasRef, overlayRef, canvasCursor, handleCanvasMouseDown, handleCanvasMouseMove, elDragRef, marqueeStartRef, coordsFromEvent, pxToPoint, hitTestR, handleCanvasMouseUp, selectOnly, snapshot, setEditingTextId, updateAnn, setCtxMenu, renderAnnotations, renderResizeHandles, renderShapeDraft, renderGuides, renderMarquee, editingTextId, ctxMenu, alignSelected, distributeSelected, reorderAnn, zoomMenu, ocrDialog, ocrLang, setOcrLang, ocrScope, setOcrScope, ocrMode, setOcrMode, runOcr, ocrResultMsg, setOcrResultMsg, ocrStatus, ocrPct, showStampPicker, setActiveStamp, activeStamp, customStampText, setCustomStampText, customStampColor, setCustomStampColor, showSigPanel, sigsData, createSigMut, startSigPlacement, deleteSigMut, confirmState, handleConfirm, handleCancel } = p
return (
    <>
      <EditorShell theme={C}
        chromeless
        topbarHeight={64}
        onBack={() => navigate('/paintsharp/pdfwriter')}
        title={titleDraft}
        onTitleChange={setTitleDraft}
        onTitleCommit={commitTitle}
        titlePlaceholder={t('common_untitled', { defaultValue: 'Sans titre' })}
        subtitle="PdfWriter"
        docInfo={`${currentPage} / ${totalPages}`}
        titleActions={(
          <button
            onClick={() => starMut.mutate(!docData?.is_starred)}
            title={docData?.is_starred ? t('pdf_unstar', { defaultValue: 'Retirer des favoris' }) : t('pdf_star', { defaultValue: 'Ajouter aux favoris' })}
            className="p-1.5 rounded hover:bg-white/10 flex-shrink-0 transition-colors"
            style={{ color: docData?.is_starred ? '#f9ab00' : C.textDim }}>
            <Star size={15} fill={docData?.is_starred ? 'currentColor' : 'none'} />
          </button>
        )}
        onDelete={() => trashMut.mutate()}
        deleteTitle={t('pdf_move_to_trash', { defaultValue: 'Mettre à la corbeille' })}
        deleteConfirm={{
          title: t('pdf_delete_confirm_title', { defaultValue: 'Supprimer ce document ?' }),
          message: t('pdf_delete_confirm_msg', { defaultValue: 'Le document sera déplacé dans la corbeille.' }),
          confirmLabel: t('common_delete', { defaultValue: 'Supprimer' }),
          variant: 'danger',
        }}
        menus={paintsharpMenus(t, {
          onSave:   handleSave,
          onExport: handleExport, exportLabel: t('common_export'),
          fileExtra: [
            { label: t('pdf_print', { defaultValue: 'Imprimer…' }), onClick: handlePrint, shortcut: 'Ctrl+P' },
          ],
          onClose:  () => navigate('/paintsharp/pdfwriter'),
          onUndo: undo, onRedo: redo, canUndo, canRedo,
          editExtra: [
            { label: t('common_cut', { defaultValue: 'Couper' }), onClick: cutSelection, disabled: !selectedIds.length, shortcut: 'Ctrl+X' },
            { label: t('common_copy', { defaultValue: 'Copier' }), onClick: copySelection, disabled: !selectedIds.length, shortcut: 'Ctrl+C' },
            { label: t('common_paste', { defaultValue: 'Coller' }), onClick: pasteClipboard, disabled: clipCount === 0, shortcut: 'Ctrl+V' },
            { label: t('common_duplicate', { defaultValue: 'Dupliquer' }), onClick: () => { if (selectedId) duplicateAnn(selectedId) }, disabled: !selectedId, shortcut: 'Ctrl+D' },
            'sep',
            { label: t('pdf_select_all', { defaultValue: 'Tout sélectionner' }), onClick: () => setSelectedIds(annotations.map(a => a.id)), shortcut: 'Ctrl+A' },
            { label: t('common_delete', { defaultValue: 'Supprimer' }), onClick: deleteSelected, disabled: !selectedIds.length, shortcut: 'Suppr' },
          ],
          extraMenus: [
            { label: t('pdf_menu_insert', { defaultValue: 'Insertion' }), items: [
              { label: t('pdf_tool_text', { defaultValue: 'Zone de texte' }), onClick: () => setActiveTool('text') },
              { label: t('pdf_add_image', { defaultValue: 'Image' }), onClick: () => { void addImageFromPicker() } },
              { label: t('pdf_tool_sticky_note', { defaultValue: 'Note' }), onClick: () => setActiveTool('sticky-note') },
              'sep',
              { label: t('pdf_tool_stamp', { defaultValue: 'Tampon' }), onClick: () => { setShowStampPicker(true) } },
              { label: t('pdf_tool_signature', { defaultValue: 'Signature' }), onClick: () => setShowSigPanel(true) },
              'sep',
              { label: t('pdf_tool_form_text', { defaultValue: 'Champ texte' }), onClick: () => setActiveTool('form-text') },
              { label: t('pdf_tool_form_checkbox', { defaultValue: 'Case à cocher' }), onClick: () => setActiveTool('form-checkbox') },
            ] },
            { label: t('pdf_menu_page', { defaultValue: 'Page' }), items: [
              { label: t('pdf_add_after', { defaultValue: 'Ajouter une page après' }), onClick: () => addPageMut.mutate(currentPage) },
              { label: t('pdf_delete_page', { defaultValue: 'Supprimer la page' }), onClick: () => deletePageMut.mutate(currentPage), disabled: totalPages <= 1 },
              { label: t('pdf_rotate_90', { defaultValue: 'Pivoter de 90°' }), onClick: () => rotatePagePlus90(currentPage) },
              'sep',
              { label: t('pdf_prev_page', { defaultValue: 'Page précédente' }), onClick: () => setCurrentPage(n => Math.max(1, n - 1)), disabled: currentPage <= 1, shortcut: 'PgUp' },
              { label: t('pdf_next_page', { defaultValue: 'Page suivante' }), onClick: () => setCurrentPage(n => Math.min(totalPages, n + 1)), disabled: currentPage >= totalPages, shortcut: 'PgDn' },
            ] },
            { label: t('pdf_menu_tools', { defaultValue: 'Outils' }), items: [
              { label: t('pdf_ocr_menu', { defaultValue: 'Reconnaître le texte (OCR)…' }), onClick: () => setOcrDialog(true), disabled: !pdfDoc || ocrRunning },
              ...(!editMode ? [{ label: t('pdf_edit_content', { defaultValue: 'Modifier le contenu' }), onClick: enableEditMode, disabled: converting }] : []),
            ] },
          ],
          onZoomIn:  () => zoomBy(1.15),
          onZoomOut: () => zoomBy(1 / 1.15),
          onFit: fitToPage,
          viewExtra: [
            { label: t('pdf_fit_width', { defaultValue: 'Ajuster à la largeur' }), onClick: fitToWidth },
            { label: t('pdf_zoom_100', { defaultValue: 'Taille réelle (100 %)' }), onClick: () => zoomTo(1), shortcut: 'Ctrl+0' },
          ],
        })}
        topbarActions={<>
        <div className="flex items-center gap-1 bg-[#2a2a2a] rounded-lg px-1">
          <button onClick={() => zoomBy(1 / 1.15)} title={t('pdf_zoom_out', { defaultValue: 'Zoom arrière (Ctrl -)' })}
                  className="p-1.5 rounded hover:bg-[#454545] text-[#8e8e8e]">
            <ZoomOut size={14} />
          </button>
          <button
            onClick={(e) => { const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); setZoomMenu({ x: r.left, y: r.bottom + 4 }) }}
            title={t('pdf_zoom_presets', { defaultValue: 'Niveau de zoom' })}
            className="text-xs text-[#8e8e8e] w-14 text-center hover:bg-[#454545] rounded py-1"
          >
            {Math.round(scale * 100)}%
          </button>
          <button onClick={() => zoomBy(1.15)} title={t('pdf_zoom_in', { defaultValue: 'Zoom avant (Ctrl +)' })}
                  className="p-1.5 rounded hover:bg-[#454545] text-[#8e8e8e]">
            <ZoomIn size={14} />
          </button>
          <button onClick={fitToWidth} title={t('pdf_fit_width', { defaultValue: 'Ajuster à la largeur' })}
                  className="p-1.5 rounded hover:bg-[#454545] text-[#8e8e8e]">
            <Maximize2 size={13} className="rotate-45" />
          </button>
        </div>

        {/* Page navigation (editable number, Acrobat-style) */}
        <div className="flex items-center gap-1 bg-[#2a2a2a] rounded-lg px-1">
          <button
            onClick={() => setCurrentPage(n => Math.max(1, n - 1))}
            disabled={currentPage <= 1}
            className="p-1.5 rounded hover:bg-[#454545] text-[#8e8e8e] disabled:opacity-30"
          >
            <ChevronLeft size={14} />
          </button>
          <input
            key={`pg-${currentPage}`}
            defaultValue={currentPage}
            onKeyDown={(e) => {
              e.stopPropagation()
              if (e.key === 'Enter') {
                const v = parseInt((e.target as HTMLInputElement).value, 10)
                if (!Number.isNaN(v)) setCurrentPage(Math.min(totalPages, Math.max(1, v)))
                ;(e.target as HTMLInputElement).blur()
              }
            }}
            onBlur={(e) => { e.target.value = String(currentPage) }}
            title={t('pdf_goto_page', { defaultValue: 'Aller à la page…' })}
            className="w-9 text-xs text-center bg-transparent text-[#d6d6d6] outline-none rounded py-1 hover:bg-[#454545] focus:bg-[#1e1e1e]"
          />
          <span className="text-xs text-[#8e8e8e] whitespace-nowrap pr-1">/ {totalPages}</span>
          <button
            onClick={() => setCurrentPage(n => Math.min(totalPages, n + 1))}
            disabled={currentPage >= totalPages}
            className="p-1.5 rounded hover:bg-[#454545] text-[#8e8e8e] disabled:opacity-30"
          >
            <ChevronRight size={14} />
          </button>
        </div>

        <div className="w-px h-5 bg-border mx-1" />

        {/* Undo / Redo */}
        <button onClick={undo} disabled={!canUndo} title={t('pdf_undo', { defaultValue: 'Annuler (Ctrl+Z)' })}
          className="p-1.5 rounded hover:bg-[#454545] text-[#8e8e8e] disabled:opacity-30"><Undo2 size={16} /></button>
        <button onClick={redo} disabled={!canRedo} title={t('pdf_redo', { defaultValue: 'Rétablir (Ctrl+Maj+Z)' })}
          className="p-1.5 rounded hover:bg-[#454545] text-[#8e8e8e] disabled:opacity-30"><Redo2 size={16} /></button>

        <div className="w-px h-5 bg-border mx-1" />

        {/* Enable content editing on the whole document (text + image extraction) */}
        {!editMode && (
          <button
            onClick={enableEditMode}
            disabled={converting}
            title={t('pdf_edit_content_hint', { defaultValue: 'Rendre tout le PDF éditable : son contenu (texte et images) devient des éléments déplaçables/modifiables (chaque page est convertie à son ouverture)' })}
            className="flex items-center gap-1.5 px-3 py-1.5 text-sm border border-[#212121] rounded-lg
                       hover:bg-[#454545] text-[#8e8e8e] transition-colors disabled:opacity-40"
          >
            {converting ? <Loader2 size={14} className="animate-spin" /> : <Wand2 size={14} />}
            {t('pdf_edit_content', { defaultValue: 'Modifier le contenu' })}
          </button>
        )}

        {/* OCR: recognise text (Acrobat-style) */}
        <button
          onClick={() => { if (!pdfDoc || ocrRunning) return; setOcrDialog(true) }}
          disabled={!pdfDoc || ocrRunning}
          title={t('pdf_ocr_hint', { defaultValue: 'Reconnaître le texte de la page (OCR) et l’insérer comme texte éditable' })}
          className="flex items-center gap-1.5 px-3 py-1.5 text-sm border border-[#212121] rounded-lg
                     hover:bg-[#454545] text-[#8e8e8e] transition-colors disabled:opacity-40"
        >
          {ocrRunning ? <Loader2 size={14} className="animate-spin" /> : <ScanText size={14} />}
          {t('pdf_ocr', { defaultValue: 'OCR' })}
        </button>

        {/* Add an image */}
        <button
          onClick={() => { void addImageFromPicker() }}
          title={t('pdf_add_image', { defaultValue: 'Add an image' })}
          className="flex items-center gap-1.5 px-3 py-1.5 text-sm border border-[#212121] rounded-lg
                     hover:bg-[#454545] text-[#8e8e8e] transition-colors"
        >
          <ImageIcon size={14} />
          {t('pdf_add_image', { defaultValue: 'Image' })}
        </button>

        {/* Print (flattened PDF → browser print dialog) */}
        <button
          onClick={handlePrint}
          disabled={printing}
          title={t('pdf_print_hint', { defaultValue: 'Imprimer le document avec ses annotations' })}
          className="flex items-center gap-1.5 px-3 py-1.5 text-sm border border-[#212121] rounded-lg
                     hover:bg-[#454545] text-[#8e8e8e] transition-colors disabled:opacity-50"
        >
          {printing ? <Loader2 size={14} className="animate-spin" /> : <Printer size={14} />}
          {t('pdf_print_short', { defaultValue: 'Imprimer' })}
        </button>

        {/* Export a real PDF with the annotations merged */}
        <button
          onClick={handleExport}
          disabled={exporting}
          title={t('pdf_export_hint')}
          className="flex items-center gap-1.5 px-3 py-1.5 text-sm border border-[#212121] rounded-lg
                     hover:bg-[#454545] text-[#8e8e8e] transition-colors disabled:opacity-50"
        >
          {exporting ? <Loader2 size={14} className="animate-spin" /> : <Download size={14} />}
          {t('common_export')}
        </button>

        {/* Sauvegarder */}
        <Button
          size="sm"
          onClick={handleSave}
          disabled={saving || !dirty}
          loading={saving}
          icon={<Save size={14} />}
        >
          {t('common_save')}
        </Button>
        </>}
        toolRail={<>
          {/* Outil Main (pan) - comme Acrobat ; barre d'espace = pan temporaire. */}
          <button
            title={t('pdf_tool_hand', { defaultValue: 'Main (déplacer la vue) - barre d’espace' })}
            onClick={() => setHandTool(h => !h)}
            className={`w-9 h-9 flex items-center justify-center rounded-lg transition-colors ${
              handTool ? 'bg-[#5a9bdc33] text-[#5a9bdc]' : 'text-[#8e8e8e] hover:bg-[#454545]'}`}
          >
            <Hand size={16} />
          </button>
          <div className="w-6 h-px bg-border my-1" />
          {([
            { tool: 'select',          Icon: MousePointer2,  title: t('pdf_tool_select') },
            null,
            { tool: 'text',            Icon: Type,           title: t('pdf_tool_text') },
            { tool: 'highlight',       Icon: Highlighter,    title: t('pdf_tool_highlight') },
            { tool: 'underline',       Icon: Underline,      title: t('pdf_tool_underline') },
            { tool: 'strikethrough',   Icon: Strikethrough,  title: t('pdf_tool_strikethrough') },
            { tool: 'sticky-note',     Icon: MessageSquare,  title: t('pdf_tool_sticky_note') },
            null,
            { tool: 'freehand',        Icon: Pen,            title: t('pdf_tool_freehand') },
            { tool: 'rect',            Icon: Square,         title: t('pdf_tool_rect') },
            { tool: 'ellipse',         Icon: Circle,         title: t('pdf_tool_ellipse') },
            { tool: 'line',            Icon: Minus,          title: t('pdf_tool_line') },
            { tool: 'arrow',           Icon: MoveRight,      title: t('pdf_tool_arrow') },
            null,
            { tool: 'stamp',           Icon: Stamp,          title: t('pdf_tool_stamp'), action: () => setShowStampPicker(p => !p) },
            { tool: 'signature',       Icon: PenLine,        title: t('pdf_tool_signature'), action: () => setShowSigPanel(p => !p) },
            null,
            { tool: 'form-text',       Icon: TextCursorInput, title: t('pdf_tool_form_text') },
            { tool: 'form-checkbox',   Icon: CheckSquare,    title: t('pdf_tool_form_checkbox') },
          ] as (null | { tool: Tool; Icon: React.FC<{ size?: number }>; title: string; action?: () => void })[])
            .map((item, i) => {
              if (!item) return <div key={i} className="w-6 h-px bg-border my-1" />
              const { tool, Icon, title, action } = item
              return (
                <button
                  key={tool}
                  title={title}
                  onClick={() => { setHandTool(false); setActiveTool(tool); action?.() }}
                  className={`w-9 h-9 flex items-center justify-center rounded-lg transition-colors ${
                    activeTool === tool && !handTool
                      ? 'bg-[#5a9bdc33] text-[#5a9bdc]'
                      : 'text-[#8e8e8e] hover:bg-[#454545]'
                  }`}
                >
                  <Icon size={16} />
                </button>
              )
            })
          }
        </>}>
        <DockArea theme={C} storageKey="kubuno:paintsharp:pdfDockLayout" viewportBg="#e5e5e5"
          defaultArrangement={{ left: [['pages']], right: [['properties']] }} panels={pdfPanels}>
        <div
          ref={scrollRef}
          className="w-full h-full overflow-auto flex items-start justify-center py-6 px-6"
          style={{ background: '#e5e5e5', cursor: panActive ? (panning ? 'grabbing' : 'grab') : undefined }}
          onMouseDown={(e) => {
            // Pan: middle click, or left click when the Hand tool / space bar is active.
            if (e.button === 1 || (e.button === 0 && panActive)) { e.preventDefault(); startPan(e.clientX, e.clientY) }
          }}
        >
          {loading && (
            <div className="flex items-center gap-2 text-[#8e8e8e] mt-20">
              <Loader2 size={24} className="animate-spin" />
              <span className="text-sm">{t('pdf_loading_pdf')}</span>
            </div>
          )}

          {(!loading || pdfDoc) && (
            <div className="relative shadow-2xl rounded" style={{ display: 'inline-block' }}>
              {/* Canvas PDF */}
              <canvas ref={canvasRef} className="block rounded" />

              {/* Freehand drawing canvas (on top) */}
              <canvas
                ref={drawCanvasRef}
                className="absolute inset-0 rounded"
                style={{ pointerEvents: 'none' }}
              />

              {/* SVG annotations */}
              <svg
                ref={overlayRef}
                className="absolute inset-0 rounded"
                style={{ cursor: canvasCursor, overflow: 'visible', pointerEvents: panActive ? 'none' : undefined }}
                onMouseDown={handleCanvasMouseDown}
                onMouseMove={(e) => {
                  handleCanvasMouseMove(e)
                  // Hover: "move" cursor over an object (select tool, outside a drag).
                  if (activeTool === 'select' && !elDragRef.current && !marqueeStartRef.current && overlayRef.current) {
                    const { x, y } = coordsFromEvent(e)
                    const pt = { x: pxToPoint(x), y: pxToPoint(y) }
                    const over = annotations.some(a => hitTestR(a, pt))
                    overlayRef.current.style.cursor = over ? 'move' : 'default'
                  }
                }}
                onMouseUp={handleCanvasMouseUp}
                onMouseLeave={(e) => { if (elDragRef.current || marqueeStartRef.current) handleCanvasMouseUp(e) }}
                onDoubleClick={(e) => {
                  const { x, y } = coordsFromEvent(e)
                  const pt = { x: pxToPoint(x), y: pxToPoint(y) }
                  // Text / note / text field: in-place editing. Checkbox: toggle.
                  const hit = [...annotations].reverse().find(a =>
                    ['text', 'sticky-note', 'form-text', 'form-date', 'form-dropdown'].includes(a.type) && hitTestR(a, pt))
                  if (hit) { elDragRef.current = null; selectOnly(hit.id); snapshot(); setEditingTextId(hit.id); return }
                  const chk = [...annotations].reverse().find(a => a.type === 'form-checkbox' && hitTestR(a, pt))
                  if (chk) { snapshot(); updateAnn(chk.id, { value: !(chk as import('../../api').FormFieldAnnotation).value }) }
                }}
                onContextMenu={(e) => {
                  e.preventDefault()
                  const { x, y } = coordsFromEvent(e)
                  const pt = { x: pxToPoint(x), y: pxToPoint(y) }
                  const hit = [...annotations].reverse().find(a => hitTestR(a, pt))
                  if (hit) {
                    if (!selectedIds.includes(hit.id)) selectOnly(hit.id)
                    setCtxMenu({ x: e.clientX, y: e.clientY, id: hit.id })
                  } else setCtxMenu(null)
                }}
              >
                {renderAnnotations()}
                {renderResizeHandles()}
                {renderShapeDraft()}
                {renderGuides()}
                {renderMarquee()}
              </svg>

              {/* In-place editor (double-click): text, note or field value */}
              {editingTextId && (() => {
                const ann = annotations.find(x => x.id === editingTextId)
                if (!ann) return null
                if (ann.type === 'text') {
                  const a = ann as import('../../api').TextAnnotation
                  return (
                    <textarea
                      autoFocus
                      value={a.content}
                      onChange={(e) => updateAnn(a.id, { content: e.target.value })}
                      onBlur={() => setEditingTextId(null)}
                      onKeyDown={(e) => { if (e.key === 'Escape') setEditingTextId(null); e.stopPropagation() }}
                      className="absolute z-10 resize-none outline outline-2 outline-[#1a73e8] bg-white/95"
                      style={{
                        left: a.x * scale, top: a.y * scale,
                        width: Math.max(60, a.width * scale), height: Math.max(24, a.height * scale),
                        // The editing area renders the text at the SAME scale as the page
                        // (previously: fixed screen pt size, off as soon as zoom != 100%).
                        fontSize: a.fontSize * scale, fontFamily: a.fontFamily, color: a.color,
                        fontWeight: a.bold ? 'bold' : 'normal', fontStyle: a.italic ? 'italic' : 'normal',
                        textDecoration: a.underline ? 'underline' : undefined,
                        textAlign: a.align, padding: '2px', lineHeight: 1.2,
                        transform: a.rotation ? `rotate(${a.rotation}deg)` : undefined,
                        transformOrigin: 'center',
                      }}
                    />
                  )
                }
                if (ann.type === 'sticky-note') {
                  const a = ann as import('../../api').StickyNoteAnnotation
                  return (
                    <textarea
                      autoFocus
                      value={a.content}
                      placeholder={t('pdf_empty_note')}
                      onChange={(e) => updateAnn(a.id, { content: e.target.value })}
                      onBlur={() => setEditingTextId(null)}
                      onKeyDown={(e) => { if (e.key === 'Escape') setEditingTextId(null); e.stopPropagation() }}
                      className="absolute z-10 resize-none outline outline-2 outline-[#1a73e8] rounded"
                      style={{
                        left: a.x * scale + 22, top: a.y * scale,
                        width: 180, height: 100,
                        background: a.color, color: '#222', fontSize: 12, padding: 6,
                      }}
                    />
                  )
                }
                if (ann.type === 'form-text' || ann.type === 'form-date' || ann.type === 'form-dropdown') {
                  const a = ann as import('../../api').FormFieldAnnotation
                  return (
                    <input
                      autoFocus
                      value={String(a.value ?? '')}
                      onChange={(e) => updateAnn(a.id, { value: e.target.value })}
                      onBlur={() => setEditingTextId(null)}
                      onKeyDown={(e) => { if (e.key === 'Escape' || e.key === 'Enter') setEditingTextId(null); e.stopPropagation() }}
                      className="absolute z-10 outline outline-2 outline-[#1a73e8] bg-white"
                      style={{
                        left: a.x * scale, top: a.y * scale,
                        width: Math.max(60, a.width * scale), height: Math.max(20, a.height * scale),
                        fontSize: 12 * scale, color: '#333', padding: '0 4px',
                      }}
                    />
                  )
                }
                return null
              })()}
            </div>
          )}
        </div>
        </DockArea>
      </EditorShell>

      {/* ── Menu contextuel d'un objet (clic droit) - MenuDropdown de @ui ── */}
      {ctxMenu && (() => {
        const a = annotations.find(x => x.id === ctxMenu.id)
        if (!a) return null
        const multi = selectedIds.length > 1
        const items: MenuItem[] = []
        if (a.type === 'text') items.push({ type: 'action', label: t('pdf_ctx_edit_text', { defaultValue: 'Modifier le texte' }), icon: <Type size={14} />, onClick: () => { snapshot(); setEditingTextId(a.id) } })
        if (a.type === 'sticky-note') items.push({ type: 'action', label: t('pdf_ctx_edit_note', { defaultValue: 'Modifier la note' }), icon: <MessageSquare size={14} />, onClick: () => { snapshot(); setEditingTextId(a.id) } })
        items.push(
          { type: 'action', label: t('common_cut', { defaultValue: 'Couper' }), icon: <Scissors size={14} />, shortcut: 'Ctrl+X', onClick: () => cutSelection() },
          { type: 'action', label: t('common_copy', { defaultValue: 'Copier' }), icon: <Copy size={14} />, shortcut: 'Ctrl+C', onClick: () => copySelection() },
          { type: 'action', label: t('common_paste', { defaultValue: 'Coller' }), icon: <ClipboardPaste size={14} />, shortcut: 'Ctrl+V', disabled: clipCount === 0, onClick: () => pasteClipboard() },
          { type: 'action', label: t('common_duplicate', { defaultValue: 'Dupliquer' }), shortcut: 'Ctrl+D', onClick: () => duplicateAnn(a.id) },
          { type: 'separator' },
          ...(multi ? [
            {
              type: 'submenu', label: t('pdf_ctx_align', { defaultValue: 'Aligner' }), icon: <AlignStartVertical size={14} />, items: [
                { type: 'action', label: t('pdf_align_left',     { defaultValue: 'Bords gauches' }),        icon: <AlignStartVertical size={14} />,   onClick: () => alignSelected('left') },
                { type: 'action', label: t('pdf_align_center_h', { defaultValue: 'Centres (vertical)' }),   icon: <AlignCenterVertical size={14} />,  onClick: () => alignSelected('center-h') },
                { type: 'action', label: t('pdf_align_right',    { defaultValue: 'Bords droits' }),         icon: <AlignEndVertical size={14} />,     onClick: () => alignSelected('right') },
                { type: 'separator' },
                { type: 'action', label: t('pdf_align_top',      { defaultValue: 'Bords supérieurs' }),     icon: <AlignStartHorizontal size={14} />, onClick: () => alignSelected('top') },
                { type: 'action', label: t('pdf_align_center_v', { defaultValue: 'Centres (horizontal)' }), icon: <AlignCenterHorizontal size={14} />, onClick: () => alignSelected('center-v') },
                { type: 'action', label: t('pdf_align_bottom',   { defaultValue: 'Bords inférieurs' }),     icon: <AlignEndHorizontal size={14} />,   onClick: () => alignSelected('bottom') },
                { type: 'separator' },
                { type: 'action', label: t('pdf_distribute_h', { defaultValue: 'Répartir horizontalement' }), icon: <AlignHorizontalSpaceBetween size={14} />, disabled: selectedIds.length < 3, onClick: () => distributeSelected('h') },
                { type: 'action', label: t('pdf_distribute_v', { defaultValue: 'Répartir verticalement' }),   icon: <AlignVerticalSpaceBetween size={14} />,   disabled: selectedIds.length < 3, onClick: () => distributeSelected('v') },
              ],
            } as MenuItem,
            { type: 'separator' } as MenuItem,
          ] : []),
          { type: 'action', label: t('pdf_ctx_to_front', { defaultValue: 'Mettre au premier plan' }), icon: <ArrowUp size={14} />, onClick: () => reorderAnn(a.id, 'front') },
          { type: 'action', label: t('pdf_ctx_forward', { defaultValue: 'Avancer' }), onClick: () => reorderAnn(a.id, 'forward') },
          { type: 'action', label: t('pdf_ctx_backward', { defaultValue: 'Reculer' }), onClick: () => reorderAnn(a.id, 'backward') },
          { type: 'action', label: t('pdf_ctx_to_back', { defaultValue: 'Mettre à l’arrière-plan' }), icon: <ArrowDown size={14} />, onClick: () => reorderAnn(a.id, 'back') },
          { type: 'separator' },
          { type: 'action', label: t('common_delete', { defaultValue: 'Supprimer' }), icon: <Trash2 size={14} />, danger: true, shortcut: 'Suppr', onClick: () => deleteSelected() },
        )
        return <MenuDropdown items={items} pos={{ top: ctxMenu.y, left: ctxMenu.x }} onClose={() => setCtxMenu(null)} />
      })()}

      {/* ── Zoom level menu (Acrobat-style) ── */}
      {zoomMenu && (() => {
        const presets = [0.5, 0.75, 1, 1.25, 1.5, 2, 4]
        const items: MenuItem[] = [
          { type: 'action', label: t('pdf_fit_width', { defaultValue: 'Ajuster à la largeur' }), onClick: () => fitToWidth() },
          { type: 'action', label: t('pdf_fit_page', { defaultValue: 'Page entière' }), onClick: () => fitToPage() },
          { type: 'separator' },
          ...presets.map<MenuItem>(p => ({
            type: 'action',
            label: `${Math.round(p * 100)}%`,
            icon: Math.round(scale * 100) === Math.round(p * 100) ? <Check size={14} /> : undefined,
            onClick: () => zoomTo(p),
          })),
        ]
        return <MenuDropdown items={items} pos={{ top: zoomMenu.y, left: zoomMenu.x }} onClose={() => setZoomMenu(null)} />
      })()}

      {/* ── OCR options dialog (language · scope · mode) ── */}
      {ocrDialog && !ocrRunning && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 no-print"
             onClick={() => setOcrDialog(false)}>
          <div className="bg-[#323232] rounded-2xl shadow-2xl p-5 w-[400px]" onClick={e => e.stopPropagation()}>
            <div className="flex items-center gap-2 mb-4">
              <ScanText size={18} className="text-[#5a9bdc]" />
              <h3 className="text-base font-semibold text-[#d6d6d6]">{t('pdf_ocr_title', { defaultValue: 'Reconnaissance de texte' })}</h3>
            </div>
            {([
              { label: t('pdf_ocr_lang', { defaultValue: 'Langue' }), value: ocrLang, set: (v: string) => setOcrLang(v as typeof ocrLang), opts: [
                ['fra+eng', t('pdf_ocr_lang_fra_eng', { defaultValue: 'Français + Anglais' })],
                ['fra',     t('pdf_ocr_lang_fra',     { defaultValue: 'Français' })],
                ['eng',     t('pdf_ocr_lang_eng',     { defaultValue: 'Anglais' })],
              ] },
              { label: t('pdf_ocr_scope', { defaultValue: 'Portée' }), value: ocrScope, set: (v: string) => setOcrScope(v as typeof ocrScope), opts: [
                ['page', t('pdf_ocr_scope_page', { defaultValue: 'Page courante' })],
                ['doc',  t('pdf_ocr_scope_doc',  { defaultValue: 'Document entier' })],
              ] },
              { label: t('pdf_ocr_mode', { defaultValue: 'Résultat' }), value: ocrMode, set: (v: string) => setOcrMode(v as typeof ocrMode), opts: [
                ['editable',  t('pdf_ocr_mode_editable',  { defaultValue: 'Texte éditable' })],
                ['invisible', t('pdf_ocr_mode_invisible', { defaultValue: 'Couche invisible (recherchable)' })],
              ] },
            ] as { label: string; value: string; set: (v: string) => void; opts: [string, string][] }[]).map(row => (
              <div key={row.label} className="mb-3">
                <p className="text-[11px] text-[#8e8e8e] mb-1.5">{row.label}</p>
                <div className="flex gap-1.5">
                  {row.opts.map(([v, lbl]) => (
                    <button key={v} onClick={() => row.set(v)}
                            className={`flex-1 text-xs py-1.5 px-2 rounded-lg border transition-colors ${
                              row.value === v
                                ? 'bg-[#5a9bdc] border-[#5a9bdc] text-white'
                                : 'bg-[#2a2a2a] border-[#454545] text-[#8e8e8e] hover:bg-[#3a3a3a]'}`}>
                      {lbl}
                    </button>
                  ))}
                </div>
              </div>
            ))}
            <div className="flex justify-end gap-2 mt-4">
              <button onClick={() => setOcrDialog(false)}
                      className="px-3 py-1.5 text-sm rounded-lg border border-[#454545] text-[#8e8e8e] hover:bg-[#3a3a3a]">
                {t('common_cancel', { defaultValue: 'Annuler' })}
              </button>
              <button onClick={() => runOcr({ lang: ocrLang, scope: ocrScope, mode: ocrMode })}
                      className="px-3 py-1.5 text-sm rounded-lg bg-[#5a9bdc] text-white hover:bg-[#4a8bcc] flex items-center gap-1.5">
                <ScanText size={14} />
                {t('pdf_ocr_run', { defaultValue: 'Lancer l’OCR' })}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* ── OCR progress / result window ── */}
      {(ocrRunning || ocrResultMsg) && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 no-print"
             onClick={() => { if (!ocrRunning) setOcrResultMsg(null) }}>
          <div className="bg-[#323232] rounded-2xl shadow-2xl p-5 w-[380px]" onClick={e => e.stopPropagation()}>
            <div className="flex items-center gap-2 mb-3">
              <ScanText size={18} className="text-[#5a9bdc]" />
              <h3 className="text-base font-semibold text-[#d6d6d6]">{t('pdf_ocr_title', { defaultValue: 'Reconnaissance de texte' })}</h3>
            </div>
            {ocrRunning ? (
              <>
                <p className="text-xs text-[#8e8e8e] mb-2">{ocrStatus}</p>
                <div className="h-2 rounded-full bg-[#1e1e1e] overflow-hidden">
                  <div className="h-full bg-[#5a9bdc] transition-all" style={{ width: `${ocrPct}%` }} />
                </div>
                <p className="text-[11px] text-[#8e8e8e] mt-2 text-right">{ocrPct}%</p>
              </>
            ) : (
              <>
                <p className="text-sm text-[#d6d6d6] mb-4">{ocrResultMsg}</p>
                <div className="flex justify-end">
                  <Button size="sm" onClick={() => setOcrResultMsg(null)}>{t('common_ok', { defaultValue: 'OK' })}</Button>
                </div>
              </>
            )}
          </div>
        </div>
      )}
      {/* ── Picker de tampon ── */}
      {showStampPicker && (
        <div
          className="fixed left-14 top-48 bg-[#323232] border border-[#212121] rounded-xl shadow-xl z-50 p-2 w-52"
          onClick={e => e.stopPropagation()}
        >
          <div className="flex items-center justify-between mb-2 px-1">
            <span className="text-xs font-medium text-[#d6d6d6]">{t('pdf_choose_stamp')}</span>
            <button onClick={() => setShowStampPicker(false)} className="text-[#8e8e8e] hover:text-[#d6d6d6]">
              <X size={13} />
            </button>
          </div>
          <div className="flex flex-col gap-1">
            {STAMP_TYPES.map(st => (
              <button
                key={st.key}
                onClick={() => {
                  setActiveStamp(st.key)
                  setActiveTool('stamp')
                  setShowStampPicker(false)
                }}
                className={`flex items-center gap-2 px-2 py-1.5 rounded-lg text-xs transition-colors ${
                  activeStamp === st.key ? 'bg-[#454545] font-medium' : 'hover:bg-[#454545]'
                }`}
              >
                <span
                  className="text-[10px] font-bold px-1.5 py-0.5 rounded border-2"
                  style={{ color: st.color, borderColor: st.color }}
                >
                  {t(st.labelKey).slice(0, 6)}
                </span>
                <span className="text-[#8e8e8e]">{t(st.labelKey)}</span>
              </button>
            ))}
            {/* Custom stamp: free text + colour */}
            <div className="border-t border-[#212121] mt-1 pt-2 flex flex-col gap-1.5">
              <span className="text-[10px] text-[#8e8e8e] px-1">{t('pdf_stamp_custom', { defaultValue: 'Tampon personnalisé' })}</span>
              <div className="flex items-center gap-1.5 px-1">
                <input
                  value={customStampText}
                  onChange={e => setCustomStampText(e.target.value)}
                  placeholder={t('pdf_stamp_custom_text', { defaultValue: 'Texte du tampon' })}
                  className="flex-1 h-6 px-1.5 text-[11px] outline-none rounded-sm min-w-0"
                  style={{ background: '#252525', color: C.text, border: `1px solid ${C.border}` }}
                />
                <ColorField t={t} C={C} color={customStampColor} onChange={setCustomStampColor} width={24} height={22} />
              </div>
              <button
                disabled={!customStampText.trim()}
                onClick={() => { setActiveStamp('custom'); setActiveTool('stamp'); setShowStampPicker(false) }}
                className="mx-1 mb-0.5 px-2 py-1.5 rounded-lg text-xs bg-[#2a2a2a] hover:bg-[#454545] text-[#d6d6d6] disabled:opacity-40 transition-colors"
              >
                {t('pdf_stamp_use_custom', { defaultValue: 'Utiliser ce tampon' })}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* ── Signature dialog (draw / type / import, previews, management) ── */}
      {showSigPanel && (
        <PdfSignatureDialog
          t={t}
          sigs={sigsData ?? []}
          busy={createSigMut.isPending}
          onPlace={startSigPlacement}
          onSave={(d) => createSigMut.mutate(d)}
          onDelete={(sigId) => deleteSigMut.mutate(sigId)}
          onClose={() => setShowSigPanel(false)}
        />
      )}

      {confirmState && (
        <ConfirmDialog {...confirmState} onConfirm={handleConfirm} onCancel={handleCancel} />
      )}
    </>
  )
}
