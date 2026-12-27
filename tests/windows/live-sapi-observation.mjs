/** Pure interpretation of Windows observations, not a process launcher. */
import assert from 'node:assert/strict';
import {win32} from 'node:path';

export function localExecutablePath(value) {
  assert.equal(typeof value,'string','EXECUTABLE_PATH_REQUIRED');
  // CIM reports Rust's canonical local executable as \\?\C:\... .
  // Accept only that spelling of a drive path; never device or UNC namespaces.
  const plain=/^\\\\\?\\[a-z]:\\/i.test(value)?value.slice(4):value;
  assert(/^[a-z]:\\/i.test(plain)&&!/(^|\\)\.\.?($|\\)/.test(plain),'LOCAL_EXECUTABLE_PATH_REQUIRED');
  return win32.normalize(plain).toLowerCase();
}

export function matchingWorker(row,{ownerPid,executable,notBefore}) {
  if(row.Name?.toLowerCase()!=='speech-sapi-worker.exe'||row.Owned!==true||row.ParentPid!==ownerPid)return false;
  if(!Number.isInteger(row.Pid)||row.Pid<=0||!row.ExecutablePath)return false;
  const created=Date.parse(row.Created),started=Date.parse(notBefore);
  return Number.isFinite(created)&&Number.isFinite(started)&&created>=started&&
    localExecutablePath(row.ExecutablePath)===localExecutablePath(executable);
}

export function verifyDistinctAudioCount(state,verification) {
  assert.equal(verification.status,'verified','CLI_VERIFY_FAILED');
  const files=new Map();
  for(const take of state.takes) {
    assert.match(take.sha256,/^[a-f0-9]{64}$/i);
    const identity={relative_path:take.relative_path,bytes:take.bytes};
    if(files.has(take.sha256))assert.deepEqual(files.get(take.sha256),identity,'SHARED_WAV_METADATA_MISMATCH');
    else files.set(take.sha256,identity);
  }
  assert.equal(verification.audio_files,files.size,'DISTINCT_AUDIO_FILE_COUNT_MISMATCH');
  return files.size;
}

/**
 * The close-only lane cannot claim the full two-scenario contract.
 * Reject missing/duplicate/unexpected scenarios instead of vacuous .every(PASS).
 */
export function classifySapiScenarios(scope,scenarios) {
  assert(['both','close-only'].includes(scope),'UNKNOWN_SAPI_SCENARIO_SCOPE');
  assert(Array.isArray(scenarios),'SAPI_SCENARIO_EVIDENCE_REQUIRED');
  const required=scope==='both'?['cancel','close']:['close'];
  assert.deepEqual(scenarios.map(x=>x.label),required,'SAPI_SCENARIO_COUNT_OR_ORDER_MISMATCH');
  for(const row of scenarios)
    assert(['PASS','FAIL','NOT_EXERCISED'].includes(row.status),'UNACCEPTED_SAPI_SCENARIO_STATUS');
  const close=scenarios[scenarios.length-1].status;
  const status=scope==='close-only'
    ?(close==='PASS'?'CLOSE_ONLY_PASS':close)
    :scenarios.every(x=>x.status==='PASS')?'PASS':scenarios.some(x=>x.status==='FAIL')?'FAIL':'NOT_EXERCISED';
  return { status, live:scope==='close-only'?'NOT_EXERCISED':status, close };
}
