import test from 'node:test';
import assert from 'node:assert/strict';
import { syntheticWav, geometry, requestCases, sha256, judgeResponse, counts } from './media-contract.mjs';
const wav = syntheticWav();
const cases = requestCases(wav, '11111111-2222-4333-8444-555555555555');
function observed(c) {
  return { transport: 'ok', status: c.expected.status, networkStatus: c.expected.status,
    bodyLength: c.expected.bodyLength, bodySha256: c.expected.bodySha256,
    networkHeaders: Object.fromEntries(Object.entries(c.expected.headers).filter(([,v])=>v!==null)) };
}
test('fixture is a genuine deterministic PCM16 WAV larger than 2 MiB', () => {
  assert.equal(wav.length, geometry.bytes); assert.ok(wav.length > 2*1024*1024);
  assert.equal(wav.subarray(0,4).toString(), 'RIFF'); assert.equal(wav.readUInt32LE(4), wav.length-8);
  assert.equal(wav.readUInt16LE(20), 1); assert.equal(wav.readUInt16LE(22), 1);
  assert.equal(wav.readUInt32LE(24), 48_000); assert.equal(wav.readUInt16LE(34), 16);
  assert.equal(wav.readUInt32LE(40)/2, geometry.frames);
  assert.equal(sha256(wav),sha256(syntheticWav()));
});
test('complete response cannot pass when truncated at 2 MiB', () => {
  const c=cases[0], a=observed(c);
  a.bodyLength=2*1024*1024; a.bodySha256=sha256(wav.subarray(0,a.bodyLength));
  assert.equal(counts(judgeResponse(c,a)).failed,2);
});
test('correct-length corrupted payload cannot pass', () => {
  const c=cases[0], a=observed(c), corrupt=Buffer.from(wav); corrupt[500]^=1;
  a.bodySha256=sha256(corrupt);
  assert.equal(counts(judgeResponse(c,a)).failed,1);
});
test('HEAD has a full representation length and empty body', () => {
  const c=cases.find(c=>c.name==='head'); assert.equal(c.expected.headers['content-length'],String(wav.length));
  assert.equal(c.expected.bodyLength,0); assert.equal(c.expected.bodySha256,sha256(Buffer.alloc(0)));
});
test('ranges bind byte windows, status and Content-Range independently', () => {
  const c=cases.find(c=>c.name==='bounded_range'), a=observed(c);
  assert.equal(c.expected.bodySha256,sha256(wav.subarray(12,32)));
  a.status=200; a.networkHeaders['content-range']='bytes 12-32/'+wav.length;
  assert.ok(counts(judgeResponse(c,a)).failed>=2);
  assert.equal(cases.find(c=>c.name==='open_ended_range').expected.bodyLength,44);
  assert.equal(cases.find(c=>c.name==='suffix_range').expected.bodyLength,128);
});
test('denied requests cannot pass with leaked bytes', () => {
  for(const c of cases.filter(c=>c.expected.status>=400)){
    const a=observed(c); a.bodyLength=1; a.bodySha256=sha256(Buffer.from([0]));
    assert.equal(counts(judgeResponse(c,a)).failed,2);
  }
});
test('opaque or CORS-failed responses never count as protocol acceptance', () => {
  assert.deepEqual(counts(judgeResponse(cases[0],{transport:'error',error:'TypeError: Failed to fetch'})),{passed:0,failed:1});
});
test('case inventory covers all thirteen specified requests without duplicate names', () => {
  assert.equal(cases.length,13); assert.equal(new Set(cases.map(c=>c.name)).size,13);
  for(const c of cases) assert.equal(counts(judgeResponse(c,observed(c))).failed,0);
  assert.equal(cases.find(c=>c.name==='unsupported_post').expected.headers.allow,'GET, HEAD');
});
