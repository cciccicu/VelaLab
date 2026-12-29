-- The watchface owns the upper half. Do not cover the native clock.
local lv = require("lvgl")
local root = lv.Object(nil, {
  w = 212, h = 520, align = lv.ALIGN.CENTER, bg_opa = 0,
  radius = 0, border_width = 0, pad_all = 0,
})
root:clear_flag(lv.FLAG.SCROLLABLE)

local function label(value, y, size)
  return lv.Label(root, {
    text = value, text_color = 0xFABB72,
    text_font = lv.Font("MiSans-Demibold", size, "normal"),
    align = { type = lv.ALIGN.TOP_MID, y_ofs = y },
  })
end

local count = label("00", 294, 44)
label("L U A", 386, 16)
local dots = {}
for i = 1, 5 do
  dots[i] = lv.Object(root, {
    w = 10, h = 10, x = 61 + (i - 1) * 20, y = 361,
    radius = 5, border_width = 0, bg_opa = 255, bg_color = 0x533D2A,
  })
end

-- Count timer callbacks independently of the wall clock.
local ticks = 0
local timer = lv.Timer({
  period = 1000,
  repeat_count = -1,
  cb = function()
    ticks = ticks + 1
    count:set({ text = string.format("%02d", ticks % 100) })
    for i, dot in ipairs(dots) do
      dot:set({ bg_color = (ticks % 5 + 1 == i) and 0xFABB72 or 0x533D2A })
    end
  end,
})
timer:resume()
