---The `jai/updateAvailable` notification: a newer Jacket release exists. The plugin sets
---`initializationOptions.handlesUpdates`, so `jailsp` sends this instead of its own message and the
---wording can depend on where the server came from (the VS Code extension does the same).
local M = {}

---@class jai.UpdateAvailable
---@field latest string
---@field current string
---@field message string  `jailsp`'s own text

---Releases already announced this session; a restarted server repeats the notification.
---@type table<string, true>
local seen = {}

---The text shown for `update` when the server came from `source` (`jai.Source`). A toolchain the
---plugin downloaded is the release the plugin pins, so it moves with the plugin; any other is
---installed by the user, and `jacket upgrade` replaces it.
---@param update jai.UpdateAvailable
---@param source string?
---@return string
function M.text(update, source)
  if source == 'toolchain' then
    return ('Jacket %s is available (the downloaded toolchain is %s). Update the plugin, then run :Jai install.'):format(
      update.latest,
      update.current
    )
  end
  return update.message
end

---Shows a notification once per release.
---@param update jai.UpdateAvailable
function M.notice(update)
  if seen[update.latest] then
    return
  end
  seen[update.latest] = true
  local found = require('jai.toolchain').find('jailsp')
  vim.schedule(function()
    vim.notify('Jai: ' .. M.text(update, found and found.source), vim.log.levels.INFO)
  end)
end

---Forgets what was shown (for tests).
function M.reset()
  seen = {}
end

return M
