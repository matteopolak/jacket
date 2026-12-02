local h = require('harness')
local T = h.set()
local config = require('jai.config')
local related = require('jai.related')

local ns = vim.api.nvim_create_namespace('jai.related.test')

---A buffer with an error on line 1 whose note is at the call on line 3, as jailsp publishes them.
local function published()
  local bufnr = vim.api.nvim_create_buf(false, true)
  vim.api.nvim_buf_set_lines(bufnr, 0, -1, false, { 'x := it.name;', '', 'find(a, "two");' })
  local hint = vim.diagnostic.severity.HINT
  vim.diagnostic.set(ns, bufnr, {
    { lnum = 0, col = 8, end_lnum = 0, end_col = 12, severity = vim.diagnostic.severity.ERROR, source = 'jaic', message = 'no member' },
    {
      lnum = 2,
      col = 0,
      end_lnum = 2,
      end_col = 14,
      severity = hint,
      source = 'jaic',
      message = 'instantiated here',
      user_data = { lsp = { data = { related = true } } },
    },
    -- Unreachable code is a hint too, with no note behind it.
    { lnum = 1, col = 0, end_lnum = 1, end_col = 0, severity = hint, source = 'jaic', message = 'unreachable code' },
  })
  return bufnr
end

T['the place a note points to is undercurled'] = function()
  config.set({})
  local bufnr = published()
  local marks = related.marks(bufnr)
  assert(vim.deep_equal(marks, { { 2, 0, 2, 14 } }), vim.inspect(marks))
  local hl = vim.api.nvim_get_hl(0, { name = 'JaiRelatedDiagnostic' })
  assert(hl.undercurl, vim.inspect(hl))
  vim.api.nvim_buf_delete(bufnr, { force = true })
end

T['diagnostics.underline_related = false draws nothing'] = function()
  config.set({ diagnostics = { underline_related = false } })
  local bufnr = published()
  assert(#related.marks(bufnr) == 0)
  config.set({})
  vim.api.nvim_buf_delete(bufnr, { force = true })
end

return T
