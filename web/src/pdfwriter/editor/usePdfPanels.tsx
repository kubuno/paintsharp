import { useConfirm } from '@kubuno/sdk'
import type { QueryClient } from '@tanstack/react-query'
import type { UseMutationResult } from '@tanstack/react-query'
import type { TFunction } from 'i18next'
import type { Dispatch, SetStateAction } from 'react'
import type { PdfDocument } from '../../api'
import { useEffect, useRef, useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import type { PDFDocumentProxy } from 'pdfjs-dist'
import {
  RotateCw, Plus, Trash2, Underline, X, Bold, Italic, TextAlignStart, TextAlignCenter,
  TextAlignEnd, AlignStartVertical, AlignCenterVertical, AlignEndVertical, AlignStartHorizontal,
  AlignCenterHorizontal, AlignEndHorizontal, AlignHorizontalSpaceBetween,
  AlignVerticalSpaceBetween,
} from 'lucide-react'
import { pdfWriterApi, type Annotation, type TextAnnotation, type ShapeAnnotation } from '../../api'
import { RangeSlider, FontSizeField } from '@ui'
import { C, ColorField } from '../../ui'
import { AlignKind } from './constants'

export interface UsePdfPanelsProps {
  docData: PdfDocument | undefined
  id: string | undefined
  refreshDoc: () => void
  totalPages: number
  setCurrentPage: Dispatch<SetStateAction<number>>
  pdfDoc: PDFDocumentProxy | null
  currentPage: number
  t: TFunction<"paintsharp", undefined>
  rotatePagePlus90: (n: number) => Promise<void>
  deletePageMut: UseMutationResult<unknown, Error, number, unknown>
  addPageMut: UseMutationResult<unknown, Error, number, unknown>
  selectedAnn: Annotation | undefined
  selectedColor: string
  setSelectedColor: Dispatch<SetStateAction<string>>
  fontFamily: string
  setFontFamily: Dispatch<SetStateAction<string>>
  fonts: string[]
  fontSize: number
  setFontSize: Dispatch<SetStateAction<number>>
  selectedIds: string[]
  updateSelProps: (patch: Record<string, unknown>, types?: string[], burstKey?: string) => void
  selHas: (...ts: string[]) => boolean
  annotations: Annotation[]
  alignSelected: (kind: AlignKind) => void
  distributeSelected: (axis: "h" | "v") => void
  deleteSelected: () => void
  qc: QueryClient
  confirm: ReturnType<typeof useConfirm>['confirm']
}

export function usePdfPanels(p: UsePdfPanelsProps) {
  const { docData, id, refreshDoc, totalPages, setCurrentPage, pdfDoc, currentPage, t, rotatePagePlus90, deletePageMut, addPageMut, selectedAnn, selectedColor, setSelectedColor, fontFamily, setFontFamily, fonts, fontSize, setFontSize, selectedIds, updateSelProps, selHas, annotations, alignSelected, distributeSelected, deleteSelected, qc, confirm } = p
const pageMetaOf = (num: number) => docData?.pages?.find(p => p.page_number === num)
  const reorderMut = useMutation({
    mutationFn: (order: number[]) => pdfWriterApi.reorderPages(id!, order),
    onSuccess: () => refreshDoc(),
  })
  const [dragPage, setDragPage] = useState<number | null>(null)
  const [dropTarget, setDropTarget] = useState<number | null>(null)
  const handlePageDrop = (from: number, to: number) => {
    setDragPage(null); setDropTarget(null)
    if (from === to || reorderMut.isPending) return
    // New order: `order[i] = old number of the page that becomes i+1`.
    const order = Array.from({ length: totalPages }, (_, i) => i + 1)
    order.splice(from - 1, 1)
    order.splice(to - 1, 0, from)
    reorderMut.mutate(order)
    setCurrentPage(to)
  }

  const ThumbPage = ({ num }: { num: number }) => {
    const cRef = useRef<HTMLCanvasElement>(null)
    const meta = pageMetaOf(num)
    const mSrc = meta ? (meta.source_index ?? null) : num - 1
    const mRot = meta?.rotation ?? 0
    useEffect(() => {
      if (!cRef.current) return
      const canvas = cRef.current
      if (pdfDoc && mSrc != null && mSrc < pdfDoc.numPages) {
        pdfDoc.getPage(mSrc + 1).then(page => {
          const rot = (((page.rotate + mRot) % 360) + 360) % 360
          const vp = rot === page.rotate ? page.getViewport({ scale: 0.18 }) : page.getViewport({ scale: 0.18, rotation: rot })
          canvas.width  = vp.width
          canvas.height = vp.height
          page.render({ canvas, canvasContext: canvas.getContext('2d')!, viewport: vp })
        })
      } else {
        // Thumbnail of a blank page (displayed dimensions, rotation included).
        const w = meta?.width ?? 595, h = meta?.height ?? 842
        const swap = mRot % 180 !== 0
        canvas.width  = Math.round((swap ? h : w) * 0.12)
        canvas.height = Math.round((swap ? w : h) * 0.12)
        const ctx = canvas.getContext('2d')!
        ctx.fillStyle = '#ffffff'; ctx.fillRect(0, 0, canvas.width, canvas.height)
      }
    }, [num, mSrc, mRot, meta?.width, meta?.height])

    return (
      <div
        draggable
        onDragStart={(e) => { setDragPage(num); e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', String(num)) }}
        onDragOver={(e) => {
          // The dragged number is read from the DataTransfer on drop: React state is
          // only used for visual feedback (it may lag one render behind).
          if (e.dataTransfer.types.includes('text/plain')) {
            e.preventDefault(); e.dataTransfer.dropEffect = 'move'
            if (dragPage !== num) setDropTarget(num)
          }
        }}
        onDragLeave={() => { if (dropTarget === num) setDropTarget(null) }}
        onDrop={(e) => {
          e.preventDefault()
          const from = dragPage ?? parseInt(e.dataTransfer.getData('text/plain'), 10)
          if (!Number.isNaN(from) && from >= 1) handlePageDrop(from, num)
        }}
        onDragEnd={() => { setDragPage(null); setDropTarget(null) }}
        className={`group relative flex flex-col items-center gap-1 p-1.5 rounded transition-all ${
          num === currentPage ? 'bg-[#5a9bdc33] ring-1 ring-primary' : 'hover:bg-[#454545]'} ${
          dragPage === num ? 'opacity-40' : ''} ${
          dropTarget === num ? (dragPage != null && dragPage < num ? 'border-b-2 border-[#5a9bdc]' : 'border-t-2 border-[#5a9bdc]') : ''}`}
      >
        <button onClick={() => setCurrentPage(num)} className="flex flex-col items-center gap-1 cursor-grab active:cursor-grabbing">
          <canvas ref={cRef} className="rounded shadow-sm border border-[#212121] max-w-[80px]" />
          <span className="text-[10px] text-[#8e8e8e]">{num}</span>
        </button>
        {/* Hover actions: rotate / delete */}
        <div className="absolute top-1 right-1 flex gap-0.5 opacity-0 group-hover:opacity-100 transition-opacity">
          <button title={t('pdf_rotate_page')} onClick={() => rotatePagePlus90(num)}
                  className="p-1 rounded bg-[#1e1e1ecc] hover:bg-[#454545] text-[#d6d6d6]"><RotateCw size={11} /></button>
          <button title={t('pdf_delete_page')} disabled={totalPages <= 1}
                  onClick={() => deletePageMut.mutate(num)}
                  className="p-1 rounded bg-[#1e1e1ecc] hover:bg-[#3a1a1a] text-[#e84a4a] disabled:opacity-30"><Trash2 size={11} /></button>
        </div>
      </div>
    )
  }

  // ── Rendu ─────────────────────────────────────────────────────────────────

  const pdfPanels = {
    pages: { label: t('pdf_pages'), render: () => (
      <div className="flex flex-col">
        <div className="flex items-center justify-between px-2 py-1.5 border-b border-[#212121]">
          <span className="text-[11px] text-[#8e8e8e]">{t('pdf_pages')} · {totalPages}</span>
          <button title={t('pdf_add_page')} onClick={() => addPageMut.mutate(currentPage)}
                  className="flex items-center gap-1 px-1.5 py-1 rounded text-[11px] bg-[#2a2a2a] hover:bg-[#454545] text-[#d6d6d6]">
            <Plus size={12} /> {t('pdf_add_page')}
          </button>
        </div>
        <div className="flex flex-col gap-1 p-1.5 overflow-y-auto">
          {Array.from({ length: totalPages }, (_, i) => (
            <ThumbPage key={i + 1} num={i + 1} />
          ))}
        </div>
      </div>
    ) },
    properties: { label: t('pdf_properties'), render: () => (
      <div className="flex flex-col" style={{ background: C.panel }}>
            {/* ── Tool settings (defaults for the next objects) ── */}
            {!selectedAnn && (<>
            <div className="px-3 py-2 border-b border-[#212121]">
              <p className="text-[11px] text-[#8e8e8e] mb-1.5">{t('pdf_color')}</p>
              <div className="flex items-center gap-2">
                <ColorField t={t} C={C} color={selectedColor} onChange={setSelectedColor} width={32} height={32} />
                <div className="flex gap-1">
                  {['#ffff00', '#90EE90', '#ADD8E6', '#FFB6C1', '#FF8C00', '#ff0000'].map(c => (
                    <button
                      key={c}
                      onClick={() => setSelectedColor(c)}
                      className={`w-5 h-5 rounded border-2 transition-all ${
                        selectedColor === c ? 'border-[#5a9bdc] scale-110' : 'border-[#212121]'
                      }`}
                      style={{ background: c }}
                    />
                  ))}
                </div>
              </div>
            </div>
            <div className="px-3 py-2 border-b border-[#212121]">
              <p className="text-[11px] text-[#8e8e8e] mb-1.5">{t('pdf_default_font', { defaultValue: 'Police du texte' })}</p>
              <FontSizeField theme="dark" height={26} fontSize={12} fontWidth={150} sizeWidth={64}
                font={fontFamily} onFontChange={setFontFamily} fonts={fonts}
                size={String(Math.round(fontSize))} onSizeChange={v => setFontSize(Number(v))}
                sizes={[6, 8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 32, 36, 48, 72, 96]} minSize={6} maxSize={96} />
            </div>
            </>)}

            {/* ── Selected object(s) ── */}
            {selectedAnn && (
              <div className="px-3 py-2 border-b border-[#212121]">
                <p className="text-[11px] text-[#8e8e8e] mb-1.5">
                  {selectedIds.length > 1
                    ? t('pdf_selected_count', { defaultValue: '{{count}} objets sélectionnés', count: selectedIds.length })
                    : t(`pdf_anntype_${selectedAnn.type.replace(/-/g, '_')}`)}
                </p>

                {/* Geometry (single selection with a box) */}
                {selectedIds.length === 1 && (selectedAnn as { width?: number }).width != null && (() => {
                  const a = selectedAnn as unknown as { x: number; y: number; width: number; height: number; rotation?: number }
                  const num = (label: string, value: number, set: (v: number) => void, min = -10000, max = 10000) => (
                    <label className="flex items-center gap-1 text-[10px] text-[#8e8e8e]">
                      {label}
                      <input type="number" value={Math.round(value * 10) / 10}
                        onChange={e => { const v = +e.target.value; if (!Number.isNaN(v)) set(Math.max(min, Math.min(max, v))) }}
                        className="w-[52px] h-5 text-[11px] text-center outline-none rounded-sm"
                        style={{ background: '#252525', color: C.text, border: `1px solid ${C.border}` }} />
                    </label>
                  )
                  return (
                    <div className="grid grid-cols-2 gap-1.5 mb-2">
                      {num('X', a.x, v => updateSelProps({ x: v }, undefined, 'geo-x'))}
                      {num('Y', a.y, v => updateSelProps({ y: v }, undefined, 'geo-y'))}
                      {num('L', a.width, v => updateSelProps({ width: Math.max(4, v) }, undefined, 'geo-w'), 4)}
                      {num('H', a.height, v => updateSelProps({ height: Math.max(4, v) }, undefined, 'geo-h'), 4)}
                      {num('∠°', a.rotation ?? 0, v => updateSelProps({ rotation: ((v % 360) + 360) % 360 || undefined }, undefined, 'geo-r'), -360, 360)}
                    </div>
                  )
                })()}

                {/* Texte : police, taille, styles, alignement, couleurs */}
                {selHas('text') && !(selectedAnn as TextAnnotation).invisible && (() => {
                  const a = selectedAnn as TextAnnotation
                  const tgl = (active: boolean, icon: React.ReactNode, title: string, patch: Record<string, unknown>) => (
                    <button title={title} onClick={() => updateSelProps(patch, ['text'])}
                      className={`w-7 h-7 flex items-center justify-center rounded transition-colors ${
                        active ? 'bg-[#5a9bdc33] text-[#5a9bdc]' : 'text-[#8e8e8e] hover:bg-[#454545]'}`}>
                      {icon}
                    </button>
                  )
                  return (
                    <div className="flex flex-col gap-2 mb-2">
                      <FontSizeField theme="dark" height={26} fontSize={12} fontWidth={150} sizeWidth={64}
                        font={a.fontFamily} onFontChange={v => updateSelProps({ fontFamily: v }, ['text'])} fonts={fonts}
                        size={String(Math.round(a.fontSize))} onSizeChange={v => updateSelProps({ fontSize: Number(v) }, ['text'], 'fontsize')}
                        sizes={[6, 8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 32, 36, 48, 72, 96]} minSize={6} maxSize={96} />
                      <div className="flex items-center gap-1">
                        {tgl(a.bold, <Bold size={13} />, t('pdf_bold', { defaultValue: 'Gras' }), { bold: !a.bold })}
                        {tgl(a.italic, <Italic size={13} />, t('pdf_italic', { defaultValue: 'Italique' }), { italic: !a.italic })}
                        {tgl(!!a.underline, <Underline size={13} />, t('pdf_underline', { defaultValue: 'Souligné' }), { underline: !a.underline })}
                        <div className="w-px h-4 bg-[#454545] mx-0.5" />
                        {tgl(a.align === 'left', <TextAlignStart size={13} />, t('pdf_align_text_left', { defaultValue: 'Aligné à gauche' }), { align: 'left' })}
                        {tgl(a.align === 'center', <TextAlignCenter size={13} />, t('pdf_align_text_center', { defaultValue: 'Centré' }), { align: 'center' })}
                        {tgl(a.align === 'right', <TextAlignEnd size={13} />, t('pdf_align_text_right', { defaultValue: 'Aligné à droite' }), { align: 'right' })}
                      </div>
                      <div className="flex items-center gap-3">
                        <div className="flex items-center gap-1.5">
                          <span className="text-[10px] text-[#8e8e8e]">{t('pdf_text_color', { defaultValue: 'Texte' })}</span>
                          <ColorField t={t} C={C} color={a.color} onChange={v => updateSelProps({ color: v }, ['text'], 'txtcol')} width={26} height={22} />
                        </div>
                        <div className="flex items-center gap-1.5">
                          <span className="text-[10px] text-[#8e8e8e]">{t('pdf_text_bg', { defaultValue: 'Fond' })}</span>
                          <ColorField t={t} C={C} color={a.backgroundColor || '#ffffff'} onChange={v => updateSelProps({ backgroundColor: v }, ['text'], 'txtbg')} width={26} height={22} />
                          {a.backgroundColor && (
                            <button onClick={() => updateSelProps({ backgroundColor: undefined }, ['text'])}
                              title={t('pdf_no_fill', { defaultValue: 'Aucun' })}
                              className="text-[10px] text-[#8e8e8e] hover:text-[#d6d6d6] underline">{t('pdf_none', { defaultValue: 'aucun' })}</button>
                          )}
                        </div>
                      </div>
                    </div>
                  )
                })()}

                {/* Shapes: outline, thickness, stroke style, fill */}
                {selHas('rect', 'ellipse', 'line', 'arrow') && (() => {
                  const a = annotations.find(x => selectedIds.includes(x.id) && ['rect', 'ellipse', 'line', 'arrow'].includes(x.type)) as ShapeAnnotation
                  const SH = ['rect', 'ellipse', 'line', 'arrow']
                  return (
                    <div className="flex flex-col gap-2 mb-2">
                      <div className="flex items-center gap-2">
                        <span className="text-[10px] text-[#8e8e8e] w-14">{t('pdf_stroke', { defaultValue: 'Contour' })}</span>
                        <ColorField t={t} C={C} color={a.strokeColor} onChange={v => updateSelProps({ strokeColor: v }, SH, 'stroke')} width={26} height={22} />
                        <RangeSlider min={0.5} max={12} step={0.5} value={a.strokeWidth}
                          onChange={v => updateSelProps({ strokeWidth: v }, SH.concat('freehand'), 'strokew')}
                          className="flex-1" accent="#5a9bdc" trackColor="rgba(255,255,255,0.15)"
                          aria-label={t('pdf_stroke_width', { defaultValue: 'Épaisseur' })} />
                        <span className="text-xs text-[#8e8e8e] w-6 text-right">{a.strokeWidth}</span>
                      </div>
                      <div className="flex items-center gap-1">
                        {(['solid', 'dashed', 'dotted'] as const).map(ls => (
                          <button key={ls} onClick={() => updateSelProps({ lineStyle: ls === 'solid' ? undefined : ls }, SH)}
                            title={t(`pdf_line_${ls}`, { defaultValue: ls === 'solid' ? 'Continu' : ls === 'dashed' ? 'Tirets' : 'Pointillés' })}
                            className={`flex-1 h-7 flex items-center justify-center rounded transition-colors ${
                              (a.lineStyle ?? 'solid') === ls ? 'bg-[#5a9bdc33] text-[#5a9bdc]' : 'text-[#8e8e8e] hover:bg-[#454545]'}`}>
                            <svg width="34" height="6"><line x1="1" y1="3" x2="33" y2="3" stroke="currentColor" strokeWidth="2"
                              strokeDasharray={ls === 'dashed' ? '6,4' : ls === 'dotted' ? '1.5,3.5' : undefined} strokeLinecap="round" /></svg>
                          </button>
                        ))}
                      </div>
                      {['rect', 'ellipse'].includes(a.type) && (
                        <div className="flex items-center gap-2">
                          <span className="text-[10px] text-[#8e8e8e] w-14">{t('pdf_fill', { defaultValue: 'Fond' })}</span>
                          <ColorField t={t} C={C} color={a.fillColor || '#ffffff'} onChange={v => updateSelProps({ fillColor: v, fillOpacity: a.fillOpacity ?? 0.35 }, SH, 'fill')} width={26} height={22} />
                          {a.fillColor
                            ? (<>
                              <RangeSlider min={0.05} max={1} step={0.05} value={a.fillOpacity ?? 0.35}
                                onChange={v => updateSelProps({ fillOpacity: v }, SH, 'fillop')}
                                className="flex-1" accent="#5a9bdc" trackColor="rgba(255,255,255,0.15)"
                                aria-label={t('pdf_fill_opacity', { defaultValue: 'Opacité du fond' })} />
                              <button onClick={() => updateSelProps({ fillColor: undefined }, SH)}
                                className="text-[10px] text-[#8e8e8e] hover:text-[#d6d6d6] underline">{t('pdf_none', { defaultValue: 'aucun' })}</button>
                            </>)
                            : <span className="text-[10px] text-[#8e8e8e]">{t('pdf_no_fill', { defaultValue: 'Aucun' })}</span>}
                        </div>
                      )}
                    </div>
                  )
                })()}

                {/* Encre / surlignage : couleur */}
                {selHas('freehand', 'highlight', 'underline', 'strikethrough') && (() => {
                  const a = annotations.find(x => selectedIds.includes(x.id) && ['freehand', 'highlight', 'underline', 'strikethrough'].includes(x.type)) as unknown as { color: string; strokeWidth?: number }
                  const MK = ['freehand', 'highlight', 'underline', 'strikethrough']
                  return (
                    <div className="flex items-center gap-2 mb-2">
                      <span className="text-[10px] text-[#8e8e8e] w-14">{t('pdf_color')}</span>
                      <ColorField t={t} C={C} color={a.color} onChange={v => updateSelProps({ color: v }, MK, 'mkcol')} width={26} height={22} />
                      {a.strokeWidth != null && (
                        <RangeSlider min={0.5} max={12} step={0.5} value={a.strokeWidth}
                          onChange={v => updateSelProps({ strokeWidth: v }, ['freehand'], 'inkw')}
                          className="flex-1" accent="#5a9bdc" trackColor="rgba(255,255,255,0.15)"
                          aria-label={t('pdf_stroke_width', { defaultValue: 'Épaisseur' })} />
                      )}
                    </div>
                  )
                })()}

                {/* Opacity (types that carry it) */}
                {selHas('image', 'stamp', 'highlight', 'freehand', 'rect', 'ellipse', 'line', 'arrow') && (() => {
                  const a = selectedAnn as unknown as { opacity?: number }
                  const OP = ['image', 'stamp', 'highlight', 'freehand', 'rect', 'ellipse', 'line', 'arrow']
                  return (
                    <div className="flex items-center gap-2 mb-2">
                      <span className="text-[10px] text-[#8e8e8e] w-14">{t('pdf_opacity', { defaultValue: 'Opacité' })}</span>
                      <RangeSlider min={0.1} max={1} step={0.05} value={a.opacity ?? 1}
                        onChange={v => updateSelProps({ opacity: v }, OP, 'opacity')}
                        className="flex-1" accent="#5a9bdc" trackColor="rgba(255,255,255,0.15)"
                        aria-label={t('pdf_opacity', { defaultValue: 'Opacité' })} />
                      <span className="text-xs text-[#8e8e8e] w-8 text-right">{Math.round(((a.opacity ?? 1) * 100))}%</span>
                    </div>
                  )
                })()}

                {/* Custom stamp: text + colour */}
                {selHas('stamp') && (selectedAnn as import('../../api').StampAnnotation).stampType === 'custom' && (() => {
                  const a = selectedAnn as import('../../api').StampAnnotation
                  return (
                    <div className="flex items-center gap-2 mb-2">
                      <input value={a.customLabel ?? ''} onChange={e => updateSelProps({ customLabel: e.target.value }, ['stamp'], 'stamptxt')}
                        placeholder={t('pdf_stamp_custom_text', { defaultValue: 'Texte du tampon' })}
                        className="flex-1 h-6 px-1.5 text-[11px] outline-none rounded-sm"
                        style={{ background: '#252525', color: C.text, border: `1px solid ${C.border}` }} />
                      <ColorField t={t} C={C} color={a.color || '#d93025'} onChange={v => updateSelProps({ color: v }, ['stamp'], 'stampcol')} width={26} height={22} />
                    </div>
                  )
                })()}

                {/* Form field: label, name, required */}
                {selHas('form-text', 'form-checkbox', 'form-date', 'form-dropdown') && (() => {
                  const a = selectedAnn as import('../../api').FormFieldAnnotation
                  const FF = ['form-text', 'form-checkbox', 'form-date', 'form-dropdown']
                  return (
                    <div className="flex flex-col gap-1.5 mb-2">
                      <input value={a.label ?? ''} onChange={e => updateSelProps({ label: e.target.value }, FF, 'fflabel')}
                        placeholder={t('pdf_form_label', { defaultValue: 'Libellé' })}
                        className="h-6 px-1.5 text-[11px] outline-none rounded-sm"
                        style={{ background: '#252525', color: C.text, border: `1px solid ${C.border}` }} />
                      <input value={a.fieldName} onChange={e => updateSelProps({ fieldName: e.target.value }, FF, 'ffname')}
                        placeholder={t('pdf_form_name', { defaultValue: 'Nom technique' })}
                        className="h-6 px-1.5 text-[11px] outline-none rounded-sm font-mono"
                        style={{ background: '#252525', color: C.textDim, border: `1px solid ${C.border}` }} />
                      <label className="flex items-center gap-2 text-[11px] text-[#8e8e8e] cursor-pointer select-none">
                        <input type="checkbox" checked={a.required} onChange={e => updateSelProps({ required: e.target.checked }, FF)} />
                        {t('pdf_form_required', { defaultValue: 'Champ requis' })}
                      </label>
                    </div>
                  )
                })()}

                {/* Alignment (multi-selection) */}
                {selectedIds.length > 1 && (
                  <div className="flex items-center gap-0.5 mb-2">
                    {([
                      ['left', <AlignStartVertical key="a" size={13} />], ['center-h', <AlignCenterVertical key="b" size={13} />], ['right', <AlignEndVertical key="c" size={13} />],
                      ['top', <AlignStartHorizontal key="d" size={13} />], ['center-v', <AlignCenterHorizontal key="e" size={13} />], ['bottom', <AlignEndHorizontal key="f" size={13} />],
                    ] as [AlignKind, React.ReactNode][]).map(([k, icon]) => (
                      <button key={k} onClick={() => alignSelected(k)} title={t(`pdf_align_${k.replace('-', '_')}`, { defaultValue: k })}
                        className="w-7 h-7 flex items-center justify-center rounded text-[#8e8e8e] hover:bg-[#454545] transition-colors">
                        {icon}
                      </button>
                    ))}
                    <div className="w-px h-4 bg-[#454545] mx-0.5" />
                    <button onClick={() => distributeSelected('h')} disabled={selectedIds.length < 3} title={t('pdf_distribute_h', { defaultValue: 'Répartir horizontalement' })}
                      className="w-7 h-7 flex items-center justify-center rounded text-[#8e8e8e] hover:bg-[#454545] disabled:opacity-30 transition-colors">
                      <AlignHorizontalSpaceBetween size={13} />
                    </button>
                    <button onClick={() => distributeSelected('v')} disabled={selectedIds.length < 3} title={t('pdf_distribute_v', { defaultValue: 'Répartir verticalement' })}
                      className="w-7 h-7 flex items-center justify-center rounded text-[#8e8e8e] hover:bg-[#454545] disabled:opacity-30 transition-colors">
                      <AlignVerticalSpaceBetween size={13} />
                    </button>
                  </div>
                )}

                <button
                  onClick={deleteSelected}
                  className="flex items-center gap-1.5 px-2 py-1.5 text-xs text-[#e84a4a] hover:bg-[#3a1a1a] rounded-lg w-full transition-colors"
                >
                  <Trash2 size={12} /> {t('common_delete')}
                </button>
              </div>
            )}

            {/* Page courante - gestion */}
            <div className="px-3 py-2 border-b border-[#212121]">
              <p className="text-[11px] text-[#8e8e8e] mb-1.5">{t('pdf_current_page')}</p>
              <div className="flex flex-col gap-1">
                <button
                  onClick={() => {
                    if (!pdfDoc) return
                    pdfWriterApi.addPage(id!, { after: currentPage }).then(() => {
                      qc.invalidateQueries({ queryKey: ['pdf-doc', id] })
                      setCurrentPage(currentPage + 1)
                    })
                  }}
                  className="flex items-center gap-1.5 px-2 py-1.5 text-xs bg-[#2a2a2a] hover:bg-[#454545] rounded-lg transition-colors"
                >
                  <Plus size={12} /> {t('pdf_add_after')}
                </button>
                <button
                  onClick={async () => {
                    if (totalPages <= 1) return
                    const ok = await confirm({
                      title:        t('pdf_delete_page_title'),
                      message:      t('pdf_delete_page_msg', { page: currentPage }),
                      confirmLabel: t('common_delete'),
                      cancelLabel:  t('common_cancel'),
                      variant:      'danger',
                    })
                    if (!ok) return
                    pdfWriterApi.deletePage(id!, currentPage).then(() => {
                      qc.invalidateQueries({ queryKey: ['pdf-doc', id] })
                      setCurrentPage(Math.max(1, currentPage - 1))
                    })
                  }}
                  className="flex items-center gap-1.5 px-2 py-1.5 text-xs text-[#e84a4a] hover:bg-[#3a1a1a] rounded-lg transition-colors"
                >
                  <Trash2 size={12} /> {t('pdf_delete_page')}
                </button>
                <button
                  onClick={() => rotatePagePlus90(currentPage)}
                  className="flex items-center gap-1.5 px-2 py-1.5 text-xs bg-[#2a2a2a] hover:bg-[#454545] rounded-lg transition-colors"
                >
                  <RotateCw size={12} /> {t('pdf_rotate_90')}
                </button>
              </div>
            </div>

      </div>
    ) },
  }

  return { pdfPanels }
}
