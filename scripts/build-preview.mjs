/** Build the real UI against a labelled offline React fixture. No product core is substituted. */
import fs from 'node:fs';
import path from 'node:path';
import {createRequire} from 'node:module';
import {fileURLToPath} from 'node:url';
import crypto from 'node:crypto';
const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'..');
const require=createRequire(import.meta.url);
let ts;
try{ts=require('typescript');}catch{
 if(!process.env.SPEECH_TYPESCRIPT_PATH)throw new Error('Install the declared TypeScript toolchain, or explicitly set SPEECH_TYPESCRIPT_PATH to a reviewed compiler for preview-only checks.');
 ts=require(path.resolve(process.env.SPEECH_TYPESCRIPT_PATH));
}
const output=path.join(root,'preview');fs.mkdirSync(output,{recursive:true});
function walk(dir){return fs.readdirSync(dir,{withFileTypes:true}).flatMap(x=>x.isDirectory()?walk(path.join(dir,x.name)):[path.join(dir,x.name)]);}
const diagnostics=[];let modules=0;
// Declaration files (such as vite-env.d.ts) contain no runtime JavaScript.
// TypeScript's transpileModule fails for these; typecheck covers them instead.
for(const file of walk(path.join(root,'src')).filter(f=>/\.tsx?$/.test(f)&&!/\.d\.ts$/.test(f))){
 const relative=path.relative(path.join(root,'src'),file).replace(/\\/g,'/').replace(/\.tsx?$/,'.js');
 const dest=path.join(output,relative);fs.mkdirSync(path.dirname(dest),{recursive:true});
 const result=ts.transpileModule(fs.readFileSync(file,'utf8'),{fileName:file,reportDiagnostics:true,compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.ES2022,jsx:ts.JsxEmit.React,esModuleInterop:true,isolatedModules:true}});
 diagnostics.push(...(result.diagnostics||[]).filter(d=>d.category===ts.DiagnosticCategory.Error));
 const runtime=path.relative(path.dirname(dest),path.join(output,'runtime.js')).replace(/\\/g,'/');const runtimePath=runtime.startsWith('.')?runtime:'./'+runtime;
 let text=result.outputText.replace(/import React,\s*\{([^}]+)\}\s*from ['"]react['"];?/g,(_,members)=>`import {React} from '${runtimePath}';\nconst {${members}} = React;`)
 .replace(/import React from ['"]react['"];?/g,`import {React} from '${runtimePath}';`)
 .replace(/import \{\s*createRoot\s*\} from ['"]react-dom\/client['"];?/g,`import {ReactDOM} from '${runtimePath}';\nconst createRoot = ReactDOM.createRoot;`)
 .replace(/import ['"]\.\/styles\.css['"];?/g,'')
 .replace(/(from\s*['"])(\.[^'"]+)(['"])/g,(_,a,b,c)=>a+(b.endsWith('.js')?b:b+'.js')+c);
 fs.writeFileSync(dest,text);modules++;
}
if(diagnostics.length){throw new Error(ts.formatDiagnosticsWithColorAndContext(diagnostics,{getCurrentDirectory:()=>root,getCanonicalFileName:x=>x,getNewLine:()=>"\n"}));}
fs.copyFileSync(path.join(root,'src/styles.css'),path.join(output,'styles.css'));
fs.copyFileSync(path.join(root,'vendor/runtime-loader.js'),path.join(output,'runtime.js'));
const vendor=JSON.parse(fs.readFileSync(path.join(root,'vendor/PROVENANCE.json'),'utf8'));
for(const file of vendor.files){const bytes=fs.readFileSync(path.join(root,'vendor',file.path));if(crypto.createHash('sha256').update(bytes).digest('hex')!==file.sha256)throw new Error('Preview vendor identity mismatch.');}
const chunks=vendor.files.filter(x=>x.path.endsWith('.js')&&!x.path.includes('runtime-loader')).map(x=>x.path);
fs.mkdirSync(path.join(output,'vendor'),{recursive:true});for(const name of chunks)fs.copyFileSync(path.join(root,'vendor',name),path.join(output,'vendor',name));
fs.writeFileSync(path.join(output,'index.html'),`<!doctype html><html lang="en"><head><meta charset="UTF-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta name="color-scheme" content="dark"><title>Speech Production — read-only preview</title><link rel="stylesheet" href="./styles.css"></head><body><div id="root"></div>${chunks.map(x=>`<script src="./vendor/${x}"></script>`).join('')}<script type="module" src="./main.js"></script></body></html>`);
// A labelled, quiet five-second analytic tone is an audition fixture, NOT speech.
const rate=48000,frames=rate*5,b=Buffer.alloc(44+frames*2);b.write('RIFF');b.writeUInt32LE(b.length-8,4);b.write('WAVEfmt ',8);b.writeUInt32LE(16,16);b.writeUInt16LE(1,20);b.writeUInt16LE(1,22);b.writeUInt32LE(rate,24);b.writeUInt32LE(rate*2,28);b.writeUInt16LE(2,32);b.writeUInt16LE(16,34);b.write('data',36);b.writeUInt32LE(frames*2,40);for(let i=0;i<frames;i++){const env=Math.min(1,i/2400,(frames-i)/2400);b.writeInt16LE(Math.round(Math.sin(i*2*Math.PI*220/rate)*32767*0.04*env),44+i*2);}fs.writeFileSync(path.join(output,'fixture-tone.wav'),b);
const report={status:'PASS',scope:'TS syntax transpilation + unchanged React 18.2.0 read-only fixture; NOT declared production TypeScript typechecking or React19/native acceptance',typescript:ts.version,modules};fs.writeFileSync(path.join(output,'BUILD.json'),JSON.stringify(report,null,2)+'\n');console.log(JSON.stringify(report));
