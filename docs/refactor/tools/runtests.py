"""runtests.py <repo> <cargo-json> <outdir> [jobs]: run every test binary, record each test's outcome."""
import json,os,re,subprocess,sys,time,collections
from concurrent.futures import ThreadPoolExecutor
repo,js,out=sys.argv[1:4]; jobs=int(sys.argv[4]) if len(sys.argv)>4 else 2
threads=str(max(1,int(os.environ.get('RUST_TEST_THREADS','4'))//jobs))  # quiet.py sets the total
os.makedirs(out,exist_ok=True); bins={}
for l in open(js):
    try: m=json.loads(l)
    except: continue
    if m.get('reason')=='compiler-artifact' and m.get('executable') and m['profile']['test']:
        d=os.path.dirname(m['manifest_path']); k=os.path.relpath(d,repo)+'::'+m['target']['kind'][0]+'::'+m['target']['name']; bins[k]=(m['executable'],d)
def run(kv):
    k,(exe,d)=kv; t=time.time(); log=out+'/'+re.sub(r'[/:]+','_',k)+'.log'
    env=dict(os.environ,CARGO_MANIFEST_DIR=d,RUST_BACKTRACE='0',CARGO=os.path.expanduser('~/.cargo/bin/cargo'))
    env['PATH']=os.path.dirname(os.path.dirname(exe))+':'+env['PATH']
    with open(log,'w') as f:
        try: rc=subprocess.run([exe,'--test-threads',threads],cwd=d,env=env,stdout=f,stderr=subprocess.STDOUT,stdin=subprocess.DEVNULL,timeout=1500).returncode
        except subprocess.TimeoutExpired: rc='timeout'
    s=open(log,errors='replace').read(); r={}
    for m in re.finditer(r'^test (.+?)(?: - should panic)? \.\.\. (?:.*?)(ok|FAILED|ignored)\b',s,re.M): r[m.group(1)]=m.group(2)
    f=re.search(r'\nfailures:\n((?:    \S.*\n)+)\ntest result',s)
    if f:
        for x in f.group(1).split('\n'):
            if x.strip(): r[x.strip()]='FAILED'
    sm=re.search(r'test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored',s)
    return k,dict(rc=rc,secs=round(time.time()-t,1),tests=r,sum=[int(x) for x in sm.groups()] if sm else None)
res={}
with ThreadPoolExecutor(jobs) as ex:
    for k,v in ex.map(run,sorted(bins.items(),key=lambda kv:-os.path.getsize(kv[1][0]))): res[k]=v; json.dump(res,open(out+'/results.json','w'))
c=[sum((v['sum'] or [0,0,0])[i] for v in res.values()) for i in range(3)]
with open(out+'/summary.txt','w') as f:
    print('binaries',len(res),'passed',c[0],'failed',c[1],'ignored',c[2],file=f)
    for k,v in res.items():
        if v['rc']!=0: print('RC',v['rc'],k,v['sum'],[t for t,o in v['tests'].items() if o=='FAILED'],file=f)
    print('slowest',sorted(((v['secs'],k) for k,v in res.items()),reverse=True)[:8],file=f)
