import { uid } from '../../shared/uid'

export function newId() { return uid() }

/** Point-in-quadrilateral test (even-odd rule), used by the free-transform hit test. */
export function pointInQuad(px: number, py: number, q: [number,number][]): boolean {
  let inside = false
  for (let i=0, j=3; i<4; j=i++) {
    const xi=q[i][0], yi=q[i][1], xj=q[j][0], yj=q[j][1]
    if (((yi>py) !== (yj>py)) && (px < (xj-xi)*(py-yi)/(yj-yi)+xi)) inside = !inside
  }
  return inside
}
