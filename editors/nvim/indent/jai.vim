" Indentation for Jai, as jaifmt indents it. Statements, `case` lines and block braces go where
" jaifmt puts them. A line continuing a statement or a bracket keeps its place against the line it
" continues, as jaifmt keeps it; a new one lines up after the opener, or one level in.

if exists('b:did_indent')
  finish
endif
let b:did_indent = 1

setlocal nocindent nosmartindent nolisp autoindent
" A line kept as it is keeps its tabs too: they are part of a here-string's text.
setlocal preserveindent
setlocal indentexpr=JaiIndent(v:lnum)
setlocal indentkeys=0{,0},0),0],!^F,o,O,0=case
let b:undo_indent = 'setlocal cindent< smartindent< lisp< autoindent< preserveindent< indentexpr< indentkeys<'
      \ . ' | unlet! b:jai_indent_last'

if exists('*JaiIndent')
  finish
endif

" The syntax item at `lnum`, `col`: the innermost one.
function! s:Item(lnum, col) abort
  return synIDattr(synID(a:lnum, a:col, 1), 'name')
endfunction

" Whether the character at `lnum`, `col` is in a string, a character or a comment. (Brackets are
" never in the items these contain.)
function! s:InText(lnum, col) abort
  return s:Item(a:lnum, a:col) =~# '\v^jai%(String|HereString|Char|BlockComment|LineComment)$'
endfunction

" What line `lnum` starts in: 'here-string' (its header's later lines, its body and its
" terminator), 'comment' for a comment of its own, 'inside' inside a block comment that an earlier
" line opened, or '' for code.
function! s:Start(lnum) abort
  let col = match(getline(a:lnum), '\S') + 1
  let item = s:Item(a:lnum, col)
  " A body line can start with a format item, as no other string spans lines.
  if item =~# '\v^%(jaiHereString|jaiFormat|Label)$'
    return 'here-string'
  elseif item !~# '\v^jai%(Directive|BlockComment|LineComment|Todo)$'
    return ''
  endif
  let stack = map(synstack(a:lnum, col), 'synIDattr(v:val, "name")')
  if item ==# 'jaiDirective'
    return index(stack, 'jaiHereString') >= 0 && getline(a:lnum) !~# '^\s*#string\>' ? 'here-string' : ''
  endif
  let comments = len(filter(stack, 'v:val ==# "jaiBlockComment"'))
  return comments > (getline(a:lnum) =~# '^\s*/\*') ? 'inside' : 'comment'
endfunction

" The lines jaifmt copies as they are, besides here-strings: those starting in an `#asm` body or
" from `// jaifmt: off` to `// jaifmt: on`. Remembered while the buffer is unchanged.
function! s:Verbatim(lnum) abort
  let known = s:Known()
  if !has_key(known, 'verbatim')
    let known.verbatim = []
    let view = winsaveview()
    call cursor(1, 1)
    let flags = 'cW'
    while search('#asm\>', flags)
      let flags = 'W'
      if s:InText(line('.'), col('.')) || !search('[{;]', 'W') || getline('.')[col('.') - 1] ==# ';'
        continue
      endif
      let open = line('.')
      let [close, col] = searchpairpos('{', '', '}', 'W', 's:InText(line("."), col("."))')
      if close > 0
        let last = match(getline(close), '\S') + 1 < col ? close : close - 1
        call add(known.verbatim, [open + 1, last])
      endif
    endwhile
    call cursor(1, 1)
    let flags = 'cW'
    let off = 0
    while search('^\s*//\s*jaifmt:\s*\%(off\|on\)\s*$', flags)
      let flags = 'W'
      if getline('.') =~# 'off\s*$'
        let off = off ? off : line('.') + 1
      elseif off
        call add(known.verbatim, [off, line('.')])
        let off = 0
      endif
    endwhile
    if off
      call add(known.verbatim, [off, line('$')])
    endif
    call winrestview(view)
  endif
  return !empty(filter(copy(known.verbatim), 'v:val[0] <= a:lnum && a:lnum <= v:val[1]'))
endfunction

" Whether line `lnum` has code: not blank, not starting in a comment or a here-string, and not
" copied as it is.
function! s:IsCode(lnum) abort
  return getline(a:lnum) =~# '\S' && s:Start(a:lnum) ==# '' && !s:Verbatim(a:lnum)
endfunction

" Facts about the buffer's lines that hold while it is unchanged, as it is through one `=`.
function! s:Known() abort
  if get(s:, 'known_for', []) != [bufnr(), b:changedtick]
    let s:known_for = [bufnr(), b:changedtick]
    let s:known = {'code line': {}}
  endif
  return s:known
endfunction

" The nearest line with code before (`step` -1) or after (1) line `lnum`, 0 when there is none.
" Remembered, so that a long comment is walked once.
function! s:CodeLine(lnum, step) abort
  let known = s:Known()['code line']
  let walked = []
  let lnum = a:lnum
  while 1
    let key = a:step . ' ' . lnum
    if has_key(known, key)
      let found = known[key]
      break
    endif
    call add(walked, key)
    let lnum = a:step < 0 ? prevnonblank(lnum - 1) : nextnonblank(lnum + 1)
    if lnum == 0 || s:IsCode(lnum)
      let found = lnum
      break
    endif
  endwhile
  for key in walked
    let known[key] = found
  endfor
  return found
endfunction

function! s:PrevCode(lnum) abort
  return s:CodeLine(a:lnum, -1)
endfunction

" The code of line `lnum`: without a trailing comment, trailing notes or trailing blanks.
function! s:Code(lnum) abort
  let line = getline(a:lnum)
  let at = match(line, '/[/*]')
  while at >= 0 && s:Item(a:lnum, at + 1) !~# 'Comment$'
    let at = match(line, '/[/*]', at + 1)
  endwhile
  let code = substitute(at < 0 ? line : strpart(line, 0, at), '\s*$', '', '')
  let note = '\s\zs@\%(\h\w*\%(([^()]*)\)\=\|"\%([^"\\]\|\\.\)*"\)$'
  let at = match(code, note)
  while at >= 0 && s:Item(a:lnum, at + 1) ==# 'jaiNote'
    let code = substitute(strpart(code, 0, at), '\s*$', '', '')
    let at = match(code, note)
  endwhile
  return code
endfunction

" Whether line `lnum` ends a statement, so that the next line starts another.
function! s:Ended(lnum) abort
  let code = s:Code(a:lnum)
  return code =~# '[;{}]$' || code =~# '^\s*#scope_\a\+$'
        \ || code =~# '#string\>' && s:Item(a:lnum, len(code)) ==# 'jaiDirective'
endfunction

" The brackets of line `lnum` outside strings and comments, as [col, char] pairs.
function! s:Brackets(lnum) abort
  let line = getline(a:lnum)
  " Only a line with a quote or a slash can have a bracket that is not code.
  let check = line =~# '["/]'
  let found = []
  let [char, begin, end] = matchstrpos(line, '[][{}()]')
  while begin >= 0
    if !check || !s:InText(a:lnum, begin + 1)
      call add(found, [begin + 1, char])
    endif
    let [char, begin, end] = matchstrpos(line, '[][{}()]', end)
  endwhile
  return found
endfunction

" How many brackets line `lnum` leaves open (negative when it closes more than it opens).
function! s:Balance(lnum) abort
  let balance = 0
  for [col, char] in s:Brackets(a:lnum)
    let balance += char =~# '[[{(]' ? 1 : -1
  endfor
  return balance
endfunction

" The [line, col] of the bracket that the closing `char` at `lnum`, `col` closes.
function! s:Opener(lnum, col, char) abort
  let pair = {'}': ['{', '}'], ')': ['(', ')'], ']': ['\[', '\]']}[a:char]
  let view = winsaveview()
  call cursor(a:lnum, a:col)
  let found = searchpairpos(pair[0], '', pair[1], 'bnW', 's:InText(line("."), col("."))')
  call winrestview(view)
  return found
endfunction

" Whether the bracket at `lnum`, `col` is a `{` that opens a block: one that ends its line's code.
function! s:OpensBlock(lnum, col) abort
  return getline(a:lnum)[a:col - 1] ==# '{' && len(s:Code(a:lnum)) == a:col
endfunction

" How many brackets of earlier lines line `lnum` closes.
function! s:Closes(lnum) abort
  let [depth, least] = [0, 0]
  for [col, char] in s:Brackets(a:lnum)
    let depth += char =~# '[[{(]' ? 1 : -1
    let least = min([least, depth])
  endfor
  return -least
endfunction

" The first line of the statement that line `lnum` is in, going back no further than the bracket
" it is in.
function! s:StatementStart(lnum) abort
  let start = a:lnum
  let depth = -s:Closes(a:lnum)
  while 1
    let prev = s:PrevCode(start)
    if prev == 0 || s:Ended(prev)
      return start
    endif
    let depth += s:Balance(prev)
    if depth > 0
      return start
    endif
    let start = prev
  endwhile
endfunction

" The indent of the `case` before line `lnum` in the same block, -1 when there is none.
function! s:PrevCase(lnum) abort
  let depth = 0
  let lnum = s:PrevCode(a:lnum)
  while lnum > 0
    let depth += s:Balance(lnum)
    if depth > 0
      return -1
    endif
    if depth == 0 && getline(lnum) =~# '^\s*case\>'
      return indent(lnum)
    endif
    let lnum = s:PrevCode(lnum)
  endwhile
  return -1
endfunction

" A `=` asks for its lines top down, skipping blank ones, and changes the buffer's tick only at
" the end: how far it moved the line before `lnum`, which a line continuing it moves with.
function! s:Moved(lnum) abort
  let [lnum, moved, tick] = get(b:, 'jai_indent_last', [0, 0, -1])
  return lnum == prevnonblank(a:lnum - 1) && tick == b:changedtick ? moved : 0
endfunction

" The indent of line `lnum`, -1 to keep it.
function! JaiIndent(lnum) abort
  let indent = s:Indent(a:lnum)
  let b:jai_indent_last = [a:lnum, indent < 0 ? 0 : indent - indent(a:lnum), b:changedtick]
  return indent
endfunction

function! s:Indent(lnum) abort
  let line = getline(a:lnum)
  let start = s:Start(a:lnum)
  if start ==# 'here-string' || s:Verbatim(a:lnum)
    return -1
  endif
  " A new line, or one that Insert mode splits or re-indents, goes where new text goes. A line that
  " `=` re-indents and that continues another keeps its place against it.
  let keep = line =~# '\S' && mode() !~# '^[iR]'
  let kept = max([indent(a:lnum) + s:Moved(a:lnum), 0])
  " A block comment's later lines move with its first.
  if start ==# 'inside'
    return keep ? kept : -1
  endif

  let closer = matchstrpos(line, '^\s*\zs[])}]')
  if closer[1] >= 0
    let [open, col] = s:Opener(a:lnum, closer[1] + 1, closer[0])
    if open == 0
      return -1
    endif
    if s:OpensBlock(open, col)
      return indent(s:StatementStart(open))
    endif
    return keep ? kept : indent(open)
  endif

  let prev = s:PrevCode(a:lnum)
  if prev == 0
    return 0
  endif
  " The line that `prev`'s statement hangs off (`prev`, or the line of a bracket it closes) and the
  " brackets it leaves open.
  let base = prev
  let open = []
  for [col, char] in s:Brackets(prev)
    if char =~# '[[{(]'
      call add(open, col)
    elseif !empty(open)
      call remove(open, -1)
    else
      let base = max([s:Opener(prev, col, char)[0], 1])
    endif
  endfor

  " A comment line goes where the code it comes before goes.
  let subject = start ==# '' ? line : getline(s:CodeLine(a:lnum, 1))
  let case = subject =~# '^\s*case\>'
  let before = case ? s:PrevCase(a:lnum) : -1
  if before >= 0
    return before
  endif

  if !empty(open) && s:OpensBlock(prev, open[-1])
    return indent(s:StatementStart(prev)) + shiftwidth()
  endif
  if empty(open) && s:Ended(prev)
    let first = s:StatementStart(base)
    " A statement under a `case` is one level deeper than it.
    return indent(first) + (!case && getline(first) =~# '^\s*case\>' ? shiftwidth() : 0)
  endif

  " A line continuing a statement or a bracket.
  if keep
    return kept
  endif
  if !empty(open)
    " After the opener, or one level in when nothing follows it on its line.
    let code = s:Code(prev)
    let after = match(code, '\S', open[-1])
    return after < 0 ? indent(prev) + shiftwidth() : strdisplaywidth(strpart(code, 0, after))
  endif
  if line =~# '^\s*{' || s:Code(prev) =~# ',$' || s:StatementStart(base) != base
    return indent(base)
  endif
  return indent(base) + shiftwidth()
endfunction
