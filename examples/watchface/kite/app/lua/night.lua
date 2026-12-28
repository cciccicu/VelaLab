-- Leave seconds, animation and touch controls off the low-power page.
local lv = require("lvgl")
local data = require("dataman")
local w, h = lv.HOR_RES(), lv.VER_RES()
local root = lv.Object(nil, {
  w = w, h = h, align = lv.ALIGN.CENTER,
  bg_color = 0, bg_opa = 255, border_width = 0, radius = 0, pad_all = 0,
})
local cells = {}
for i = 1, 5 do
  cells[i] = root:Image {
    x = (w - 113) // 2 + 23 * (i - 1), y = (h - 32) // 2,
    src = SCRIPT_PATH .. "lap/000.png", img_opa = 130,
  }
end
local hour, minute = tonumber(os.date("%H")), tonumber(os.date("%M"))
local function refresh()
  local now = string.format("%02d:%02d", hour, minute)
  for i, cell in ipairs(cells) do
    local id = i == 3 and "010" or ("00" .. now:sub(i, i))
    cell:set({ src = SCRIPT_PATH .. "lap/" .. id .. ".png" })
  end
end
refresh()
data.subscribe("timeHour", root, function(_, v) hour = v // 256; refresh() end)
data.subscribe("timeMinute", root, function(_, v) minute = v // 256; refresh() end)
