-- Loaded with the plugin: `:Jai` and `jailsp` itself (the filetype is in ftdetect/). All of it
-- works without a setup call; see docs/editors/neovim-plugin.md.
if vim.g.loaded_jai_plugin or vim.fn.has('nvim-0.11') == 0 then
  return
end
vim.g.loaded_jai_plugin = true

vim.api.nvim_create_user_command('Jai', function(opts)
  require('jai.commands').run(opts)
end, {
  nargs = 1,
  desc = 'Jai toolchain: install, restart, fix, lint, format, expand, polymorphs, costs, run, build, check, health',
  complete = function(lead)
    return require('jai.commands').complete(lead)
  end,
})

vim.api.nvim_create_autocmd('BufReadCmd', {
  pattern = 'jai-generated://*',
  desc = 'Read code a build metaprogram generated, from jailsp',
  callback = function(args)
    require('jai.commands').read_generated(args.buf)
  end,
})

-- The server's custom semantic token type has no default highlight.
vim.api.nvim_set_hl(0, '@lsp.type.formatSpecifier.jai', { link = 'SpecialChar', default = true })

-- The places diagnostics' notes point to get an undercurl of their own (lua/jai/related.lua).
local related = require('jai.related')
related.highlight()
local group = vim.api.nvim_create_augroup('jai.related', {})
vim.api.nvim_create_autocmd('ColorScheme', { group = group, callback = related.highlight })
vim.api.nvim_create_autocmd('DiagnosticChanged', {
  group = group,
  desc = 'Underline the places Jai diagnostics\' notes point to',
  callback = function(args)
    related.draw(args.buf)
  end,
})

if require('jai.config').get().lsp.enable then
  vim.lsp.enable('jailsp')
end
