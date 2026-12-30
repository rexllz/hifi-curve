--!nonstrict
-- Noctalia draws this panel. The Rust helper owns all device and session changes.
local tool = noctalia.expandPath("~/.local/bin/hifi-control")
local data, failure, open, busy, reading = nil, nil, false, false, false
local round = 0
local render
local options = {
  { label = noctalia.tr("off"), value = "off" },
  { label = noctalia.tr("balanced"), value = "balanced" },
  { label = noctalia.tr("air"), value = "air" },
  { label = noctalia.tr("game"), value = "game" },
  { label = noctalia.tr("reference"), value = "reference" },
}
local function rate(hz)
  return hz and (hz / 1000 .. " kHz") or "—"
end

local function option_value(first, second)
  if type(second) == "string" then
    for _, opt in ipairs(options) do
      if opt.value == second then return opt.value end
    end
  end
  local idx = tonumber(first)
  if idx ~= nil then
    local opt = options[idx + 1]
    if opt then return opt.value end
  end
  if type(first) == "string" then
    for _, opt in ipairs(options) do
      if opt.value == first then return opt.value end
    end
  end
  return nil
end

local function request(cmd)
  local read = cmd == "status"
  if busy or (read and reading) then return end
  if read then
    reading = true
  else
    busy, failure = true, nil
    render()
  end
  if not noctalia.runAsync({ tool, cmd }, function(result)
    if read then
      reading = false
    else
      busy = false
      round += 1
    end
    if not open or (read and busy) then return end
    if result.exitCode ~= 0 then
      failure = result.stderr ~= "" and noctalia.string.trim(result.stderr) or noctalia.tr("missing")
    elseif cmd ~= "web" then
      data = noctalia.json.decode(result.stdout)
    end
    render()
  end, 15000) then
    reading, busy = false, false
    round += 1
    failure = noctalia.tr("missing")
    render()
  end
end

render = function()
  local rows = {
    ui.row({ gap = 9, align = "center" }, {
      ui.glyph({ name = "volume", size = 20, color = "primary" }),
      ui.label({ text = noctalia.tr("title"), fontWeight = "semibold", flexGrow = 1 }),
      ui.button({ text = noctalia.tr("web"), controlSize = "sm", enabled = not busy,
        onClick = function() request("web") end }),
    }),
  }
  if failure then
    table.insert(rows, ui.label({ text = failure, maxLines = 4, color = "error" }))
  end
  if data then
    local sink, mode = data.sink, data.profile
    local detail = noctalia.tr("idle")
    if not sink or not sink.eligible then
      detail = noctalia.tr("unavailable")
    elseif sink.running then
      if sink.active_filter_channels == 2 and sink.streams_into_filter > 0 then
        detail = noctalia.tr(sink.effective_profile or mode) .. "  ·  " .. rate(sink.filter_rate_hz) .. "  →  " .. rate(sink.rate_hz)
        if sink.effective_profile and sink.effective_profile ~= mode then
          detail ..= noctalia.tr("fallback")
        elseif sink.algorithmic_delay_frames and sink.filter_rate_hz then
          detail ..= string.format("  ·  %.2f ms", sink.algorithmic_delay_frames * 1000 / sink.filter_rate_hz)
        end
      else
        detail = noctalia.tr("direct") .. rate(sink.rate_hz)
      end
    end
    table.insert(rows, ui.column({ gap = 4, padding = 12, radius = 10, fill = "primary/0.08" }, {
      ui.label({ text = data.name, fontWeight = "semibold", maxLines = 1 }),
      ui.label({ text = detail, color = "on_surface_variant", maxLines = 2 }),
    }))
    local selected = 0
    for i, opt in ipairs(options) do
      if opt.value == mode then selected = i - 1 end
    end
    table.insert(rows, ui.segmented({
      key = "profile-" .. mode .. "-" .. round, options = options, selectedIndex = selected, enabled = not busy,
      onChange = function(first, second)
        local value = option_value(first, second)
        if not value or value == mode then return end
        local high = data.high and (value == "balanced" or value == "reference")
        request(value .. (high and "-high" or ""))
      end,
    }))
    local capable = mode == "balanced" or mode == "reference"
    table.insert(rows, ui.row({ align = "center", gap = 8 }, {
      ui.column({ flexGrow = 1, gap = 2 }, {
        ui.label({ text = noctalia.tr("prefer") }),
        ui.label({ text = capable and noctalia.tr("wired") or noctalia.tr("compatible"), fontSize = 12, color = "on_surface_variant" }),
      }),
      ui.toggle({ key = "rate-" .. tostring(data.high) .. "-" .. round, checked = data.high, enabled = capable and not busy,
        onChange = function(value)
          local high = value == true or value == "true"
          if capable then request(mode .. (high and "-high" or "")) end
        end,
      }),
    }))
    table.insert(rows, ui.row({ align = "center", gap = 8 }, {
      ui.label({ text = busy and noctalia.tr("applying") or noctalia.tr("temporary"), color = "on_surface_variant", flexGrow = 1 }),
      ui.button({ text = (data.muted and noctalia.tr("unmute") or noctalia.tr("mute")) .. " · " .. tostring(data.volume or "—") .. "%",
        variant = "ghost", controlSize = "sm", enabled = not busy,
        onClick = function() request("mute") end }),
    }))
  elseif not failure then
    table.insert(rows, ui.label({ text = noctalia.tr("loading") }))
  end
  panel.render(ui.column({ padding = 16, gap = 14, radius = 14, fill = "surface_container" }, rows))
end

function onOpen()
  open, failure = true, nil
  noctalia.setUpdateInterval(3000)
  render()
  request("status")
end

function onClose()
  open = false
end

function update()
  if open then request("status") end
end
