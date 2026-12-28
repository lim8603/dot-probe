"""Print each comment token with its line and the next code line: dump_comments.py <file>..."""
import os
import sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from source_lexer import lex, kind_of

for path in sys.argv[1:]:
    text = open(path, encoding='utf-8').read()
    lines = text.split('\n')
    print(f'===== {path}')
    for k, v, ln in lex(text, kind_of(path)):
        if k != 'comment':
            continue
        end = ln + v.count('\n')
        nxt = next((lines[i].strip() for i in range(end, min(end + 3, len(lines))) if lines[i].strip() and not lines[i].strip().startswith(('//', '*', '/*'))), '')
        print(f'--- L{ln}' + (f'-{end}' if end != ln else '') + f'  next: {nxt[:90]}')
        print(v)
