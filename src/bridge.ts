import type { ProjectState, Voice, Job, JobPlan, Take, ErrorInfo, ScriptInput } from './generated/wire';
import { fixture, fixturePeaks } from './preview-fixture';

declare global { interface Window { __TAURI_INTERNALS__?: { invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T> }; } }
export const isNative = typeof window !== 'undefined' && !!window.__TAURI_INTERNALS__;
export class StudioError extends Error { constructor(public code: string, message: string) { super(message); } }
export function describeError(value: unknown): ErrorInfo {
  if (value && typeof value === 'object' && 'code' in value && 'message' in value) return { code: String(value.code), message: String(value.message) };
  return { code: 'UNEXPECTED_ERROR', message: value instanceof Error ? value.message : 'The operation did not finish.' };
}
async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isNative || !window.__TAURI_INTERNALS__) throw new StudioError('PREVIEW_READ_ONLY', 'Open the Windows application for project operations. This browser is a read-only interface preview.');
  return window.__TAURI_INTERNALS__.invoke<T>(command, args);
}
import type { Mutation } from './generated/wire';
export type { Mutation } from './generated/wire';
export const studio = {
  initial: async ():Promise<ProjectState|null> => {
    if (!isNative) return fixture;
    try { return await invoke<ProjectState>('project_snapshot'); }
    catch (error) { if (describeError(error).code === 'NO_PROJECT') return null; throw error; }
  },
  snapshot: () => invoke<ProjectState>('project_snapshot'),
  create: (name:string,title:string,language:string) => invoke<ProjectState>('project_create',{name,title,language}),
  open: () => invoke<ProjectState>('project_open'),
  close: () => invoke<void>('project_close'),
  apply: (command:Mutation) => invoke<ProjectState>('project_apply',{command}),
  renameProject: (expectedRevision:number,title:string):Promise<ProjectState> => invoke<ProjectState>('project_apply',{command:{op:'rename_project',expected_revision:expectedRevision,title}}),
  importScript: (expectedRevision:number) => invoke<ProjectState>('script_import',{expectedRevision}),
  importTake: (expectedRevision:number,lineId:string,note:string) => invoke<Take>('take_import',{expectedRevision,lineId,note}),
  voices: () => invoke<Voice[]>('voice_inventory'),
  plan: (lineId:string) => invoke<JobPlan>('speech_plan',{lineId,requestId:crypto.randomUUID(),timeoutSeconds:120}),
  generate: async (plan:JobPlan):Promise<Job> => {
    const job=await invoke<Job>('speech_generate',{plan});
    if(job.status!=='succeeded'||!job.take_id) throw new StudioError(job.error_code||'JOB_NOT_SUCCESSFUL','This request did not produce a completed take. Inspect its existing outcome; no job was replayed.');
    return job;
  },
  batch: (expectedRevision:number,lineIds:string[]) => invoke<{status:string;completed:number;requested:number}>('speech_batch',{input:{schema_version:'speech-batch/0.1',expected_revision:expectedRevision,line_ids:lineIds}}),
  cancel: () => invoke<boolean>('speech_cancel'),
  waveform: (takeId:string) => isNative ? invoke<number[]>('take_waveform',{takeId}) : Promise.resolve(fixturePeaks),
  export: (expectedRevision:number,name:string,mode:string,profile:string,includeText:boolean) => invoke<unknown>('project_export',{expectedRevision,name,mode,profile,includeText}),
  backup: (name:string) => invoke<unknown>('project_backup',{name}),
  restore: (name:string) => invoke<ProjectState>('project_restore',{name}),
  verify: () => invoke<unknown>('project_verify'),
  audioUrl: (id:string) => isNative ? `http://speech-audio.localhost/${encodeURIComponent(id)}` : './fixture-tone.wav',
};
