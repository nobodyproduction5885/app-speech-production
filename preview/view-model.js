export function revisionOf(s, lineId) { const line = s.lines.find(l => l.id === lineId); return s.line_revisions.find(r => r.id === line?.current_revision_id); }
export function speakerOf(s, id) { return s.speakers.find(v => v.id === id)?.name ?? 'Unknown speaker'; }
export function currentTake(s, t) { return revisionOf(s, t.line_id)?.id === t.line_revision_id; }
export function reviewOf(s, t, scope) { return [...s.reviews].reverse().find(r => r.take_id === t.id && r.scope === scope && r.audio_sha256 === t.audio.sha256); }
export function hasReview(s, t, scope) { const r = reviewOf(s, t, scope); return r?.decision === 'approve' && r?.basis === 'owner_attested'; }
export function counts(s) { const selected = s.lines.map(l => s.takes.find(t => t.id === l.selected_take_id)).filter((v) => !!v); return { lines: s.lines.length, takes: s.takes.length, selected: selected.length, ready: selected.filter(t => currentTake(s, t) && hasReview(s, t, 'listening') && hasReview(s, t, 'rights')).length }; }
export function duration(seconds) { return `${Math.floor(seconds / 60)}:${(seconds % 60).toFixed(1).padStart(4, '0')}`; }
