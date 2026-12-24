local h = require('harness')
local T = h.set()
local update = require('jai.update')

local newer = {
  latest = '0.43.0',
  current = '0.42.0',
  message = 'jacket 0.43.0 is available (you have 0.42.0); run `jacket upgrade`',
}

T['a toolchain the user installed is told to run jacket upgrade'] = function()
  assert(update.text(newer, 'path') == newer.message)
  assert(update.text(newer, 'setting') == newer.message)
end

T['the downloaded toolchain moves with the plugin'] = function()
  local text = update.text(newer, 'toolchain')
  assert(text:find('0.43.0', 1, true), text)
  assert(text:find('Update the plugin', 1, true), text)
  assert(not text:find('jacket upgrade', 1, true), text)
end

T['a release is announced once, a newer one again'] = function()
  update.reset()
  local shown = {}
  local original = vim.notify
  vim.notify = function(msg, level)
    shown[#shown + 1] = { msg, level }
  end
  update.notice(newer)
  update.notice(newer)
  vim.wait(100, function()
    return #shown > 0
  end)
  assert(#shown == 1, vim.inspect(shown))
  assert(shown[1][1]:find('0.43.0', 1, true), vim.inspect(shown))
  assert(shown[1][2] == vim.log.levels.INFO)
  update.notice(vim.tbl_extend('force', newer, { latest = '0.44.0' }))
  vim.wait(100, function()
    return #shown > 1
  end)
  assert(#shown == 2, vim.inspect(shown))
  vim.notify = original
  update.reset()
end

T['the server config takes the notification and says the plugin handles updates'] = function()
  local cfg = vim.lsp.config['jailsp']
  assert(type(cfg.handlers['jai/updateAvailable']) == 'function')
  local params = {}
  cfg.before_init(params, {})
  assert(params.initializationOptions.handlesUpdates == true, vim.inspect(params))
  assert(params.initializationOptions.trusted ~= nil, 'the other settings are still sent')

  local mine = { initializationOptions = { inlayHints = { closingBraceMinLines = 3 }, extra = true } }
  local server = { settings = { jai = { trusted = false } } }
  cfg.before_init(mine, server)
  assert(mine.initializationOptions.inlayHints.closingBraceMinLines == 3 and mine.initializationOptions.extra, vim.inspect(mine))
  assert(server.settings.jai.trusted == false and server.settings.jai.completion, vim.inspect(server))
end

return T
