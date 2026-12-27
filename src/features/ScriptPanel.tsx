import React,{useEffect,useState} from 'react';
import type {ProjectState,Line} from '../generated/wire';
import {isNative,studio} from '../bridge';
import {revisionOf,speakerOf} from '../view-model';
import {Icon} from '../components/Icon';
export function ScriptPanel({state,line,busy,onState,onGenerate,onImport,onVoices,act}:{state:ProjectState;line?:Line;busy:boolean;onState:(s:ProjectState)=>void;onGenerate:()=>void;onImport:()=>void;onVoices:()=>void;act:(f:()=>Promise<void>)=>void}){
 const revision=line?revisionOf(state,line.id):undefined;
 const [text,setText]=useState('');const [prepared,setPrepared]=useState('');const [profile,setProfile]=useState('');const [language,setLanguage]=useState('en-US');const [showPreparation,setShowPreparation]=useState(false);
 useEffect(()=>{setText(revision?.text||'');setPrepared(revision?.prepared_text||'');setProfile(revision?.profile_id||'');setLanguage(revision?.language||'en-US');},[revision?.id]);
 if(!line||!revision)return <div className="empty-inner"><Icon name="script" size={36}/><h2>Your script starts here</h2><p>Add a spoken line or import a speech-script/0.1 JSON file.</p></div>;
 const changed=text!==revision.text||prepared!==revision.prepared_text||profile!==(revision.profile_id||'')||language!==revision.language;
 return <section className="script-editor"><div className="section-heading"><div><span className="small-label">Line {String(line.position+1).padStart(2,'0')} · {line.scene}</span><h2>{speakerOf(state,line.speaker_id)}</h2></div><span className="status-tag">{revision.source?'Imported source':'Standalone script'}</span></div>
 <label className="field-label" htmlFor="spoken-text">Original spoken text</label><textarea id="spoken-text" className="script-text" value={text} readOnly={!isNative} maxLength={4000} onChange={e=>{setText(e.target.value);if(prepared===text)setPrepared(e.target.value);}}/>
 <div className="editor-meta"><span>{text.length} characters</span><span>{changed?'Unsaved draft — generation uses the last saved revision':isNative?'Revision saved in project':'Read-only example, not a saved project'}</span></div>
 <div className="voice-strip"><div className="voice-avatar"><Icon name="voices" size={25}/></div><label>Voice profile<select aria-label="Line voice profile" disabled={!isNative||busy} value={profile} onChange={e=>setProfile(e.target.value)}><option value="">Choose a voice profile</option>{state.profiles.map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</select></label><button className="text-button" onClick={onVoices}>Manage voices<Icon name="arrow" size={16}/></button></div>
 <button className="disclosure" onClick={()=>setShowPreparation(v=>!v)} aria-expanded={showPreparation}><Icon name="chevron" size={13}/>{showPreparation?'Hide':'Show'} pronunciation preparation</button>
 {showPreparation&&<div className="preparation"><label className="field-label" htmlFor="prepared-text">Effective synthesis text</label><textarea id="prepared-text" value={prepared} maxLength={4000} readOnly={!isNative} onChange={e=>setPrepared(e.target.value)}/><label className="field-label">Language tag<input value={language} readOnly={!isNative} maxLength={35} onChange={e=>setLanguage(e.target.value)}/></label><p className="hint">Original wording stays intact. Changes create a new revision and clear the current selection.</p></div>}
 <div className="action-row"><button className="button secondary" disabled={!isNative||busy||!changed||!text.trim()||!prepared.trim()} onClick={()=>act(async()=>onState(await studio.apply({op:'revise_line',expected_revision:state.project.revision,line_id:line.id,text,prepared_text:prepared,language,profile_id:profile||null})))}>Save revision</button><button className="button secondary" disabled={!isNative||busy} onClick={onImport}><Icon name="folder"/>Import take</button><button className="button primary" disabled={!isNative||busy||changed||!revision.profile_id} onClick={onGenerate}><Icon name="wave"/>Generate take</button></div>
 {!isNative&&<div className="notice"><Icon name="info"/><span>This browser preview does not generate or save audio. Native project controls become available in the Windows build.</span></div>}
 {isNative&&!state.profiles.length&&<p className="hint">Add an installed voice in Manage voices, then assign it to this line.</p>}
 </section>;
}
