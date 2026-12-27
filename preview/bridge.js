import { fixture, fixturePeaks } from './preview-fixture.js';
export const isNative = typeof window !== 'undefined' && !!window.__TAURI_INTERNALS__;
export class StudioError extends Error {
    code;
    constructor(code, message) {
        super(message);
        this.code = code;
    }
}
export function describeError(value) {
    if (value && typeof value === 'object' && 'code' in value && 'message' in value)
        return { code: String(value.code), message: String(value.message) };
    return { code: 'UNEXPECTED_ERROR', message: value instanceof Error ? value.message : 'The operation did not finish.' };
}
async function invoke(command, args) {
    if (!isNative || !window.__TAURI_INTERNALS__)
        throw new StudioError('PREVIEW_READ_ONLY', 'Open the Windows application for project operations. This browser is a read-only interface preview.');
    return window.__TAURI_INTERNALS__.invoke(command, args);
}
export const studio = {
    initial: async () => {
        if (!isNative)
            return fixture;
        try {
            return await invoke('project_snapshot');
        }
        catch (error) {
            if (describeError(error).code === 'NO_PROJECT')
                return null;
            throw error;
        }
    },
    snapshot: () => invoke('project_snapshot'),
    create: (name, title, language) => invoke('project_create', { name, title, language }),
    open: () => invoke('project_open'),
    close: () => invoke('project_close'),
    apply: (command) => invoke('project_apply', { command }),
    importScript: (expectedRevision) => invoke('script_import', { expectedRevision }),
    importTake: (expectedRevision, lineId, note) => invoke('take_import', { expectedRevision, lineId, note }),
    voices: () => invoke('voice_inventory'),
    plan: (lineId) => invoke('speech_plan', { lineId, requestId: crypto.randomUUID(), timeoutSeconds: 120 }),
    generate: async (plan) => {
        const job = await invoke('speech_generate', { plan });
        if (job.status !== 'succeeded' || !job.take_id)
            throw new StudioError(job.error_code || 'JOB_NOT_SUCCESSFUL', 'This request did not produce a completed take. Inspect its existing outcome; no job was replayed.');
        return job;
    },
    batch: (expectedRevision, lineIds) => invoke('speech_batch', { input: { schema_version: 'speech-batch/0.1', expected_revision: expectedRevision, line_ids: lineIds } }),
    cancel: () => invoke('speech_cancel'),
    waveform: (takeId) => isNative ? invoke('take_waveform', { takeId }) : Promise.resolve(fixturePeaks),
    export: (expectedRevision, name, mode, profile, includeText) => invoke('project_export', { expectedRevision, name, mode, profile, includeText }),
    backup: (name) => invoke('project_backup', { name }),
    restore: (name) => invoke('project_restore', { name }),
    verify: () => invoke('project_verify'),
    audioUrl: (id) => isNative ? `http://speech-audio.localhost/${encodeURIComponent(id)}` : './fixture-tone.wav',
};
