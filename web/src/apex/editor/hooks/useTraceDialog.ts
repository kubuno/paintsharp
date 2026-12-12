import { useState, useCallback, useRef, useEffect, type RefObject, type Dispatch, type SetStateAction } from 'react'
import { type PathElement, apexApi, type PathPoint, type TextElement, type GroupElement, type VectorPageData } from '../../../api'
import { type TFunction } from 'i18next'
import { OcrText, TRACE_DEFAULTS, TraceOpts, TraceSource, ocrPrepare, rasterForTrace, traceOptsToPayload } from '../trace'
import { imageBitmapCache } from '../render'
import { newId } from '../common'
import { pathBounds } from '../geometry'

export interface UseTraceDialogParams {
  pageDataRef: RefObject<VectorPageData>
  pushHistory: () => void
  setPageData: Dispatch<SetStateAction<VectorPageData>>
  setSelectedIds: Dispatch<SetStateAction<string[]>>
  t: TFunction<"paintsharp", undefined>
}

export function useTraceDialog(p: UseTraceDialogParams) {
  const {
    pageDataRef, pushHistory, setPageData, setSelectedIds, t,
  } = p


  // ── Export dialog (format / scope / preview) - see ApexExportDialog below ────
  const [exportDlg, setExportDlg] = useState(false)

  // "Image trace" dialog on the visioncortex/VTracer engine (server-side): the
  // bitmap is uploaded, clustered and spline-fitted there, and comes back as an
  // SVG this editor imports as editable shapes. Options mirror VTracer's.
  const [traceDlg, setTraceDlg]   = useState<string | null>(null)   // image element id
  const [traceOpts, setTraceOpts] = useState<TraceOpts>(() => {
    try { return { ...TRACE_DEFAULTS, ...JSON.parse(localStorage.getItem('apex:trace') || '{}') } }
    catch { return TRACE_DEFAULTS }
  })
  const patchTrace = useCallback((p: Partial<TraceOpts>) => {
    setTraceOpts(prev => {
      const next = { ...prev, ...p }
      try { localStorage.setItem('apex:trace', JSON.stringify(next)) } catch { /* quota */ }
      return next
    })
  }, [])
  const [traceOcr, setTraceOcr]   = useState(true)     // recognize text lines as real text
  const [traceBusy, setTraceBusy] = useState(false)    // OCR / server trace in flight
  const [traceErr, setTraceErr]   = useState<string | null>(null)
  const traceBusyRef = useRef(false)
  // ── Live preview: re-trace (debounced) whenever an option changes ────────────
  const [tracePrev, setTracePrev]         = useState<string | null>(null)  // result SVG text
  const [tracePrevBusy, setTracePrevBusy] = useState(false)
  const [traceCount, setTraceCount]       = useState<{ before: number; after: number } | null>(null)
  const [prevView, setPrevView]           = useState({ z: 1, x: 0, y: 0 }) // preview zoom/pan
  const tracePayloadRef = useRef<{ id: string; url: string; w: number; h: number } | null>(null)
  const traceSeqRef     = useRef(0)
  // Server result per (payload, server options): moving the client-only
  // "simplify" slider re-simplifies locally without re-tracing on the server.
  const traceSrvRef     = useRef<{ key: string; svg: string } | null>(null)
  // Parse the server SVG, drop shape-neutral anchors, rebuild a preview SVG.
  // Returns exactly what applyTrace would put in the document.
  const processTraceSvg = useCallback(async (svg: string, eps: number): Promise<{ svg: string; before: number; after: number }> => {
    const [{ svgToPageData, pathToD }, { simplifyTracedPoints }] = await Promise.all([
      import('../../apexSvg'), import('../../apexSimplify'),
    ])
    const paths = svgToPageData(svg).elements.filter(e => e.type === 'path') as PathElement[]
    let before = 0, after = 0
    const out = paths.map(p => {
      before += p.points.length
      const points = simplifyTracedPoints(p.points, p.closed, eps)
      after += points.length
      return { ...p, points }
    })
    const pl = tracePayloadRef.current
    const w = pl?.w ?? 0, h = pl?.h ?? 0
    const body = out.map(p =>
      `<path d="${pathToD(p.points, p.closed)}" fill="${p.fill.type === 'solid' ? p.fill.color : '#000'}"/>`).join('\n')
    return {
      svg: `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">\n${body}\n</svg>`,
      before, after,
    }
  }, [])
  const PREV_BOX = { w: 430, h: 470 }   // fixed preview viewport (px)
  const fitPreview = useCallback(() => {
    const p = tracePayloadRef.current
    if (!p) return
    const z = Math.min(PREV_BOX.w / p.w, PREV_BOX.h / p.h)
    setPrevView({ z, x: (PREV_BOX.w - p.w * z) / 2, y: (PREV_BOX.h - p.h * z) / 2 })
  }, []) // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (!traceDlg) { tracePayloadRef.current = null; setTracePrev(null); return }
    // Rasterise the source once per dialog opening (preview traces WITHOUT the
    // OCR pass - it is slow, and erased text zones barely change the tuning).
    const el = pageDataRef.current.elements.find(e => e.id === traceDlg)
    if (!el || el.type !== 'image') return
    const bmp = imageBitmapCache.get((el as import('../../../api').ImageElement).src)
    if (!bmp || !bmp.complete || !bmp.naturalWidth) return
    tracePayloadRef.current = { id: traceDlg, ...rasterForTrace(bmp) }
    fitPreview()
  }, [traceDlg, fitPreview])
  useEffect(() => {
    if (!traceDlg) return
    const payload = tracePayloadRef.current
    if (!payload || payload.id !== traceDlg) return
    const seq = ++traceSeqRef.current
    setTracePrevBusy(true)
    const srvKey = payload.id + JSON.stringify(traceOptsToPayload(traceOpts))
    const timer = setTimeout(() => {
      const srv = traceSrvRef.current?.key === srvKey
        ? Promise.resolve(traceSrvRef.current!.svg)
        : apexApi.traceImage({ image: payload.url, ...traceOptsToPayload(traceOpts) })
            .then(svg => { traceSrvRef.current = { key: srvKey, svg }; return svg })
      srv
        .then(svg => processTraceSvg(svg, traceOpts.simplify))
        .then(r => {
          if (traceSeqRef.current !== seq) return
          setTracePrev(r.svg)
          setTraceCount({ before: r.before, after: r.after })
          setTraceErr(null)
        })
        .catch(() => { if (traceSeqRef.current === seq) { setTracePrev(null); setTraceCount(null) } })
        .finally(() => { if (traceSeqRef.current === seq) setTracePrevBusy(false) })
    }, 350)
    return () => clearTimeout(timer)
  }, [traceDlg, traceOpts, processTraceSvg])
  const applyTrace = useCallback(async () => {
    if (!traceDlg || traceBusyRef.current) return
    const el = pageDataRef.current.elements.find(e => e.id === traceDlg)
    if (!el || el.type !== 'image') { setTraceDlg(null); return }
    const ie = el as import('../../../api').ImageElement
    const bmp = imageBitmapCache.get(ie.src)
    if (!bmp || !bmp.complete || !bmp.naturalWidth) { setTraceDlg(null); return }
    traceBusyRef.current = true; setTraceBusy(true); setTraceErr(null)
    try {
      // OCR pass (optional): extract text lines as REAL text elements and erase
      // them from the tracing source so shapes and text are vectorized separately.
      let src: TraceSource = bmp
      let texts: OcrText[] = []
      if (traceOcr) {
        try { ({ src, texts } = await ocrPrepare(bmp, el.x, el.y, el.w, el.h)) } catch { /* trace without OCR */ }
      }
      // Without OCR the source is the raw bitmap - exactly what the live preview
      // traced - so reuse its (already simplified) result instead of a second
      // server round-trip.
      let svg: string, cw: number, ch: number
      const cached = tracePayloadRef.current
      const reused = !traceOcr && !!tracePrev && !!cached && cached.id === traceDlg
      if (reused) {
        svg = tracePrev!; cw = cached!.w; ch = cached!.h
      } else {
        const r = rasterForTrace(src)
        cw = r.w; ch = r.h
        svg = await apexApi.traceImage({ image: r.url, ...traceOptsToPayload(traceOpts) })
      }
      const { svgToPageData } = await import('../../apexSvg')
      let traced = svgToPageData(svg).elements.filter(e => e.type === 'path') as PathElement[]
      if (!traced.length) { setTraceErr(t('apex_trace_empty')); return }
      // Drop shape-neutral anchors (collinear runs, mergeable smooth curves).
      if (!reused && traceOpts.simplify > 0) {
        const { simplifyTracedPoints } = await import('../../apexSimplify')
        traced = traced.map(p => ({ ...p, points: simplifyTracedPoints(p.points, p.closed, traceOpts.simplify) }))
      }
      // Map from trace-canvas pixel space into the placed element's box.
      const sx = el.w / cw, sy = el.h / ch
      const mapped = traced.map(p => {
        const points = p.points.map(pt => {
          const out: PathPoint = { x: el.x + pt.x * sx, y: el.y + pt.y * sy, move: pt.move }
          if (pt.hIn)  out.hIn  = [pt.hIn[0] * sx,  pt.hIn[1] * sy]
          if (pt.hOut) out.hOut = [pt.hOut[0] * sx, pt.hOut[1] * sy]
          return out
        })
        return { ...p, points }
      })
      setTraceDlg(null)
      pushHistory()
      const mkText = (tx: OcrText, zIndex: number, parentId: string | null): TextElement => ({
        id: newId(), type: 'text', name: tx.text.slice(0, 24),
        text: tx.text, x: tx.x, y: tx.y, w: tx.w, h: tx.h,
        rotation: el.rotation, visible: true, locked: false, opacity: el.opacity,
        zIndex, parentId,
        fill: { type: 'solid', color: tx.color, opacity: 100 }, stroke: null,
        fontSize: tx.fontSize, fontFamily: 'Inter', fontWeight: tx.bold ? 700 : 400,
        italic: false, align: 'left',
      })
      // Single path (typical of binary mode): replace the image in place, no group.
      if (mapped.length === 1 && !texts.length) {
        const bb = pathBounds(mapped[0].points, true)
        const traced1: PathElement = {
          ...mapped[0], id: newId(), name: el.name,
          x: bb.x, y: bb.y, w: bb.w || 1, h: bb.h || 1,
          rotation: el.rotation, opacity: el.opacity,
          zIndex: el.zIndex, parentId: el.parentId ?? null,
        }
        setPageData(prev => ({ ...prev, elements: prev.elements.map(e => e.id === el.id ? traced1 : e) }))
        setSelectedIds([traced1.id])
        return
      }
      // One path per colour region (bottom→top) + OCR texts on top, in a group.
      const gid = `g-${newId()}`
      const group: GroupElement = {
        id: gid, type: 'group', name: el.name,
        x: 0, y: 0, w: 0, h: 0, rotation: 0, visible: true, locked: false,
        opacity: 100, zIndex: el.zIndex,
        fill: { type: 'none' }, stroke: null, parentId: el.parentId ?? null, collapsed: true,
      }
      const paths = mapped.map((p, i) => {
        const bb = pathBounds(p.points, true)
        return {
          ...p, id: newId(), name: `${el.name} ${i + 1}`,
          x: bb.x, y: bb.y, w: bb.w || 1, h: bb.h || 1,
          rotation: el.rotation, opacity: el.opacity,
          zIndex: i, parentId: gid,
        } as PathElement
      })
      const textEls = texts.map((tx, i) => mkText(tx, paths.length + i, gid))
      setPageData(prev => ({ ...prev, elements: [...prev.elements.filter(e => e.id !== el.id), group, ...paths, ...textEls] }))
      setSelectedIds([...paths.map(p => p.id), ...textEls.map(t2 => t2.id)])
    } catch (err) {
      setTraceErr(err instanceof Error ? err.message : t('apex_trace_failed'))
    } finally {
      traceBusyRef.current = false; setTraceBusy(false)
    }
  }, [traceDlg, traceOpts, traceOcr, tracePrev, pushHistory, t])
  return {
    exportDlg, setExportDlg, traceDlg, setTraceDlg, traceOpts, patchTrace, traceOcr, setTraceOcr, traceBusy,
    traceErr, tracePrev, tracePrevBusy, traceCount, prevView, setPrevView, tracePayloadRef, PREV_BOX,
    fitPreview, applyTrace,
  }
}
