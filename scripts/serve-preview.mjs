/** Static read-only preview only. No project API, bridge, writes, network provider or process dispatch. */
import http from 'node:http';import fs from 'node:fs';import path from 'node:path';import {fileURLToPath} from 'node:url';
const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'..','preview');
const port=Number(process.env.SPEECH_PREVIEW_PORT||3148);if(!Number.isInteger(port)||port<1024||port>65535)throw new Error('Invalid explicit preview port');
const mime={'.html':'text/html; charset=utf-8','.js':'text/javascript; charset=utf-8','.css':'text/css; charset=utf-8','.wav':'audio/wav','.json':'application/json'};
const server=http.createServer((req,res)=>{try{
 if(!['GET','HEAD'].includes(req.method||'')){res.writeHead(405);res.end();return;}
 const raw=new URL(req.url||'/',`http://127.0.0.1:${port}`).pathname;const relative=decodeURIComponent(raw==='/'?'index.html':raw.slice(1));
 if(relative.includes('..')||relative.includes('\\')||!/^[-a-zA-Z0-9_./]+$/.test(relative))throw new Error('Rejected path');
 const file=path.join(root,relative);if(!file.startsWith(root+path.sep)||!fs.statSync(file).isFile()||fs.lstatSync(file).isSymbolicLink())throw new Error('Not a preview file');
 const data=fs.readFileSync(file);const headers={'Content-Type':mime[path.extname(file)]||'application/octet-stream','Content-Length':data.length,'Cache-Control':'no-store','X-Content-Type-Options':'nosniff','Content-Security-Policy':"default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; media-src 'self'; img-src 'self' data:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'"};
 res.writeHead(200,headers);res.end(req.method==='HEAD'?undefined:data);
 }catch{res.writeHead(404,{'Content-Type':'text/plain'});res.end('Preview resource not found.');}});
server.on('error',e=>{console.error(`Preview failed: ${e.code||'ERROR'}. No unrelated process was stopped.`);process.exitCode=1;});
server.listen(port,'127.0.0.1',()=>console.log(`READ-ONLY PREVIEW http://127.0.0.1:${port}`));
for(const event of ['SIGINT','SIGTERM'])process.on(event,()=>server.close(()=>process.exit(0)));
