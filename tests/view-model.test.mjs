// These tests execute the transpiled presentation helper, not native project logic.
import test from 'node:test';import assert from 'node:assert/strict';
import {fixture} from '../preview/preview-fixture.js';
import {counts,revisionOf,hasReview,currentTake,duration} from '../preview/view-model.js';
test('readonly fixture is explicitly labelled',()=>assert.ok(fixture.takes.every(t=>t.source_note.includes('not speech'))));
test('line lookup resolves current revision',()=>assert.equal(revisionOf(fixture,fixture.lines[0].id).text,fixture.line_revisions[0].text));
test('selected and review-ready are different',()=>assert.deepEqual(counts(fixture),{lines:3,takes:3,selected:1,ready:0}));
test('imported historical approval is not trusted local approval',()=>assert.equal(hasReview(fixture,fixture.takes[1],'listening'),false));
test('matching revision is current presentation',()=>assert.equal(currentTake(fixture,fixture.takes[0]),true));
test('changed line is historical presentation',()=>{const t=structuredClone(fixture.takes[0]);t.line_revision_id='old';assert.equal(currentTake(fixture,t),false);});
test('duration rendering',()=>assert.equal(duration(65.1),'1:05.1'));
test('missing line does not synthesize a replacement',()=>assert.equal(revisionOf(fixture,'unknown'),undefined));
