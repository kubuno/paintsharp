import { useEffect, useState } from 'react'
import { C } from './constants'

// Compact label+number row for the properties panel.
export function NumRow({ label, value, onCommit, min = -10000, max = 10000 }: {
  label: string; value: number; onCommit: (v: number) => void; min?: number; max?: number
}) {
  const [draft, setDraft] = useState(String(value))
  useEffect(() => { setDraft(String(value)) }, [value])
  const commitDraft = () => {
    const v = Math.round(+draft)
    if (Number.isFinite(v)) onCommit(Math.max(min, Math.min(max, v)))
    else setDraft(String(value))
  }
  return (
    <label className="flex items-center justify-between gap-2 text-[11px]" style={{ color: C.textDim }}>
      <span className="truncate">{label}</span>
      <input type="number" value={draft}
             onChange={e => setDraft(e.target.value)}
             onBlur={commitDraft}
             onKeyDown={e => { if (e.key === 'Enter') (e.target as HTMLInputElement).blur() }}
             className="w-16 h-6 text-[11px] text-center rounded outline-none flex-shrink-0"
             style={{ background: '#252525', color: C.text, border: `1px solid ${C.border}` }} />
    </label>
  )
}

export function TextRow({ label, value, onCommit }: { label: string; value: string; onCommit: (v: string) => void }) {
  const [draft, setDraft] = useState(value)
  useEffect(() => { setDraft(value) }, [value])
  return (
    <label className="flex items-center justify-between gap-2 text-[11px]" style={{ color: C.textDim }}>
      <span className="truncate">{label}</span>
      <input value={draft}
             onChange={e => setDraft(e.target.value)}
             onBlur={() => { if (draft.trim()) onCommit(draft.trim()); else setDraft(value) }}
             onKeyDown={e => { if (e.key === 'Enter') (e.target as HTMLInputElement).blur() }}
             className="w-28 h-6 text-[11px] px-1.5 rounded outline-none flex-shrink-0"
             style={{ background: '#252525', color: C.text, border: `1px solid ${C.border}` }} />
    </label>
  )
}
