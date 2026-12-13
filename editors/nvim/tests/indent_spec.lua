local h = require('harness')
local T = h.set()

---Opens `lines` as a Jai file with the cursor on its last line, types `keys` and returns the lines.
---@param lines string[]
---@param keys string
---@return string[]
local function typed(lines, keys)
  local file = h.tmpdir() .. '/a.jai'
  vim.fn.writefile(lines, file)
  vim.cmd.edit(file)
  assert(vim.bo.indentexpr == 'JaiIndent(v:lnum)', 'indentexpr: ' .. vim.bo.indentexpr)
  assert(not vim.bo.cindent)
  vim.api.nvim_win_set_cursor(0, { #lines, 0 })
  vim.api.nvim_feedkeys(vim.keycode(keys), 'xt', false)
  local got = vim.api.nvim_buf_get_lines(0, 0, -1, false)
  vim.cmd('bwipeout!')
  return got
end

---@param got string[]
---@param want string[]
local function same(got, want)
  assert(vim.deep_equal(got, want), 'got:\n' .. table.concat(got, '\n'))
end

T['a line after a declaration stays in its block'] = function()
  same(typed({ 'main :: () {', '    x: int = 1;', '}' }, 'kox := 2;<Esc>'), { 'main :: () {', '    x: int = 1;', '    x := 2;', '}' })
  same(typed({ 'main :: () {', '    x: int = 1;', '}' }, 'koz :<Esc>'), { 'main :: () {', '    x: int = 1;', '    z :', '}' })
end

T['blocks and closing brackets'] = function()
  same(typed({ 'main :: () {', '    if x {', '        y;' }, 'o}<Esc>'), { 'main :: () {', '    if x {', '        y;', '    }' })
  same(typed({ '    if a &&', '       b {' }, 'ox;<CR>}<Esc>'), { '    if a &&', '       b {', '        x;', '    }' })
  same(typed({ '    p := .{', '        x = 1,' }, 'oy = 2<CR>};<Esc>'), { '    p := .{', '        x = 1,', '        y = 2', '    };' })
end

T['continuation lines'] = function()
  same(typed({ '    foo(a,' }, 'ob);<Esc>'), { '    foo(a,', '        b);' })
  same(typed({ '    foo(', '        a,' }, 'ob<CR>);<Esc>'), { '    foo(', '        a,', '        b', '    );' })
  same(typed({ '    x := a +' }, 'ob;<CR>y;<Esc>'), { '    x := a +', '        b;', '    y;' })
  same(typed({ '    foo(a, b);' }, '0fbi<CR><Esc>'), { '    foo(a, ', '        b);' })
end

T['case lines'] = function()
  same(typed({ '    if x == {', '        case 1;', '            a();' }, 'ocase 2;<CR>b();<CR>}<Esc>'), {
    '    if x == {',
    '        case 1;',
    '            a();',
    '        case 2;',
    '            b();',
    '    }',
  })
end

T['here-strings are left as they are'] = function()
  same(typed({ '    s := #string END', 'text', 'END;' }, 'ox;<Esc>'), { '    s := #string END', 'text', 'END;', '    x;' })
end

T['= indents as jaifmt does and keeps what jaifmt keeps'] = function()
  local formatted = {
    'main :: () {',
    '    x: int = 1;',
    '    y := foo(a,',
    '             b);',
    '    if x == {',
    '        case 1;',
    '            a();',
    '        case 2;',
    '    }',
    '    S :: #string END',
    '   kept',
    'END',
    '    #asm {',
    '      mov a, b;',
    '    }',
    '    z := 3;',
    '}',
  }
  local mangled = vim.tbl_map(function(line)
    return line:match('^ *(.*)$')
  end, formatted)
  -- Only what jaifmt copies as it is, and a continuation's place against the line it continues.
  mangled[4] = '         b);'
  mangled[11] = '   kept'
  mangled[14] = '      mov a, b;'
  same(typed(mangled, 'gg=G'), formatted)
  same(typed(formatted, 'gg=G'), formatted)
end

return T
