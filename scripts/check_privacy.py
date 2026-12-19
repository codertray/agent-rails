"""Check the Git index and working copies without disclosing local identifiers."""
import io
import os
from pathlib import Path
import re
import socket
import subprocess
import sys


def git(*args, data=None):
    return subprocess.run(['git', *args], input=data, capture_output=True,
                          check=True).stdout


def machine_names():
    yield socket.gethostname()
    if sys.platform == 'darwin':
        for key in ('ComputerName', 'LocalHostName'):
            result = subprocess.run(['/usr/sbin/scutil', '--get', key],
                                    capture_output=True, text=True)
            if result.returncode == 0:
                yield result.stdout.strip()


def check_siblings(root):
    key = 'AGENT_RAILS_CHECK_SIBLINGS'
    value = os.environ.get(key)
    dotenv = root / '.env'
    if value is None and dotenv.is_file():
        # Read only this setting. Never evaluate shell expressions or load secrets.
        for line in dotenv.read_text(encoding='utf-8').splitlines():
            name, sep, setting = line.partition('=')
            if sep and name.strip() == key:
                value = setting.partition('#')[0].strip().strip('"').strip("'")
    if value is None:
        return True
    if value.strip().lower() not in ('true', 'false'):
        sys.exit(f'{key} must be true or false.')
    return value.strip().lower() == 'true'


def private_patterns(root):
    # Keep generic home and temporary path checks portable across machines.
    terms = {'/Us' + 'ers/', '/var/' + 'folders', '/ho' + 'me/', ':/Us' + 'ers/'}
    for folder in (Path.home(), root, root.parent):
        if folder.parent != folder and len(folder.parts) > 2:
            terms.add(folder.as_posix())
    for name in machine_names():
        if name:
            terms.add(name)
            if name.endswith('.local'):
                terms.add(name[:-6])

    # Inspect only the names of immediate neighboring directories.
    neighbors = set()
    for entry in root.parent.iterdir() if check_siblings(root) else ():
        if entry == root or entry.name.startswith('.') or not entry.is_dir():
            continue
        neighbors.add(entry.name)
        if entry.name.casefold().endswith(' site'):
            neighbors.add(entry.name[:-5])

    private = Path(os.fsdecode(git('rev-parse', '--git-path',
                                   'info/agent-rails-private').rstrip(b'\n')))
    extra = os.environ.get('AGENT_RAILS_PRIVATE_TERMS', '').splitlines()
    if private.exists():
        extra.extend(private.read_text(encoding='utf-8').splitlines())
    terms.update(s.strip() for s in extra if s.strip())
    exact = [re.escape(s) for s in sorted(terms) if s]
    # Bound inferred names to avoid matching short names inside public words.
    inferred = [r'(?<!\w)' + re.escape(s) + r'(?!\w)' for s in sorted(neighbors)
                if len(s) >= 4]
    return re.compile('|'.join(exact + inferred), re.IGNORECASE)


def tracked_files():
    entries = []
    for item in git('ls-files', '--stage', '-z').split(b'\0'):
        if not item:
            continue
        meta, path = item.split(b'\t', 1)
        mode, oid, _ = meta.split()
        if mode != b'160000':  # Submodule commits are not file blobs.
            entries.append((Path(os.fsdecode(path)), oid))
    # Read staged content too, even when the working file has been cleaned.
    blobs = io.BytesIO(git('cat-file', '--batch',
                           data=b''.join(oid+b'\n' for _,oid in entries)))
    for path, oid in entries:
        obj, kind, length = blobs.readline().split()
        if obj != oid or kind != b'blob':
            raise ValueError('Unexpected Git object')
        staged = blobs.read(int(length))
        if blobs.read(1) != b'\n':
            raise ValueError('Incomplete Git object')
        working = (os.fsencode(os.readlink(path)) if path.is_symlink()
                   else path.read_bytes() if path.exists() else b'')
        yield path, staged, working


def main():
    root = Path(os.fsdecode(git('rev-parse', '--show-toplevel').rstrip(b'\n')))
    os.chdir(root)
    patterns = private_patterns(root)
    def matches(data):
        return patterns.search(data.replace(chr(92), '/'))
    failed = False
    for path, staged, working in tracked_files():
        hidden = matches(path.as_posix())
        if hidden or any(matches(data.decode('utf-8', 'replace'))
                         for data in (staged, working)):
            label = '[redacted filename]' if hidden else repr(str(path))
            print('Private reference in', label, file=sys.stderr)
            failed = True
    return int(failed)


if __name__ == '__main__':
    try:
        sys.exit(main())
    except (OSError, ValueError, subprocess.SubprocessError):
        sys.exit('Privacy check could not complete. Check Git and local permissions.')
