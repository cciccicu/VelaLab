-- Clock and session stopwatch. The only packaged artwork is a digit set.
local lv = require("lvgl")
local data = require("dataman")
local w, h = lv.HOR_RES(), lv.VER_RES()
local ink, green, orange, paper = 0x111725, 0x8DE9C1, 0xFF955B, 0xFFF7E8
local root = lv.Object(nil, {
  w = w, h = h, bg_color = ink, bg_opa = 255, radius = 0,
  pad_all = 0, border_width = 0, align = lv.ALIGN.CENTER,
})
root:clear_flag(lv.FLAG.CLICKABLE)
root:clear_flag(lv.FLAG.SCROLLABLE)
root:add_flag(lv.FLAG.EVENT_BUBBLE)

local function label(parent, text, dy, size, color)
  local obj = lv.Label(parent, {
    text = text, text_color = color, text_font = lv.Font("montserrat", size, "normal"),
    align = { type = lv.ALIGN.CENTER, y_ofs = dy },
  })
  obj:clear_flag(lv.FLAG.CLICKABLE)
  return obj
end

local function box(x, dy, width, height, radius, color)
  local obj = lv.Object(root, {
    x = x, y = h // 2 + dy, w = width, h = height, radius = radius,
    bg_color = color, bg_opa = 255, border_width = 0, pad_all = 0,
  })
  obj:clear_flag(lv.FLAG.SCROLLABLE)
  obj:clear_flag(lv.FLAG.CLICKABLE)
  obj:add_flag(lv.FLAG.EVENT_BUBBLE)
  return obj
end

local day = label(root, os.date("%a   %d %b"):upper(), -150, 16, green)
local x0 = w // 2
local clock, last = {}, ""
for i, dx in ipairs({ -83, -44, 9, 48 }) do
  clock[i] = root:Image {
    x = x0 + dx, y = h // 2 - 122, src = SCRIPT_PATH .. "clock/000.png",
  }
  clock[i]:clear_flag(lv.FLAG.CLICKABLE)
end
for _, dy in ipairs({ -110, -92 }) do box(x0 - 3, dy, 6, 6, 3, orange) end

local marks = {}
for i = 1, 12 do
  marks[i] = box(x0 - 82 + 14 * (i - 1), -57, 10, 5, 2, 0x394052)
end
local battery = label(root, "K I T E", -29, 16, green)
data.subscribe("systemStatusBattery", root, function(_, v)
  battery:set({ text = "K I T E    /    " .. (v // 256) .. "%" })
end)

-- Use fixed cells for the timer too. Some system fonts only exist
-- at a few sizes. Keep an optional pair of hour cells in reserve.
local cells = {}
for i = 1, 8 do
  cells[i] = root:Image { src = SCRIPT_PATH .. "lap/000.png", y = h // 2 - 1 }
  cells[i]:add_flag(lv.FLAG.HIDDEN)
end
local previous = ""
local function show(s)
  if previous == s then return end
  for i, cell in ipairs(cells) do
    if i > #s then
      cell:add_flag(lv.FLAG.HIDDEN)
    else
      local c = s:sub(i, i)
      local id = c == ":" and "010" or ("00" .. c)
      cell:set({ x = x0 - (23 * #s) // 2 + (i - 1) * 23, src = SCRIPT_PATH .. "lap/" .. id .. ".png" })
      cell:clear_flag(lv.FLAG.HIDDEN)
    end
  end
  previous = s
end
show("00:00")
local split = label(root, "STOPWATCH", 53, 16, 0xA5B1C6)
local started, bank, lap = nil, 0, 0

local function elapsed()
  if not started then return bank end
  return bank + math.max(0, os.time() - started)
end

local function duration(n)
  local mmss = string.format("%02d:%02d", n // 60 % 60, n % 60)
  if n < 3600 then return mmss end
  return string.format("%02d:", n // 3600 % 100) .. mmss
end

local function button(x, word, bg, fg, click)
  local key = box(x, 88, 82, 50, 25, bg)
  local text = label(key, word, 0, 16, fg)
  key:add_flag(lv.FLAG.CLICKABLE)
  key:onevent(lv.EVENT.CLICKED, click)
  return text
end

local toggle, mark
toggle = button(x0 - 86, "START", orange, ink, function()
  if started then
    bank, started = elapsed(), nil
    show(duration(bank))
    toggle:set({ text = "GO" })
    mark:set({ text = "RESET" })
  else
    started = os.time()
    toggle:set({ text = "STOP" })
    mark:set({ text = "LAP" })
  end
end)
mark = button(x0 + 4, "RESET", 0x2B354B, paper, function()
  if started then
    lap = lap + 1
    local stamp = duration(elapsed())
    show(stamp)
    split:set({ text = "LAP " .. lap .. "    " .. stamp })
  else
    bank, lap = 0, 0
    show("00:00")
    split:set({ text = "STOPWATCH" })
    toggle:set({ text = "START" })
  end
end)

local function tick()
  local now = os.date("%H%M")
  for i = 1, 4 do
    local n = now:sub(i, i)
    if n ~= last:sub(i, i) then
      clock[i]:set({ src = SCRIPT_PATH .. "clock/00" .. n .. ".png" })
    end
  end
  if now ~= last then
    day:set({ text = os.date("%a   %d %b"):upper() })
    last = now
  end
  local active = tonumber(os.date("%S")) // 5 + 1
  for i, obj in ipairs(marks) do
    obj:set({ bg_color = i < active and green or (i == active and orange or 0x394052) })
  end
  if started then show(duration(elapsed())) end
end

tick()
local timer = lv.Timer({ period = 1000, repeat_count = -1, cb = tick })
timer:resume()
