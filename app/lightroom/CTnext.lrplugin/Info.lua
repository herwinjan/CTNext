-- The menu item, in the language Lightroom is in: English here, Dutch in
-- TranslatedStrings_nl.txt. CTnext finds the item by these two names (reconnect in
-- lightroom.rs): a new language goes there too.
local connect = LOC '$$$/CTnext/Connect=Connect CTnext'

return {
    LrSdkVersion = 6.0,
    LrSdkMinimumVersion = 6.0,
    LrToolkitIdentifier = 'app.ctnext.lightroom',
    LrPluginName = 'CTnext',
    LrInitPlugin = 'Init.lua',
    LrForceInitPlugin = true,
    LrShutdownPlugin = 'Shutdown.lua',
    LrLibraryMenuItems = { { title = connect, file = 'Init.lua' } },
    LrExportMenuItems = { { title = connect, file = 'Init.lua' } },
    VERSION = { major = 1, minor = 1, revision = 0 },
}
