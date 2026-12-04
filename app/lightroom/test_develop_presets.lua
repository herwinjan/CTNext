-- The list of develop presets the bridge gives CTnext: run with `lua app/lightroom/test_develop_presets.lua`
local code = assert(io.open('app/lightroom/CTnext.lrplugin/Init.lua')):read('*a')
local source = assert(code:match('\n(local function presetLines.-\nend)\n'))
local presetLines = assert((loadstring or load)(source .. '\nreturn presetLines'))()

local function preset(name) return { getName = function() return name end } end
local function folder(name, presets)
    return { getName = function() return name end, getDevelopPresets = function() return presets end }
end

local text = presetLines({
    folder('Mine', { preset('Warm'), preset('B|W'), preset('two\nlines'), preset(''), preset(nil) }),
    folder('Odd|Folder', { preset('Lost') }),
    folder('Line\nFolder', { preset('Lost') }),
    folder('Color', { preset('Vivid') }),
})
-- every line can be found again by the Preset command: folder up to the first "|", then the name
assert(text == 'Mine|Warm\nMine|B|W\nColor|Vivid', text)

-- many presets stay bounded
local many = {}
for i = 1, 6000 do many[i] = preset('P' .. i) end
local _, lines = presetLines({ folder('Big', many) }):gsub('\n', '')
assert(lines + 1 == 5000, lines)
assert(presetLines({}) == '')
print('Develop presets: listed so they can be found again, and bounded')
