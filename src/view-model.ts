/** Presentation-only projections. Export/review eligibility is always enforced again in Rust. */
import type { ProjectState, Take } from './generated/wire';
export function revisionOf(s:ProjectState,lineId:string){const line=s.lines.find(l=>l.id===lineId);return s.line_revisions.find(r=>r.id===line?.current_revision_id);}
export function speakerOf(s:ProjectState,id:string){return s.speakers.find(v=>v.id===id)?.name ?? 'Unknown speaker';}
export function currentTake(s:ProjectState,t:Take){return revisionOf(s,t.line_id)?.id===t.line_revision_id;}
export function reviewOf(s:ProjectState,t:Take,scope:string){return [...s.reviews].reverse().find(r=>r.take_id===t.id&&r.scope===scope&&r.audio_sha256===t.audio.sha256);}
export function hasReview(s:ProjectState,t:Take,scope:string){const r=reviewOf(s,t,scope);return r?.decision==='approve'&&r?.basis==='owner_attested';}
export function counts(s:ProjectState){const selected=s.lines.map(l=>s.takes.find(t=>t.id===l.selected_take_id)).filter((v):v is Take=>!!v);return {lines:s.lines.length,takes:s.takes.length,selected:selected.length,ready:selected.filter(t=>currentTake(s,t)&&hasReview(s,t,'listening')&&hasReview(s,t,'rights')).length};}
export function duration(seconds:number){return `${Math.floor(seconds/60)}:${(seconds%60).toFixed(1).padStart(4,'0')}`;}
