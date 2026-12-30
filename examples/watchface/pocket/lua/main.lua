-- One script, three views. Counts belong to this instance of the watch face.
-- VWF draws the clock and owns the shortcut below this card.
local lv = require("lvgl")
local w, h = lv.HOR_RES(), lv.VER_RES()
local width = math.min(w - 20, 284)
local face = lv.Font("MiSans-Demibold", w <= 212 and 20 or 24, "normal")
local ink, panel, key = 0x09222D, 0x102D3A, 0x214454
local white, aqua, gold = 0xF3F8FF, 0x66F0D4, 0xFFC47D

local function box(parent, x, y, width, height, radius, color)
  local obj = lv.Object(parent, {
    x = x, y = y, w = width, h = height, radius = radius,
    pad_all = 0, border_width = 0, bg_color = color, bg_opa = 255,
  })
  obj:clear_flag(lv.FLAG.SCROLLABLE)
  obj:clear_flag(lv.FLAG.CLICKABLE)
  return obj
end

local function label(parent, text, dy, color)
  local obj = lv.Label(parent, {
    text = text, text_color = color, text_font = face,
    align = { type = lv.ALIGN.CENTER, y_ofs = dy },
  })
  obj:clear_flag(lv.FLAG.CLICKABLE)
  return obj
end

local function button(parent, y, text, color, click)
  local btn = box(parent, 12, y, width - 24, 48, 24, color)
  label(btn, text, 0, color == key and white or ink)
  btn:add_flag(lv.FLAG.CLICKABLE)
  btn:onevent(lv.EVENT.CLICKED, click)
end

local function card()
  local obj = box(nil, (w - width) // 2, h // 2 - 100, width, 200, 26, panel)
  obj:add_flag(lv.FLAG.HIDDEN)
  return obj
end

-- Keep one set of controls per view. Change visibility, not event bindings.
local home, menu, detail = card(), card(), card()
local current
local function show(view)
  if current then current:add_flag(lv.FLAG.HIDDEN) end
  current = view
  current:clear_flag(lv.FLAG.HIDDEN)
end

local cups = { title = "WATER", count = 0 }
local breaks = { title = "BREAKS", count = 0 }
local selected
local drop = home:Image { x = width // 2 - 16, y = 14, src = SCRIPT_PATH .. "drop.bin" }
drop:clear_flag(lv.FLAG.CLICKABLE)
local water = label(home, "", -28, white)
local rest = label(home, "", 4, gold)
button(home, 138, "COUNTERS  >", aqua, function() show(menu) end)

local function summary()
  water:set({ text = cups.count .. (cups.count == 1 and " cup" or " cups") })
  rest:set({ text = breaks.count .. (breaks.count == 1 and " break" or " breaks") })
  show(home)
end

local total = label(detail, "", -64, white)
local function update()
  total:set({ text = selected.title .. "   " .. selected.count })
end

local function open(counter)
  selected = counter
  update()
  show(detail)
end

button(menu, 16, "WATER", aqua, function() open(cups) end)
button(menu, 76, "BREAKS", gold, function() open(breaks) end)
button(menu, 136, "<  HOME", key, summary)

button(detail, 68, "+ 1", aqua, function()
  selected.count = selected.count + 1
  update()
end)
button(detail, 136, "<  BACK", key, function() show(menu) end)
summary()
