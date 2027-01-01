--!nonstrict
-- Noctalia draws this panel. The Rust helper owns all device and session changes.
local tool = noctalia.expandPath("~/.local/bin/hifi-control")
local data, failure, open, busy, reading = nil, nil, false, false, false
local round, sequence = 0, 0
local render
local showDemo = false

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
      local ok, value = pcall(noctalia.json.decode, result.stdout)
      if ok and type(value) == "table" and type(value.playback) == "table"
          and type(value.air_choices) == "table" and #value.air_choices == 3 then
        data, failure = value, nil
      else
        data, failure = nil, noctalia.tr("unreadable")
      end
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
      ui.label({ text = noctalia.tr("title"), fontWeight = "semibold" }),
      ui.label({ text = data and data.control_version or "", flexGrow = 1, fontSize = 12, color = "on_surface_variant" }),
      ui.button({ text = noctalia.tr("web"), controlSize = "sm", enabled = not busy,
        onClick = function() request("web") end }),
    }),
  }
  if failure then
    table.insert(rows, ui.label({ text = failure, maxLines = 4, color = "error" }))
  end
  if data then
    local route = data.playback
    -- Keep the output tied to this rendering, even during a later poll.
    local output = data.output_ref
    local detail = route.detail
    -- Several players already list their own rates in the format line.
    local formats = route.pcm
    if route.live and route.source_rates and route.source_rates ~= "" then
      local input = "In " .. route.source_rates
      if not formats then
        formats = input
      elseif string.sub(formats, 1, 3) ~= "In " then
        formats = input .. " → " .. formats
      elseif route.input_streams + route.direct_streams == 1 then
        formats = input .. " " .. string.sub(formats, 4)
      end
    end
    local transport = route.transport or data.codec
    local idle = route.state == "idle"
    local path = {}
    -- A suspended device has no rate. Show one only while PipeWire reports it.
    local corner = route.output_rate or ""
    if idle then corner = corner ~= "" and (corner .. " · " .. detail) or detail end
    table.insert(path, ui.row({ gap = 8, align = "center" }, {
      ui.label({ text = data.name, fontWeight = "semibold", flexGrow = 1, maxLines = 1 }),
      ui.label({ text = corner, color = idle and "on_surface_variant" or "primary" }),
    }))
    if not idle then
      table.insert(path, ui.label({ text = detail, color = route.adding and "primary" or "on_surface_variant", maxLines = 2 }))
    end
    if formats then
      table.insert(path, ui.label({ text = formats, fontSize = 12, color = "on_surface_variant", maxLines = 3 }))
    end
    if not idle or transport then
      local reason = idle and transport or ((transport and (transport .. " · ") or "") .. route.reason)
      table.insert(path, ui.label({ text = reason, fontSize = 12, color = "on_surface_variant", maxLines = 3 }))
    end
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
    local function switch(id, checked, enabled)
      return ui.toggle({ key = id .. "-" .. tostring(checked) .. "-" .. round, checked = checked, enabled = enabled and editable,
        onChange = function(value)
          local on = value == true or value == "true"
          if on ~= checked then request(id .. (on and "-on" or "-off")) end
        end,
      })
    end
    if data.legacy then
      table.insert(rows, ui.label({ text = noctalia.tr("legacy"), fontSize = 12, maxLines = 2 }))
    else
      local choices = {}
      for _, option in ipairs(data.air_choices) do
        local command = option.command
        table.insert(choices, ui.button({
          key = option.id .. "-" .. command, text = option.label, flexGrow = 1,
          controlSize = "sm", variant = option.selected and "primary" or "ghost",
          enabled = editable, onClick = function() request(command) end,
        }))
      end
      table.insert(rows, ui.row({ align = "center", gap = 4, padding = 4, radius = 10, fill = "primary/0.08" }, choices))
      if data.film and not route.latency_note then
        table.insert(rows, ui.label({ text = noctalia.tr("film_delay"), fontSize = 12, maxLines = 2 }))
      end
      if route.analysis then
        table.insert(rows, ui.label({ text = route.analysis, fontSize = 12, maxLines = 2 }))
      end
      if route.addition then
        table.insert(rows, ui.label({ text = route.addition, fontSize = 12, maxLines = 2 }))
      end
      local preset = data.eq_on and data.eq_detail or (data.preset .. " · " .. noctalia.tr("eq_off"))
      table.insert(rows, ui.row({ align = "center", gap = 8 }, {
        ui.label({ text = noctalia.tr("eq") }),
        ui.button({ text = "‹", controlSize = "sm", enabled = editable,
          onClick = function() request("preset-prev") end }),
        ui.label({ text = preset, fontSize = 12, color = "on_surface_variant", flexGrow = 1, maxLines = 1 }),
        ui.button({ text = "›", controlSize = "sm", enabled = editable,
          onClick = function() request("preset-next") end }),
        switch("eq", data.eq_on, true),
      }))
      table.insert(rows, ui.row({ align = "center", gap = 8 }, {
        ui.label({ text = noctalia.tr("high") }),
        ui.label({ text = data.rate_note, flexGrow = 1, fontSize = 12, color = "on_surface_variant", maxLines = 1 }),
        switch("high", data.high, data.profile ~= "off"),
      }))
    end
    local volume = data.volume ~= nil and (tostring(data.volume) .. "%") or "—"
    local demo = data.demo and noctalia.tr("playing") or noctalia.tr("demo")
    table.insert(rows, ui.row({ align = "center", gap = 8 }, {
      ui.button({ text = demo .. (showDemo and " ▾" or " ▸"), controlSize = "sm",
        onClick = function() showDemo = not showDemo; render() end }),
      ui.box({ flexGrow = 1 }),
      ui.button({ key = "mute-" .. (output or "none"), text = (data.muted and noctalia.tr("unmute") or noctalia.tr("mute")) .. " · " .. volume,
        variant = "ghost", controlSize = "sm", enabled = not busy and data.volume ~= nil and output ~= nil,
        onClick = function() if output then request("mute/" .. output) end end }),
      ui.button({ text = busy and noctalia.tr("applying") or noctalia.tr("off"), controlSize = "sm", enabled = editable and data.profile ~= "off",
        onClick = function() request("off") end }),
    }))
    if showDemo then
      table.insert(rows, ui.row({ align = "center", gap = 6 }, {
        ui.button({ text = noctalia.tr("original"), flexGrow = 1, controlSize = "sm", enabled = not busy,
          onClick = function() request("demo-play") end }),
        ui.button({ text = noctalia.tr("limited"), flexGrow = 1, controlSize = "sm", enabled = not busy,
          onClick = function() request("demo-limited") end }),
        ui.button({ text = noctalia.tr("stop"), controlSize = "sm", enabled = not busy and data.demo,
          onClick = function() request("demo-stop") end }),
      }))
    end
  elseif not failure then
    table.insert(rows, ui.label({ text = noctalia.tr("loading") }))
  end
  panel.render(ui.column({ padding = 15, gap = 9, radius = 14, fill = "surface_container" }, rows))
end

function onOpen()
  open, failure, data, showDemo = true, nil, nil, false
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
