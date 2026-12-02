---Underlines each place a diagnostic's note points to, such as the call that instantiated a
---procedure with an error. jailsp publishes such a place as a hint whose `data.related` is true;
---it gets an undercurl in `JaiRelatedDiagnostic` (green: `DiagnosticOk`'s colour by default).
---`diagnostics.underline_related = false` turns it off.
local config = require('jai.config')

local M = {}

local ns = vim.api.nvim_create_namespace('jai.related')

---The toolchain's diagnostic sources.
local SOURCES = { jaic = true, jailint = true, jacket = true }

---Whether `d` marks the place of another diagnostic's note.
---@param d vim.Diagnostic
---@return boolean
function M.is_related(d)
  local lsp = d.user_data and d.user_data.lsp
  return d.severity == vim.diagnostic.severity.HINT
    and SOURCES[d.source or ''] == true
    and type(lsp) == 'table'
    and type(lsp.data) == 'table'
    and lsp.data.related == true
end

---Draws the underlines of buffer `bufnr` again, from its diagnostics now.
---@param bufnr integer
function M.draw(bufnr)
  vim.api.nvim_buf_clear_namespace(bufnr, ns, 0, -1)
  if not config.get().diagnostics.underline_related then
    return
  end
  for _, d in ipairs(vim.diagnostic.get(bufnr, { severity = vim.diagnostic.severity.HINT })) do
    if M.is_related(d) then
      -- A note on text that changed since may end past the buffer: it is skipped.
      pcall(vim.api.nvim_buf_set_extmark, bufnr, ns, d.lnum, d.col, {
        end_row = d.end_lnum,
        end_col = d.end_col,
        hl_group = 'JaiRelatedDiagnostic',
        priority = vim.hl.priorities.diagnostics + 1,
      })
    end
  end
end

---Defines `JaiRelatedDiagnostic` unless the user or the colour scheme has.
function M.highlight()
  local ok = vim.api.nvim_get_hl(0, { name = 'DiagnosticOk', link = false })
  vim.api.nvim_set_hl(0, 'JaiRelatedDiagnostic', { undercurl = true, sp = ok.fg or 'Green', default = true })
end

---The extmarks drawn in buffer `bufnr`, as `{ row, col, end_row, end_col }` (for tests).
---@param bufnr integer
---@return integer[][]
function M.marks(bufnr)
  return vim.tbl_map(function(m)
    return { m[2], m[3], m[4].end_row, m[4].end_col }
  end, vim.api.nvim_buf_get_extmarks(bufnr, ns, 0, -1, { details = true }))
end

return M
