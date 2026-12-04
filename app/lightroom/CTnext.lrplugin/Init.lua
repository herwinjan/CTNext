-- Every run (start-up or File > Plug-in Extras > Connect CTnext) takes over from an
-- older running bridge, so a new version loads without restarting Lightroom Classic.
_G.ctnextGeneration = (_G.ctnextGeneration or 0) + 1
local generation = _G.ctnextGeneration
_G.ctnextRunning = false -- stops bridges of version 2 and 3, which watch only this flag
local function current() return _G.ctnextGeneration == generation end
local function readText(path)
    local f = io.open(path, 'r')
    if not f then return nil end
    local text = f:read('*a'); f:close(); return text
end
local Tasks = import 'LrTasks'
local Files = import 'LrFileUtils'
local Paths = import 'LrPathUtils'
local Develop = import 'LrDevelopController'
local View = import 'LrApplicationView'
local Application = import 'LrApplication'
local Selection = import 'LrSelection'
local Undo = import 'LrUndo'
local root = _PLUGIN.path
-- Since version 5 a newer Init.lua placed by CTnext loads itself: the running bridge
-- notices the file changed and starts it, and the new one takes over.
local ownCode = readText(Paths.child(root, 'Init.lua'))
local environment = getfenv and getfenv(1)
local compile = loadstring or load
local queue = Paths.child(root, 'commands')
-- Commands run inside Lightroom, so no keyboard permission or focus is needed.
-- 'develop' needs a photo in Develop, 'photo' needs a selected photo, 'any' needs nothing.
local function flag(value)
    return function()
        if Selection.getFlag() == value then Selection.removeFlag()
        elseif value == 1 then Selection.flagAsPick() else Selection.flagAsReject() end
    end
end
-- A brush or gradient: a new mask of that kind where Lightroom has masks (11 and
-- later), else the tool of that name.
local function maskTool(old, kind)
    if Develop.createNewMask then Develop.createNewMask(kind) else Develop.selectTool(old) end
end
local commands = {
    ToolCrop = { 'develop', function() Develop.selectTool('crop') end },
    CropApply = { 'develop', function() Develop.selectTool('loupe') end },
    CropReset = { 'develop', function() Develop.resetCrop() end },
    ToolSpot = { 'develop', function() Develop.selectTool('dust') end },
    -- (since Lightroom 11 these tools are masks: selectTool refuses their old names)
    ToolBrush = { 'develop', function() maskTool('localized', 'brush') end },
    ToolGradient = { 'develop', function() maskTool('gradient', 'gradient') end },
    ToolRadial = { 'develop', function() maskTool('circularGradient', 'radialGradient') end },
    AutoTone = { 'develop', function() Develop.setAutoTone() end },
    AutoWhiteBalance = { 'develop', function() Develop.setAutoWhiteBalance() end },
    ToggleColorMode = { 'develop', function() Develop.setValue('ConvertToGrayscale', not Develop.getValue('ConvertToGrayscale')) end },
    ModuleDevelop = { 'any', function() View.switchToModule('develop') end },
    -- (gridView and loupeView alone do nothing while Develop is shown: to the Library first)
    LibraryGrid = { 'any', function() View.switchToModule('library'); View.gridView() end },
    LibraryLoupe = { 'any', function() View.switchToModule('library'); View.loupeView() end },
    FlagPick = { 'photo', function() Selection.flagAsPick() end },
    FlagReject = { 'photo', function() Selection.flagAsReject() end },
    FlagNone = { 'photo', function() Selection.removeFlag() end },
    TogglePick = { 'photo', flag(1) },
    ToggleReject = { 'photo', flag(-1) },
    Undo = { 'any', function() Undo.undo() end },
    Redo = { 'any', function() Undo.redo() end },
}
for n = 0, 5 do commands['Rating' .. n] = { 'photo', function() Selection.setRating(n) end } end
-- The big wheel's crop mode: turn to straighten (0.05 degree per step, as the
-- original's wheel) or to scale the crop around its centre; 0 resets.
local function clamp(v, lo, hi) return math.max(lo, math.min(hi, v)) end
commands.CropRotate = { 'develop', function(d)
    if d == 0 then Develop.setValue('straightenAngle', 0); return end
    Develop.setValue('straightenAngle', clamp((Develop.getValue('straightenAngle') or 0) + d * 0.05, -45, 45))
end, adjust = true }
commands.CropSize = { 'develop', function(d)
    local l, r = Develop.getValue('CropLeft'), Develop.getValue('CropRight')
    local t, b = Develop.getValue('CropTop'), Develop.getValue('CropBottom')
    if d == 0 then l, r, t, b = 0, 1, 0, 1
    else
        local k = 1 - d * 0.01
        local w, h = (r - l) * k, (b - t) * k
        local fit = math.min(1, 1 / w, 1 / h)
        w, h = math.max(0.05, w * fit), math.max(0.05, h * fit)
        local cx = clamp((l + r) / 2, w / 2, 1 - w / 2)
        local cy = clamp((t + b) / 2, h / 2, 1 - h / 2)
        l, r, t, b = cx - w / 2, cx + w / 2, cy - h / 2, cy + h / 2
    end
    Develop.setValue('CropLeft', l); Develop.setValue('CropRight', r)
    Develop.setValue('CropTop', t); Develop.setValue('CropBottom', b)
end, adjust = true }

-- Masking (Lightroom 11 and later): new masks and the selected mask.
local function mask(kind, subtype)
    return function() Develop.createNewMask(kind, subtype) end
end
commands.MaskBrush = { 'develop', mask('brush') }
commands.MaskLinear = { 'develop', mask('gradient') }
commands.MaskRadial = { 'develop', mask('radialGradient') }
commands.MaskSubject = { 'develop', mask('aiSelection', 'subject') }
commands.MaskSky = { 'develop', mask('aiSelection', 'sky') }
commands.MaskInvert = { 'develop', function() Develop.invertMask(Develop.getSelectedMask()) end }
commands.MaskDelete = { 'develop', function() Develop.deleteMask(Develop.getSelectedMask()) end }
commands.MaskDeleteTool = { 'develop', function() Develop.deleteMaskTool(Develop.getSelectedMaskTool()) end }

-- Version 6: more of the original console's Lightroom commands.
commands.ToolNone = { 'develop', function() Develop.selectTool('loupe') end }
commands.Zoom = { 'any', function(d)
    if d == 0 then View.toggleZoom()
    elseif d > 0 then View.zoomInSome() else View.zoomOutSome() end
end, adjust = true }
commands.LensProfile = { 'develop', function()
    local on = Develop.getValue('LensProfileEnable')
    Develop.setValue('LensProfileEnable', (on == 1 or on == true) and 0 or 1)
end }
-- Upright: 0 off, 1 auto, 2 level, 3 vertical, 4 full (5 guided is set by hand).
-- Lightroom ignores setValue for Upright, so it goes as a develop setting.
local function setUpright(value)
    local catalog = Application.activeCatalog()
    catalog:withWriteAccessDo('Upright', function()
        for _, photo in ipairs(catalog:getTargetPhotos()) do photo:applyDevelopSettings({ PerspectiveUpright = value }) end
    end)
end
commands.UprightToggle = { 'develop', function()
    setUpright((Develop.getValue('PerspectiveUpright') or 0) == 0 and 1 or 0)
end }
commands.UprightCycle = { 'develop', function()
    setUpright(((Develop.getValue('PerspectiveUpright') or 0) + 1) % 5)
end }
-- The Remove tool's brush (Lightroom 13 and later), as the Logi plug-in does it.
local function removePanel(name, delta, lo, hi)
    local prefs = Develop.getRemovePanelPreferences()
    if delta == nil then prefs[name] = not prefs[name]
    else prefs[name] = clamp((prefs[name] or lo) + delta, lo, hi) end
    Develop.setRemovePanelPreferences(prefs)
end
commands.SpotSize = { 'develop', function(d) removePanel('brushSize', d * 2, 1, 100) end, adjust = true }
commands.SpotFeather = { 'develop', function(d) removePanel('brushFeather', d * 2, 0, 100) end, adjust = true }
commands.SpotVisualize = { 'develop', function() removePanel('visualizeSpots') end }

-- Commands with an argument (preset name, filter, ratio); the argument comes hex-encoded.
local function unhex(h) return (h:gsub('%x%x', function(c) return string.char(tonumber(c, 16)) end)) end
local withArgument = {}
local function findPreset(folderName, presetName)
    for _, folder in ipairs(Application.developPresetFolders()) do
        if folderName == '' or folder:getName() == folderName then
            for _, preset in ipairs(folder:getDevelopPresets()) do
                if preset:getName() == presetName then return preset end
            end
        end
    end
end
-- The develop presets as "Folder|Name" lines, for CTnext's list of commands. A folder
-- name with "|" or a line break, or a name with a line break, could not be found again
-- by Preset below, so it is left out; at most 5000 lines.
local function presetLines(folders)
    local lines = {}
    for _, folder in ipairs(folders) do
        local folderName = folder:getName()
        if type(folderName) == 'string' and not folderName:find('[|\r\n]') then
            for _, preset in ipairs(folder:getDevelopPresets()) do
                local name = preset:getName()
                if type(name) == 'string' and name ~= '' and not name:find('[\r\n]') then
                    if #lines >= 5000 then return table.concat(lines, '\n') end
                    lines[#lines + 1] = folderName .. '|' .. name
                end
            end
        end
    end
    return table.concat(lines, '\n')
end
withArgument.Preset = { 'photo', function(arg)
    local folderName, presetName = arg:match('^(.-)|(.*)$')
    if not presetName then folderName, presetName = '', arg end
    local preset = findPreset(folderName, presetName) or findPreset('', presetName)
    if not preset then error('Preset not found: ' .. presetName) end
    local catalog = Application.activeCatalog()
    catalog:withWriteAccessDo('CTnext: ' .. presetName, function()
        for _, photo in ipairs(catalog:getTargetPhotos()) do photo:applyDevelopPreset(preset, nil, nil, true) end
    end)
end }
-- Library filter: rating=3, pick=1|0|-1, label=red. The same filter again turns it off.
-- Lightroom's own field names: minRating/ratingOp, pick, label1..label5/labelOp.
local labelNumber = { red = 1, yellow = 2, green = 3, blue = 4, purple = 5 }
withArgument.Filter = { 'any', function(arg)
    local catalog = Application.activeCatalog()
    local f = catalog:getCurrentViewFilter() or {}
    local kind, value = arg:match('^(%a+)=(.*)$')
    -- what is switched on now (an inactive filter counts as off)
    local active = f.filtersActive == true
    local ratingOn = active and (f.minRating or 0) > 0
    local pick = nil
    if active and type(f.pick) == 'number' then pick = f.pick end
    local labels = {}
    for n = 1, 5 do labels[n] = active and f['label' .. n] == true end
    if kind == 'rating' then
        local n = tonumber(value)
        if ratingOn and f.minRating == n then ratingOn = false else ratingOn, f.minRating, f.ratingOp = true, n, '>=' end
    elseif kind == 'pick' then
        local n = tonumber(value)
        if pick == n then pick = nil else pick = n end
    elseif kind == 'label' and labelNumber[value] then
        labels[labelNumber[value]] = not labels[labelNumber[value]]
    else
        error('Unknown filter: ' .. arg)
    end
    -- nil leaves Lightroom's value as it is; false clears it
    f.pick = pick or false
    local anyLabel = false
    for n = 1, 5 do f['label' .. n] = labels[n]; anyLabel = anyLabel or labels[n] end
    f.labelOp = 'any'
    local others = pick ~= nil or anyLabel
    -- Lightroom keeps a filter on while a rating is set, so a rating that is
    -- off only stays in when nothing else filters
    if not ratingOn and others then f.minRating = 0 end
    f.filtersActive = ratingOn or others
    catalog:setViewFilter(f)
end }
-- Add to or subtract from the selected mask: "brush", "aiSelection/subject"...
local function maskChange(change)
    return function(arg)
        if not Develop.getSelectedMask() then error('Choose a mask in Lightroom Classic first.') end
        local kind, subtype = arg:match('^([%a]+)/?(%a*)$')
        if subtype == '' then subtype = nil end
        Develop[change](kind, subtype)
    end
end
-- The Library's Quick Develop: a setting of the selected photos a step up or down (the
-- small < > buttons), or back to 0 (dir 0), without leaving the Library.
-- quickDevelopAdjustImage's size is in the units of its buttons: for Exposure 16.5 is
-- the small step, for the others 5 (measured by others; Adobe does not say).
local quickSettings = { Exposure = 16.5, Contrast = 5, Highlights = 5, Shadows = 5, Whites = 5, Blacks = 5, Clarity = 5, Vibrance = 5, Saturation = 5 }
withArgument.QuickDevelop = { 'photo', function(setting, dir)
    local step = quickSettings[setting]
    if not step then error('Unknown Quick Develop setting: ' .. tostring(setting)) end
    local catalog = Application.activeCatalog()
    catalog:withWriteAccessDo('CTnext: ' .. setting, function()
        for _, photo in ipairs(catalog:getTargetPhotos()) do
            if dir == 0 then
                local name = setting .. ((setting == 'Vibrance' or setting == 'Saturation') and '' or '2012')
                photo:applyDevelopSettings({ [name] = 0 })
            else
                photo:quickDevelopAdjustImage(setting, dir * step)
            end
        end
    end)
end, adjust = true }
-- Sliders whose own step is too big: Lightroom moves Defringe 5 at a time (of 0..20),
-- so four clicks crossed the whole range. These are set one unit further instead
-- (measured in Lightroom Classic, 3 December 2026), within their range.
local fineStep = { DefringePurpleAmount = 1, DefringePurpleHueLo = 1, DefringePurpleHueHi = 1,
    DefringeGreenAmount = 1, DefringeGreenHueLo = 1, DefringeGreenHueHi = 1 }
local function stepBy(param, delta)
    local now = Develop.getValue(param)
    if type(now) ~= 'number' then error('Lightroom gives no value for ' .. param) end
    local lo, hi = Develop.getRange(param)
    local to = now + delta
    if type(lo) == 'number' and to < lo then to = lo end
    if type(hi) == 'number' and to > hi then to = hi end
    Develop.setValue(param, to)
end
withArgument.MaskAdd = { 'develop', maskChange('addToCurrentMask') }
withArgument.MaskSubtract = { 'develop', maskChange('subtractFromCurrentMask') }
-- Reads a preset file ("s = { ... }") as data only: strings, numbers, true/false/nil,
-- tables and LOC/ZSTR "..." titles. Nothing in the file is ever run as code.
local function readPreset(text)
    local pos, len = 1, #text
    local function fail(what) error('Export preset unreadable: ' .. what .. ' at character ' .. pos) end
    local function skip()
        while pos <= len do
            local s, e = text:find('^%s+', pos)
            if s then pos = e + 1
            elseif text:sub(pos, pos + 1) == '--' then
                local level = text:match('^%-%-%[(=*)%[', pos)
                if level then
                    local _, close = text:find(']' .. level .. ']', pos, true)
                    if not close then fail('comment') end
                    pos = close + 1
                else
                    local nl = text:find('\n', pos, true)
                    pos = nl and nl + 1 or len + 1
                end
            else return end
        end
    end
    local escapes = { n = '\n', t = '\t', r = '\r', a = '\a', b = '\b', f = '\f', v = '\v', ['\\'] = '\\', ['"'] = '"', ["'"] = "'", ['\n'] = '\n' }
    local function str()
        local quote = text:sub(pos, pos)
        local level = text:match('^%[(=*)%[', pos)
        if level then
            local open = pos + #level + 2
            local _, close = text:find(']' .. level .. ']', open, true)
            if not close then fail('text') end
            local body = text:sub(open, close - #level - 2)
            pos = close + 1
            return (body:gsub('^\r?\n', ''))
        end
        pos = pos + 1
        local out = {}
        while true do
            if pos > len then fail('text') end
            local c = text:sub(pos, pos)
            if c == quote then pos = pos + 1; return table.concat(out) end
            if c == '\\' then
                local n = text:sub(pos + 1, pos + 1)
                local digits = text:match('^%d%d?%d?', pos + 1)
                if digits then out[#out + 1] = string.char(tonumber(digits) % 256); pos = pos + 1 + #digits
                elseif escapes[n] then out[#out + 1] = escapes[n]; pos = pos + 2
                else fail('character after \\') end
            else out[#out + 1] = c; pos = pos + 1 end
        end
    end
    local value
    local depth = 0
    local function tbl()
        depth = depth + 1
        if depth > 20 then fail('too deep') end
        pos = pos + 1
        local t, n = {}, 0
        while true do
            skip()
            local c = text:sub(pos, pos)
            if c == '}' then pos = pos + 1; depth = depth - 1; return t end
            local key
            if c == '[' and not text:match('^%[=*%[', pos) then
                pos = pos + 1; skip(); key = value(); skip()
                if text:sub(pos, pos) ~= ']' then fail(']') end
                pos = pos + 1; skip()
                if text:sub(pos, pos) ~= '=' then fail('=') end
                pos = pos + 1
            else
                local name, e = text:match('^([%a_][%w_]*)%s*=()', pos)
                if name and text:sub(e, e) ~= '=' then key = name; pos = e end
            end
            if key == nil then n = n + 1; key = n end
            t[key] = value()
            skip()
            c = text:sub(pos, pos)
            if c == ',' or c == ';' then pos = pos + 1
            elseif c ~= '}' then fail('} or ,') end
        end
    end
    value = function()
        skip()
        local c = text:sub(pos, pos)
        if c == '{' then return tbl() end
        if c == '"' or c == "'" or text:match('^%[=*%[', pos) then return str() end
        local word, e = text:match('^([%a_][%w_]*)()', pos)
        if word == 'true' then pos = e; return true end
        if word == 'false' then pos = e; return false end
        if word == 'nil' then pos = e; return nil end
        if word == 'LOC' or word == 'ZSTR' then
            pos = e; skip()
            local s = str()
            -- "$$$/Key=Shown text": the text after the first "="
            return s:match('^%$%$%$[^=]*=(.*)$') or s
        end
        local num = text:match('^%-?0[xX]%x+', pos) or text:match('^%-?%d*%.?%d+[eE][%+%-]?%d+', pos) or text:match('^%-?%d*%.?%d+', pos)
        if num and tonumber(num) then pos = pos + #num; return tonumber(num) end
        fail('value')
    end
    skip()
    local _, e = text:find('^s%s*=', pos)
    if e then pos = e + 1 else local _, r = text:find('^return%s', pos); if r then pos = r + 1 end end
    local result = value()
    skip()
    if pos <= len then fail('extra text') end
    return result
end
-- Export with a saved export preset ("Folder/Name", from Lightroom's Export Presets).
-- Only a preset file right inside one of the preset folders is accepted.
withArgument.Export = { 'photo', function(arg)
    local folder, name = arg:match('^([^/]+)/([^/]+)$')
    if not folder or folder == '.' or folder == '..' or name == '.' or name == '..' or arg:find('%z') then
        error('Unknown export preset: ' .. arg)
    end
    local base = Paths.getStandardFilePath('appData') .. '/Export Presets/'
    local path = base .. folder .. '/' .. name .. '.lrtemplate'
    local code = readText(path)
    if not code then error('Export preset not found: ' .. arg) end
    if #code > 2000000 then error('Export preset too large: ' .. arg) end
    local ok, preset = pcall(readPreset, (code:gsub('^\239\187\191', '')))
    if not ok then error((tostring(preset):gsub('^.-Export preset', 'Export preset')) .. ' (' .. arg .. ')') end
    local stored = type(preset) == 'table' and type(preset.value) == 'table' and preset.value
    if not stored then error('Export preset unreadable: ' .. arg) end
    -- presets store the settings without the LR_ prefix an export session wants
    local settings = {}
    for k, v in pairs(stored) do
        if type(k) == 'string' and k:sub(1, 3) ~= 'LR_' then settings['LR_' .. k] = v else settings[k] = v end
    end
    local catalog = Application.activeCatalog()
    local photos = catalog:getTargetPhotos()
    local Export = import 'LrExportSession'
    -- at most two exports at a time (also across a reload of this bridge): pressing
    -- the export button again and again never piles up export jobs
    local running = _G.ctnextExports or 0
    if running >= 2 then error('Two exports of CTnext are already running; wait until they are done.') end
    _G.ctnextExports = running + 1
    -- its own task: the console keeps working while Lightroom exports
    Tasks.startAsyncTask(function()
        local ok, err = Tasks.pcall(function()
            Export({ photosToExport = photos, exportSettings = settings }):doExportOnCurrentTask()
        end)
        _G.ctnextExports = math.max(0, (_G.ctnextExports or 1) - 1)
        if not ok then
            local f = io.open(Paths.child(root, 'error'), 'w')
            if f then f:write('Export failed: ' .. tostring(err)); f:close() end
        end
    end)
end }
-- Crop to a ratio such as 16:9, as large as fits, around the present crop's centre.
-- The long side of the ratio follows the photo's long side.
withArgument.Aspect = { 'develop', function(arg)
    local a, b = arg:match('^(%d+):(%d+)$')
    a, b = tonumber(a), tonumber(b)
    if not a or not b or a == 0 or b == 0 then error('Unknown ratio: ' .. arg) end
    local photo = Application.activeCatalog():getTargetPhoto()
    local dim = photo:getRawMetadata('dimensions') or {}
    local W, H = dim.width or 3, dim.height or 2
    local ratio = math.max(a, b) / math.min(a, b)
    if H > W then ratio = 1 / ratio end
    local w, h = W, W / ratio
    if h > H then h, w = H, H * ratio end
    local nw, nh = w / W, h / H
    local l, r = Develop.getValue('CropLeft'), Develop.getValue('CropRight')
    local t, bt = Develop.getValue('CropTop'), Develop.getValue('CropBottom')
    local cx = clamp((l + r) / 2, nw / 2, 1 - nw / 2)
    local cy = clamp((t + bt) / 2, nh / 2, 1 - nh / 2)
    Develop.setValue('CropLeft', cx - nw / 2); Develop.setValue('CropRight', cx + nw / 2)
    Develop.setValue('CropTop', cy - nh / 2); Develop.setValue('CropBottom', cy + nh / 2)
end }

-- Sliders of the selected mask. Names are tried as written, then with 2012.
local function localName(param)
    for _, name in ipairs({ param, param .. '2012' }) do
        local ok, value = Tasks.pcall(function() return Develop.getValue(name) end)
        if ok and value ~= nil then return name, value end
    end
    error('Choose a mask in Lightroom Classic first.')
end
local function adjustLocal(param, dir)
    local name, value = localName(param)
    if dir == 0 then Develop.setValue(name, 0); return end
    local lo, hi = Develop.getRange(name)
    lo, hi = lo or -100, hi or 100
    Develop.setValue(name, clamp(value + dir * (hi - lo) / 200, lo, hi))
end

-- What CTnext needs to follow Lightroom: the module, or in Develop the selected
-- tool, plus the straighten angle while cropping.
local allowed
-- Where the slider CTnext watches stands (its wheel's dot shows it), and where its 0 is
-- when that lies inside its range: "name=0..1,0..1" (the second part may be empty).
local function slider()
    local name = readText(Paths.child(root, 'watch'))
    if not name or not allowed[name] then return '' end
    local value = Develop.getValue(name)
    local low, high = Develop.getRange(name)
    if type(value) ~= 'number' or type(low) ~= 'number' or type(high) ~= 'number' or high <= low then return '' end
    local zero = ''
    if low < 0 and high > 0 then zero = string.format('%.4f', -low / (high - low)) end
    return name .. '=' .. string.format('%.4f', math.max(0, math.min(1, (value - low) / (high - low)))) .. ',' .. zero
end
local function state()
    local ok, text = Tasks.pcall(function()
        local module = View.getCurrentModuleName() or ''
        if module ~= 'develop' then return module .. '|' end
        local tool = Develop.getSelectedTool() or 'loupe'
        local angle = ''
        if tool == 'crop' then angle = string.format('%.2f', Develop.getValue('straightenAngle') or 0) end
        local ok2, where = Tasks.pcall(slider)
        return tool .. '|' .. angle .. '|' .. (ok2 and where or '')
    end)
    return ok and text or '|'
end
allowed = {
    Texture=true, SplitToningHighlightHue=true, SplitToningHighlightSaturation=true, SplitToningBalance=true, SplitToningShadowHue=true, SplitToningShadowSaturation=true, HueAdjustmentRed=true, SaturationAdjustmentRed=true, LuminanceAdjustmentRed=true, HueAdjustmentOrange=true, SaturationAdjustmentOrange=true, LuminanceAdjustmentOrange=true, HueAdjustmentYellow=true, SaturationAdjustmentYellow=true, LuminanceAdjustmentYellow=true, HueAdjustmentGreen=true, SaturationAdjustmentGreen=true, LuminanceAdjustmentGreen=true, HueAdjustmentAqua=true, SaturationAdjustmentAqua=true, LuminanceAdjustmentAqua=true, HueAdjustmentBlue=true, SaturationAdjustmentBlue=true, LuminanceAdjustmentBlue=true, HueAdjustmentPurple=true, SaturationAdjustmentPurple=true, LuminanceAdjustmentPurple=true, HueAdjustmentMagenta=true, SaturationAdjustmentMagenta=true, LuminanceAdjustmentMagenta=true, GrayMixerRed=true, GrayMixerOrange=true, GrayMixerYellow=true, GrayMixerGreen=true, GrayMixerAqua=true, GrayMixerBlue=true, GrayMixerPurple=true, GrayMixerMagenta=true, DefringePurpleAmount=true, DefringePurpleHueHi=true, DefringePurpleHueLo=true, DefringeGreenAmount=true, DefringeGreenHueHi=true, DefringeGreenHueLo=true, Exposure2012=true, Contrast2012=true, Highlights2012=true,
    Shadows2012=true, Whites2012=true, Blacks2012=true, Temperature=true,
    Tint=true, Clarity2012=true, Vibrance=true, Saturation=true, Dehaze=true,
    PostCropVignetteAmount=true, PostCropVignetteMidpoint=true, PostCropVignetteRoundness=true, PostCropVignetteFeather=true, PostCropVignetteHighlightContrast=true, PostCropVignetteStyle=true, GrainAmount=true, GrainSize=true, GrainFrequency=true, Sharpness=true, SharpenRadius=true, SharpenDetail=true, SharpenEdgeMasking=true, LuminanceSmoothing=true, LuminanceNoiseReductionDetail=true, LuminanceNoiseReductionContrast=true, ColorNoiseReduction=true, ColorNoiseReductionDetail=true, ColorNoiseReductionSmoothness=true, ParametricShadows=true, ParametricDarks=true, ParametricLights=true, ParametricHighlights=true, ParametricShadowSplit=true, ParametricMidtoneSplit=true, ParametricHighlightSplit=true, PerspectiveVertical=true, PerspectiveHorizontal=true, PerspectiveRotate=true, PerspectiveScale=true, PerspectiveAspect=true, PerspectiveX=true, PerspectiveY=true, LensManualDistortionAmount=true, LensProfileDistortionScale=true, LensProfileVignettingScale=true, ShadowTint=true, RedHue=true, RedSaturation=true, GreenHue=true, GreenSaturation=true, BlueHue=true, BlueSaturation=true }
Tasks.startAsyncTask(function()
    local ok, fatal = Tasks.pcall(function()
    Files.createAllDirectories(queue)
    local beat, polls, now, written, checks = 0, 0, '|', nil, 0
    local presetPolls, presetsWritten = 0, nil
    while current() do
        -- the develop presets for CTnext's list: at the start, then every half minute,
        -- and the file only when the list changed
        presetPolls = presetPolls - 1
        if presetPolls <= 0 then
            presetPolls = 600
            local ok, text = Tasks.pcall(function() return presetLines(Application.developPresetFolders()) end)
            if ok and text ~= presetsWritten then
                local f = io.open(Paths.child(root, 'develop-presets'), 'w')
                if f then f:write(text); f:close(); presetsWritten = text end
            end
        end
        checks = checks + 1
        if checks >= 40 then
            checks = 0
            local code = readText(Paths.child(root, 'Init.lua'))
            if code and ownCode and code ~= ownCode then
                ownCode = code
                local start = compile(code)
                if start and setfenv and environment then setfenv(start, environment) end
                if start then Tasks.pcall(start) end
            end
        end
        polls = polls + 1
        if polls >= 4 then polls = 0; now = state() end
        if os.time() ~= beat or now ~= written then
            beat, written = os.time(), now
            local f = io.open(Paths.child(root, 'heartbeat'), 'w')
            if f then f:write('11|' ..tostring(beat) .. '|' .. now); f:close() end
        end
        local pending = {}
        if Files.exists(queue) then
            for path in Files.files(queue) do
                if path:sub(-4) == '.txt' then pending[#pending+1] = path end
            end
        end
        table.sort(pending)
        for _, path in ipairs(pending) do
            local f = io.open(path, 'r')
            if f then
                local body = f:read('*a'); f:close(); Files.delete(path)
                local time, param, direction, hex = body:match('^(%d+)|([%w_]+)|([%-%d]+)|?(%x*)$')
                -- Expired turns must never replay after Lightroom was closed.
                local dir = tonumber(direction)
                local argument = hex and hex ~= '' and unhex(hex) or nil
                local command = commands[param]
                if argument then command = withArgument[param] end
                local isLocal = param and param:match('^local_%a+$') ~= nil
                local valid = dir and ((command and (dir == 0 or (command.adjust and dir >= -2 and dir <= 2)))
                    or ((allowed[param] or isLocal) and dir >= -1 and dir <= 1))
                if time and os.time() - tonumber(time) >= 0 and os.time() - tonumber(time) <= 2 and valid then
                    local ok, err = Tasks.pcall(function()
                        local need = command and command[1] or 'develop'
                        if need ~= 'any' and not Application.activeCatalog():getTargetPhoto() then
                            error('Select a photo in Lightroom Classic first.')
                        end
                        if need == 'develop' and View.getCurrentModuleName() ~= 'develop' then
                            View.switchToModule('develop')
                            Tasks.sleep(0.2)
                        end
                        if argument then command[2](argument, dir)
                        elseif command then command[2](dir)
                        elseif isLocal then adjustLocal(param, dir)
                        elseif fineStep[param] and dir ~= 0 then stepBy(param, dir * fineStep[param])
                        elseif direction == '-1' then Develop.decrement(param)
                        elseif direction == '1' then Develop.increment(param)
                        elseif direction == '0' then Develop.resetToDefault(param) end
                    end)
                    if ok then Files.delete(Paths.child(root, 'error')) end
                    if not ok then
                        local errorFile = io.open(Paths.child(root, 'error'), 'w')
                        if errorFile then errorFile:write(tostring(err)); errorFile:close() end
                    end
                end
            end
        end
        Tasks.sleep(0.05)
    end
    end)
    -- A newer bridge owns the heartbeat once it has taken over.
    if current() then
        _G.ctnextGeneration = generation + 1
        Files.delete(Paths.child(root, 'heartbeat'))
    end
    if not ok then
        local f = io.open(Paths.child(root, 'error'), 'w')
        if f then f:write(tostring(fatal)); f:close() end
    end
end)
