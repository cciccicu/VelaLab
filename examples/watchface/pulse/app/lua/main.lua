local lv = require("lvgl")

local root = lv.Object(nil, {
  w = 212, h = 520, align = lv.ALIGN.CENTER,
  bg_opa = 255, bg_color = 0x061229, border_width = 0, radius = 0, pad_all = 0,
})
root:clear_flag(lv.FLAG.SCROLLABLE)

local function label(text, y, size, color)
  return lv.Label(root, {
    text = text, text_color = color,
    text_font = lv.Font("montserrat", size, "normal"),
    align = { type = lv.ALIGN.TOP_MID, y_ofs = y },
  })
end

local heading = label("P U L S E", 104, 16, 0x64E4CD)
local clock = label(os.date("%H:%M:%S"), 166, 24, 0xFFFFFF)
local count = label("TICK 0", 300, 16, 0xFFCD89)
local bars = {}
for i = 1, 8 do
  bars[i] = lv.Object(root, {
    w = 12, h = 36, x = 26 + (i - 1) * 19, y = 230,
    radius = 5, border_width = 0, bg_opa = 255, bg_color = 0x213854,
  })
end
local footer = label("LUA / 466", 384, 16, 0x90A6CF)

local ticks = 0
local function update()
  ticks = ticks + 1
  clock:set({ text = os.date("%H:%M:%S") })
  count:set({ text = "TICK " .. ticks })
  local filled = (ticks - 1) % #bars + 1
  for i, bar in ipairs(bars) do
    bar:set({ bg_color = i <= filled and 0x64E4CD or 0x213854 })
  end
end

local timer = lv.Timer({ period = 1000, repeat_count = -1, cb = update })
timer:resume()
