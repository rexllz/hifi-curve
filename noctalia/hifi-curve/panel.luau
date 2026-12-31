--!nonstrict
-- Noctalia draws this panel. The Rust helper owns all device and session changes.
local tool = noctalia.expandPath("~/.local/bin/hifi-control")
local data, failure, open, busy, reading = nil, nil, false, false, false
local round = 0
local render
local function rate(hz)
  return hz and (hz / 1000 .. " kHz") or "—"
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
      if sink and sink.wireless then
        local codec = data.codec and (" · " .. data.codec) or ""
        detail = rate(sink.rate_hz) .. codec .. (sink.call and " · Call mode" or "") .. " · Effects off"
      end
    elseif sink.running then
      if sink.active_filter_channels == 2 and sink.streams_into_filter > 0 then
        detail = noctalia.tr(sink.effective_profile or mode) .. "  ·  " .. rate(sink.filter_rate_hz) .. "  →  " .. rate(sink.rate_hz)
        if data.air_on and sink.effective_profile and sink.effective_profile ~= mode then
          detail ..= noctalia.tr("fallback")
        elseif sink.algorithmic_delay_frames and sink.filter_rate_hz then
          detail ..= string.format("  ·  %.2f ms", sink.algorithmic_delay_frames * 1000 / sink.filter_rate_hz)
        end
      else
        detail = noctalia.tr("direct") .. rate(sink.rate_hz)
      end
    elseif sink.rate_hz then
      detail = rate(sink.rate_hz) .. " · " .. noctalia.tr("idle")
    end
    table.insert(rows, ui.column({ gap = 4, padding = 12, radius = 10, fill = "primary/0.08" }, {
      ui.label({ text = data.name, fontWeight = "semibold", maxLines = 1 }),
      ui.label({ text = detail, color = "on_surface_variant", maxLines = 2 }),
    }))
    if data.legacy then
      table.insert(rows, ui.button({ text = noctalia.tr("legacy"), enabled = not busy,
        onClick = function() request("off") end }))
    end
    local function effect(id, checked, help)
      table.insert(rows, ui.row({ align = "center", gap = 8 }, {
        ui.column({ flexGrow = 1, gap = 2 }, {
          ui.label({ text = noctalia.tr(id) }),
          ui.label({ text = (id == "eq" and sink and sink.autoeq) or noctalia.tr(help), fontSize = 12, color = "on_surface_variant" }),
        }),
        ui.toggle({ key = id .. "-" .. tostring(checked) .. "-" .. round, checked = checked, enabled = not busy,
          onChange = function(value)
            local on = value == true or value == "true"
            if on ~= checked then request(id .. (on and "-on" or "-off")) end
          end,
        }),
      }))
    end
    effect("eq", data.eq_on, "eq_help")
    effect("air", data.air_on, "air_help")
    if data.air_on and not data.legacy then
      local report = sink and sink.air_status
      local summary = data.adaptive and "Adaptive · Waiting" or "Classic Air"
      if data.adaptive and report then
        local edge = report.edge_hz and ("≈ " .. rate(report.edge_hz) .. " · ") or ""
        summary = edge .. tostring(report.activity_percent) .. "% active · up to " .. rate(report.ceiling_hz)
      end
      table.insert(rows, ui.row({ align = "center", gap = 6 }, {
        ui.label({ text = summary, fontSize = 12, maxLines = 2, flexGrow = 1 }),
        ui.button({ text = data.adaptive and "Use classic" or "Use adaptive", controlSize = "sm", enabled = not busy,
          onClick = function() request(data.adaptive and "adaptive-off" or "adaptive-on") end }),
      }))
    else
      table.insert(rows, ui.button({ text = "Auto · EQ + Adaptive Air + high rates", controlSize = "sm", enabled = not busy,
        onClick = function() request("auto") end }))
    end
    table.insert(rows, ui.row({ align = "center", gap = 6 }, {
      ui.button({ text = "‹", controlSize = "sm", enabled = not busy,
        onClick = function() request("preset-prev") end }),
      ui.label({ text = data.preset, fontWeight = "semibold", flexGrow = 1, maxLines = 1 }),
      ui.button({ text = "›", controlSize = "sm", enabled = not busy,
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
      ui.label({ text = busy and noctalia.tr("applying") or noctalia.tr("temporary"), color = "on_surface_variant", flexGrow = 1 }),
      ui.button({ text = (data.muted and noctalia.tr("unmute") or noctalia.tr("mute")) .. " · " .. tostring(data.volume or "—") .. "%",
        variant = "ghost", controlSize = "sm", enabled = not busy,
        onClick = function() request("mute") end }),
    }))
  elseif not failure then
    table.insert(rows, ui.label({ text = noctalia.tr("loading") }))
  end
  panel.render(ui.column({ padding = 16, gap = 11, radius = 14, fill = "surface_container" }, rows))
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
