import { type VectorPageData, type VectorElement, apexApi } from '../../api'
import { type TFunction } from 'i18next'
import { useState, useCallback, useRef, useEffect, Fragment } from 'react'
import { RangeSlider } from '@ui'
import { isContainer, selBBox } from './geometry'
import { descendantIds, migrateGroups } from './tree'
import { C, makePage1 } from './common'

// ── Export dialog (Illustrator-style: live preview left, options right) ─────────
export interface ExportScale { s: number; suffix: string }
export interface ExportOpts {
  format: 'svg' | 'png' | 'jpeg' | 'webp' | 'pdf'
  scope: 'selection' | 'page' | 'pages' | 'document'
  pagesSpec: string                                   // "1,3-5"
  scales: ExportScale[]                               // raster: one output per scale
  quality: number                                     // jpeg/webp: 10..100
  background: 'transparent' | 'white' | 'artboard'
  dest: 'download' | 'drive'
  svgPrecision: number                                // SVG decimal places 0..4
  svgResponsive: boolean                              // SVG without fixed width/height
  prefix: string                                      // filename prefix
}
export const EXPORT_DEFAULTS: ExportOpts = {
  format: 'png', scope: 'page', pagesSpec: '', scales: [{ s: 1, suffix: '' }],
  quality: 90, background: 'transparent', dest: 'download',
  svgPrecision: 3, svgResponsive: false, prefix: '',
}

// Zero-based indices → compact "1,3-5" spec (used by the thumbnail toggles).
export function compressPagesSpec(list: number[]): string {
  const out: string[] = []
  for (let i = 0; i < list.length;) {
    let j = i
    while (j + 1 < list.length && list[j + 1] === list[j] + 1) j++
    out.push(j > i ? `${list[i] + 1}-${list[j] + 1}` : `${list[i] + 1}`)
    i = j + 1
  }
  return out.join(',')
}

// "1,3-5" → zero-based page indices, clamped and deduplicated.
export function parsePagesSpec(spec: string, max: number): number[] {
  const out = new Set<number>()
  for (const part of spec.split(',')) {
    const m = /^\s*(\d+)\s*(?:-\s*(\d+))?\s*$/.exec(part)
    if (!m) continue
    const a = parseInt(m[1]), b = m[2] ? parseInt(m[2]) : a
    for (let i = Math.min(a, b); i <= Math.max(a, b); i++) if (i >= 1 && i <= max) out.add(i - 1)
  }
  return [...out].sort((x, y) => x - y)
}

// Restrict a page to the export scope: selection keeps the subtree (orphans
// reparented to root) with a tight artboard; the background option overrides
// the artboard fill.
export function scopeData(pd: VectorPageData, selection: string[] | null, bg: ExportOpts['background']): VectorPageData | null {
  let els = pd.elements
  let ab = pd.artboards[0] ?? { id: 'ab', name: '', x: 0, y: 0, width: 1000, height: 1000, background: '#ffffff' }
  if (selection) {
    const ids = new Set(selection)
    for (const id of selection) {
      const el = pd.elements.find(e => e.id === id)
      if (el && isContainer(el)) descendantIds(pd.elements, id).forEach(d => ids.add(d))
    }
    els = pd.elements.filter(e => ids.has(e.id))
      .map(e => e.parentId && !ids.has(e.parentId) ? { ...e, parentId: null } as VectorElement : e)
    const bb = selBBox(els.filter(e => !isContainer(e)))
    if (!bb) return null
    ab = { ...ab, x: bb.x, y: bb.y, width: Math.max(1, bb.w), height: Math.max(1, bb.h) }
  }
  const background = bg === 'transparent' ? 'transparent' : bg === 'white' ? '#ffffff'
    : (!ab.background || ab.background === 'transparent' ? '#ffffff' : ab.background)
  return { artboards: [{ ...ab, background }], elements: els, guides: [] }
}

export function ApexExportDialog(props: {
  t: TFunction
  pageData: VectorPageData
  selectedIds: string[]
  pages: { id: string; name: string }[]
  currentPageIdx: number
  projectId: string | null
  title: string
  onClose: () => void
}) {
  const { t, onClose } = props
  const [opts, setOpts] = useState<ExportOpts>(() => {
    try { return { ...EXPORT_DEFAULTS, ...JSON.parse(localStorage.getItem('apex:export') || '{}') } }
    catch { return EXPORT_DEFAULTS }
  })
  const patch = useCallback((p: Partial<ExportOpts>) => {
    setOpts(prev => {
      const next = { ...prev, ...p }
      try { localStorage.setItem('apex:export', JSON.stringify(next)) } catch { /* quota */ }
      return next
    })
  }, [])
  const [preview, setPreview]   = useState<{ url: string; w: number; h: number; bytes: number } | null>(null)
  const [prevIdx, setPrevIdx]   = useState(0)     // position within the scoped page list
  const [busy, setBusy]         = useState(false)
  const [err, setErr]           = useState<string | null>(null)
  const [done, setDone]         = useState<string | null>(null)
  const [view, setView]         = useState({ z: 1, x: 0, y: 0 })
  const pageCacheRef = useRef(new Map<string, VectorPageData>())
  const seqRef       = useRef(0)
  const [thumbs, setThumbs] = useState<Record<string, string>>({})
  const BOX = { w: 520, h: 400 }

  const hasSelection = props.selectedIds.length > 0
  const multiPage    = props.pages.length > 1

  const scopePages = useCallback((): number[] => {
    if (opts.scope === 'selection' || opts.scope === 'page') return [props.currentPageIdx]
    if (opts.scope === 'document') return props.pages.map((_, i) => i)
    return parsePagesSpec(opts.pagesSpec, props.pages.length)
  }, [opts.scope, opts.pagesSpec, props.currentPageIdx, props.pages])

  const getPage = useCallback(async (idx: number): Promise<VectorPageData | null> => {
    if (idx === props.currentPageIdx) return props.pageData
    const pg = props.pages[idx]
    if (!pg || !props.projectId) return null
    const hit = pageCacheRef.current.get(pg.id)
    if (hit) return hit
    const r = await apexApi.getPage(props.projectId, pg.id)
    const data = migrateGroups(r.data.data ?? makePage1())
    pageCacheRef.current.set(pg.id, data)
    return data
  }, [props.currentPageIdx, props.pageData, props.pages, props.projectId])

  // Page thumbnails for the Export-for-Screens-style picker strip (lazy, cached).
  useEffect(() => {
    if (props.pages.length < 2) return
    let stop = false
    ;(async () => {
      const { pageDataToSvg } = await import('../apexSvg')
      for (let i = 0; i < props.pages.length; i++) {
        if (stop) return
        const pg = props.pages[i]
        if (thumbs[pg.id]) continue
        const pd = await getPage(i)
        if (!pd) continue
        const scoped = scopeData(pd, null, 'artboard')
        if (!scoped) continue
        const ab = scoped.artboards[0]
        const svg = pageDataToSvg(scoped)
        const img = new Image()
        try {
          await new Promise<void>((res, rej) => {
            img.onload = () => res(); img.onerror = () => rej(new Error('thumb'))
            img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`
          })
        } catch { continue }
        const s = 54 / ab.height
        const cv = document.createElement('canvas')
        cv.width = Math.max(1, Math.round(ab.width * s)); cv.height = 54
        cv.getContext('2d')!.drawImage(img, 0, 0, cv.width, cv.height)
        if (stop) return
        setThumbs(prev => ({ ...prev, [pg.id]: cv.toDataURL('image/png') }))
      }
    })()
    return () => { stop = true }
  }, [props.pages, getPage, thumbs])

  // Rasterise one scoped page to a canvas at the given scale.
  const rasterOne = useCallback(async (idx: number, scale: number): Promise<HTMLCanvasElement | null> => {
    const pd = await getPage(idx)
    if (!pd) return null
    const sel = opts.scope === 'selection' ? props.selectedIds : null
    if (sel && !sel.length) return null
    // JPEG and PDF embeds have no alpha channel: transparent becomes white.
    const noAlpha = opts.format === 'jpeg' || opts.format === 'pdf'
    const bg = noAlpha && opts.background === 'transparent' ? 'white' : opts.background
    const scoped = scopeData(pd, sel, bg)
    if (!scoped) return null
    const { pageDataToSvg } = await import('../apexSvg')
    const svg = pageDataToSvg(scoped)
    const ab = scoped.artboards[0]
    const img = new Image()
    await new Promise<void>((res, rej) => {
      img.onload = () => res()
      img.onerror = () => rej(new Error('raster'))
      img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`
    })
    const cv = document.createElement('canvas')
    cv.width = Math.max(1, Math.round(ab.width * scale))
    cv.height = Math.max(1, Math.round(ab.height * scale))
    cv.getContext('2d')!.drawImage(img, 0, 0, cv.width, cv.height)
    return cv
  }, [getPage, opts, props.selectedIds])

  // Build one page of the export exactly as it will be written.
  const buildOne = useCallback(async (idx: number, scale: number): Promise<{ blob: Blob; w: number; h: number } | null> => {
    if (opts.format === 'svg') {
      const pd = await getPage(idx)
      if (!pd) return null
      const sel = opts.scope === 'selection' ? props.selectedIds : null
      if (sel && !sel.length) return null
      const scoped = scopeData(pd, sel, opts.background)
      if (!scoped) return null
      const { pageDataToSvg } = await import('../apexSvg')
      const svg = pageDataToSvg(scoped, { precision: opts.svgPrecision, responsive: opts.svgResponsive })
      const ab = scoped.artboards[0]
      return { blob: new Blob([svg], { type: 'image/svg+xml' }), w: Math.round(ab.width), h: Math.round(ab.height) }
    }
    const cv = await rasterOne(idx, scale)
    if (!cv) return null
    if (opts.format === 'pdf') {
      // Single-page preview only - the real export assembles ONE multi-page PDF.
      const blob = await new Promise<Blob | null>(res => cv.toBlob(res, 'image/png'))
      return blob ? { blob, w: cv.width, h: cv.height } : null
    }
    const mime = opts.format === 'png' ? 'image/png' : opts.format === 'jpeg' ? 'image/jpeg' : 'image/webp'
    const blob = await new Promise<Blob | null>(res => cv.toBlob(res, mime, opts.quality / 100))
    return blob ? { blob, w: cv.width, h: cv.height } : null
  }, [getPage, opts, props.selectedIds, rasterOne])

  // Assemble the scoped pages into one PDF (pages rasterised ×2 for quality,
  // PDF page size = artboard size in points).
  const buildPdf = useCallback(async (pages: number[]): Promise<Blob | null> => {
    const { PDFDocument } = await import('pdf-lib')
    const doc = await PDFDocument.create()
    for (const idx of pages) {
      const cv = await rasterOne(idx, 2)
      if (!cv) continue
      const png = await new Promise<Blob | null>(res => cv.toBlob(res, 'image/png'))
      if (!png) continue
      const embedded = await doc.embedPng(await png.arrayBuffer())
      const page = doc.addPage([cv.width / 2, cv.height / 2])
      page.drawImage(embedded, { x: 0, y: 0, width: cv.width / 2, height: cv.height / 2 })
    }
    if (!doc.getPageCount()) return null
    const bytes = await doc.save()
    return new Blob([bytes as unknown as BlobPart], { type: 'application/pdf' })
  }, [rasterOne])

  // Live preview of the scoped page under the pager.
  useEffect(() => {
    const seq = ++seqRef.current
    const timer = setTimeout(() => {
      const pages = scopePages()
      if (!pages.length) { setPreview(null); setErr(t('apex_export_empty')); return }
      const idx = pages[Math.min(prevIdx, pages.length - 1)]
      buildOne(idx, opts.scales[0]?.s ?? 1)
        .then(r => {
          if (seqRef.current !== seq) return
          setPreview(prev => {
            if (prev) URL.revokeObjectURL(prev.url)
            return r ? { url: URL.createObjectURL(r.blob), w: r.w, h: r.h, bytes: r.blob.size } : null
          })
          setErr(r ? null : t('apex_export_empty'))
          if (r) {
            const z = Math.min(BOX.w / r.w, BOX.h / r.h, 1)
            setView({ z, x: (BOX.w - r.w * z) / 2, y: (BOX.h - r.h * z) / 2 })
          }
        })
        .catch(() => { if (seqRef.current === seq) { setPreview(null); setErr(t('apex_export_failed')) } })
    }, 250)
    return () => clearTimeout(timer)
  }, [buildOne, scopePages, prevIdx, t]) // eslint-disable-line react-hooks/exhaustive-deps

  const doExport = useCallback(async () => {
    if (busy) return
    setBusy(true); setErr(null); setDone(null)
    try {
      const pages = scopePages()
      if (!pages.length) { setErr(t('apex_export_empty')); return }
      const base = (opts.prefix + (props.title.trim() || 'apex')).replace(/[/\\:]+/g, '-')
      const save = async (blob: Blob, name: string) => {
        if (opts.dest === 'drive') {
          const { filesApi } = await import('@kubuno/drive')
          await filesApi.uploadFile(new File([blob], name, { type: blob.type }), null)
        } else {
          const a = document.createElement('a')
          a.href = URL.createObjectURL(blob)
          a.download = name
          a.click()
          setTimeout(() => URL.revokeObjectURL(a.href), 10_000)
        }
      }
      let n = 0
      if (opts.format === 'pdf') {
        const blob = await buildPdf(pages)
        if (blob) { await save(blob, `${base}.pdf`); n = 1 }
      } else if (opts.format === 'svg') {
        for (const idx of pages) {
          const r = await buildOne(idx, 1)
          if (!r) continue
          await save(r.blob, `${base}${pages.length > 1 ? `-p${idx + 1}` : ''}.svg`)
          n++
        }
      } else {
        const ext = opts.format === 'jpeg' ? 'jpg' : opts.format
        for (const idx of pages) {
          for (const sc of opts.scales) {
            const r = await buildOne(idx, sc.s)
            if (!r) continue
            const suffix = (pages.length > 1 ? `-p${idx + 1}` : '')
              + (sc.suffix || (sc.s !== 1 ? `@${sc.s}x` : ''))
            await save(r.blob, `${base}${suffix}.${ext}`)
            n++
          }
        }
      }
      if (!n) { setErr(t('apex_export_empty')); return }
      if (opts.dest === 'drive') { setDone(t('apex_export_done_drive', { count: n })) }
      else onClose()
    } catch {
      setErr(t('apex_export_failed'))
    } finally {
      setBusy(false)
    }
  }, [busy, buildOne, buildPdf, scopePages, opts, props.title, onClose, t])

  const seg = <K extends string>(value: K, entries: [K, string, boolean?][], set: (v: K) => void) => (
    <div className="flex rounded overflow-hidden" style={{ border: `1px solid ${C.border}` }}>
      {entries.map(([v, label, disabled]) => (
        <button key={v} onClick={() => !disabled && set(v)} disabled={disabled}
          className="flex-1 px-2 py-1 text-[11px] transition-colors disabled:opacity-40"
          style={{ background: value === v ? C.accent + '30' : 'transparent', color: value === v ? C.accent : C.textDim }}>
          {label}
        </button>
      ))}
    </div>
  )
  const label = (txt: string) => <span className="text-[11px]" style={{ color: C.textDim }}>{txt}</span>

  const isRaster = opts.format !== 'svg' && opts.format !== 'pdf'
  const nPages = scopePages().length
  const nFiles = opts.format === 'pdf' ? Math.min(1, nPages) : isRaster ? nPages * opts.scales.length : nPages
  const onWheel = (e: React.WheelEvent) => {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const mx = e.clientX - box.left, my = e.clientY - box.top
    setView(v => {
      const z = Math.min(16, Math.max(0.02, v.z * (e.deltaY < 0 ? 1.2 : 1 / 1.2)))
      return { z, x: mx - (mx - v.x) * (z / v.z), y: my - (my - v.y) * (z / v.z) }
    })
  }
  const onDown = (e: React.PointerEvent) => {
    const start = { px: e.clientX, py: e.clientY }
    const v0 = view
    const el = e.currentTarget as HTMLElement
    el.setPointerCapture(e.pointerId)
    const move = (ev: PointerEvent) => setView({ ...v0, x: v0.x + ev.clientX - start.px, y: v0.y + ev.clientY - start.py })
    const up = () => { el.removeEventListener('pointermove', move); el.removeEventListener('pointerup', up) }
    el.addEventListener('pointermove', move)
    el.addEventListener('pointerup', up)
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center" style={{ background: 'rgba(0,0,0,0.45)' }} onClick={onClose}>
      <div className="rounded-xl shadow-2xl" style={{ background: C.panel, border: `1px solid ${C.border}`, width: 960, maxWidth: 'calc(100vw - 40px)' }}
        onClick={e => e.stopPropagation()}>
        <div className="flex items-center px-4 py-2.5" style={{ borderBottom: `1px solid ${C.border}` }}>
          <span className="flex-1 text-center text-xs font-semibold" style={{ color: C.text }}>{t('apex_export_title')}</span>
          <button onClick={onClose} className="w-6 h-6 rounded flex items-center justify-center hover:bg-white/10" style={{ color: C.textDim }}>✕</button>
        </div>
        <div className="flex items-stretch">
          {/* Preview pane (left, as in the reference mock) */}
          <div className="flex flex-col gap-2 px-4 py-3" style={{ flexShrink: 0 }}>
            <div className="flex items-center gap-2" style={{ width: BOX.w }}>
              <span className="flex-1 text-[11px] truncate" style={{ color: C.textDim }}>
                {t('apex_trace_preview')}
                {preview && (
                  <span className="ml-2 tabular-nums" style={{ opacity: 0.8 }}>
                    {preview.w}×{preview.h}px · {preview.bytes > 1024 * 1024 ? `${(preview.bytes / 1048576).toFixed(1)} Mo` : `${Math.max(1, Math.round(preview.bytes / 1024))} Ko`}
                  </span>
                )}
              </span>
              {nPages > 1 && (
                <span className="flex items-center gap-1 text-[11px] tabular-nums" style={{ color: C.textDim }}>
                  <button onClick={() => setPrevIdx(i => Math.max(0, i - 1))} className="w-5 h-5 rounded hover:bg-white/10">‹</button>
                  {Math.min(prevIdx, nPages - 1) + 1}/{nPages}
                  <button onClick={() => setPrevIdx(i => Math.min(nPages - 1, i + 1))} className="w-5 h-5 rounded hover:bg-white/10">›</button>
                </span>
              )}
              <button onClick={() => {
                if (!preview) return
                const z = Math.min(BOX.w / preview.w, BOX.h / preview.h, 1)
                setView({ z, x: (BOX.w - preview.w * z) / 2, y: (BOX.h - preview.h * z) / 2 })
              }} className="px-2 h-6 rounded text-[11px] hover:bg-white/10" style={{ color: C.textDim, border: `1px solid ${C.border}` }}>
                {t('apex_fit')}
              </button>
            </div>
            <div className="relative rounded overflow-hidden select-none" onWheel={onWheel} onPointerDown={onDown}
              style={{
                width: BOX.w, height: BOX.h, cursor: 'grab', touchAction: 'none',
                backgroundImage: 'conic-gradient(#3a3a3a 0 25%, #2e2e2e 0 50%, #3a3a3a 0 75%, #2e2e2e 0)',
                backgroundSize: '16px 16px', border: `1px solid ${C.border}`,
              }}>
              {preview && (
                <img src={preview.url} alt="" draggable={false}
                  style={{
                    position: 'absolute', left: 0, top: 0, width: preview.w, height: preview.h,
                    transform: `translate(${view.x}px, ${view.y}px) scale(${view.z})`,
                    transformOrigin: '0 0', imageRendering: view.z > 3 ? 'pixelated' : undefined, maxWidth: 'none',
                  }} />
              )}
            </div>
            {/* Page picker strip (Export-for-Screens style): thumbnails with
                checkboxes in "pages" scope; click previews the page. */}
            {multiPage && (
              <div className="flex gap-2 overflow-x-auto pb-1" style={{ width: BOX.w }}>
                {props.pages.map((pg, i) => {
                  const scoped = scopePages()
                  const pos = scoped.indexOf(i)
                  const inScope = pos >= 0
                  const toggle = () => {
                    if (opts.scope !== 'pages') return
                    const cur = parsePagesSpec(opts.pagesSpec, props.pages.length)
                    const next = cur.includes(i) ? cur.filter(x => x !== i) : [...cur, i].sort((a, b) => a - b)
                    patch({ pagesSpec: compressPagesSpec(next) })
                  }
                  return (
                    <div key={pg.id} className="relative flex flex-col items-center gap-0.5 flex-shrink-0 cursor-pointer"
                      onClick={() => { if (inScope) setPrevIdx(pos); else toggle() }}>
                      <div className="rounded overflow-hidden flex items-center justify-center"
                        style={{
                          width: 76, height: 56, background: '#ffffff',
                          border: `2px solid ${inScope ? C.accent : C.border}`,
                          opacity: inScope ? 1 : 0.55,
                        }}>
                        {thumbs[pg.id] && <img src={thumbs[pg.id]} alt="" draggable={false} style={{ maxWidth: '100%', maxHeight: '100%' }} />}
                      </div>
                      {opts.scope === 'pages' && (
                        <input type="checkbox" checked={inScope} onChange={toggle} onClick={e => e.stopPropagation()}
                          className="absolute top-0.5 left-0.5" style={{ accentColor: C.accent }} />
                      )}
                      <span className="text-[10px] max-w-[76px] truncate" style={{ color: C.textDim }}>{i + 1} · {pg.name}</span>
                    </div>
                  )
                })}
              </div>
            )}
          </div>
          {/* Options (right) */}
          <div className="flex flex-col gap-3 px-4 py-3" style={{ borderLeft: `1px solid ${C.border}`, flex: 1, minWidth: 0 }}>
            <div className="flex flex-col gap-1">
              {label(t('apex_export_format'))}
              {seg(opts.format, [['svg', 'SVG'], ['png', 'PNG'], ['jpeg', 'JPEG'], ['webp', 'WebP'], ['pdf', 'PDF']], v => patch({ format: v }))}
            </div>
            <div className="flex flex-col gap-1">
              {label(t('apex_export_scope'))}
              <div className="grid grid-cols-2 gap-1.5">
                {seg(opts.scope, [['selection', t('apex_export_scope_selection'), !hasSelection], ['page', t('apex_export_scope_page')]], v => patch({ scope: v }))}
                {seg(opts.scope, [['pages', t('apex_export_scope_pages'), !multiPage], ['document', t('apex_export_scope_document'), !multiPage]], v => patch({ scope: v }))}
              </div>
            </div>
            {opts.scope === 'pages' && (
              <input value={opts.pagesSpec} onChange={e => patch({ pagesSpec: e.target.value })}
                placeholder={t('apex_export_pages_hint')}
                className="px-2 py-1 rounded text-sm outline-none"
                style={{ background: '#2c2c2c', border: `1px solid ${C.border}`, color: C.text }} />
            )}
            {isRaster && (
              <div className="flex flex-col gap-1">
                <div className="grid gap-1.5 text-[11px]" style={{ gridTemplateColumns: '90px 1fr 20px', color: C.textDim }}>
                  <span>{t('apex_export_scale')}</span><span>{t('apex_export_suffix')}</span><span />
                  {opts.scales.map((sc, i) => (
                    <Fragment key={i}>
                      <select value={sc.s}
                        onChange={e => patch({ scales: opts.scales.map((x, k) => k === i ? { ...x, s: Number(e.target.value) } : x) })}
                        className="px-1.5 py-1 rounded text-sm outline-none"
                        style={{ background: '#2c2c2c', border: `1px solid ${C.border}`, color: C.text }}>
                        {[0.5, 1, 2, 3, 4].map(v => <option key={v} value={v}>×{v}</option>)}
                      </select>
                      <input value={sc.suffix}
                        placeholder={sc.s !== 1 ? `@${sc.s}x` : t('apex_export_suffix_none')}
                        onChange={e => patch({ scales: opts.scales.map((x, k) => k === i ? { ...x, suffix: e.target.value } : x) })}
                        className="px-2 py-1 rounded text-sm outline-none"
                        style={{ background: '#2c2c2c', border: `1px solid ${C.border}`, color: C.text }} />
                      <button onClick={() => patch({ scales: opts.scales.filter((_, k) => k !== i) })}
                        disabled={opts.scales.length < 2}
                        className="w-5 self-center rounded hover:bg-white/10 disabled:opacity-30 text-xs"
                        style={{ color: C.textDim }}>✕</button>
                    </Fragment>
                  ))}
                </div>
                {opts.scales.length < 4 && (
                  <button onClick={() => {
                    const next = [2, 3, 4, 0.5].find(v => !opts.scales.some(x => x.s === v)) ?? 2
                    patch({ scales: [...opts.scales, { s: next, suffix: `@${next}x` }] })
                  }}
                    className="px-2 py-1 rounded text-[11px] hover:bg-white/10"
                    style={{ border: `1px dashed ${C.border}`, color: C.textDim }}>
                    + {t('apex_export_add_scale')}
                  </button>
                )}
              </div>
            )}
            {opts.format === 'svg' && (
              <>
                <div className="flex flex-col gap-1">
                  {label(t('apex_export_precision'))}
                  {seg<string>(String(opts.svgPrecision), [['0', '0'], ['1', '1'], ['2', '2'], ['3', '3'], ['4', '4']], v => patch({ svgPrecision: Number(v) }))}
                </div>
                <label className="flex items-center gap-2 cursor-pointer select-none">
                  <input type="checkbox" checked={opts.svgResponsive} onChange={e => patch({ svgResponsive: e.target.checked })}
                    style={{ accentColor: C.accent }} />
                  <span className="text-xs" style={{ color: C.text }}>{t('apex_export_responsive')}</span>
                </label>
              </>
            )}
            {(opts.format === 'jpeg' || opts.format === 'webp') && (
              <div className="flex flex-col gap-1">
                {label(t('apex_export_quality'))}
                <div className="flex items-center gap-2">
                  <RangeSlider min={10} max={100} step={1} className="flex-1" value={opts.quality}
                    onChange={v => patch({ quality: v })} accent={C.accent} trackColor="rgba(255,255,255,0.15)"
                    aria-label={t('apex_export_quality')} />
                  <span className="w-8 text-right text-xs tabular-nums" style={{ color: C.text }}>{opts.quality}</span>
                </div>
                <div className="flex justify-between text-[10px]" style={{ color: C.textDim, opacity: 0.75 }}>
                  <span>{t('apex_export_quality_small')}</span><span>{t('apex_export_quality_large')}</span>
                </div>
              </div>
            )}
            <div className="flex flex-col gap-1">
              {label(t('apex_export_background'))}
              {seg(opts.background, [
                ['transparent', t('apex_export_bg_transparent'), opts.format === 'jpeg'],
                ['white', t('apex_export_bg_white')],
                ['artboard', t('apex_export_bg_artboard')],
              ], v => patch({ background: v }))}
            </div>
            <div className="flex flex-col gap-1">
              {label(t('apex_export_dest'))}
              {seg(opts.dest, [['download', t('apex_export_dest_download')], ['drive', 'Drive']], v => patch({ dest: v }))}
            </div>
            <div className="flex items-center gap-2">
              {label(t('apex_export_prefix'))}
              <input value={opts.prefix} onChange={e => patch({ prefix: e.target.value })}
                className="flex-1 px-2 py-1 rounded text-xs outline-none"
                style={{ background: '#2c2c2c', border: `1px solid ${C.border}`, color: C.text }} />
            </div>
            <div className="text-[11px]" style={{ color: C.textDim }}>
              {t('apex_export_summary', { pages: nPages, count: nFiles })}
            </div>
            {err && <div className="text-xs" style={{ color: '#f87171' }}>{err}</div>}
            {done && <div className="text-xs" style={{ color: '#4ade80' }}>{done}</div>}
          </div>
        </div>
        <div className="flex items-center gap-2 px-4 py-2.5" style={{ borderTop: `1px solid ${C.border}` }}>
          <div style={{ flex: 1 }} />
          <button onClick={() => { void doExport() }} disabled={busy}
            className="h-8 px-4 rounded text-xs font-medium hover:brightness-110 disabled:opacity-60"
            style={{ background: C.accent, color: '#fff' }}>
            {busy ? '…' : t('apex_export_do')}
          </button>
          <button onClick={onClose} className="h-8 px-4 rounded text-xs hover:brightness-110"
            style={{ background: C.toolbar, color: C.text, border: `1px solid ${C.border}` }}>{t('common_cancel')}</button>
        </div>
      </div>
    </div>
  )
}