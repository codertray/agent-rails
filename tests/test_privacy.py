import os
import socket
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

guard = Path('scripts/check_privacy.py').resolve()


class PrivacyCheck(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.parent = Path(tmp.name)
        self.repo = self.parent / 'sample-repo'
        self.repo.mkdir()
        self.env = dict(os.environ, HOME=str(self.parent / 'mock-account'),
                        AGENT_RAILS_PRIVATE_TERMS='privately-supplied-alias')
        self.git('init', '-q')
        self.sample = self.repo / 'sample.txt'
        self.sample.write_text('public information')
        self.git('add', 'sample.txt')

    def git(self,*args):
        subprocess.run(['git',*args], cwd=self.repo, env=self.env, check=True)

    def check(self, expected):
        p=subprocess.run([sys.executable,guard],cwd=self.repo,env=self.env,capture_output=True,text=True)
        self.assertEqual(p.returncode,expected)
        return p.stdout+p.stderr

    def test_discovery_and_redaction(self):
        (self.parent / 'Hidden-Orchard Site').mkdir()
        (self.repo / '.git/info/agent-rails-private').write_text('local-only-alias\n')
        self.check(0)
        for value in [socket.gethostname(),str(self.repo),self.env['HOME'],'Hidden-Orchard',
                      'LOCAL-ONLY-ALIAS','privately-supplied-alias','/Us'+'ers/example',
                      '/var/'+'folders/example']:
            self.sample.write_text('prefix '+value+' suffix')
            report=self.check(1)
            self.assertNotIn(value.casefold(),report.casefold())
            self.assertIn('sample.txt',report)

    def test_staged_copy_and_private_filename(self):
        self.sample.write_text('privately-supplied-alias')
        self.git('add','sample.txt')
        self.sample.write_text('public again')
        self.check(1)
        self.git('add','sample.txt')
        (self.repo / 'privately-supplied-alias.txt').touch()
        self.git('add','privately-supplied-alias.txt')
        self.assertNotIn('privately-supplied-alias', self.check(1))

    def test_dotenv_only_controls_neighbors(self):
        self.env.pop('AGENT_RAILS_CHECK_SIBLINGS', None)
        (self.parent / 'rust').mkdir()
        self.sample.write_text('Rust is a programming language.')
        self.check(1)
        dotenv = self.repo / '.env'
        dotenv.write_text('AGENT_RAILS_CHECK_SIBLINGS=false\n')
        self.check(0)
        self.sample.write_text('privately-supplied-alias')
        self.check(1)
        self.sample.write_text('Rust')
        self.env['AGENT_RAILS_CHECK_SIBLINGS'] = 'true'
        self.check(1)
        self.env.pop('AGENT_RAILS_CHECK_SIBLINGS')
        dotenv.write_text('AGENT_RAILS_CHECK_SIBLINGS=typo\n')
        self.check(1)
