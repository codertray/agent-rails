"""Compatibility entry point for the native, tracked-file release guard."""
import os
from pathlib import Path
import subprocess
import sys


def check_siblings(root):
    key = 'AGENT_RAILS_CHECK_SIBLINGS'
    value = os.environ.get(key)
    dotenv = root / '.env'
    if value is None and dotenv.is_file():
        for line in dotenv.read_text(encoding='utf-8').splitlines():
            name, sep, setting = line.partition('=')
            if sep and name.strip() == key:
                value = setting.partition('#')[0].strip().strip('"').strip("'")
    if value is None:
        return True
    if value.strip().lower() not in ('true', 'false'):
        sys.exit(f'{key} must be true or false.')
    return value.strip().lower() == 'true'


def main():
    root = Path(os.fsdecode(subprocess.check_output(
        ['git', 'rev-parse', '--show-toplevel'], stderr=subprocess.DEVNULL).rstrip(b'\n')))
    project = Path(__file__).resolve().parents[1]
    executable = os.environ.get('RAILS')
    command = [executable] if executable else [
        'cargo', 'run', '--offline', '--quiet', '--locked',
        '--manifest-path', str(project / 'Cargo.toml'), '--']
    args = ['privacy', str(root)]
    if check_siblings(root):
        args.append('--siblings')
    return subprocess.run(command + args, cwd=project).returncode


if __name__ == '__main__':
    try:
        sys.exit(main())
    except (OSError, ValueError, subprocess.SubprocessError):
        sys.exit('Privacy check could not complete. Check Git and local permissions.')
