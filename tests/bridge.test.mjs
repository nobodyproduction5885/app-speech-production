// Executes transpiled src/bridge.ts against a declared mock host. This is NOT
// Tauri, Rust, device or production dependency qualification.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {createRequire} from 'node:module';
const require=createRequire(import.meta.url);
let ts;
try {ts=require('typescript');} catch {
  if(!process.env.SPEECH_TYPESCRIPT_PATH) throw new Error('Use the declared TypeScript compiler or explicitly set SPEECH_TYPESCRIPT_PATH for source-level bridge tests.');
  ts=require(process.env.SPEECH_TYPESCRIPT_PATH);
}
let serial=0;
async function bridge(host) {
  globalThis.window=host?{__TAURI_INTERNALS__:{invoke:host}}:{};
  const source=fs.readFileSync(new URL('../src/bridge.ts',import.meta.url),'utf8');
  const compiled=ts.transpileModule(source,{compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.ES2022}}).outputText
    .replace("'./preview-fixture'",JSON.stringify(new URL('../preview/preview-fixture.js',import.meta.url).href));
  return import('data:text/javascript;base64,'+Buffer.from(compiled+`\n// instance ${serial++}`).toString('base64'));
}
test.afterEach(()=>{delete globalThis.window;});
test('native reload reconnects to the retained project',async()=>{
  const calls=[],snapshot={project:{id:'retained'},jobs:[]};
  const {studio}=await bridge(async(command)=>{calls.push(command);return snapshot;});
  assert.deepEqual(await studio.initial(),snapshot);assert.deepEqual(calls,['project_snapshot']);
});
test('only NO_PROJECT means an empty native session',async()=>{
  const {studio}=await bridge(async()=>{throw {code:'NO_PROJECT',message:'None open'};});
  assert.equal(await studio.initial(),null);
});
test('initial state errors are not hidden as an empty project',async()=>{
  const failure={code:'DATABASE_ERROR',message:'Do not reset this project'};
  const {studio}=await bridge(async()=>{throw failure;});
  await assert.rejects(studio.initial(),e=>e===failure);
});
test('preview still uses the labelled fixture without a native call',async()=>{
  const {studio,isNative}=await bridge();assert.equal(isNative,false);
  const state=await studio.initial();assert.equal(state.lines.length,3);
  await assert.rejects(studio.close(),e=>e.code==='PREVIEW_READ_ONLY');
});
test('a completed generation retains its actual take identity',async()=>{
  const job={status:'succeeded',take_id:'take-1',error_code:null};
  const {studio}=await bridge(async()=>job);assert.deepEqual(await studio.generate({}),job);
});
test('a replayed failed job cannot be announced as a new take',async()=>{
  let calls=0;const {studio}=await bridge(async()=>{calls++;return {status:'failed',take_id:null,error_code:'VOICE_UNAVAILABLE'};});
  await assert.rejects(studio.generate({}),e=>e.code==='VOICE_UNAVAILABLE');assert.equal(calls,1);
});
test('a success flag without a take is not a successful generation',async()=>{
  const {studio}=await bridge(async()=>({status:'succeeded',take_id:null,error_code:null}));
  await assert.rejects(studio.generate({}),e=>e.code==='JOB_NOT_SUCCESSFUL');
});
test('cancelled and interrupted jobs are not production success',async()=>{
  for(const status of ['cancelled','interrupted','running']){
    const {studio}=await bridge(async()=>({status,take_id:null,error_code:null}));
    await assert.rejects(studio.generate({}),e=>e.code==='JOB_NOT_SUCCESSFUL');
  }
});

test('project rename sends the exact revision-bound core mutation',async()=>{
  const calls=[],updated={project:{id:'project-1',revision:8,title:'Scene Two'},jobs:[]};
  const {studio}=await bridge(async(command,args)=>{calls.push({command,args});return updated;});
  assert.deepEqual(await studio.renameProject(7,'Scene Two'),updated);
  assert.deepEqual(calls,[{
    command:'project_apply',
    args:{command:{op:'rename_project',expected_revision:7,title:'Scene Two'}}
  }]);
});
test('stale project rename surfaces the original error without replay',async()=>{
  let calls=0;const failure={code:'REVISION_CONFLICT',message:'This action used an older project revision. Refresh and review the change.'};
  const {studio}=await bridge(async(command,args)=>{
    assert.equal(command,'project_apply');
    assert.equal(args.command.op,'rename_project');
    calls++;
    throw failure;
  });
  await assert.rejects(studio.renameProject(3,'New title'),error=>error===failure);
  assert.equal(calls,1);
});
test('read-only browser preview refuses project rename',async()=>{
  const {studio}=await bridge();
  await assert.rejects(studio.renameProject(0,'Never saved'),error=>error.code==='PREVIEW_READ_ONLY');
});
