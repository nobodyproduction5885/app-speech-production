const id = (n) => `00000000-0000-4000-8000-${String(n).padStart(12, '0')}`;
const at = '2026-10-14T12:00:00.000Z';
const profile = { id: id(7), revision: 1, name: 'Elara · reference', voice_key: '0'.repeat(64), voice_label: 'Synthetic UI fixture A', backend: 'sapi', language: 'en-US', rate: 0, volume: 90 };
const profileB = { ...profile, id: id(8), name: 'Rowan · reference', voice_key: '1'.repeat(64), voice_label: 'Synthetic UI fixture B' };
const text = [
    'The harbor lights are out. Someone reached the watchtower before us.',
    'Then we take the eastern road. Stay close, and keep your lantern low.',
    'Beyond the seawall, the quiet island was beginning to wake.'
];
const audio = { relative_path: 'media/sha256/00/' + '0'.repeat(64) + '.wav', sha256: '0'.repeat(64), bytes: 480044, frames: 240000, sample_rate: 48000, channels: 1, bits_per_sample: 16, sample_format: 'pcm', duration_seconds: 5, peak: 0.12, rms: 0.06, silent: false };
export const fixture = {
    project: { id: id(1), replica_id: id(2), storage_version: 1, title: 'The harbor at dawn', language: 'en-US', revision: 12, created_at: at, updated_at: at },
    speakers: [{ id: id(3), name: 'Elara' }, { id: id(4), name: 'Rowan' }, { id: id(5), name: 'Narrator' }], profiles: [profile, profileB],
    lines: text.map((_, i) => ({ id: id(10 + i), scene: 'Opening scene', position: i, speaker_id: id(3 + i), current_revision_id: id(20 + i), ...(i === 0 ? { selected_take_id: id(31) } : {}) })),
    line_revisions: text.map((t, i) => ({ id: id(20 + i), line_id: id(10 + i), text: t, prepared_text: t, language: 'en-US', profile_id: i === 1 ? profileB.id : profile.id, profile_revision: 1, created_at: at })),
    takes: [0, 1, 2].map((i) => ({ id: id(30 + i), line_id: id(10), line_revision_id: id(20), input_fingerprint: '2'.repeat(64), profile, origin: i === 2 ? 'recording' : 'generated', source_note: 'Read-only synthetic interface fixture. Preview audio is a quiet test tone, not speech.', audio: { ...audio }, created_at: at })),
    reviews: [{ id: id(40), take_id: id(31), scope: 'listening', decision: 'approve', actor: 'Synthetic fixture', basis: 'imported_history', notes: 'Illustrates a retained review; not a real listening claim.', audio_sha256: audio.sha256, created_at: at }], jobs: [], exports: []
};
export const fixturePeaks = Array.from({ length: 160 }, (_, i) => Math.max(0.025, Math.abs(Math.sin(i * 0.83) * Math.sin(i * 0.17)) * 0.45 * (0.4 + 0.6 * Math.sin((i / 160) * Math.PI))));
