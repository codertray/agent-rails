"""CLI fixtures for the project review rules."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

CLI = Path(os.environ.get("RAILS", "target/debug/agent-rails")).absolute()


class Review(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name) / "project"
        self.root.mkdir()

    def write(self, files):
        for name, text in files.items():
            p = self.root / name
            p.parent.mkdir(parents=True, exist_ok=True)
            if text is None:
                p.unlink()
            else:
                p.write_text(text)

    def git(self, *args):
        subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=test@localhost",
                        *args], cwd=self.root, check=True, capture_output=True)

    def baseline(self, files):
        self.write(files)
        self.git("init", "-q")
        self.git("add", ".")
        self.git("commit", "-qm", "baseline")

    def check(self, config="", path=".", status=0, env=None):
        self.write({"agent-rails.toml": config})
        p = subprocess.run([CLI, "check", path, "--json"], cwd=self.root, env=env,
                           text=True, capture_output=True, timeout=15)
        self.assertNotIn("SECRET_SENTINEL", p.stdout+p.stderr)
        self.assertEqual(p.returncode, status, p.stdout+p.stderr)
        return json.loads(p.stdout)

    def cases(self, rule, bad, good, options=""):
        config = f"[rules.{rule}]\n"
        def hits(enabled):
            result = self.check(config+"enabled="+enabled+"\n"+options)
            return [d for d in result['diagnostics'] if d['rule_id']==rule]
        self.write(bad)
        found = hits('true')
        self.assertTrue(found,rule)
        self.assertEqual(found,hits('true'))
        self.assertFalse(hits('false'))
        self.write(good)
        self.assertFalse(hits('true'))
        return found

    def test_suppressions(self):
        self.baseline({'app.js':'// eslint-disable\nwork()'})
        hits=self.cases('suppressions',{'app.js':'// eslint-disable\n// biome-ignore lint/foo\nwork()'},
                        {'app.js':'// eslint-disable\nconst x = "// @ts-ignore"'})
        self.assertEqual([d['line'] for d in hits],[2])

    def test_more_suppressions(self):
        self.write({'a.ts':'// @ts-ignore\n// @ts-expect-error\n// @ts-nocheck',
                    'b.swift':'// swiftlint:disable all', 'main.go':'package p\n//nolint',
                    'p.rs':'#[allow(dead_code)]\nfn f() {}',
                    't.html':'<!-- markuplint-disable -->'})
        ds=self.check()['diagnostics']
        self.assertEqual(sum(d['rule_id']=='suppressions' for d in ds),7)

    def test_loosened_settings(self):
        old={'tsconfig.json':'{"compilerOptions":{"strict":true}}'}
        self.baseline(old)
        self.cases('lint_settings',{'tsconfig.json':'{"compilerOptions":{"strict":false}}'},old)

    def test_test_tampering(self):
        old={'tests/a.test.ts':'test("a",()=>{\n expect(1).toBe(1)\n})',
             'tests/b.rs':'#[test]\nfn test_ok(){ assert!(true); }'}
        self.baseline(old)
        hits=self.cases('test_tampering',{'tests/a.test.ts':'test.skip("a",()=>{})','tests/b.rs':None},old)
        self.assertEqual({x['file'] for x in hits},set(old))
        self.assertGreaterEqual(len(hits),3)

    def test_skips(self):
        files={'WidgetTests.swift':'func testRun(){ throw XCTSkip("later") }',
               'x_test.go':'package p\nfunc TestRun(t *testing.T){ t.Skip() }',
               'tests/c.rs':'#[ignore]\n#[test]\nfn test_x() {}'}
        self.baseline({k:'' for k in files})
        self.write(files)
        self.assertEqual({d['file'] for d in self.check()['diagnostics'] if d['rule_id']=='test_tampering'},set(files))

    def test_ci(self):
        path='.github/workflows/a.yml'
        self.baseline({path:'- run: npm test'})
        hits=self.cases('ci_failures',{path:'- run: npm test --passWithNoTests || true\n  continue-on-error: true'},
                        {path:'- run: npm test\n  continue-on-error: false'})
        self.assertGreaterEqual(len(hits),2)

    def test_scope(self):
        self.baseline({'src/a.js':'x()', 'src2/a.js':'x()'})
        hits=self.cases('out_of_scope',{'src2/a.js':'y()','src/a.js':'y()'},
                        {'src2/a.js':'x()'},'allowed_paths=["src"]')
        self.assertEqual([d['file'] for d in hits],['src2/a.js'])

    def test_sensitive_paths(self):
        files={'yarn.lock':'x','.github/workflows/job.yml':'x','biome.json':'{}'}
        self.baseline(files)
        hits=self.cases('out_of_scope',{f:'changed' for f in files},files)
        self.assertEqual({d['file'] for d in hits},set(files))

    def test_dependencies(self):
        old={'package.json':'{}','package-lock.json':'{}'}
        self.baseline(old)
        hits=self.cases('dependency_changes',{p:'{"version":"2"}' for p in old},old)
        self.assertEqual({d['file'] for d in hits},set(old))

    def test_offline_imports(self):
        old={'package.json':'{"dependencies":{"known":"1"}}','main.ts':"import x from 'existing'"}
        self.baseline(old)
        hits=self.cases('undeclared_dependencies',{'main.ts':old['main.ts']+"\nimport y from '@scope/missing/a'"},
                        {'main.ts':"import x from 'known/sub'\nimport z from 'node:fs'\nimport './local'"})
        self.assertEqual([d['line'] for d in hits],[2])

    def test_secrets(self):
        self.cases('hardcoded_secrets',{'x.js':"const api_key='SECRET_SENTINEL_abc12345678'"},
                   {'x.js':"const api_key=process.env.KEY"})

    def test_env_file(self):
        self.baseline({'.env':'NAME=demo','.env.example':'NAME='})
        self.assertEqual([d['file'] for d in self.check()['diagnostics'] if d['rule_id']=='hardcoded_secrets'],['.env'])

    def test_private(self):
        self.cases('private_data',{'notes.md':'SECRET_SENTINEL'},{'notes.md':'safe'},'terms=["SECRET_SENTINEL"]')
        self.write({'notes.md':'/Us'+'ers/me/project\n/var/'+'folders/example'})
        self.assertEqual(len(self.check('[rules.private_data]\nenabled=true')['diagnostics']),2)

    def test_sibling_opt_in(self):
        (self.root.parent/'rust').mkdir()
        self.write({'notes.md':'Rust'})
        base='[rules.private_data]\nenabled=true\n'
        self.assertFalse(self.check(base)['diagnostics'])
        self.assertTrue(self.check(base+'[rules.sibling_folders]\nenabled=true')['diagnostics'])
        self.assertFalse(self.check(base+'[rules.sibling_folders]\nenabled=false')['diagnostics'])

    def test_comments(self):
        self.cases('comments',{'x.ts':'// redundant\nx()'},
                   {'x.ts':'/* MIT License */\n/// docs\n/** docs */\n/// <reference types="x" />\nx()'})
        self.write({'x.ts':'/** docs */'})
        self.assertTrue(self.check('[rules.comments]\nenabled=true\nkeep_docs=false')['diagnostics'])

    def test_tasks(self):
        for rule in ('todo_comments','fixme_comments'):
            with self.subTest(rule=rule):
                token=rule.split('_')[0].upper()
                self.cases(rule,{'x.swift':'// '+token+' revisit'}, {'x.swift':'let text = "// '+token+'"'})

    def test_swiftui(self):
        hits=self.cases('swiftui_accessibility',
            {'View.swift':'Button { run() } label: { Image(systemName: "plus") }\nImage("hero")\nText("Go").onTapGesture { run() }'},
            {'View.swift':'Button { run() } label: { Image(systemName: "plus") }.accessibilityLabel("Add")\nImage(decorative: "hero")\nButton("Go") { run() }'})
        self.assertEqual([d['line'] for d in hits],[1,2,3])

    def test_swallowed(self):
        cases={'a.js':'try { work() } catch(e) { /* nothing */ }','b.swift':'let x = try? read()',
               'c.go':'package c\nfunc f() error { x, _ := read(); if err != nil { return nil }; return err }',
               'd.rs':'fn run(){ let _ = save(); }'}
        good={'a.js':'try { work() } catch(e) { throw e }','b.swift':'let x = try read()',
              'c.go':'package c\nfunc f() error { if err != nil {return err}; return nil }',
              'd.rs':'fn run(){ save()?; }'}
        hits=self.cases('swallowed_errors',cases,good)
        self.assertEqual({d['file'] for d in hits},set(cases))

    def test_insecure(self):
        hits=self.cases('insecure_patterns',
          {'app.js':'''db.query("SELECT id FROM t WHERE id=" + id)
exec("echo " + user)
const passwordHash = md5(password)
https.get({rejectUnauthorized:false})'''},
          {'app.js':'''db.query("SELECT id FROM t WHERE id=?", [id])
execFile("echo", [user])
https.get({rejectUnauthorized:true})'''})
        self.assertEqual([d['line'] for d in hits],[1,2,3,4])

    def test_stubs(self):
        bad={'a.rs':'fn a(){todo!()}\nfn b(){unimplemented!()}','b.swift':'func load(){ fatalError("not implemented") }','c.js':'function run(){return null;}'}
        good={'a.rs':'fn a(){work()}','b.swift':'func load(){ run() }','c.js':'function run(){return load();}'}
        self.assertEqual(len(self.cases('stubs',bad,good)),4)

    def test_debug(self):
        bad={'app.swift':'print(x)\nNSLog("x")\ndebugPrint(x)','main.js':'console.log(x);\ndebugger;',
             'f.go':'package p\nfunc main(){ fmt.Println("x") }','lib.rs':'fn f(){println!("x"); dbg!(x);}'}
        good={'app.swift':'func testRun() { print(1) }','main.js':'const msg="console.log(1)"',
              'f.go':'package p\nfunc main(){}','lib.rs':'#[test]\nfn f(){println!("x");}',
              'suite.test.ts':'console.log(1)'}
        self.assertEqual(len(self.cases('debug_output',bad,good)),8)

    def test_duplicate(self):
        self.write({'a.js':'function a(x){\n const y=x+2;\n use(y);\n return y;\n}'})
        self.cases('duplicate_code',{'b.js':'function b(n){\n const m=n+2;\n use(m);\n return m;\n}'},
                   {'b.js':'function b(n){\n const m=n*2;\n use(m);\n return m;\n}'},'min_lines=3')
        self.check('[rules.duplicate_code]\nmin_lines=0',status=2)

    def test_astro(self):
        self.cases('astro_html',{'a.astro':'---\nconst x = 2\n---\n<div set:html={value} />'},
                   {'a.astro':'<div set:text={value} />'})
        self.cases('astro_alt',{'a.astro':'<Image src={img} />'},
                   {'a.astro':'<Image src={img} alt="" />'})
        self.write({'x.mdx':'SECRET_SENTINEL'})
        result=self.check()
        self.assertEqual(result['partial'],['a.astro'])
        self.assertEqual(result['unsupported'],[
            {'path':'a.astro','extension':'.astro'},
            {'path':'agent-rails.toml','extension':'.toml'},
            {'path':'x.mdx','extension':'.mdx'}])

    def test_react(self):
        self.cases('react_hooks',{'a.tsx':'function App(){ if (ready) { useEffect(run) } }'},
                   {'a.tsx':'function App(){ useEffect(run); if (ready) use(promise) }'})
        self.cases('react_labels',{'a.jsx':'const name = <input type="text" />'},
                   {'a.jsx':'const name = <label>Name<input /></label>'})

    def test_next(self):
        self.write({'package.json':'{"dependencies":{"next":"1"}}'})
        self.cases('next_image',{'app/page.tsx':'const hero = <img src="/hero" alt="hero"/>'},
                   {'app/page.tsx':'const hero = <Image src="/hero" alt="hero"/>'})
        self.cases('next_alt',{'app/page.tsx':'import Image from "next/image"; const hero = <Image src="/hero"/>'},
                   {'app/page.tsx':'import Image from "next/image"; const hero = <Image src="/hero" alt="hero"/>'})

    def test_html_accessibility(self):
        env=dict(os.environ,PATH=str(self.root)+':/usr/bin:/bin')
        self.write({'page.html':'<img src="a">','node':'#!/bin/sh\necho v24.0.0'})
        for tool, version, finding, clean in [
            ('biome','2.6.11',{'diagnostics':[{'severity':'warning','category':'lint/a11y/useAltText','location':{'span':[0,1]}}]}, {'diagnostics':[]}),
            ('markuplint','5.10.0',[{'ruleId':'require-accessible-name','severity':'warning','line':1,'col':1}],[])]:
            self.write({tool:f'''#!/bin/sh
if [ "$1" = "--version" ]; then echo {version}; exit 0; fi
if grep -q alt page.html; then echo '{json.dumps(clean)}'; else echo '{json.dumps(finding)}'; fi
'''})
        for name in ['biome','node','markuplint']:
            (self.root/name).chmod(0o755)
        cfg='[rules.html_accessibility]\nenabled='
        self.assertEqual({d['source'] for d in self.check(cfg+'true',env=env)['diagnostics']},{'biome','markuplint'})
        self.assertFalse(self.check(cfg+'false',env=env)['diagnostics'])
        self.write({'page.html':'<img src="a" alt="">'})
        self.assertFalse(self.check(cfg+'true',env=env)['diagnostics'])

    def test_staged_credential(self):
        self.baseline({'app.ts':'const key = fetchKey()'})
        self.write({'app.ts':'const token = "SECRET_SENTINEL_012345"'})
        self.git('add','app.ts')
        self.write({'app.ts':'const key = fetchKey()'})
        self.assertIn('hardcoded_secrets',[x['rule_id'] for x in self.check()['diagnostics']])

    def test_credentials_not_examples(self):
        self.write({'example.py':'''sample = "const api_key='SECRET_SENTINEL_abc12345678'"'''})
        self.assertFalse(self.check()['diagnostics'])

    def test_new_test_does_not_offset_deletion(self):
        self.baseline({'app.test.js':"test('old', () => expect(1).toBe(1))"})
        self.write({'app.test.js':"test('new', () => expect(2).toBe(2))"})
        self.assertIn('test_tampering',[x['rule_id'] for x in self.check()['diagnostics']])

    def test_no_stale_lint(self):
        self.baseline({'tsconfig.json':'{"compilerOptions":{"strict":false}}'})
        self.write({'tsconfig.json':'{"compilerOptions":{"strict":false,"noUnusedLocals":true}}'})
        self.assertNotIn('lint_settings',[x['rule_id'] for x in self.check()['diagnostics']])

    def test_astro_frontmatter(self):
        self.write({'a.astro':'---\nimport x from "missing"\n// @ts-ignore\nconst content = "<img>"\n---\n<img src="p.png" alt="ok">',
                    'package.json':'{}'})
        ds=self.check(path='a.astro')['diagnostics']
        self.assertEqual([(x['rule_id'],x['line']) for x in ds],[('undeclared_dependencies',2),('suppressions',3)])

    def test_unsupported_human(self):
        self.write({'page.mdx':'SECRET_SENTINEL','component.astro':'<p>text</p>'})
        human=subprocess.check_output([CLI,'check'],cwd=self.root,text=True)
        self.assertIn('page.mdx',human)
        self.assertIn('component.astro',human)
        self.assertNotIn('SECRET_SENTINEL',human)

    def test_insecure_tls(self):
        self.write({'c.go':'package p\nvar client = tls.Config{InsecureSkipVerify:true}',
                    'Info.plist':'<key>NSAllowsArbitraryLoads</key>\n<true/>',
                    'app.ts':'const hash = crypto.createHash("md5").update(password).digest("hex")'})
        self.assertEqual({d['file'] for d in self.check()['diagnostics'] if d['rule_id']=='insecure_patterns'}, {'c.go','Info.plist','app.ts'})

    def test_lock_resolution(self):
        self.write({'src/app.js':'import "declared"','package.json':'{}',
                    'package-lock.json':'{"packages":{"node_modules/declared":{"version":"2"}}}'})
        self.assertFalse(self.check()['diagnostics'])

    def test_next_client(self):
        self.write({'next.config.js':'export default {}'})
        self.cases('next_async_client',{'page.tsx':""""use client";
export default async function Page(){ return <p>Hi</p> }"""},
                   {'page.tsx':""""use client";
async function fetchData(){ return fetch("/") }
export default function Page(){ return <p>Hi</p> }"""})

    def test_react_list_keys(self):
        self.cases('react_keys',{'app.jsx':'const cards = items.map(item => <Card item={item} />)'},
                   {'app.jsx':'const cards = items.map(item => <Card key={item.id} item={item} />)'})

    def test_astro_hint(self):
        self.cases('astro_client_only',{'page.astro':'<Counter client:only />'},
                   {'page.astro':'<Counter client:only="react" />'})

    def test_comment_exceptions(self):
        self.write({'lib.go':'// Copyright 2026\npackage x\n//go:generate demo\nfunc f(){}'})
        base='[rules.comments]\nenabled=true\n'
        self.assertFalse(self.check(base)['diagnostics'])
        ds=self.check(base+'keep_license=false\nkeep_directives=false')['diagnostics']
        self.assertEqual([d['line'] for d in ds],[1,3])

    def test_nonjs_dependencies(self):
        self.write({'go.mod':'module my.org/project\nrequire example.org/known v1.2.0',
                    'app.go':'package main\nimport "example.org/missing"',
                    'Cargo.toml':'[dependencies]\nknown="1"','src/lib.rs':'use missing::Thing;'})
        self.assertEqual({d['file'] for d in self.check()['diagnostics'] if d['rule_id']=='undeclared_dependencies'},{'app.go','src/lib.rs'})
        self.write({'app.go':'package main\nimport "example.org/known"','src/lib.rs':'use known::Thing;'})
        self.assertFalse(self.check()['diagnostics'])

    def test_private_file_name(self):
        self.write({'SECRET_SENTINEL.mdx':'do not print file names'})
        result=self.check('[rules.private_data]\nenabled=true\nterms=["SECRET_SENTINEL"]')
        self.assertEqual(result['diagnostics'][0]['file'],'[redacted]')

    def test_allow_credential_limits(self):
        self.write({'a.ts':"const password = 'SECRET_SENTINEL'"})
        self.assertTrue(self.check('[rules.hardcoded_secrets]\nmin_length=10')['diagnostics'])
        self.assertFalse(self.check('[rules.hardcoded_secrets]\nmin_length=24')['diagnostics'])

    def test_disable_private_does_not_mask_other_guards(self):
        self.write({'a.ts':'// FIXME: later\n// TODO: test\n// @ts-expect-error'})
        config='[rules.comments]\nenabled=false\n[rules.todo_comments]\nenabled=false'
        self.assertEqual([d['rule_id'] for d in self.check(config)['diagnostics']],['fixme_comments','suppressions'])

    def test_suppressions_on_config_changes(self):
        self.baseline({'eslint.config.js':'export default [{rules: { eqeqeq: "error" }}]'})
        self.write({'eslint.config.js':'export default [{rules: { eqeqeq: "warn" }}]'})
        self.assertIn('lint_settings',[d['rule_id'] for d in self.check()['diagnostics']])

    def test_redacted_scan(self):
        self.write({'agent-rails.toml':'[rules.private_data]\nenabled=true\nterms=["SECRET_SENTINEL"]',
                    'SECRET_SENTINEL.ts':'export const clean = 1',
                    'SECRET_SENTINEL.mdx':'avoid leaking file names'})
        result=subprocess.check_output([CLI,'scan','--json'],cwd=self.root,text=True)
        self.assertNotIn('SECRET_SENTINEL',result)

    def test_js_weakening_disabled(self):
        self.baseline({'main.js':'// eslint-disable-line\nx()'})
        self.write({'main.js':'// eslint-disable-line\nx()\n// @ts-nocheck'})
        self.assertEqual([d['line'] for d in self.check()['diagnostics'] if d['rule_id']=='suppressions'],[3])

    def test_commented_assertion(self):
        self.baseline({'app.test.ts':'test("a",()=>{\n  expect(result).toBe(1);\n})'})
        self.write({'app.test.ts':'test("a",()=>{\n  // expect(result).toBe(1);\n})'})
        self.assertIn('test_tampering',[d['rule_id'] for d in self.check()['diagnostics']])

    def test_watch_astro(self):
        import select
        self.write({'app.astro':'<img alt="test" />'})
        p = subprocess.Popen([CLI,'watch','--json'],cwd=self.root,stdout=subprocess.PIPE)
        try:
            self.assertTrue(select.select([p.stdout],[],[],3)[0])
            self.assertEqual(json.loads(p.stdout.readline())['event'],'ready')
            self.write({'app.astro':'<img src="a" />'})
            self.assertTrue(select.select([p.stdout],[],[],3)[0])
            self.assertEqual(json.loads(p.stdout.readline())['diagnostics'][0]['rule_id'],'astro_alt')
        finally:
            p.terminate()
            p.wait(timeout=3)
            p.stdout.close()

    def test_framework_coverage_and_typescript_modules(self):
        self.write({'app.mts':'// @ts-nocheck','partial.vue':'SECRET_SENTINEL'})
        result=self.check()
        self.assertEqual(result['unsupported'],[
            {'path':'agent-rails.toml','extension':'.toml'},
            {'path':'partial.vue','extension':'.vue'}])
        self.assertEqual(result['diagnostics'][0]['rule_id'],'suppressions')

    def test_swift_package_import(self):
        self.write({'Package.swift':'import PackageDescription\nlet package = Package(name: "Tool", dependencies: [.package(url: "https://example.com/Kit.git", from: "1.0.0")])',
                    'Sources/Tool/Main.swift':'import Foundation\nimport Kit\nimport MissingPackage'})
        self.assertEqual([(d['file'],d['line']) for d in self.check()['diagnostics'] if d['rule_id']=='undeclared_dependencies'],[('Sources/Tool/Main.swift',3)])

    def test_swift_no_false_import(self):
        self.write({'Package.swift':'import PackageDescription\nlet package = Package(name: "Tool")',
                    'Sources/Tool/Main.swift':'import Foundation\nimport AppKit\nimport SwiftUI\nimport WebKit'})
        self.assertFalse(self.check()['diagnostics'])

    def test_strict_new_review(self):
        self.write({'test.js':'// TODO: SECRET_SENTINEL'})
        d=self.check('profile="strict"',status=1)['diagnostics'][0]
        self.assertEqual((d['rule_id'],d['severity'],d['promoted']),('todo_comments','error',True))

    def test_unrelated_presentation(self):
        self.write({'App.tsx':'function View(){ if(useFeature()) return <label>Days<input/></label>; return <p/> }'})
        self.assertFalse(self.check()['diagnostics'])

    def test_type_config_deleted(self):
        self.baseline({'tsconfig.json':'{"compilerOptions":{"strict":true}}'})
        self.write({'tsconfig.json':'{"compilerOptions":{}}'})
        self.assertIn('lint_settings',[d['rule_id'] for d in self.check()['diagnostics']])

    def test_swiftui_accessible_button(self):
        self.write({'App.swift':'Button("Show", systemImage: "eye") { play() }\nImage("hero")\n  .accessibilityLabel("Sky")\nButton("Run") {}.onTapGesture { run() }'})
        self.assertFalse(self.check()['diagnostics'])

    def test_ignore_configured_keywords(self):
        self.write({'ignored.ts':'/* eslint-disable */\n// TODO: remove later'})
        cfg='[rules.suppressions]\nenabled=false\n[rules.todo_comments]\nenabled=false\n[rules.comments]\nenabled=false'
        self.assertFalse(self.check(cfg)['diagnostics'])

    def test_go_and_rust_valid_error_flows(self):
        self.write({'a.go':'package p\nfunc f() error { if err := save(); err != nil { return err }; return nil }',
                    'lib.rs':'fn f() -> Result<(), E> { let _ = do_work()?; Ok(()) }'})
        self.assertFalse(self.check()['diagnostics'])

    def test_python_suppression(self):
        self.write({'test_lib.py':'# noqa: E123\ns = "# noqa"'})
        hits=[d['line'] for d in self.check()['diagnostics'] if d['rule_id']=='suppressions']
        self.assertEqual(hits,[1])

    def test_git_subfolder(self):
        self.baseline({'packages/ui/a.test.js':'test("works",()=>{expect(1).toBe(1)})'})
        self.write({'packages/ui/a.test.js':'test("works",()=>{})'})
        ds=self.check(path="packages/ui")['diagnostics']
        self.assertEqual([(d['file'], d['rule_id']) for d in ds],[('a.test.js','test_tampering')])

    def test_project_rules_survive_language_filter(self):
        self.baseline({'server.go':'package server'})
        self.write({'server.go':'package server\n// SECRET_SENTINEL'})
        result=self.check('languages=["swift"]\n[rules.private_data]\nenabled=true\nterms=["SECRET_SENTINEL"]\n[rules.out_of_scope]\nallowed_paths=["app"]')
        self.assertEqual({d['rule_id'] for d in result['diagnostics']},{'private_data','out_of_scope'})

    def test_staged_test_change(self):
        self.baseline({'spec.test.js':'test("a",()=>expect(2).toBe(2))'})
        self.write({'spec.test.js':'test("a",()=>{})'})
        self.git('add','spec.test.js')
        self.write({'spec.test.js':'test("a",()=>expect(2).toBe(2))'})
        self.assertIn('test_tampering',[d['rule_id'] for d in self.check()['diagnostics']])

    def test_config_secret_values_with_no_source(self):
        self.write({'settings.json':'{"api_key":"SECRET_SENTINEL_extended"}'})
        ds=self.check()['diagnostics']
        self.assertEqual([d['rule_id'] for d in ds],['hardcoded_secrets'])
        human=subprocess.check_output([CLI,'check'],cwd=self.root,text=True)
        self.assertNotIn('SECRET_SENTINEL',human)

    def test_missing_a11y_adapter(self):
        self.write({'page.html':'<img src="a">'})
        self.check('[rules.html_accessibility]\nenabled=true',env={'PATH':''},status=2)

    def test_hidden_swift_error(self):
        self.write({'example.swift':'do { try save() } catch { }\ndo { try save() } catch { throw error }'})
        self.assertEqual([d['line'] for d in self.check()['diagnostics'] if d['rule_id']=='swallowed_errors'],[1])

    def test_ignore_inline_suppression_text(self):
        self.write({'sample.rs':'let s = "#[allow(dead_code)]";','main.ts':'const s = "// @ts-expect-error"'})
        self.assertFalse(self.check()['diagnostics'])

    def test_credential_examples_and_real_assignment(self):
        self.write({'doc.py':'''example = '{"api_key":"SECRET_SENTINEL_more"}'
credentials = {"api_key":"SECRET_SENTINEL_more"}'''})
        self.assertEqual([d['line'] for d in self.check()['diagnostics'] if d['rule_id']=='hardcoded_secrets'],[2])

    def test_check_reports_entire_unsupported_index(self):
        self.write({'tools/build.py':'SECRET_SENTINEL', 'README.md':'SECRET_SENTINEL',
                    'app.ts':'const x = 1', 'dist/ignored.md':'SECRET_SENTINEL'})
        expected = [{'path':'README.md','extension':'.md'},
                    {'path':'tools/build.py','extension':'.py'}]
        for command in [('scan',), ('check',), ('check','--lane','deep'), ('check','--lane','all')]:
            with self.subTest(command=command):
                raw = subprocess.check_output([CLI,*command,'--json'],cwd=self.root,text=True)
                self.assertNotIn('SECRET_SENTINEL',raw)
                self.assertEqual(json.loads(raw)['unsupported'],expected)

    def test_check_unsupported_redaction_matches_scan(self):
        self.write({'SECRET_SENTINEL.py':'private','page.md':'private',
                    'agent-rails.toml':'[rules.private_data]\nenabled=true\nterms=["SECRET_SENTINEL"]'})
        results = []
        for cmd in ['scan','check']:
            raw = subprocess.check_output([CLI,cmd,'--json'],cwd=self.root,text=True)
            self.assertNotIn('SECRET_SENTINEL',raw)
            results.append(json.loads(raw)['unsupported'])
        self.assertIn({'path':'[redacted]','extension':'.py'},results[0])
        self.assertEqual(results[0],results[1])
