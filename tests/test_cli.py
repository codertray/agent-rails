import unittest, subprocess, json, tempfile, os, shutil, time
from pathlib import Path
exe = Path(os.environ.get('RAILS','target/debug/agent-rails')).absolute()
class CLI(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
    def cli(self,*args,status=0,env=None):
        p=subprocess.run([exe,*args,'--json'],cwd=self.root,capture_output=True,text=True,env=env,timeout=15)
        self.assertEqual(p.returncode,status,p.stdout+p.stderr)
        self.assertNotIn('SECRET_SENTINEL',p.stdout+p.stderr)
        return json.loads(p.stdout)
    def test_grammar(self):
        shutil.copytree('tests/grammar',self.root,dirs_exist_ok=True)
        files=self.cli('scan')['files']
        self.assertEqual([(x['language'],x['errors']) for x in files],[(s,0) for s in 'swift javascript typescript typescript html go rust'.split()])
        self.assertTrue(all(x['nodes']>2 for x in files))
    def put(self,path,s):
        (self.root/path).write_text(s)
    def test_index(self):
        self.put('a.js','export function work() {\n if(true){ return 1 }\n}\n')
        self.put('b.js',"import {work} from './a'\nwork()")
        self.put('c.js','function work() {}')
        self.put('Cargo.toml','')
        out=self.cli('outline','a.js','--line','2')
        self.assertEqual(out['inside'],['work'])
        self.assertEqual(out['scopes'][0]['lines'],3)
        self.assertEqual(out['scopes'][0]['children'][0]['kind'],'block')
        self.assertTrue((self.root/'.agent-rails/cache').exists())
        scan=self.cli('scan')
        self.assertEqual(scan['languages'],['javascript','rust'])
        self.assertEqual(scan['dependents']['a.js'],['b.js'])
        refs=self.cli('refs','work')
        self.assertEqual([x['file'] for x in refs['candidates']],['a.js','c.js'])
        self.assertTrue(any(x['line']==2 and x['file']=='b.js' for x in refs['matches']))
        self.put('a.js','export function rest() {}')
        warm=self.cli('scan')
        self.assertEqual(len(self.cli('refs','work')['candidates']),1)
        shutil.rmtree(self.root/'.agent-rails')
        self.assertEqual(warm,self.cli('scan'))
        self.cli('outline','a.js','--line','8',status=2)
    def test_init(self):
        self.assertTrue(self.cli('init','--lang','swift','demo')['created'])
        d=self.root/'demo'
        self.assertEqual(sorted(p.name for p in d.iterdir()),['.swiftlint.yml','agent-rails.toml'])
        self.put('demo/.swiftlint.yml','custom')
        self.assertIn('.swiftlint.yml',self.cli('init','--lang','swift','demo')['conflicts'])
        self.assertEqual((d/'.swiftlint.yml').read_text(),'custom')
    def test_rules(self):
        self.put('x.js','const ééééééééééééééé = 1;\nfunction LongCheckerHandler() {}\nobj.veryLongExternalMethodNeverCounted()')
        self.put('agent-rails.toml','[rules.max_file_lines]\nmax_lines=2\n[javascript.max_identifier_length]\nmax_length=15')
        ds=self.cli('check')['diagnostics']
        self.assertEqual(sorted(x['rule_id'] for x in ds),['banned_slop_suffixes','max_file_lines','max_identifier_length'])
        for x in self.cli('check','--profile','strict',status=1)['diagnostics']:
            self.assertEqual((x['original_severity'],x['severity'],x['promoted']),('warning','error',True))
            self.assertTrue({'file','line','column','end_line','end_column','source','lane','message'}<=set(x))
        for bad in ['[rules.typo]','[rules.max_identifier_length]\nmax_length=14','[rules.max_file_lines]\nmax_lines=0']:
            self.put('agent-rails.toml',bad)
            self.cli('check',status=2)
    def test_xcode(self):
        self.put('project.xcproj','{"last-upgrade":"1500"}')
        self.put('project.pbxproj','{ LastUpgradeCheck = 1500; DEAD_CODE_STRIPPING = NO; GCC_WARN_UNUSED_VARIABLE = NO; }')
        ds=self.cli('check')['diagnostics']
        self.assertEqual(len(ds),4)
        self.assertEqual(set(x['rule_id'] for x in ds),{'xcode_settings'})
    def tool(self,name,version,script):
        p=self.root/name
        p.write_text('#!/bin/sh\nif [ "$1" = "--version" ]; then echo "'+version+'"; exit 0; fi\n'+script)
        p.chmod(0o755)
        return dict(os.environ,PATH=str(self.root)+':/usr/bin:/bin')
    def test_live_protocol(self):
        for tool,ext,version,args,result in [
            ('swiftlint','swift','0.65.1','lint --reporter json x.swift',[dict(line=1,character=2,rule_id='style',severity='Warning',reason='SECRET_SENTINEL')]),
            ('biome','tsx','2.6.11','lint --reporter=json --max-diagnostics=none x.tsx',dict(diagnostics=[dict(category='lint/test',severity='warning',location=dict(span=[1,2]),description='SECRET_SENTINEL')]))]:
            self.put('x.'+ext,'let SECRET_SENTINEL = 2')
            self.put('agent-rails.toml','[linters]\n'+tool+'=true')
            env=self.tool(tool,version,'[ "$*" = "'+args+'" ] || exit 42\necho \''+json.dumps(result)+'\'')
            d=self.cli('check',env=env)['diagnostics'][0]
            self.assertEqual((d['source'],d['column'],d['severity']),(tool,2,'warning'))
            self.tool(tool,version,'echo invalid')
            self.cli('check',env=env,status=2)
            self.tool(tool,version,"echo '[]'; exit 42")
            self.cli('check',env=env,status=2)
    def test_contracts(self):
        for tool,payload in [
            ('markuplint',[dict(filePath='x.html',line=3,col=2,severity='error',ruleId='attr',message='SECRET_SENTINEL')]),
            ('golangci-lint',dict(Issues=[dict(FromLinter='staticcheck',Pos=dict(Filename='x.go',Line=3,Column=2),Text='SECRET_SENTINEL')])),
            ('go-vet',{'pkg':{'printf':[dict(posn='x.go:3:2',message='SECRET_SENTINEL')]}}),
            ('clippy',dict(reason='compiler-message',message=dict(level='error',rendered='SECRET_SENTINEL',spans=[dict(is_primary=True,file_name='x.rs',line_start=3,column_start=2,line_end=3,column_end=5)])))]:
            self.put('report',('{"reason":"build-finished"}\n' if tool=='clippy' else '')+json.dumps(payload))
            d=self.cli('import',tool,'report',status=1)['diagnostics'][0]
            self.assertEqual((d['line'],d['column'],d['source']),(3,2,tool))
        self.put('agent-rails.toml','[linters]\nxcodebuild=true')
        self.cli('check','--lane','deep',status=2)
    def test_watch(self):
        import select
        self.put('agent-rails.toml','trust=true\n[linters]\nswiftc=true')
        self.put('x.swift','let a = 0')
        env=self.tool('swiftc','Swift version 6','sleep 1; echo "x.swift:1:1: warning: SECRET_SENTINEL" >&2')
        p=subprocess.Popen([exe,'watch','--json','--deep'],cwd=self.root,env=env,stdout=subprocess.PIPE)
        try:
            def event():
                self.assertTrue(select.select([p.stdout],[],[],5)[0])
                line=p.stdout.readline()
                self.assertNotIn(b'SECRET_SENTINEL',line)
                return json.loads(line)
            self.assertEqual(event()['event'],'ready')
            for i in range(10):
                self.put('tmp','let a = '+str(i))
                (self.root/'tmp').replace(self.root/'x.swift')
                time.sleep(.004)
            for rev in range(1,4):
                e=event()
                self.assertEqual((e['lane'],e['revision'],e['status']),('fast',rev,0))
                if rev<3:
                    time.sleep(.1)
                    self.put('x.swift','let b = '+str(rev))
            e=event()
            self.assertEqual((e['lane'],e['revision'],e['status']),('deep',3,0))
            self.assertEqual(e['diagnostics'][0]['source'],'swiftc')
        finally:
            p.terminate()
            p.wait(timeout=3)
            p.stdout.close()
    def test_chain(self):
        self.put('View.swift','struct ContentView: View {\n var body: some View {\n  Text("SECRET_SENTINEL")\n    .bold()\n    .padding()\n }\n}\n')
        v=self.cli('outline','View.swift','--line','5')
        self.assertEqual(v['text'],'Line 5 of 7. Inside ContentView, body. Connected to Text on line 3.')
        human=subprocess.check_output([exe,'outline','View.swift','--line','5'],cwd=self.root,text=True)
        self.assertTrue(human.startswith(v['text']))
        self.assertNotIn('SECRET_SENTINEL',human)
    def test_navbar(self):
        self.put('home.html','<nav class="top">Menu</nav>')
        self.put('other.html','<div id="navbar2"></div>')
        self.put('a.js','const navbarItem = 0')
        self.put('b.js','// navbar\ndocument.querySelector(".navbar")')
        def matches():
            return [(x['file'],x['line']) for x in self.cli('refs','navbar','--mode','term')['matches']]
        self.assertEqual(matches(),[('b.js',2)])
        self.put('b.js','document.querySelector(".top")')
        self.assertEqual(matches(),[])
        self.put('home.html','<nav class="top navbar">Menu</nav>')
        self.assertEqual(matches(),[('home.html',1)])
    def test_missing(self):
        self.put('agent-rails.toml','[linters]\nbiome=true')
        self.put('x.js','let foo = 1')
        self.assertIn('biome',self.cli('check',env={'PATH':''},status=2)['error'])
    def test_reproducible(self):
        self.put('a.js','export const VeryLongCheckerHandler = "SECRET_SENTINEL";')
        self.put('b.ts','export interface OtherManagerHelper {}')
        self.put('agent-rails.toml','profile="strict"')
        for args in [('scan',),('check','--lane','all'),('outline','a.js'),('refs','VeryLongCheckerHandler')]:
            outputs=[]
            for threads in (1,4,2):
                if threads==1 and (self.root/'.agent-rails').exists():
                    shutil.rmtree(self.root/'.agent-rails')
                p=subprocess.run([exe,*args,'--json'],cwd=self.root,env=dict(os.environ,RAYON_NUM_THREADS=str(threads)),capture_output=True)
                self.assertEqual(p.returncode,int(args[0]=='check'))
                self.assertNotIn(b'SECRET_SENTINEL',p.stdout+p.stderr)
                outputs.append(p.stdout)
            self.assertEqual(len(set(outputs)),1)
        self.assertIn('VeryLongCheckerHandler',self.cli('scan')['files'][0]['exports'])
    def test_relative_dependency(self):
        (self.root/'src').mkdir()
        self.put('lib.js','export const item = 1')
        self.put('src/main.js',"import {item} from '../lib.js'")
        self.assertEqual(self.cli('scan')['dependents'],{'lib.js':['src/main.js']})
    def test_human_and_presets(self):
        self.put('main.go','package main\nfunc main(){\n longIdentifierNameManagerHelper := 0\n}\n')
        self.put('agent-rails.toml','[go.max_identifier_length]\nenabled=false')
        self.assertEqual([x['rule_id'] for x in self.cli('check')['diagnostics']],['banned_slop_suffixes'])
        human=subprocess.check_output([exe,'check'],cwd=self.root,text=True)
        self.assertIn('main.go:3:2',human)
        self.put('agent-rails.toml','profile="invalid"')
        self.cli('scan',status=2)
    def test_vet_stderr(self):
        self.put('stdout','')
        self.put('stderr','# example\n{"example":{"printf":[{"posn":"util.go:5:7","message":"SECRET_SENTINEL"}]}}')
        d=self.cli('import','go-vet','stdout','--stderr','stderr',status=1)['diagnostics'][0]
        self.assertEqual((d['file'],d['line']),('util.go',5))
    def test_watch_changes_only(self):
        import select
        self.put('one.js','export const a = 1')
        self.put('two.js','export const b = 2')
        self.put('agent-rails.toml','[linters]\nbiome=true')
        env=self.tool('biome','2.6.11','echo "$4" >> calls; echo \'{"diagnostics":[]}\'')
        p=subprocess.Popen([exe,'watch','--json'],cwd=self.root,env=env,stdout=subprocess.PIPE)
        try:
            self.assertTrue(select.select([p.stdout],[],[],5)[0])
            self.assertEqual(json.loads(p.stdout.readline())['event'],'ready')
            self.put('one.js','export const a = 3')
            self.assertTrue(select.select([p.stdout],[],[],5)[0])
            self.assertEqual(json.loads(p.stdout.readline())['status'],0)
            self.assertEqual((self.root/'calls').read_text().splitlines(),['one.js'])
        finally:
            p.terminate()
            p.wait(timeout=3)
            p.stdout.close()
    def test_rust_modules(self):
        self.put('lib.rs','mod model;\npub use model::Person;')
        self.put('model.rs','pub struct Person { pub name: String }')
        self.assertEqual(self.cli('scan')['dependents'],{'model.rs':['lib.rs']})
        self.assertEqual(len(self.cli('refs','Person')['candidates']),1)
    def test_contract_commands(self):
        for name,cmd,sample in [
            ('golangci-lint','golangci-lint run --output.json.path=stdout ./...','{"Issues":[]}'),
            ('go-vet','go vet -json ./...','{}'),
            ('clippy','cargo clippy --quiet --message-format=json -- --no-deps','{"reason":"build-finished"}')]:
            self.put('data',sample)
            self.assertEqual(self.cli('import',name,'data')['command'],cmd.split())
    def test_legacy_settings(self):
        names='STRING_CATALOG_GENERATE_SYMBOLS LOCALIZATION_PREFERS_STRING_CATALOGS ENABLE_USER_SCRIPT_SANDBOXING ASSETCATALOG_COMPILER_GENERATE_SWIFT_ASSET_SYMBOL_EXTENSIONS DEAD_CODE_STRIPPING CLANG_WARN_BOOL_CONVERSION GCC_WARN_64_TO_32_BIT_CONVERSION'.split()
        self.put('project.pbxproj','{ /* DEAD_CODE_STRIPPING = NO; */\n'+'\n'.join(k+' = "NO";' for k in names)+'\n}')
        self.assertEqual([d['line'] for d in self.cli('check')['diagnostics']],list(range(2,9)))
    def test_clean_repository(self):
        p=subprocess.run([exe,'check','.','--lane','all','--json'],text=True,capture_output=True)
        self.assertEqual(p.returncode,0)
        self.assertEqual(json.loads(p.stdout)['diagnostics'],[])
    def test_dependency_churn(self):
        (self.root/'components').mkdir()
        self.put('components/index.ts','export const Button = 1')
        self.put('page.ts',"import { Button } from './components'")
        self.assertEqual(self.cli('scan')['dependents'],{'components/index.ts':['page.ts']})
        self.put('page.ts',"import { link } from './other'")
        self.assertEqual(self.cli('scan')['dependents'],{})
        self.put('other.ts','export const link=1')
        self.assertEqual(self.cli('scan')['dependents'],{'other.ts':['page.ts']})
        (self.root/'other.ts').unlink()
        self.assertEqual(self.cli('scan')['dependents'],{})
    def test_compiler_package_error(self):
        self.put('x.swift','import Foundation')
        self.put('agent-rails.toml','trust=true\n[linters]\nswiftc=true')
        env=self.tool('swiftc','Swift version 6','echo "error: missing module SECRET_SENTINEL" >&2; exit 1')
        d=self.cli('check','--lane','deep',status=1,env=env)['diagnostics'][0]
        self.assertIsNone(d['line'])
        self.assertEqual(d['severity'],'error')
    def test_xcode_build_selection(self):
        schemes=self.root/'Demo.xcodeproj/xcshareddata/xcschemes'
        schemes.mkdir(parents=True)
        (schemes/'Demo.xcscheme').touch()
        env=self.tool('xcodebuild','Xcode 27.3','if [ "$1" = "-version" ]; then echo Xcode; exit 0; fi\nprintf "%s\\n" "$@" > invoked')
        config='trust=true\n[linters]\nxcodebuild=true\n'
        self.put('agent-rails.toml',config)
        self.assertEqual(self.cli('check','--lane','deep',env=env)['diagnostics'],[])
        args=self.root/'invoked'
        self.assertEqual(args.read_text().splitlines(),['-project','Demo.xcodeproj','-scheme','Demo','-configuration','Debug','build'])
        self.put('agent-rails.toml',config+'[xcodebuild]\nscheme="Demo Mac"\nconfiguration="Release"\ndestination="platform=macOS,variant=Mac Catalyst"')
        self.assertEqual(self.cli('check','--lane','all',env=env)['diagnostics'],[])
        self.assertEqual(args.read_text().splitlines(),['-project','Demo.xcodeproj','-scheme','Demo Mac','-configuration','Release','-destination','platform=macOS,variant=Mac Catalyst','build'])
        self.put('agent-rails.toml',config+'[xcodebuild]\nscheme=""')
        self.cli('check','--lane','deep',env=env,status=2)
    def test_generated_directories(self):
        self.put('agent-rails.toml','profile="strict"')
        for folder in ['dist','packages/app/dist','node_modules','build','target','.build','DerivedData','.astro','.next','coverage']:
            (self.root/folder).mkdir(parents=True)
            self.put(folder+'/copy.js','function CopyManagerHelper() {}')
        self.put('dist.js','function source() {}')
        self.assertEqual([f['file'] for f in self.cli('scan')['files']],['dist.js'])
        self.assertEqual(self.cli('check')['diagnostics'],[])
        self.assertEqual(self.cli('refs','CopyManagerHelper')['matches'],[])
        self.assertEqual(self.cli('check','dist/copy.js',status=1)['diagnostics'][0]['file'],'dist/copy.js')
        self.assertEqual(self.cli('outline','dist/copy.js')['lines'],1)
        self.assertEqual(self.cli('refs','CopyManagerHelper')['matches'],[])
    def test_generated_watch(self):
        import select
        (self.root/'dist').mkdir()
        p=subprocess.Popen([exe,'watch','--json'],cwd=self.root,stdout=subprocess.PIPE)
        try:
            self.assertTrue(select.select([p.stdout],[],[],5)[0])
            self.assertEqual(json.loads(p.stdout.readline())['event'],'ready')
            self.put('dist/out.js','const x = 1')
            self.assertFalse(select.select([p.stdout],[],[],.65)[0])
            self.put('app.js','const x = 2')
            self.assertTrue(select.select([p.stdout],[],[],5)[0])
            self.assertEqual(json.loads(p.stdout.readline())['revision'],1)
        finally:
            p.terminate()
            p.wait(timeout=3)
            p.stdout.close()
    def test_long_test_functions(self):
        self.put('agent-rails.toml','profile="strict"\n[rules.max_identifier_length]\nmax_length=15')
        fixtures={
            'suite.swift':'func testLongDescriptiveScenario() {}\n@Test("SECRET_SENTINEL")\nfunc verifiesLongScenario() {}\nfunc _testLongDescriptiveScenario() {}',
            'suite.rs':'#[tokio::test]\nasync fn verifies_long_scenario() {}\n#[test]\nfn another_long_scenario() {}\nfn long_scenario_test() {}',
            'suite_test.go':'package sample\nfunc TestLongScenarioWorks(t *testing.T) {}',
            'suite.js':'function test_long_scenario_works() {}\nconst testLongScenarioWorks = () => {}',
            'suite.ts':'class Suite {\n@test\n verifiesLongScenario() {}\n}'}
        for path,body in fixtures.items():
            self.put(path,body)
        for run in range(2):
            self.assertEqual(self.cli('check')['diagnostics'],[])
        self.assertEqual(len(self.cli('refs','verifiesLongScenario')['candidates']),2)
    def test_long_non_test_declarations(self):
        self.put('agent-rails.toml','[rules.max_identifier_length]\nmax_length=15')
        self.put('Tests.swift','// @Test\nfunc testingProductionEngine() {}\nlet testLongVariableName = 1\nfunc longHelperFunction() {}\nfunc testLongManagerHelper() {}')
        self.put('suite.rs','#[test]\nfn ok() {}\nfn ordinary_long_function() {}')
        ds=self.cli('check')['diagnostics']
        self.assertEqual([(d['file'],d['line']) for d in ds if d['rule_id']=='max_identifier_length'],[('Tests.swift',2),('Tests.swift',3),('Tests.swift',4),('suite.rs',3)])
        self.assertEqual([d['line'] for d in ds if d['rule_id']=='banned_slop_suffixes'],[5])
    def test_swift_framework_names(self):
        self.put('agent-rails.toml','profile="strict"')
        self.put('App.swift','''class App: NSObject, NSApplicationDelegate {
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
    override func inheritedMethodWithAnExtremelyLongRequiredName() {}
    @objc func customDelegateWithAnExtremelyLongRequiredName(_ sender: Any) {}
    func ordinaryApplicationMethodWithAnExtremelyLongName() {}
    func applicationShouldTerminateAfterLastWindowClosedLater() {}
}
class Plain {
    @objc func ordinaryExposedMethodWithAnExtremelyLongName() {}
    // override
    func anotherOrdinaryMethodWithAnExtremelyLongName() {}
}
''')
        for _ in range(2):
            ds=self.cli('check',status=1)['diagnostics']
            self.assertEqual([d['line'] for d in ds],[5,6,9,11])
            self.assertTrue(all(d['promoted'] and d['rule_id']=='max_identifier_length' for d in ds))
        self.put('App.swift','func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }')
        self.assertEqual(self.cli('check')['diagnostics'],[])
    def test_other_delegate_names(self):
        self.put('agent-rails.toml','profile="strict"\n[swift.max_identifier_length]\nmax_length=15')
        self.put('App.swift','class App {\n func applicationDidReceiveMemoryWarning(_ sender: UIApplication) {}\n func webViewWebContentProcessDidTerminate(_ view: WKWebView) {}\n}')
        self.assertEqual(self.cli('check')['diagnostics'],[])
    def test_unsupported(self):
        (self.root/'pages').mkdir()
        (self.root/'dist').mkdir()
        self.put('pages/home.astro','SECRET_SENTINEL')
        self.put('about.mdx','SECRET_SENTINEL')
        self.put('dist/skip.mdx','SECRET_SENTINEL')
        self.put('code.js','const x = 1')
        expected=[{'extension':'.mdx','path':'about.mdx'},{'extension':'.astro','path':'pages/home.astro'}]
        for _ in range(2):
            self.assertEqual(self.cli('scan')['unsupported'],expected)
        (self.root/'about.mdx').unlink()
        self.assertEqual(self.cli('scan')['unsupported'],expected[1:])
    def test_objc_protocol_delegate(self):
        self.put('agent-rails.toml','profile="strict"')
        self.put('Delegate.swift','''@objc protocol DownloadDelegate {
    func downloadSessionDidFinishProcessingAllPendingItems(_ session: Any)
}
extension Controller: DownloadDelegate {
    @objc func downloadSessionDidFinishProcessingAllPendingItems(_ session: Any) {}
}
''')
        self.assertEqual(self.cli('check')['diagnostics'],[])
