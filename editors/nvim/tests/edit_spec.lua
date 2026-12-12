-- Edits that are never saved, against a real jailsp: JAILSP=/path/to/jailsp.
local h = require('harness')

local jailsp = vim.env.JAILSP
if not jailsp or jailsp == '' then
  return h.skipped(h.set(), 'JAILSP is not set')
end

local config = require('jai.config')

local T = h.set()

-- A project with a folder makes jailsp ask what to check in the background; nobody answers here,
-- which keeps only the open files checked.
vim.lsp.handlers['window/showMessageRequest'] = function()
  return vim.NIL
end

---A project directory holding `files` (name -> lines) and a `jacket.toml` entry on main.jai.
---@param files table<string, string[]>
---@return string
local function project(files)
  local dir = h.tmpdir()
  vim.fn.writefile({ '[project]', 'entry = ["main.jai"]' }, dir .. '/jacket.toml')
  for name, lines in pairs(files) do
    vim.fn.writefile(lines, dir .. '/' .. name)
  end
  return dir
end

---Opens `path` with jailsp attached and returns its buffer.
---@param path string
---@return integer
local function open(path)
  config.set({ server = { path = jailsp } })
  vim.lsp.enable('jailsp')
  vim.cmd.edit(path)
  local bufnr = vim.api.nvim_get_current_buf()
  h.wait_for(15000, function()
    return #vim.lsp.get_clients({ bufnr = bufnr, name = 'jailsp' }) > 0
  end, 'jailsp to attach')
  return bufnr
end

---@param bufnr integer
---@param pattern string
---@return vim.Diagnostic[]
local function diagnostics_matching(bufnr, pattern)
  return vim.tbl_filter(function(d)
    return d.message:find(pattern, 1, true) ~= nil
  end, vim.diagnostic.get(bufnr))
end

---The errors reported for the buffer (lints are warnings).
---@param bufnr integer
---@return vim.Diagnostic[]
local function errors(bufnr)
  return vim.diagnostic.get(bufnr, { severity = vim.diagnostic.severity.ERROR })
end

---The inlay hint labels shown in the buffer, joined.
---@param bufnr integer
---@return string
local function hints(bufnr)
  local labels = {}
  for _, hint in ipairs(vim.lsp.inlay_hint.get({ bufnr = bufnr })) do
    local label = hint.inlay_hint.label
    if type(label) == 'table' then
      label = table.concat(vim.tbl_map(function(part)
        return part.value
      end, label))
    end
    labels[#labels + 1] = label
  end
  return table.concat(labels, ' ')
end

T['an unsaved edit that breaks a name reports it, and putting the character back clears it'] = function()
  local dir = project({
    ['main.jai'] = {
      'add :: (a: int, b: int) -> int {',
      '    return a + b;',
      '}',
      '',
      'main :: () {',
      '    total := add(1, 2);',
      '    again := total;',
      '}',
    },
  })
  local bufnr = open(dir .. '/main.jai')
  -- Settled first, so the edit below is what changes the answer.
  h.wait_for(30000, function()
    return vim.b[bufnr].changedtick > 0 and #vim.lsp.get_clients({ bufnr = bufnr, name = 'jailsp' }) > 0
  end, 'the client')

  -- `again := total;` loses the `l`.
  local line = vim.api.nvim_buf_get_lines(bufnr, 6, 7, false)[1]
  local column = assert(line:find('total', 1, true)) + 3
  vim.api.nvim_buf_set_text(bufnr, 6, column, 6, column + 1, { '' })
  assert(vim.bo[bufnr].modified)
  h.wait_for(30000, function()
    return #diagnostics_matching(bufnr, 'unknown identifier') > 0
  end, 'the unknown identifier error')

  vim.api.nvim_buf_set_text(bufnr, 6, column, 6, column, { 'l' })
  assert(vim.bo[bufnr].modified)
  h.wait_for(30000, function()
    return #diagnostics_matching(bufnr, 'unknown identifier') == 0
  end, 'the error to clear')
  assert(vim.api.nvim_buf_get_lines(bufnr, 6, 7, false)[1] == line)
end

T["a changed return type in an unsaved file updates the hints and errors of the file that loads it"] = function()
  local dir = project({
    ['lib.jai'] = { 'value :: () -> int {', '    return 1;', '}' },
    ['main.jai'] = {
      '#load "lib.jai";',
      '',
      'main :: () {',
      '    got := value();',
      '    n: int = value();',
      '}',
    },
  })
  local lib = open(dir .. '/lib.jai')
  local main = open(dir .. '/main.jai')
  vim.lsp.inlay_hint.enable(true, { bufnr = main })

  h.wait_for(30000, function()
    return hints(main):find('s64', 1, true) ~= nil
  end, 'the s64 hint on `got`')
  assert(#errors(main) == 0, vim.inspect(errors(main)))

  -- Both files are on screen, and the edit is made in lib.jai.
  vim.cmd.split()
  vim.api.nvim_set_current_buf(lib)
  vim.api.nvim_buf_set_lines(lib, 0, -1, false, { 'value :: () -> string {', '    return "a";', '}' })
  assert(vim.bo[lib].modified)
  h.wait_for(30000, function()
    return hints(main):find('string', 1, true) ~= nil
  end, 'the string hint on `got`')
  h.wait_for(30000, function()
    return #errors(main) > 0
  end, 'the type error on `n`')

  vim.api.nvim_buf_set_lines(lib, 0, -1, false, { 'value :: () -> int {', '    return 1;', '}' })
  h.wait_for(30000, function()
    return hints(main):find('string', 1, true) == nil and hints(main):find('s64', 1, true) ~= nil
  end, 'the hint to go back to s64')
  h.wait_for(30000, function()
    return #errors(main) == 0
  end, 'the type error to clear')
end

return T
