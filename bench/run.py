import json, subprocess, shutil, tempfile, time, statistics
from pathlib import Path
exe=Path('target/release/agent-rails').absolute()
with tempfile.TemporaryDirectory() as d:
    root=Path(d)
    shutil.copytree('bench/mixed',root,dirs_exist_ok=True)
    assert len(list(root.iterdir()))==50
    def run(*args):
        start=time.perf_counter_ns()
        output=subprocess.check_output([exe,*args,'--json'],cwd=d)
        elapsed=(time.perf_counter_ns()-start)/1e6
        return elapsed,json.loads(output)
    assert len(run('scan')[1]['files'])==50
    def measure(name,args,limit,edit=None):
        samples=[]
        for i in range(21):
            if edit:
                (root/edit).write_text(('struct Card0 { let count: Int }' if edit.endswith('swift') else 'export function card1() { return 1 }')+'\n'*(1+i%2))
            ms,v=run(*args)
            samples.append(ms)
            if name=='outline': assert v['scopes']
            if name=='refs': assert v['matches']
            if args[0]=='check': assert 'diagnostics' in v
        p95=sorted(samples)[19]
        print('%s median %.2f p95 %.2f max %.2f ms'%(name,statistics.median(samples),p95,max(samples)),flush=True)
        assert max(samples)<limit and (limit!=250 or p95<100)
    measure('cold',['scan'],1000)
    measure('native',['check','card0.swift'],250,'card0.swift')
    measure('outline',['outline','card0.swift'],250)
    measure('refs',['refs','Card0'],250)
    (root/'agent-rails.toml').write_text('[linters]\nswiftlint=true\nbiome=true')
    measure('SwiftLint',['check','card0.swift'],500,'card0.swift')
    measure('Biome',['check','card1.js'],500,'card1.js')
