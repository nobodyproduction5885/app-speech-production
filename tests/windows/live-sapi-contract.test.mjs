import test from 'node:test';
import assert from 'node:assert/strict';
import { assessCancellation, summarizeProject } from './live-sapi-contract.mjs';

const h = 'a'.repeat(64);
const clone = value => JSON.parse(JSON.stringify(value));

function fixture() {
  const before = {
    project_id: 'project-one', revision: 7,
    lines: [{ id: 'short', selected_take_id: 'take-one' }, { id: 'long', selected_take_id: null }],
    takes: [{ id: 'take-one', line_id: 'short', job_id: 'job-short', sha256: h, bytes: 44000, relative_path: 'media/sha256/file.wav' }],
    jobs: [{ id: 'job-short', request_id: 'request-short', line_id: 'short', status: 'succeeded', error_code: null, take_id: 'take-one' }]
  };
  const after = clone(before);
  after.revision++;
  after.jobs.push({ id: 'job-cancel', request_id: 'request-cancel', line_id: 'long',
    status: 'cancelled', error_code: 'CANCELLED', take_id: null });
  const active = { jobId: 'job-cancel', lineId: 'long', runningJobObserved: true,
    workerObservedBeforeAction: true };
  const worker = { owned: true, pid: 24711, creationTime: '2026-10-25T20:00:00Z',
    exitConfirmed: true, unownedWorkerInterference: false };
  const action = { kind: 'cancel-button', appliedBeforeCompletion: true, clickedOnce: true };
  const verification = { cliVerifyPassed: true, projectStateReadOnly: true,
    retainedWavHashes: { 'take-one': h }, remainingOwnedWorkers: 0,
    remainingOwnedProfileProcesses: 0, installedFilesUnchanged: true,
    productRegistrationUnchanged: true };
  return { before, after, active, worker, action, verification };
}
test('sanitize project data; never emit spoken text, profiles or source references', () => {
  const state = {
    project: { id: 'project-one', revision: 5 },
    lines: [{ id: 'short', selected_take_id: 'take-one' }],
    jobs: [{ id: 'job-short', request_id: 'request-short', line_id: 'short',
      status: 'succeeded', take_id: 'take-one', effective_text: 'PRIVATE SPOKEN TEXT' }],
    takes: [{ id: 'take-one', line_id: 'short', job_id: 'job-short',
      audio: { sha256: h, bytes: 44000, relative_path: 'media/file.wav' },
      source_note: 'PRIVATE AUDIO METADATA' }]
  };
  const output = summarizeProject(state);
  assert(!JSON.stringify(output).includes('PRIVATE'));
  assert.equal(output.takes[0].sha256, h);
  assert.equal(output.jobs[0].status, 'succeeded');
});
test('actual verified one-click cancellation returns PASS, no private text', () => {
  const result = assessCancellation(fixture());
  assert.equal(result.status, 'PASS');
  assert.equal(result.cancelled_job_id, 'job-cancel');
  assert.equal(result.retained_take_count, 1);
});
test('fast worker and unobserved running job are NOT_EXERCISED, never PASS', () => {
  const x = fixture(); x.active.workerObservedBeforeAction = false;
  assert.equal(assessCancellation(x).status, 'NOT_EXERCISED');
  const y = fixture(); y.active.runningJobObserved = false;
  assert.equal(assessCancellation(y).status, 'NOT_EXERCISED');
});
test('action after completion is NOT_EXERCISED, not worker cancellation', () => {
  const x = fixture(); x.action.appliedBeforeCompletion = false;
  assert.equal(assessCancellation(x).status, 'NOT_EXERCISED');
});
test('cancelled job must be terminal with exact CANCELLED error and no take', () => {
  for (const field of ['status', 'error_code', 'take_id']) {
    const x = fixture();
    x.after.jobs[1][field] = field === 'status' ? 'succeeded' : field === 'take_id' ? 'take-two' : 'TIMEOUT';
    assert.throws(() => assessCancellation(x));
  }
});
test('prior selected take, WAV hash and request history cannot change', () => {
  const edits = [
    x => { x.after.lines[0].selected_take_id = null; },
    x => { x.after.takes.push({ id: 'take-two', line_id: 'long', sha256: h }); },
    x => { x.after.takes[0].sha256 = 'b'.repeat(64); },
    x => { x.after.jobs[0].status = 'cancelled'; },
    x => { x.verification.retainedWavHashes['take-one'] = 'b'.repeat(64); },
    x => { x.after.jobs.push({ id: 'job-hidden', request_id: 'request-hidden', line_id: 'long', status: 'succeeded' }); }
  ];
  for (const edit of edits) { const x = fixture(); edit(x); assert.throws(() => assessCancellation(x)); }
});
test('cannot PASS without owned worker exit, clean profile and independent verify', () => {
  const edits = [
    x => { x.worker.owned = false; },
    x => { x.worker.exitConfirmed = false; },
    x => { x.worker.unownedWorkerInterference = true; },
    x => { x.verification.remainingOwnedWorkers = 1; },
    x => { x.verification.remainingOwnedProfileProcesses = 1; },
    x => { x.verification.cliVerifyPassed = false; },
    x => { x.verification.installedFilesUnchanged = false; },
    x => { x.verification.productRegistrationUnchanged = false; },
    x => { x.action.clickedOnce = false; }
  ];
  for (const edit of edits) { const x = fixture(); edit(x); assert.throws(() => assessCancellation(x)); }
});
test('real CloseRequested needs a deferred first close, then graceful close and reopen', () => {
  const x = fixture();
  x.action = { kind: 'window-close', appliedBeforeCompletion: true, closeRequestedOnce: true,
    deferredWhileActive: true, windowRemainedOpen: true, gracefulCloseAfterIdle: true, exitCode: 0 };
  assert.equal(assessCancellation({ ...x, reopened: clone(x.after) }).status, 'PASS');
  const noDeferral = clone(x); noDeferral.action.deferredWhileActive = false;
  assert.throws(() => assessCancellation({ ...noDeferral, reopened: clone(x.after) }));
  const replay = clone(x.after); replay.jobs.push({ id: 'unapproved', request_id: 'unexpected',
    line_id: 'long', status: 'running', error_code: null, take_id: null });
  assert.throws(() => assessCancellation({ ...x, reopened: replay }));
  assert.throws(() => assessCancellation(x));
});
test('baseline must contain one genuinely selected prior take', () => {
  const x = fixture();
  x.before.lines[0].selected_take_id = null;
  x.after.lines[0].selected_take_id = null;
  assert.throws(() => assessCancellation(x), /PRIOR_SELECTED_TAKE_NOT_ESTABLISHED/);
});
test('identities are unique and malformed audio/job records fail closed', () => {
  const x = {
    project: { id: 'p', revision: 0 },
    lines: [{ id: 'l' }, { id: 'l' }],
    takes: [{ id: 't', line_id: 'l', audio: { sha256: 'invalid' } }],
    jobs: []
  };
  assert.throws(() => summarizeProject(x));
});
