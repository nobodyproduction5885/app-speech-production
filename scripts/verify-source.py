"""Verify this delivery's exact file inventory. No installation or application execution."""
from pathlib import Path
import hashlib,json,sys
ROOT=Path(__file__).resolve().parents[1]
p=ROOT/'SOURCE-MANIFEST.json'
if not p.is_file():raise SystemExit('Source manifest missing. This is not a verified delivery.')
data=json.loads(p.read_text()); failures=[]
for record in data['files']:
    path=ROOT/record['path']
    if not path.is_file() or path.is_symlink():failures.append(record['path']);continue
    if hashlib.sha256(path.read_bytes()).hexdigest()!=record['sha256']:failures.append(record['path'])
if failures:
    print(json.dumps({'status':'FAIL','changed_or_missing':failures}));sys.exit(1)
print(json.dumps({'status':'PASS','files':len(data['files']),'scope':'Delivered listed source identity, not runtime or dependency acceptance.'}))
