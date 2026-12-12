

// A traceable pixel source: the imported bitmap, or a canvas pre-processed by the
// OCR stage (text regions inpainted away before the shapes are traced).
export type TraceSource = HTMLImageElement | HTMLCanvasElement
export function traceSrcSize(bmp: TraceSource): { w: number; h: number } {
  const el = bmp as HTMLImageElement
  return { w: el.naturalWidth || bmp.width, h: el.naturalHeight || bmp.height }
}
export const hex2 = (v: number) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, '0')

// ── Image tracing (server-side visioncortex/VTracer engine) ──────────────────────
export interface TraceOpts {
  clusterMode: 'color' | 'binary'
  hierarchical: 'stacked' | 'cutout'
  curveMode: 'spline' | 'polygon' | 'pixel'
  filterSpeckle: number     // 0..=16
  colorPrecision: number    // 1..=8
  gradientStep: number      // 0..=128
  cornerThreshold: number   // 0..=180
  segmentLength: number     // 3.5..=10
  spliceThreshold: number   // 0..=180
  // Client-side post-pass (never sent to the server): tolerance in trace-canvas
  // pixels for removing shape-neutral anchors. 0 = off.
  simplify: number          // 0..=10
}
export const TRACE_DEFAULTS: TraceOpts = {
  clusterMode: 'color', hierarchical: 'stacked', curveMode: 'spline',
  filterSpeckle: 4, colorPrecision: 6, gradientStep: 16,
  cornerThreshold: 60, segmentLength: 4, spliceThreshold: 45,
  simplify: 1,
}
// VTracer's own presets (bw / poster / photo).
export const TRACE_PRESETS: Record<'bw' | 'poster' | 'photo', Partial<TraceOpts>> = {
  bw:     { clusterMode: 'binary', filterSpeckle: 4,  colorPrecision: 6, gradientStep: 16, cornerThreshold: 60 },
  poster: { clusterMode: 'color',  filterSpeckle: 4,  colorPrecision: 8, gradientStep: 16, cornerThreshold: 60 },
  photo:  { clusterMode: 'color',  filterSpeckle: 10, colorPrecision: 8, gradientStep: 48, cornerThreshold: 180 },
}
export function traceOptsToPayload(o: TraceOpts): Omit<import('../../api').TracePayload, 'image'> {
  return {
    color_mode: o.clusterMode, hierarchical: o.hierarchical, mode: o.curveMode,
    filter_speckle: o.filterSpeckle, color_precision: o.colorPrecision,
    layer_difference: o.gradientStep, corner_threshold: o.cornerThreshold,
    length_threshold: o.segmentLength, splice_threshold: o.spliceThreshold,
  }
}
// Rasterise the source to a PNG payload, capped so the upload and the trace stay
// fast - detail beyond ~1600px is invisible once the result is scaled back into
// the placed element's box.
export function rasterForTrace(src: TraceSource): { url: string; w: number; h: number } {
  const nat = traceSrcSize(src)
  const scale = Math.min(1, 1600 / Math.max(nat.w, nat.h))
  const w = Math.max(1, Math.round(nat.w * scale)), h = Math.max(1, Math.round(nat.h * scale))
  const cv = document.createElement('canvas')
  cv.width = w; cv.height = h
  cv.getContext('2d')!.drawImage(src, 0, 0, w, h)
  return { url: cv.toDataURL('image/png'), w, h }
}

// Recognize text lines in the bitmap (self-hosted tesseract WASM), turn each
// confident line into a REAL TextElement (position, size, colour sampled from the
// glyph pixels), and inpaint the text boxes away so the shape tracer never sees
// them - text stays editable text instead of becoming traced blobs.
export type OcrText = { text: string; x: number; y: number; w: number; h: number; fontSize: number; color: string; bold: boolean }
export async function ocrPrepare(bmp: HTMLImageElement, elX: number, elY: number, elW: number, elH: number):
    Promise<{ src: TraceSource; texts: OcrText[] }> {
  const nat = traceSrcSize(bmp)
  const cv = document.createElement('canvas'); cv.width = nat.w; cv.height = nat.h
  const g = cv.getContext('2d', { willReadFrequently: true })
  if (!g) return { src: bmp, texts: [] }
  g.drawImage(bmp, 0, 0)
  let lines: import('../../pdfwriter/pdfOcr').OcrWord[] = []
  try {
    // OCR at a capped resolution for speed; map boxes back to natural pixels.
    const oscale = Math.min(1, 1200 / Math.max(nat.w, nat.h))
    let ocrCv: HTMLCanvasElement = cv
    if (oscale < 1) {
      ocrCv = document.createElement('canvas')
      ocrCv.width = Math.round(nat.w * oscale); ocrCv.height = Math.round(nat.h * oscale)
      ocrCv.getContext('2d')!.drawImage(bmp, 0, 0, ocrCv.width, ocrCv.height)
    }
    const { recognizeImage } = await import('../../pdfwriter/pdfOcr')
    const res = await recognizeImage(ocrCv, 'fra+eng')
    // Regroup WORDS ourselves: same row, but split on wide horizontal gaps
    // (> 1.2× the line height) so spaced-out captions stay separate elements.
    const words = res.words.map(l => ({ ...l, x0: l.x0 / oscale, y0: l.y0 / oscale, x1: l.x1 / oscale, y1: l.y1 / oscale }))
      .sort((a, b) => (a.y0 - b.y0) || (a.x0 - b.x0))
    for (const wd of words) {
      const prev = lines[lines.length - 1]
      const h = Math.min(prev ? prev.y1 - prev.y0 : 1e9, wd.y1 - wd.y0)
      const sameRow = prev && Math.min(prev.y1, wd.y1) - Math.max(prev.y0, wd.y0) > 0.5 * h
      if (sameRow && wd.x0 - prev.x1 < 1.2 * h && wd.x0 > prev.x0) {
        prev.text += ' ' + wd.text
        prev.x1 = Math.max(prev.x1, wd.x1); prev.y0 = Math.min(prev.y0, wd.y0); prev.y1 = Math.max(prev.y1, wd.y1)
        prev.confidence = Math.min(prev.confidence, wd.confidence)
      } else {
        lines.push({ ...wd })
      }
    }
  } catch { return { src: bmp, texts: [] } }
  const sx = elW / nat.w, sy = elH / nat.h
  const texts: OcrText[] = []
  for (const ln of lines) {
    const bw = ln.x1 - ln.x0, bh = ln.y1 - ln.y0
    if (ln.confidence < 65 || bh < 6 || bh > nat.h * 0.25 || bw < 4 || !/[\p{L}\p{N}]/u.test(ln.text)) continue
    // Glyph colour: pixels inside the box far from the border's background colour.
    const pad = Math.max(2, Math.round(bh * 0.18))
    const x0 = Math.max(0, Math.round(ln.x0) - pad), y0 = Math.max(0, Math.round(ln.y0) - pad)
    const x1 = Math.min(nat.w, Math.round(ln.x1) + pad), y1 = Math.min(nat.h, Math.round(ln.y1) + pad)
    let img: ImageData
    try { img = g.getImageData(x0, y0, x1 - x0, y1 - y0) } catch { continue }
    const d = img.data, iw = x1 - x0, ih = y1 - y0
    // Background = mean of the box's 1px border ring.
    let br = 0, bg2 = 0, bb = 0, bn = 0
    for (let x = 0; x < iw; x++) for (const y of [0, ih - 1]) { const o = (y * iw + x) * 4; br += d[o]; bg2 += d[o + 1]; bb += d[o + 2]; bn++ }
    for (let y = 0; y < ih; y++) for (const x of [0, iw - 1]) { const o = (y * iw + x) * 4; br += d[o]; bg2 += d[o + 1]; bb += d[o + 2]; bn++ }
    br /= bn; bg2 /= bn; bb /= bn
    let gr = 0, gg = 0, gb = 0, gn = 0
    for (let i = 0; i < iw * ih; i++) {
      const o = i * 4
      const dist = Math.abs(d[o] - br) + Math.abs(d[o + 1] - bg2) + Math.abs(d[o + 2] - bb)
      if (dist > 120) { gr += d[o]; gg += d[o + 1]; gb += d[o + 2]; gn++ }
    }
    if (gn < 8) continue                                   // no real glyph pixels → skip
    // Inpaint: flood the padded box with the border background colour.
    g.fillStyle = `rgb(${Math.round(br)},${Math.round(bg2)},${Math.round(bb)})`
    g.fillRect(x0, y0, x1 - x0, y1 - y0)
    texts.push({
      text: ln.text, x: elX + ln.x0 * sx, y: elY + ln.y0 * sy, w: bw * sx, h: bh * sy,
      fontSize: Math.max(4, bh * sy * 0.82),
      color: `#${hex2(gr / gn)}${hex2(gg / gn)}${hex2(gb / gn)}`,
      bold: gn / (iw * ih) > 0.28,                         // ink coverage heuristic
    })
  }
  return { src: texts.length ? cv : bmp, texts }
}