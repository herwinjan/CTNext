-- Run with luajit (Lua 5.1 like Lightroom) from the project root. Self-reload: a changed Init.lua is started by the running bridge, which then stops.
local started = 0
_PLUGIN = { path = 'bridge' }
local loops = 0
local modules = {
    LrTasks = { startAsyncTask = function(f) started = started + 1; if started == 1 then f() end end, pcall = pcall,
        sleep = function() loops = loops + 1 end },
    LrPathUtils = { child = function(a, b) return a .. '/' .. b end },
    LrFileUtils = { createAllDirectories = function() end, exists = function() return false end, files = function() return function() end end, delete = function() end },
    LrDevelopController = {}, LrApplicationView = { getCurrentModuleName = function() return 'library' end },
    LrApplication = {}, LrSelection = {}, LrUndo = {},
}
function import(n) return modules[n] end
local reads = 0
local original = io.open
io.open = function(path, mode)
    if mode == 'r' and path == 'bridge/Init.lua' then
        reads = reads + 1
        local text = reads == 1 and 'old' or original('app/lightroom/CTnext.lrplugin/Init.lua', 'r'):read('*a')
        return { read = function() return text end, close = function() end }
    end
    return { write = function() end, close = function() end }
end
dofile('app/lightroom/CTnext.lrplugin/Init.lua')
assert(started == 2, 'new code was not started: ' .. started)
print('Bridge: a changed Init.lua starts itself and the old loop stops after ' .. loops .. ' rounds')
