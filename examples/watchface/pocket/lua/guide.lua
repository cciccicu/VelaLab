-- This file is opened by a native hotspot on firmware with lua_shortcuts.
-- It owns a different root. It cannot reach the counters in main.lua.
local lv = require("lvgl")
local w, h = lv.HOR_RES(), lv.VER_RES()
local root = lv.Object(nil, {
  w = w, h = h, align = lv.ALIGN.CENTER, bg_color = 0x0E1E29, bg_opa = 255,
  border_width = 0, radius = 0, pad_all = 0,
})
root:clear_flag(lv.FLAG.SCROLLABLE)
root:clear_flag(lv.FLAG.CLICKABLE)

local function line(y, text, size, color)
  return lv.Label(root, {
    text = text, text_font = lv.Font("MiSans-Demibold", size, "normal"), text_color = color,
    align = { type = lv.ALIGN.CENTER, y_ofs = y },
  })
end

line(-104, "POCKET", 16, 0x62F4CF)
line(-66, "Guide", 32, 0xF3F8FF)
line(-8, "Pick a counter", 20, 0xF3F8FF)
line(18, "and tap + 1.", 20, 0xF3F8FF)
line(86, "Swipe right", 20, 0xFEC87A)
