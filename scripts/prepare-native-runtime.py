"""Stage actual built worker/CLI and their identity. Never fabricates binaries or a lockfile."""
from pathlib import Path
import hashlib,json,shutil,os
ROOT=Path(__file__).resolve().parents[1]
if os.name!='nt':raise SystemExit('Windows packaging requires actual Windows binaries; cross-host placeholders are prohibited.')
for f in ['Cargo.lock','src-tauri/Cargo.lock','pnpm-lock.yaml']:
 if not(ROOT/f).is_file():raise SystemExit('Missing genuine dependency lock: '+f)
def digest(p):return hashlib.sha256(p.read_bytes()).hexdigest()
source_files=sorted([*ROOT.glob('crates/**/*.rs'),*ROOT.glob('crates/**/*.cpp'),*ROOT.glob('crates/**/Cargo.toml'),ROOT/'Cargo.toml',ROOT/'Cargo.lock'])
source_hash=hashlib.sha256('\n'.join(str(p.relative_to(ROOT)).replace('\\','/')+':'+digest(p) for p in source_files).encode()).hexdigest()
binaries={name:ROOT/'target/release'/name for name in ['speech-sapi-worker.exe','nw-speech.exe']}
for name,path in binaries.items():
 if not path.is_file() or path.read_bytes()[:2]!=b'MZ':raise SystemExit('Missing actual Windows PE binary: '+name)
out=ROOT/'build/native-runtime';out.mkdir(parents=True,exist_ok=True)
for name,path in binaries.items():
 dest=out/name
 if dest.exists() and digest(dest)!=digest(path):raise SystemExit('Retained staged runtime differs. Move the old build/native-runtime aside deliberately, then retry.')
 if not dest.exists():shutil.copy2(path,dest)
manifest={'schema_version':'speech-native-runtime/0.1','product_version':'0.1.0-alpha.1','source_sha256':source_hash,'worker_sha256':digest(out/'speech-sapi-worker.exe')}
(out/'native-runtime.json').write_text(json.dumps(manifest,indent=2)+'\n')
print(json.dumps({'status':'staged','worker_sha256':manifest['worker_sha256'],'cli_sha256':digest(out/'nw-speech.exe'),'qualification':'NOT_INFERRED'}))
