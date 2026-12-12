
export type Tool =
  | 'select' | 'text' | 'highlight' | 'underline' | 'strikethrough'
  | 'sticky-note' | 'freehand' | 'rect' | 'ellipse' | 'line' | 'arrow'
  | 'stamp' | 'signature' | 'form-text' | 'form-checkbox'

export const STAMP_TYPES = [
  { key: 'approved',     labelKey: 'pdf_stamp_approved',     color: '#1e8e3e' },
  { key: 'not-approved', labelKey: 'pdf_stamp_not_approved', color: '#d93025' },
  { key: 'rejected',     labelKey: 'pdf_stamp_rejected',     color: '#d93025' },
  { key: 'confidential', labelKey: 'pdf_stamp_confidential', color: '#d93025' },
  { key: 'draft',        labelKey: 'pdf_stamp_draft',        color: '#f9ab00' },
  { key: 'revised',      labelKey: 'pdf_stamp_revised',      color: '#1a73e8' },
  { key: 'final',        labelKey: 'pdf_stamp_final',        color: '#1e8e3e' },
  { key: 'for-review',   labelKey: 'pdf_stamp_for_review',   color: '#1a73e8' },
]

export const MIN_SCALE = 0.1
export const MAX_SCALE = 6
export const clampScale = (s: number) => Math.min(MAX_SCALE, Math.max(MIN_SCALE, s))
export const VIEW_PAD = 56 // inner margin of the page container (px) used by the fit computations
export type AlignKind = 'left' | 'center-h' | 'right' | 'top' | 'center-v' | 'bottom'
