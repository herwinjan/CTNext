-- Run from the project root: lua app/lightroom/test_bridge.lua
local calls = {}
local bodies = {
    ['bridge/commands/01.txt'] = os.time() .. '|Exposure2012|1',
    ['bridge/commands/02.txt'] = os.time() .. '|Tint|-1',
    ['bridge/commands/03.txt'] = os.time() .. '|Contrast2012|0',
    ['bridge/commands/04.txt'] = (os.time() - 10) .. '|Exposure2012|1',
    ['bridge/commands/05.txt'] = os.time() .. '|Invalid|1',
    ['bridge/commands/06.txt'] = os.time() .. '|ToolCrop|0',
    ['bridge/commands/07.txt'] = os.time() .. '|CropApply|0',
    ['bridge/commands/08.txt'] = os.time() .. '|CropReset|0',
    ['bridge/commands/09.txt'] = os.time() .. '|ToolCrop|1',
    ['bridge/commands/10.txt'] = (os.time()+10) .. '|ToolCrop|0',
    ['bridge/commands/11.txt'] = os.time() .. '|ToolRadial|0',
    ['bridge/commands/12.txt'] = os.time() .. '|TogglePick|0',
    ['bridge/commands/13.txt'] = os.time() .. '|Rating3|0',
    ['bridge/commands/14.txt'] = os.time() .. '|LibraryGrid|0',
    ['bridge/commands/15.txt'] = os.time() .. '|Undo|0',
    ['bridge/commands/16.txt'] = os.time() .. '|CropRotate|2',
    ['bridge/commands/17.txt'] = os.time() .. '|CropSize|-1',
    ['bridge/commands/18.txt'] = os.time() .. '|Exposure2012|2',
    ['bridge/commands/19.txt'] = os.time() .. '|ToolCrop|2',
    ['bridge/commands/20.txt'] = os.time() .. '|local_Exposure|1',
    ['bridge/commands/21.txt'] = os.time() .. '|MaskSubject|0',
    ['bridge/commands/22.txt'] = os.time() .. '|local_Bad-Name|1',
    ['bridge/commands/23.txt'] = os.time() .. '|QuickDevelop|1|436c6172697479',
    ['bridge/commands/24.txt'] = os.time() .. '|QuickDevelop|0|436f6e7472617374',
    ['bridge/commands/26.txt'] = os.time() .. '|DefringePurpleAmount|1',
    -- (one unit, kept within the range: the stand-in Lightroom says -4..4, so 39 becomes 4)
    ['bridge/commands/27.txt'] = os.time() .. '|DefringeGreenHueLo|-1',
    ['bridge/commands/25.txt'] = os.time() .. '|QuickDevelop|-1|4e6f6e73656e7365',
}
_PLUGIN = { path = 'bridge' }
local removed = {}
local modules = {
    LrTasks = { startAsyncTask = function(f) f() end, pcall = pcall,
        sleep = function() _G.ctnextGeneration = (_G.ctnextGeneration or 0) + 1 end },
    LrPathUtils = { child = function(a, b) return a .. '/' .. b end },
    LrFileUtils = { createAllDirectories = function() end, exists = function() return true end,
        files = function() local keys = {}; for p in pairs(bodies) do keys[#keys+1] = p end; return function() return table.remove(keys) end end,
        delete = function(p) removed[p] = true end },
    LrDevelopController = {
        selectTool = function(p) calls[#calls+1] = 'tool:' .. p end,
        resetCrop = function() calls[#calls+1] = 'reset:crop' end,
        increment = function(p) calls[#calls+1] = '+' .. p end,
        decrement = function(p) calls[#calls+1] = '-' .. p end,
        resetToDefault = function(p) calls[#calls+1] = '=' .. p end,
        getSelectedTool = function() return 'crop' end,
        getRange = function() return -4, 4 end,
        createNewMask = function(k, sub) calls[#calls+1] = 'mask:' .. k .. ':' .. tostring(sub) end,
        getValue = function(p) return ({ DefringePurpleAmount = 0, DefringeGreenHueLo = 40, local_Exposure = 0.5, straightenAngle = 1, CropLeft = 0.1, CropRight = 0.9, CropTop = 0.1, CropBottom = 0.9 })[p] end,
        setValue = function(p, v) calls[#calls+1] = p .. '=' .. string.format('%.3f', v) end,
    },
    LrSelection = { getFlag = function() return 1 end, removeFlag = function() calls[#calls+1] = 'flag:none' end,
        flagAsPick = function() calls[#calls+1] = 'flag:pick' end, flagAsReject = function() calls[#calls+1] = 'flag:reject' end,
        setRating = function(n) calls[#calls+1] = 'rating:' .. n end },
    LrUndo = { undo = function() calls[#calls+1] = 'undo' end, redo = function() calls[#calls+1] = 'redo' end },
    LrApplication = { activeCatalog = function() return {
        getTargetPhoto = function() return {} end,
        withWriteAccessDo = function(_, _, f) f() end,
        getTargetPhotos = function() return { {
            quickDevelopAdjustImage = function(_, s, n) calls[#calls+1] = 'qd:' .. s .. ':' .. n end,
            applyDevelopSettings = function(_, t) for k, v in pairs(t) do calls[#calls+1] = 'set:' .. k .. '=' .. v end end,
        } } end,
    } end },
    LrApplicationView = { getCurrentModuleName = function() return 'develop' end, switchToModule = function(m) calls[#calls+1] = 'module:' .. m end,
        gridView = function() calls[#calls+1] = 'grid' end },
}
function import(name) return assert(modules[name], name) end
io.open = function(path, mode)
    if mode == 'w' and path == 'bridge/heartbeat' then
        return { write = function(_, text) heartbeat = text end, close = function() end }
    end
    if mode == 'r' and path:sub(-8) == 'Init.lua' then return nil end
    if mode == 'r' then return { read = function() return assert(bodies[path]) end, close = function() end } end
    return { write = function() end, close = function() end }
end
dofile('app/lightroom/CTnext.lrplugin/Init.lua')
assert(table.concat(calls, ',') == '+Exposure2012,-Tint,=Contrast2012,tool:crop,tool:loupe,reset:crop,mask:radialGradient:nil,flag:none,rating:3,module:library,grid,undo,straightenAngle=1.100,CropLeft=0.096,CropRight=0.904,CropTop=0.096,CropBottom=0.904,local_Exposure=0.540,mask:aiSelection:subject,qd:Clarity:5,set:Contrast2012=0,DefringePurpleAmount=1.000,DefringeGreenHueLo=4.000', table.concat(calls, ','))
for p in pairs(bodies) do assert(removed[p], p) end
assert(heartbeat and heartbeat:match('^11|%d+|'), tostring(heartbeat))
print('Bridge: increase, decrease, reset, ordering and expired/unknown command checks passed')

-- A fatal queue failure must clear the running flag, allowing manual reconnect.
modules.LrFileUtils.files = function() error('queue unavailable') end
removed = {}
dofile('app/lightroom/CTnext.lrplugin/Init.lua')
assert(removed['bridge/heartbeat'])
print('Bridge: fatal failure permits reconnect and clears heartbeat')

-- A second start takes over from a running older bridge: the old loop sees its flag drop.
_G.ctnextRunning = true
local before = _G.ctnextGeneration
modules.LrTasks.startAsyncTask = function() end
dofile('app/lightroom/CTnext.lrplugin/Init.lua')
assert(_G.ctnextRunning == false and _G.ctnextGeneration == before + 1)
print('Bridge: a reconnect replaces an older running bridge without restarting Lightroom')
