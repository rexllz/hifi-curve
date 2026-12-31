--!nonstrict
-- Noctalia draws this panel. The Rust helper owns all device and session changes.
local tool = noctalia.expandPath("~/.local/bin/hifi-control")
local data, failure, open, busy, reading = nil, nil, false, false, false
local round, sequence = 0, 0
local render
local function rate(hz)
  return hz and (hz / 1000 .. " kHz") or "—"
end

local function request(cmd)
  local read = cmd == "status"
  if busy or (read and reading) then return end
  sequence += 1
  local ticket = sequence
  if read then
    reading = true
  else
    busy, reading, failure = true, false, nil
    render()
  end
  if not noctalia.runAsync({ tool, cmd }, function(result)
    if ticket ~= sequence then return end
    if read then
      reading = false
    else
      busy = false
      round += 1
    end
    if not open or (read and busy) then return end
    if result.exitCode ~= 0 then
      if read then data = nil end
      failure = result.stderr ~= "" and noctalia.string.trim(result.stderr) or noctalia.tr("missing")
    elseif cmd ~= "web" then
      data = noctalia.json.decode(result.stdout)
      failure = nil
    end
    render()
  end, 15000) then
    reading, busy = false, false
    if read then data = nil end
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
    local sink, route = data.sink, data.playback
    -- Keep the output tied to this rendering, even during a later poll.
    local output = data.output_ref
    local detail = route.detail
    if route.live and route.source_rates and route.source_rates ~= "" then detail ..= " · In " .. route.source_rates end
    local transport = route.transport or data.codec
    local path = {
      ui.label({ text = data.name, fontWeight = "semibold", maxLines = 1 }),
      ui.label({ text = detail, color = route.adding and "primary" or "on_surface_variant", maxLines = 2 }),
    }
    if route.pcm then
      table.insert(path, ui.label({ text = route.pcm, fontSize = 12, color = "on_surface_variant", maxLines = 3 }))
    end
    table.insert(path, ui.label({ text = (transport and (transport .. " · ") or "") .. route.reason,
      fontSize = 12, color = "on_surface_variant", maxLines = transport and 3 or 2 }))
    if route.latency_note then
      table.insert(path, ui.label({ text = route.latency_note, fontSize = 12, color = "primary", maxLines = 3 }))
    end
    if route.peak_warning then
      table.insert(path, ui.label({ text = route.peak_warning, fontSize = 12, color = "error", maxLines = 3 }))
    end
    table.insert(rows, ui.column({ gap = 4, padding = 12, radius = 10, fill = "primary/0.08" }, path))
    if #data.other_outputs > 0 then
      local extra = {}
      for _, other in ipairs(data.other_outputs) do
        table.insert(extra, other.line or ("Output " .. tostring(other.id) .. " · " .. other.playback.detail))
      end
      table.insert(rows, ui.label({ text = table.concat(extra, "  /  "), fontSize = 12, maxLines = 3, color = "on_surface_variant" }))
    end
    local editable = not data.foreground and not busy
    if data.foreground then
      table.insert(rows, ui.label({ text = "Foreground session · Stop it in the terminal to edit effects.", fontSize = 12, maxLines = 2 }))
    end
    if data.can_retry then
      table.insert(rows, ui.button({ text = "Filter unavailable · Retry session", enabled = not busy,
        onClick = function() request("retry") end }))
    end
    if data.legacy then
      table.insert(rows, ui.button({ text = noctalia.tr("legacy"), enabled = editable,
        onClick = function() request("off") end }))
    end
    local function effect(id, checked, help, enabled)
      table.insert(rows, ui.row({ align = "center", gap = 8 }, {
        ui.column({ flexGrow = 1, gap = 2 }, {
          ui.label({ text = noctalia.tr(id) }),
          ui.label({ text = help, fontSize = 12, color = "on_surface_variant", maxLines = 1 }),
        }),
        ui.toggle({ key = id .. "-" .. tostring(checked) .. "-" .. round, checked = checked, enabled = enabled and editable,
          onChange = function(value)
            local on = value == true or value == "true"
            if on ~= checked then request(id .. (on and "-on" or "-off")) end
          end,
        }),
      }))
    end
    local tuning = (not data.foreground and data.eq_readable ~= false) and route.eq_note or nil
    effect("eq", data.eq_on, tuning or (sink and sink.autoeq) or noctalia.tr("eq_help"), true)
    local model = data.film and "Air 2 Film" or data.preferred_adaptive and "Air 2" or "Classic"
    effect("air", data.air_on, model .. " · 48 kHz CPU", true)
    if not data.legacy then
      local high = sink and sink.best_high_rate_hz
      local help = high and ("Wired · up to " .. rate(high)) or "Wired devices only"
      effect("high", data.high, help, data.profile ~= "off")
    end
    if data.air_on and not data.legacy then
      local function choice(title, command, current)
        return ui.button({ text = title, controlSize = "sm", variant = current and "primary" or "ghost",
          enabled = editable, onClick = function() if not current then request(command) end end })
      end
      table.insert(rows, ui.row({ align = "center", gap = 6 }, {
        choice("Classic", "adaptive-off", not data.adaptive),
        choice("Air 2", "adaptive-on", data.adaptive and not data.film),
        choice("Film · ~90 ms", "film-on", data.film),
      }))
      if route.analysis then
        table.insert(rows, ui.label({ text = route.analysis, fontSize = 12, maxLines = 2 }))
      end
      if route.addition then
        table.insert(rows, ui.label({ text = route.addition, fontSize = 12, maxLines = 2 }))
      end
      if data.film then
        table.insert(rows, ui.label({ text = "Film buffers all apps. Choose Air 2 for games.", fontSize = 12, maxLines = 2 }))
      end
    else
      table.insert(rows, ui.button({ text = "Auto · EQ + Air 2 + high rates", controlSize = "sm", enabled = editable,
        onClick = function() request("auto") end }))
    end
    table.insert(rows, ui.row({ align = "center", gap = 6 }, {
      ui.button({ text = "‹", controlSize = "sm", enabled = editable,
        onClick = function() request("preset-prev") end }),
      ui.label({ text = data.eq_detail or data.preset, fontWeight = "semibold", flexGrow = 1, maxLines = 1 }),
      ui.button({ text = "›", controlSize = "sm", enabled = editable,
        onClick = function() request("preset-next") end }),
    }))
    table.insert(rows, ui.row({ align = "center", gap = 6 }, {
      ui.button({ text = "Play original", controlSize = "sm", enabled = not busy,
        onClick = function() request("demo-play") end }),
      ui.button({ text = "Play 10 kHz cut", controlSize = "sm", enabled = not busy,
        onClick = function() request("demo-limited") end }),
      ui.button({ text = "Stop", controlSize = "sm", enabled = not busy and data.demo,
        onClick = function() request("demo-stop") end }),
    }))
    table.insert(rows, ui.row({ align = "center", gap = 8 }, {
      ui.button({ text = busy and noctalia.tr("applying") or "Turn off", controlSize = "sm", enabled = editable and data.profile ~= "off",
        onClick = function() request("off") end }),
      ui.label({ text = "Session", fontSize = 12, color = "on_surface_variant", flexGrow = 1 }),
      ui.button({ key = "mute-" .. (output or "none"), text = (data.muted and noctalia.tr("unmute") or noctalia.tr("mute")) .. " · " .. tostring(data.volume or "—") .. "%",
        variant = "ghost", controlSize = "sm", enabled = not busy and data.volume ~= nil and output ~= nil,
        onClick = function() if output then request("mute/" .. output) end end }),
    }))
  elseif not failure then
    table.insert(rows, ui.label({ text = noctalia.tr("loading") }))
  end
  panel.render(ui.column({ padding = 15, gap = 9, radius = 14, fill = "surface_container" }, rows))
end

function onOpen()
  open, failure, data = true, nil, nil
  noctalia.setUpdateInterval(2000)
  render()
  request("status")
end

function onClose()
  sequence += 1
  open, busy, reading = false, false, false
end

function update()
  if open then request("status") end
end
