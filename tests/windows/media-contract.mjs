import { createHash } from 'node:crypto';
import assert from 'node:assert/strict';

export const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');
export const geometry = Object.freeze({ frames: 1_200_000, sampleRate: 48_000, channels: 1, bits: 16, bytes: 2_400_044, seconds: 25 });
export function syntheticWav() {
  const data = Buffer.alloc(geometry.bytes);
  data.write('RIFF', 0); data.writeUInt32LE(data.length - 8, 4); data.write('WAVEfmt ', 8);
  data.writeUInt32LE(16, 16); data.writeUInt16LE(1, 20); data.writeUInt16LE(1, 22);
  data.writeUInt32LE(48_000, 24); data.writeUInt32LE(96_000, 28);
  data.writeUInt16LE(2, 32); data.writeUInt16LE(16, 34);
  data.write('data', 36); data.writeUInt32LE(data.length - 44, 40);
  // Quiet deterministic sawtooth tone; no voice, private recording or provider.
  for (let i = 0; i < geometry.frames; i++) data.writeInt16LE(((i % 120) - 60) * 8, 44 + i * 2);
  return data;
}
export function requestCases(wav, takeId) {
  assert.match(takeId, /^[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/i);
  assert.equal(wav.length, geometry.bytes);
  const url = 'http://speech-audio.localhost/' + takeId;
  const empty = Buffer.alloc(0);
  function item(name, method, headers, status, body, responseHeaders, target = url) {
    return { name, url: target, method, headers, expected: {
      status, bodyLength: body.length, bodySha256: sha256(body),
      headers: { 'cache-control': 'no-store', ...responseHeaders }
    }};
  }
  const full = { 'content-length': String(wav.length), 'content-type': 'audio/wav', 'accept-ranges': 'bytes', 'content-range': null, 'x-content-type-options': 'nosniff' };
  const partial = (start, end) => ({ ...full, 'content-length': String(end-start+1), 'content-range': 'bytes '+start+'-'+end+'/'+wav.length });
  const denied = { 'content-length': '0' };
  return [
    item('full_get', 'GET', {}, 200, wav, full),
    item('head', 'HEAD', {}, 200, empty, full),
    item('head_ignores_range', 'HEAD', { Range: 'bytes=12-31' }, 200, empty, full),
    item('bounded_range', 'GET', { Range: 'bytes=12-31' }, 206, wav.subarray(12,32), partial(12,31)),
    item('open_ended_range', 'GET', { Range: 'bytes=2400000-' }, 206, wav.subarray(2_400_000), partial(2_400_000,wav.length-1)),
    item('suffix_range', 'GET', { Range: 'bytes=-128' }, 206, wav.subarray(-128), partial(wav.length-128,wav.length-1)),
    item('unsatisfiable_range', 'GET', { Range: 'bytes=9000000-' }, 416, empty, { ...denied, 'content-range': 'bytes */'+wav.length }),
    item('unsupported_unit', 'GET', { Range: 'items=0-99' }, 200, wav, full),
    item('multipart_ignored', 'GET', { Range: 'bytes=0-9,20-29' }, 200, wav, full),
    item('if_range_ignored', 'GET', { Range: 'bytes=0-9', 'If-Range': '"no-server-validator"' }, 200, wav, full),
    item('unsupported_post', 'POST', {}, 405, empty, { ...denied, allow: 'GET, HEAD' }),
    item('invalid_identity', 'GET', {}, 400, empty, denied, 'http://speech-audio.localhost/not-a-uuid'),
    item('unexpected_query', 'GET', {}, 400, empty, denied, url+'?untrusted=1')
  ];
}
export function judgeResponse(testCase, actual) {
  const checks = [];
  const check = (name, expected, observed) => checks.push({
    name: testCase.name+'.'+name, status: Object.is(expected, observed) ? 'PASS' : 'FAIL', expected, actual: observed ?? null
  });
  check('readable_page_response', true, actual.transport === 'ok');
  if (actual.transport !== 'ok') return checks;
  check('status', testCase.expected.status, actual.status);
  check('body_length', testCase.expected.bodyLength, actual.bodyLength);
  check('body_sha256', testCase.expected.bodySha256, actual.bodySha256);
  check('network_status_matches_page', actual.status, actual.networkStatus);
  const headers = Object.fromEntries(Object.entries(actual.networkHeaders || {}).map(([k,v]) => [k.toLowerCase(), String(v)]));
  for (const [name,value] of Object.entries(testCase.expected.headers)) check('header.'+name, value, headers[name] ?? null);
  return checks;
}
export function counts(checks) {
  return { passed: checks.filter(c=>c.status==='PASS').length, failed: checks.filter(c=>c.status==='FAIL').length };
}
