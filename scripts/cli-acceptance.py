"""Runs the REAL compiled nw-speech CLI against a disposable recording workflow.
No fake backend and no microphone. --sapi adds real synthesis with explicit voice IDs.
"""
import argparse,json,subprocess,hashlib,wave,math,struct,uuid
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--cli',type=Path,required=True);p.add_argument('--out',type=Path,required=True);p.add_argument('--runtime',type=Path);p.add_argument('--sapi',action='store_true');p.add_argument('--voice-a');p.add_argument('--voice-b');a=p.parse_args()
if not a.cli.is_absolute() or not a.cli.is_file():raise SystemExit('An actual absolute compiled CLI path is required.')
if a.out.exists():raise SystemExit('Evidence directory must not already exist.')
a.out.mkdir(parents=True);project=a.out/'project';steps=[]
def cli(*args,expect=0,project_arg=True):
 cmd=[str(a.cli)]
 if a.runtime:cmd+=['--runtime-dir',str(a.runtime)]
 if project_arg:cmd+=['--project',str(project)]
 run=subprocess.run(cmd+list(map(str,args)),text=True,capture_output=True,timeout=620)
 (a.out/f'call-{len(steps)+1:03}.json').write_text(json.dumps({'args':list(map(str,args)),'exit':run.returncode,'stdout':run.stdout,'stderr':run.stderr},indent=2))
 if run.returncode!=expect:raise RuntimeError(f'CLI stage failed, expected {expect}, got {run.returncode}. Retain evidence.')
 data=json.loads(run.stdout);steps.append({'operation':str(args[0]),'status':'PASS'})
 return data.get('result',data)
def apply(obj):
 file=a.out/f'input-{len(steps):03}.json';file.write_text(json.dumps(obj));return cli('apply','--input',file)
state=cli('project','create','--path',project,'--title','Synthetic acceptance scene','--language','en-US',project_arg=False)
state=apply({'op':'add_lines','expected_revision':state['project']['revision'],'script':{'schema_version':'speech-script/0.1','lines':[{'speaker':'Elara','text':'Keep your lantern low.','scene':'Harbor','language':'en-US'},{'speaker':'Rowan','text':'We take the eastern road.','scene':'Harbor','language':'en-US'},{'speaker':'Narrator','text':'The island was beginning to wake.','scene':'Harbor','language':'en-US'}]}})
recording=a.out/'explicit-test-tone.wav'
with wave.open(str(recording),'wb') as w:
 w.setnchannels(1);w.setsampwidth(2);w.setframerate(48000);w.writeframes(b''.join(struct.pack('<h',round(math.sin(i*math.tau*220/48000)*1200)) for i in range(24000)))
for line in list(state['lines']):
 take=cli('take','import','--line',line['id'],'--input',recording,'--note','Synthetic tone for mechanics, not speech or a listening assertion.','--expected-revision',state['project']['revision'])
 state=cli('project','inspect');state=apply({'op':'select_take','expected_revision':state['project']['revision'],'take_id':take['id']})
export=a.out/'review-export';cli('export','write','--out',export,'--mode','review','--expected-revision',state['project']['revision']);cli('verify','--input',export,project_arg=False)
backup=a.out/'backup';cli('project','backup','--out',backup);cli('verify','--input',backup,project_arg=False)
restored=a.out/'restored';cli('project','restore','--input',backup,'--out',restored,project_arg=False)
state=cli('project','inspect');assert len(state['takes'])==3
if a.sapi:
 if not a.voice_a or not a.voice_b or a.voice_a==a.voice_b:raise SystemExit('Real SAPI acceptance requires two explicitly selected distinct --voice-a/--voice-b keys from voices list. No auto-substitution.')
 voices=cli('voices','list',project_arg=False)
 for i,key in enumerate([a.voice_a,a.voice_b,a.voice_a]):
  voice=next(v for v in voices if v['key']==key)
  state=apply({'op':'add_profile','expected_revision':state['project']['revision'],'name':f'Acceptance voice {i+1}','voice_key':key,'voice_label':voice['label'],'language':voice['language'],'rate':0,'volume':100})
  line=state['lines'][i];rev=next(v for v in state['line_revisions'] if v['id']==line['current_revision_id'])
  state=apply({'op':'revise_line','expected_revision':state['project']['revision'],'line_id':line['id'],'text':rev['text'],'prepared_text':rev['text'],'language':voice['language'],'profile_id':state['profiles'][-1]['id']})
  plan=a.out/f'job-{i}.json';cli('job','plan','--line',line['id'],'--out',plan);cli('job','run','--input',plan);state=cli('project','inspect')
 assert sum(t['origin']=='generated' for t in state['takes'])==3
report={'status':'PASS','checks':len(steps),'steps':steps,'sapi':a.sapi,'human_listening':'NOT_RUN','consumer_application':'NOT_RUN','scope':'Real CLI mechanics; test tone is not speech. Real SAPI file generation only when --sapi explicitly enabled.'};(a.out/'RESULT.json').write_text(json.dumps(report,indent=2));print(json.dumps(report))
