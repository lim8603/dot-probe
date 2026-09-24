"""Compare rustdoc section headings (# Errors, # Panics, ...) between a base commit and the worktree.

Usage: python doc_sections.py <base> <path>...   Exit 1 when any file lost a section.
"""
import re
import subprocess
import sys

SECTION = re.compile(r'^\s*//[/!]\s*#\s+(Errors|Panics|Safety|Examples)\b', re.M)
base, paths = sys.argv[1], sys.argv[2:]
files = subprocess.run(['git', 'ls-files', '--', *paths], capture_output=True, text=True).stdout.split()
lost = 0
for f in files:
    if not f.endswith('.rs'):
        continue
    old = subprocess.run(['git', 'show', f'{base}:{f}'], capture_output=True).stdout.decode('utf-8', 'replace')
    new = open(f, encoding='utf-8').read()
    for name in ('Errors', 'Panics', 'Safety', 'Examples'):
        a = sum(1 for m in SECTION.finditer(old) if m.group(1) == name)
        b = sum(1 for m in SECTION.finditer(new) if m.group(1) == name)
        if a != b:
            print(f'{f}: # {name} {a} -> {b}')
            lost += a > b
print('lost sections:', lost)
sys.exit(1 if lost else 0)
