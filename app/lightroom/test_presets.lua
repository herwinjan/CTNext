-- The export preset reader in Init.lua reads data only: run with `lua app/lightroom/test_presets.lua`
local code = assert(io.open('app/lightroom/CTnext.lrplugin/Init.lua')):read('*a')
local source = assert(code:match('\n(local function readPreset.-\nend)\n'))
local readPreset = assert((loadstring or load)(source .. '\nreturn readPreset'))()

local t = readPreset([===[
s = {
	id = "X",
	title = LOC "$$$/Some/Key=Shown title",
	other = ZSTR "$$$/Other=Two",
	value = {
		a = -1.5e2, b = 0x10, c = "q\"\n\65", [ "d.e" ] = { 1, 2, 3 },
		f = [==[raw]]x]==], g = nil, h = true; i = 'single',
	}, -- a comment
	--[[ a long
	comment ]]
	version = 0,
}
]===])
assert(t.title == 'Shown title' and t.other == 'Two' and t.id == 'X' and t.version == 0)
local v = t.value
assert(v.a == -150 and v.b == 16 and v.c == 'q"\nA' and #v['d.e'] == 3 and v.f == 'raw]]x' and v.h == true and v.i == 'single')
-- anything that is code, not data, is refused without running it
_G.ran = false
for _, bad in ipairs({
    's = { a = os.exit(1) }', 's = { a = (function() _G.ran = true end)() }', 's = { a = "x" .. "y" }',
    's = {', 's = { [[x', 's = { a = 1 } os.exit(1)', 's = { a = b }', 's = { a = 1 + 2 }',
    's = ' .. string.rep('{', 50) .. string.rep('}', 50),
}) do
    assert(not pcall(readPreset, bad), bad)
end
assert(_G.ran == false)
print('Presets: data is read, code is refused')
