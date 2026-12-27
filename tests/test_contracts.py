"""Actual JSON Schema tests; deliberately not a surrogate for the Rust engine tests."""
import copy,json,unittest
from pathlib import Path
from jsonschema import Draft202012Validator
ROOT=Path(__file__).resolve().parents[1]
class Contracts(unittest.TestCase):
 def setUp(self):
  self.v=Draft202012Validator(json.loads((ROOT/'schemas/ScriptInput.schema.json').read_text()))
  self.sample={'schema_version':'speech-script/0.1','lines':[{'speaker':'Narrator','text':'Beyond the wall, the island was waking.','scene':'Opening','language':'en-US'}]}
 def rejects(self,obj):self.assertTrue(list(self.v.iter_errors(obj)))
 def test_all_generated_schemas_are_valid(self):
  for p in (ROOT/'schemas').glob('*.json'):Draft202012Validator.check_schema(json.loads(p.read_text()))
 def test_valid_script(self):self.v.validate(self.sample)
 def test_future_version(self):self.sample['schema_version']='speech-script/99';self.rejects(self.sample)
 def test_unknown_top_level_field(self):self.sample['execute']='cmd';self.rejects(self.sample)
 def test_unknown_line_field(self):self.sample['lines'][0]['shell']='bad';self.rejects(self.sample)
 def test_missing_speaker(self):del self.sample['lines'][0]['speaker'];self.rejects(self.sample)
 def test_wrong_line_type(self):self.sample['lines']=['text'];self.rejects(self.sample)
 def test_null_lines(self):self.sample['lines']=None;self.rejects(self.sample)
 def test_oversized_string(self):self.sample['lines'][0]['text']='x'*65537;self.rejects(self.sample)
 def test_source_requires_exact_fields(self):
  self.sample['lines'][0]['source']={'system':'yayay','document_id':'doc','revision':'1','sha256':'a'*64,'line_id':'line'};self.v.validate(self.sample)
  self.sample['lines'][0]['source']['approved']=True;self.rejects(self.sample)
 def test_generated_mutations(self):
  v=Draft202012Validator(json.loads((ROOT/'schemas/Mutation.schema.json').read_text()));v.validate({'op':'rename_project','expected_revision':0,'title':'Harbor'})
 def test_negative_revision_rejected(self):
  v=Draft202012Validator(json.loads((ROOT/'schemas/Mutation.schema.json').read_text()));self.assertTrue(list(v.iter_errors({'op':'rename_project','expected_revision':-1,'title':'Harbor'})))
 def test_unknown_mutation_rejected(self):
  v=Draft202012Validator(json.loads((ROOT/'schemas/Mutation.schema.json').read_text()));self.assertTrue(list(v.iter_errors({'op':'run_shell','expected_revision':0})))
 def test_unknown_mutation_field_rejected(self):
  v=Draft202012Validator(json.loads((ROOT/'schemas/Mutation.schema.json').read_text()));self.assertTrue(list(v.iter_errors({'op':'rename_project','expected_revision':0,'title':'T','force':True})))
 def test_optional_profile_can_be_null(self):
  v=Draft202012Validator(json.loads((ROOT/'schemas/Mutation.schema.json').read_text()));v.validate({'op':'revise_line','expected_revision':1,'line_id':'test','text':'a','prepared_text':'b','language':'en-US','profile_id':None})
 def test_versioned_batch(self):
  v=Draft202012Validator(json.loads((ROOT/'schemas/BatchInput.schema.json').read_text()));v.validate({'schema_version':'speech-batch/0.1','expected_revision':0,'line_ids':['a']});self.assertTrue(list(v.iter_errors({'schema_version':'future','expected_revision':0,'line_ids':[]})))
 def test_line_and_preparation_are_distinct_wire_fields(self):
  d=json.loads((ROOT/'contracts/wire.json').read_text());self.assertIn('prepared_text',d['models']['LineRevision']);self.assertIn('text',d['models']['LineRevision'])
 def test_review_scope_and_selection_separate(self):
  d=json.loads((ROOT/'contracts/wire.json').read_text());self.assertIn('scope',d['models']['Review']);self.assertIn('selected_take_id',d['models']['Line'])
 def test_export_retains_voice_and_source_bindings(self):
  d=json.loads((ROOT/'contracts/wire.json').read_text())['models']['ExportItem']
  for field in ['input_fingerprint','source_text_sha256','effective_text_sha256','voice_profile','voice_binding','source_reference']:self.assertIn(field,d)
 def test_worker_and_models_not_shipped_as_mocks(self):
  self.assertIn('voice->Speak(spoken.c_str(),SPF_ASYNC|SPF_IS_NOT_XML', (ROOT/'crates/speech-sapi-worker/native/sapi.cpp').read_text());self.assertFalse((ROOT/'workers/kokoro').exists())
if __name__=='__main__':unittest.main()
