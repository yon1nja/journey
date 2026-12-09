-- Journey for Rex: one Rex session per Journey, an orchestrator agent in its
-- first tab, and worker agents in named tabs that report back to it.
--
-- Actions:
--   journey_open    Journey: Open Session…   (palette) pick or create a journey,
--                   pick a harness, open or create its session.
--   journey_worker  Journey: Start Worker…   (orchestrator, via `rex do`)
--   journey_report  Journey: Report to Orchestrator (worker, via `rex do`)

local M = {}

local TERMINAL = "com.superlogical.terminal"
local SHELL = "com.superlogical.terminal.shell"
local ORCH_WINDOW = "orchestrator"

local HOME = os.getenv("HOME") or ""
local JOURNEY_HOME = os.getenv("JOURNEY_HOME") or (HOME .. "/.journey")

-- The plugin's own folder (prompts/ lives next to this file), wherever it was
-- installed. Falls back to ~/.config/rex/journey.
local PLUGIN_DIR = (function()
  local ok, info = pcall(function() return debug.getinfo(1, "S") end)
  local src = ok and info and info.source or ""
  src = src:gsub("^@", "")
  if src:sub(1, 1) == "/" then
    local dir = src:match("^(.*)/[^/]+$")
    if dir and dir ~= "" then return dir end
  end
  return (os.getenv("XDG_CONFIG_HOME") or (HOME .. "/.config")) .. "/rex/journey"
end)()

-- Settings. Override them from init.lua with
--   require("journey.plugin").setup{ harnesses = { claude = { command = { "claude", "--model", "opus" } } } }
--
-- `command` is how each harness starts, before the role flags are added.
-- Agents start through your interactive login shell (see with_user_shell), so
-- your PATH and rc-file environment apply and a bare program name is found the
-- same way as in a tab you open yourself. Shell aliases don't apply: spell out
-- any flags your alias adds.
local HARNESSES = {
  claude = { title = "Claude Code", subtitle = "claude", icon = "code", command = { "claude" } },
  codex = { title = "Codex", subtitle = "codex", icon = "terminal", command = { "codex" } },
}

-- The shell agents start through. nil means $SHELL when it's zsh or bash, else zsh.
local SHELL_PATH = nil

function M.setup(opts)
  opts = opts or {}
  for id, h in pairs(opts.harnesses or {}) do
    if HARNESSES[id] == nil then error("journey: unknown harness " .. tostring(id), 0) end
    for k, v in pairs(h) do HARNESSES[id][k] = v end
  end
  if opts.shell then SHELL_PATH = opts.shell end
  return M
end

local function base_command(harness)
  local cmd = {}
  for _, a in ipairs(HARNESSES[harness].command) do cmd[#cmd + 1] = a end
  return cmd
end

local function append(cmd, ...)
  for _, a in ipairs({ ... }) do cmd[#cmd + 1] = a end
  return cmd
end

-- Helpers -------------------------------------------------------------------

local function fail(msg) error("journey: " .. msg, 0) end

local function file_exists(path)
  local f = io.open(path, "r")
  if f then f:close() return true end
  return false
end

local function read_file(path)
  local f, err = io.open(path, "r")
  if not f then fail("can't read " .. path .. ": " .. tostring(err)) end
  local s = f:read("*a")
  f:close()
  return s
end

local function render(template, vars)
  return (template:gsub("{{([%w_]+)}}", function(k)
    local v = vars[k]
    if v == nil then return "{{" .. k .. "}}" end
    return tostring(v)
  end))
end

local function prompt(name, vars)
  return render(read_file(PLUGIN_DIR .. "/prompts/" .. name .. ".md"), vars)
end

-- The Rex server may not have ~/.cargo/bin on its PATH.
local function journey_bin()
  for _, p in ipairs({ HOME .. "/.cargo/bin/journey", "/opt/homebrew/bin/journey", "/usr/local/bin/journey" }) do
    if file_exists(p) then return p end
  end
  return "journey"
end

local function rex_bin()
  for _, p in ipairs({
    HOME .. "/Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS/rex",
    "/opt/homebrew/bin/rex", "/usr/local/bin/rex",
  }) do
    if file_exists(p) then return p end
  end
  return "rex"
end

local function journey_json(args)
  local argv = { journey_bin() }
  for _, a in ipairs(args) do argv[#argv + 1] = a end
  argv[#argv + 1] = "--json"
  local r, err = rex.exec(argv, { cwd = HOME, timeout = 15 })
  if r == nil then fail(err) end
  if not r.ok then fail(table.concat(args, " ") .. ": " .. (r.stderr ~= "" and r.stderr or r.stdout)) end
  local v, derr = rex.json.decode(r.stdout)
  if v == nil then fail("bad JSON from journey " .. args[1] .. ": " .. tostring(derr)) end
  return v
end

local function journey_status(id)
  return journey_json({ "status", id })
end

local function find_session(label)
  local res, err = rex.call("session.list", {})
  if res == nil then fail(err) end
  for _, s in ipairs(res.sessions or {}) do
    if s.label == label then return s.session_id end
  end
  return nil
end

-- An action can only act on sessions its connection is attached to. Attach to
-- the journey's session when the action runs from another one.
local function ensure_attached(session_id)
  if rex.session.view{ session_id = session_id } ~= nil then return end
  local _, err = rex.call("session.attach", { session_id = session_id })
  if err then fail("can't attach to " .. session_id .. ": " .. tostring(err)) end
end

-- The orchestrator's agent session name (claude -n), which other Claude Code
-- sessions use as its address.
local function orchestrator_name(journey_id)
  return journey_id .. "-orchestrator"
end

local function view(session_id)
  ensure_attached(session_id)
  local v, err = rex.session.view{ session_id = session_id }
  if v == nil then fail(err) end
  return v
end

local function first_block(window)
  if window.focused_block_id then return window.focused_block_id end
  for _, layer in ipairs(window.layers or {}) do
    for _, b in ipairs(layer.blocks or {}) do return b.block_id end
  end
  return nil
end

-- The orchestrator's tab is the window labeled "orchestrator". Its block label
-- records the harness, such as "orchestrator (claude)".
local function find_orchestrator(session_id)
  for _, w in ipairs(view(session_id).windows or {}) do
    if w.label == ORCH_WINDOW then
      local harness
      for _, layer in ipairs(w.layers or {}) do
        for _, b in ipairs(layer.blocks or {}) do
          harness = harness or (b.label or ""):match("^orchestrator %((%w+)%)$")
        end
      end
      return { window_id = w.window_id, block_id = first_block(w), harness = harness }
    end
  end
  return nil
end

local function find_window(session_id, label)
  for _, w in ipairs(view(session_id).windows or {}) do
    if w.label == label then return w end
  end
  return nil
end

local function select_session(session_id, window_id)
  -- Switch the app that ran the action. Fails quietly when there is no client,
  -- for example when run from the CLI without Remote Control.
  pcall(rex.client.queue, "session.select", { session_id = session_id, window_id = window_id })
end

-- Harnesses -------------------------------------------------------------------

-- Build the command that starts an agent.
--   role:    the standing instructions (survive compaction)
--   kickoff: the first user message
--   dir:     where the agent runs
--   writable: extra directories the agent must be able to write (Codex sandbox)
local function agent_command(harness, o)
  if harness == "claude" then
    local cmd = append(base_command("claude"), "-n", o.name, "--append-system-prompt", o.role)
    for _, d in ipairs(o.writable or {}) do append(cmd, "--add-dir", d) end
    -- --add-dir takes several values, so end the options before the prompt.
    return append(cmd, "--", o.kickoff)
  elseif harness == "codex" then
    local cmd = append(base_command("codex"),
      "-C", o.dir,
      "--sandbox", "workspace-write",
      "--ask-for-approval", "on-request",
      "-c", "developer_instructions=" .. rex.json.encode(o.role))
    for _, d in ipairs(o.writable or {}) do
      cmd[#cmd + 1] = "--add-dir"
      cmd[#cmd + 1] = d
    end
    cmd[#cmd + 1] = o.kickoff
    return cmd
  end
  fail("unknown harness " .. tostring(harness))
end

-- Start the agent through the user's interactive login shell so it gets the
-- same environment as a tab they open themselves (rc files: PATH, version
-- managers, exports). `exec "$@"` replaces the shell with the agent, so Rex
-- sees the agent as the terminal's program, and the arguments are never
-- re-parsed or alias-expanded.
local function user_shell()
  if SHELL_PATH then return SHELL_PATH end
  local sh = os.getenv("SHELL") or ""
  local base = sh:match("([^/]+)$") or ""
  if (base == "zsh" or base == "bash") and file_exists(sh) then return sh end
  if file_exists("/bin/zsh") then return "/bin/zsh" end
  return "/bin/bash"
end

local function with_user_shell(command)
  local sh = user_shell()
  local argv = { sh, "-i", "-l", "-c", 'exec "$@"', sh:match("([^/]+)$") }
  for _, a in ipairs(command) do argv[#argv + 1] = a end
  return argv
end

local function terminal_layout(cwd, command, label)
  return {
    block = {
      flavor = SHELL,
      label = label,
      options = { cwd = cwd, shell = "none", command = with_user_shell(command) },
    },
  }
end

-- journey_open ------------------------------------------------------------------

local function pick_journey()
  local list = journey_json({ "list", "--all" })
  local items = {}
  for _, status in ipairs({ "active", "paused" }) do
    for _, j in ipairs(list) do
      if j.status == status then
        local repos = (j.repos and #j.repos > 0) and table.concat(j.repos, ", ") or "no repos"
        items[#items + 1] = {
          id = j.id,
          title = j.title ~= "" and j.title or j.id,
          subtitle = j.id .. " · " .. repos,
          detail = j.kind == "side-quest" and (status .. " · side-quest") or status,
          icon = j.kind == "side-quest" and "branch" or "folder",
        }
      end
    end
  end
  local choice, why = rex.ui.pick{
    title = "Open journey",
    placeholder = "Filter journeys, or type a title to start a new one",
    confirm = "Open",
    items = items,
    allow_other = true,
  }
  if choice == nil then
    if why ~= "cancelled" then rex.log("warn", "journey_open: " .. tostring(why)) end
    return nil
  end
  if type(choice) == "table" then
    local title = (choice.text or ""):gsub("^%s+", ""):gsub("%s+$", "")
    if title == "" then return nil end
    local created = journey_json({ "new", title })
    return created.id, true
  end
  return choice, false
end

local function pick_harness()
  local items = {}
  for _, id in ipairs({ "claude", "codex" }) do
    local h = HARNESSES[id]
    items[#items + 1] = { id = id, title = h.title, subtitle = h.subtitle, icon = h.icon }
  end
  return rex.ui.pick{ title = "Orchestrator harness", confirm = "Start orchestrator", items = items }
end

local function open_orchestrator(session_id, j, harness, is_new)
  local role = prompt("orchestrator", { journey_id = j.id, journey_path = j.path })
  local kickoff
  if is_new then
    kickoff = "This journey (" .. j.id .. ") was just created. Ask me what it is about, then record it in the journey."
  else
    kickoff = "You are the orchestrator of journey " .. j.id .. ". Get oriented: read the journey and tell me where it stands and what's next."
  end
  local cmd = agent_command(harness, {
    name = orchestrator_name(j.id),
    role = role,
    kickoff = kickoff,
    dir = j.path,
    writable = { JOURNEY_HOME },
  })
  return terminal_layout(j.path, cmd, "orchestrator (" .. harness .. ")")
end

rex.action{
  name = "journey_open",
  title = "Journey: Open Session…",
  description = "Open the Rex session of a journey, creating it with an orchestrator agent if needed.",
  category = "Journey",
  keywords = "journey session orchestrator agent claude codex",
  args = { journey = "string?", harness = "string?" },
  run = function(ctx, args)
    local id, is_new = args.journey, false
    if id == nil then
      id, is_new = pick_journey()
      if id == nil then return end
    end

    local existing = find_session(id)
    if existing then
      local orch = find_orchestrator(existing)
      if orch then
        select_session(existing, orch.window_id)
        return { session_id = existing, created = false }
      end
    end

    local harness = args.harness or pick_harness()
    if harness == nil then return end
    if HARNESSES[harness] == nil then fail("unknown harness " .. harness) end

    local j = journey_status(id)
    local layout = open_orchestrator(existing, j, harness, is_new)

    local session_id, window_id
    if existing then
      -- The session exists but has no orchestrator tab: add one.
      local w, err = rex.session.new_window{ session_id = existing, window_label = ORCH_WINDOW, layout = layout }
      if w == nil then fail(err) end
      session_id, window_id = existing, w.window_id
    else
      local s, err = rex.call("session.create", {
        label = id,
        initial_windows = { { window_label = ORCH_WINDOW, layout = layout } },
      })
      if s == nil then fail(err) end
      session_id = s.session_id
      window_id = s.initial_windows and s.initial_windows[1] and s.initial_windows[1].window_id
    end
    select_session(session_id, window_id)
    return { session_id = session_id, window_id = window_id, harness = harness, created = true }
  end,
}

-- journey_worker -----------------------------------------------------------------

local function valid_name(name)
  return type(name) == "string" and name:match("^[a-z0-9][a-z0-9-]*$") ~= nil and #name <= 64
end

local function pick_worktree(j)
  local items = {}
  for _, r in ipairs(j.repos or {}) do
    items[#items + 1] = { id = r.worktree, title = r.name, subtitle = r.worktree, detail = r.branch, icon = "branch" }
  end
  if #items == 0 then fail("journey " .. j.id .. " has no linked worktrees") end
  return rex.ui.pick{ title = "Worker's worktree", items = items, confirm = "Use worktree" }
end

rex.action{
  name = "journey_worker",
  title = "Journey: Start Worker…",
  description = "Start a worker agent for a journey task in a new named tab of the journey's session.",
  category = "Journey",
  keywords = "journey worker agent task delegate",
  args = { journey = "string?", name = "string?", worktree = "string?", task = "string?", focus = "boolean?" },
  run = function(ctx, args)
    local id = args.journey
    if id == nil and ctx.session_id then
      id = view(ctx.session_id).label
    end
    if id == nil then fail("pass journey=<id>") end

    local session_id = find_session(id)
    if session_id == nil then fail("no Rex session labeled " .. id .. "; open it with journey_open first") end
    local orch = find_orchestrator(session_id)
    if orch == nil or orch.harness == nil then fail("session " .. id .. " has no orchestrator tab") end

    local name = args.name or rex.ui.input{ title = "Worker name", placeholder = "kebab-case responsibility, e.g. draft-parity-tests", confirm = "Start worker" }
    if name == nil then return end
    if not valid_name(name) then fail("worker name must be kebab-case (a-z, 0-9, -): " .. tostring(name)) end
    if name == ORCH_WINDOW then fail("'orchestrator' is reserved") end
    if find_window(session_id, name) then fail("a tab named " .. name .. " already exists in " .. id) end

    local j = journey_status(id)
    local worktree = args.worktree or pick_worktree(j)
    if worktree == nil then return end

    local task_rel = args.task or ("docs/tasks/" .. name .. ".md")
    local task_path = task_rel:sub(1, 1) == "/" and task_rel or (j.path .. "/" .. task_rel)
    if not file_exists(task_path) then
      if args.task or not args.name then
        -- Started from the palette without a brief: leave a stub to fill in.
        rex.exec({ "mkdir", "-p", (task_path:gsub("/[^/]+$", "")) })
        local f = io.open(task_path, "w")
        if f then
          f:write("# " .. name .. "\n\n## Goal\n\n_To be written._\n\n## Report\n")
          f:close()
        end
      else
        fail("brief not found: " .. task_path .. " (write it before starting the worker)")
      end
    end

    local report_cmd = "rex do journey_report journey=" .. id .. " name=" .. name .. " task=" .. task_path
    local report_instructions, orchestrator_address
    if orch.harness == "claude" then
      -- Claude Code sessions message each other natively, by their -n name.
      local orch_name = orchestrator_name(id)
      orchestrator_address = "Its agent session is named `" .. orch_name .. "`."
      report_instructions = table.concat({
        "   Send a message with the `SendMessage` tool to `" .. orch_name .. "`:",
        "",
        "   ```",
        "   [journey worker " .. name .. "] done: report in " .. task_path .. " — <one-line summary>, draft PR <url>",
        "   ```",
        "",
        "   Use `blocked` instead of `done` when you need a decision. If `" .. orch_name .. "` isn't listed by `ListAgents`, or the message can't be delivered, fall back to Rex:",
        "",
        "   ```sh",
        "   " .. report_cmd .. " status=done msg=\"<one-line summary>\"",
        "   ```",
        "",
        "   The orchestrator may message you back with `SendMessage` for follow-ups. Reply to its `from` name the same way.",
      }, "\n")
    else
      orchestrator_address = ""
      report_instructions = table.concat({
        "   ```sh",
        "   " .. report_cmd .. " status=done msg=\"<one-line summary>, draft PR <url>\"",
        "   ```",
        "",
        "   Use `status=blocked` when you need a decision. This types your message into the orchestrator's tab.",
      }, "\n")
    end

    local role = prompt("worker", {
      name = name, journey_id = id, journey_path = j.path,
      worktree = worktree, task_path = task_path,
      report_instructions = report_instructions,
      orchestrator_address = orchestrator_address,
    })
    local cmd = agent_command(orch.harness, {
      name = name,
      role = role,
      kickoff = "You are " .. name .. ". Start your task: read " .. task_path .. " and begin.",
      dir = worktree,
      writable = { j.path },
    })
    local w, err = rex.session.new_window{
      session_id = session_id,
      window_label = name,
      focus = args.focus == true,
      layout = terminal_layout(worktree, cmd, name .. " (" .. orch.harness .. ")"),
    }
    if w == nil then fail(err) end
    return {
      session_id = session_id, window_id = w.window_id, block_id = w.block_ids and w.block_ids[1],
      name = name, harness = orch.harness, worktree = worktree, task = task_path,
    }
  end,
}

-- journey_report -----------------------------------------------------------------

local function one_line(s)
  return (tostring(s or ""):gsub("[%c]+", " "))
end

rex.action{
  name = "journey_report",
  title = "Journey: Report to Orchestrator",
  description = "Tell a journey's orchestrator that a worker finished or is blocked.",
  category = "Journey",
  args = { journey = "string", name = "string", status = "string?", msg = "string?", task = "string?" },
  run = function(ctx, args)
    local status = args.status or "done"
    local session_id = find_session(args.journey)
    if session_id == nil then fail("no Rex session labeled " .. args.journey) end
    local orch = find_orchestrator(session_id)
    if orch == nil or orch.block_id == nil then fail("no orchestrator tab in " .. args.journey) end

    local task = args.task or ("docs/tasks/" .. args.name .. ".md")
    local text = "[journey worker " .. one_line(args.name) .. "] " .. one_line(status) .. ": report in " .. one_line(task)
    if args.msg and args.msg ~= "" then text = text .. " — " .. one_line(args.msg) end

    -- Paste the message into the orchestrator's prompt, wait, then press Return
    -- as a real key. Typing the text and "\r" in one burst makes agent TUIs
    -- treat it as a paste, so the Return lands in the text instead of sending it.
    local _, err = rex.call("block.event", {
      session_id = session_id,
      block_id = orch.block_id,
      event = { type = "paste", payload = { text = text } },
    })
    if err then fail(err) end
    rex.exec({ "sleep", "0.6" })
    local r, err2 = rex.exec({ rex_bin(), "send-key", "-s", session_id, "-b", orch.block_id, "enter" }, { timeout = 10 })
    if r == nil then fail(err2) end
    if not r.ok then fail("send-key: " .. r.stderr) end
    return { delivered = true, block_id = orch.block_id, message = text }
  end,
}

return M
