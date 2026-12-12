import { useCallback, useEffect, type RefObject, type Dispatch, type SetStateAction } from 'react'
import { type VectorElement, type GroupElement, type VectorPageData } from '../../../api'
import { pickImageFiles } from '@kubuno/sdk'
import { type TFunction } from 'i18next'
import { CanvasState, newId } from '../common'
import { isContainer, selBBox } from '../geometry'
import { translateEl } from '../pathEdit'
import { toCanvas } from '../render'

export interface UseImageImportParams {
  canvasRef: RefObject<HTMLCanvasElement | null>
  csRef: RefObject<CanvasState>
  pageDataRef: RefObject<VectorPageData>
  pasteHandledRef: RefObject<boolean>
  pasteInPlace: () => void
  pasteInPlaceRef: RefObject<boolean>
  pasteSel: () => void
  pushHistory: () => void
  setPageData: Dispatch<SetStateAction<VectorPageData>>
  setSelectedIds: Dispatch<SetStateAction<string[]>>
  t: TFunction<"paintsharp", undefined>
}

export function useImageImport(p: UseImageImportParams) {
  const {
    canvasRef, csRef, pageDataRef, pasteHandledRef, pasteInPlace, pasteInPlaceRef, pasteSel, pushHistory,
    setPageData, setSelectedIds, t,
  } = p


  // ── Raster images: import (core image picker / drag-and-drop) + vectorisation ──
  const importImageFiles = useCallback((files: FileList | File[], at?: { x: number; y: number }) => {
    const list = [...files].filter(f => f.type.startsWith('image/'))
    if (!list.length) return
    pushHistory()
    list.forEach((file, k) => {
      const reader = new FileReader()
      reader.onload = () => {
        const src = String(reader.result)
        const probe = new Image()
        probe.onload = () => {
          // Fit oversized bitmaps inside the artboard; keep small ones 1:1.
          const ab = pageDataRef.current.artboards[0]
          const maxW = ab ? ab.width * 0.6 : 800, maxH = ab ? ab.height * 0.6 : 600
          const sc = Math.min(1, maxW / probe.naturalWidth, maxH / probe.naturalHeight)
          const w = Math.max(8, probe.naturalWidth * sc), h = Math.max(8, probe.naturalHeight * sc)
          const cx = at ? at.x : ab ? ab.x + ab.width / 2 : 0
          const cy = at ? at.y : ab ? ab.y + ab.height / 2 : 0
          const el: import('../../../api').ImageElement = {
            id: newId(), type: 'image', name: file.name.replace(/\.[^.]+$/, '') || t('apex_image'),
            x: cx - w / 2 + k * 24, y: cy - h / 2 + k * 24, w, h,
            rotation: 0, visible: true, locked: false, opacity: 100,
            zIndex: pageDataRef.current.elements.length + k,
            fill: { type: 'none' }, stroke: null, parentId: null,
            src, natW: probe.naturalWidth, natH: probe.naturalHeight,
          }
          setPageData(prev => ({ ...prev, elements: [...prev.elements, el] }))
          setSelectedIds([el.id])
        }
        probe.src = src
      }
      reader.readAsDataURL(file)
    })
  }, [pushHistory, t])

  // Import dropped SVG files as EDITABLE vector shapes (not a raster image): parse
  // the SVG, translate its drawing to the drop point, wrap it in a group.
  const importSvgFiles = useCallback((files: FileList | File[], at?: { x: number; y: number }) => {
    const list = [...files].filter(f => f.type === 'image/svg+xml' || /\.svg$/i.test(f.name))
    if (!list.length) return
    list.forEach((file, fi) => {
      const reader = new FileReader()
      reader.onload = async () => {
        try {
          const { svgToPageData } = await import('../../apexSvg')
          const parsed = svgToPageData(String(reader.result))
          const imported = parsed.elements
          if (!imported.length) return
          // Centre the imported drawing on the drop point.
          const bb = selBBox(imported.filter(e => !isContainer(e)))
          const ab = pageDataRef.current.artboards[0]
          const tx = (at ? at.x : ab ? ab.x + ab.width / 2 : 0) - (bb ? bb.x + bb.w / 2 : 0) + fi * 24
          const ty = (at ? at.y : ab ? ab.y + ab.height / 2 : 0) - (bb ? bb.y + bb.h / 2 : 0) + fi * 24
          pushHistory()
          const gid = `g-${newId()}`
          setPageData(prev => {
            const z0 = prev.elements.length
            const moved = imported.map((e, i) => {
              const t2 = translateEl(e, tx, ty)
              return { ...t2, parentId: e.parentId ?? gid, zIndex: z0 + 1 + i } as VectorElement
            })
            const group: GroupElement = {
              id: gid, type: 'group', name: file.name.replace(/\.svg$/i, '') || t('apex_group_name'),
              x: 0, y: 0, w: 0, h: 0, rotation: 0, visible: true, locked: false,
              opacity: 100, zIndex: z0, fill: { type: 'none' }, stroke: null, parentId: null, collapsed: true,
            }
            return { ...prev, elements: [...prev.elements, group, ...moved] }
          })
          setSelectedIds([gid])
        } catch { /* invalid SVG → ignore */ }
      }
      reader.readAsText(file)
    })
  }, [pushHistory, t])

  // "File → Import an image…": the image comes from the core picker, which also
  // yields SVGs, so keep dispatching on the MIME type to preserve vectorisation.
  const importImageFromPicker = useCallback(async () => {
    // Several at once, like the file input this replaced: SVGs become editable
    // shapes, bitmaps are placed as images, each batch cascading as before.
    const files = await pickImageFiles({ title: t('apex_import_image') })
    if (!files.length) return
    const svgs = files.filter(f => f.type === 'image/svg+xml' || /\.svg$/i.test(f.name))
    const bitmaps = files.filter(f => !svgs.includes(f))
    if (svgs.length)    importSvgFiles(svgs)
    if (bitmaps.length) importImageFiles(bitmaps)
  }, [importImageFiles, importSvgFiles, t])

  // ── Pasting images from the system clipboard ─────────────────────────────────
  // Whatever the user copied elsewhere - a screenshot, a browser image, SVG markup
  // from a design tool - lands as real content at the centre of the view: SVG as
  // editable shapes, bitmaps as a placed image.
  const viewCentre = useCallback(() => {
    const canvas = canvasRef.current
    if (!canvas) return undefined
    const rect = canvas.getBoundingClientRect()
    return toCanvas({ clientX: rect.left + rect.width / 2, clientY: rect.top + rect.height / 2 }, rect, csRef.current)
  }, [])

  // Consumes an image from the clipboard payload; false when there was none, so
  // the caller can fall back to the internal element clipboard.
  const pasteImagePayload = useCallback((files: File[], text: string) => {
    const at = viewCentre()
    const isSvg = (f: File) => f.type === 'image/svg+xml' || /\.svg$/i.test(f.name)
    const svgs = files.filter(isSvg)
    const rasters = files.filter(f => f.type.startsWith('image/') && !isSvg(f))
    if (svgs.length || rasters.length) {
      if (svgs.length) importSvgFiles(svgs, at)
      if (rasters.length) importImageFiles(rasters, at)
      return true
    }
    // No file entry: many apps put raw SVG markup on the clipboard as plain text.
    if (/^\s*(?:<\?xml[^>]*\?>|<!--[\s\S]*?-->|<!DOCTYPE[^>]*>)*\s*<svg[\s>]/i.test(text)) {
      importSvgFiles([new File([text], 'clipboard.svg', { type: 'image/svg+xml' })], at)
      return true
    }
    return false
  }, [importImageFiles, importSvgFiles, viewCentre])

  // Menu/context-menu paste: no ClipboardEvent to read, so ask the async API.
  // Unavailable or denied (Firefox, insecure context) → internal clipboard.
  const pasteSmart = useCallback(async (inPlace = false) => {
    try {
      const files: File[] = []
      let text = ''
      for (const item of await navigator.clipboard.read()) {
        const imgType = item.types.find(ty => ty.startsWith('image/'))
        if (imgType) {
          const blob = await item.getType(imgType)
          files.push(new File([blob], imgType === 'image/svg+xml' ? 'clipboard.svg' : 'clipboard', { type: imgType }))
        } else if (!text && item.types.includes('text/plain')) {
          text = await (await item.getType('text/plain')).text()
        }
      }
      if (pasteImagePayload(files, text)) return
    } catch { /* no clipboard permission → internal clipboard only */ }
    if (inPlace) pasteInPlace(); else pasteSel()
  }, [pasteImagePayload, pasteInPlace, pasteSel])

  useEffect(() => {
    const onPaste = (e: ClipboardEvent) => {
      const tgt = e.target
      if (tgt instanceof HTMLInputElement || tgt instanceof HTMLTextAreaElement || tgt instanceof HTMLSelectElement) return
      pasteHandledRef.current = true
      const inPlace = pasteInPlaceRef.current
      pasteInPlaceRef.current = false
      const dt = e.clipboardData
      e.preventDefault()
      if (pasteImagePayload(dt ? [...dt.files] : [], dt?.getData('text/plain') ?? '')) return
      if (inPlace) pasteInPlace(); else pasteSel()
    }
    document.addEventListener('paste', onPaste)
    return () => document.removeEventListener('paste', onPaste)
  }, [pasteImagePayload, pasteInPlace, pasteSel])
  return {
    importImageFiles, importSvgFiles, importImageFromPicker, pasteSmart,
  }
}
