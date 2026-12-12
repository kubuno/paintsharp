import { type VectorPageData } from '../../api'

// ── Main editor component ──────────────────────────────────────────────────────
// Embedded mode: the SAME editor mounted inside another app (e.g. Keyframe draws a
// cel with the real Apex engine). Server loading/saving is bypassed - the scene is
// seeded from memory and every edit is reported through onCommit - so any feature
// added to Apex is instantly available here too.
export interface ApexEmbed {
  width:       number
  height:      number
  initialData: VectorPageData | null
  onCommit:    (data: VectorPageData) => void
  onClose:     () => void
  title?:      string
}
export type FreehandOpts = { stabilizer: number; pencilWidth: number; brushSize: number; brushDynamics: number; color: string }