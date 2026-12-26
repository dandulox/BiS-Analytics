-- BiS Analytics: Kämpfe im Spiel mitschreiben (Ersatz, falls BiS-Analytics.exe nicht läuft).
-- Das Kampflog ist für Addons gesperrt; lesbar sind:
--   * eigene Zauber (UNIT_SPELLCAST_SUCCEEDED)            -> Anzahl je Fähigkeit
--   * Treffer am Ziel (UNIT_COMBAT, Betrag ist geheim)    -> Treffer/Krits/Fehlschläge (Art, kein Betrag)
--   * Blizzards Schadensmesser (C_DamageMeter) nach dem Kampf -> Schaden je Zauber
local _, ns = ...
local N = ns.N

local cur

local function Enum_(group, name, fallback)
	local e = Enum and Enum[group]
	return (e and e[name]) or fallback
end

local function Start()
	cur = {
		lt = ns.LT(), t = time(), start = GetTime(), stand = ns.currentStand,
		level = N(UnitLevel("player")), casts = {}, ziel = { treffer = 0, krits = 0, streif = 0, verfehlt = 0 },
		quelle = "spiel",
	}
end

-- Schaden je Zauber aus dem Schadensmesser (außerhalb des Kampfes nicht geheim)
local function ReadMeter()
	if not (C_DamageMeter and (C_DamageMeter.GetCombatSessionSourceFromType or C_DamageMeter.GetCombatSessionSourceFromID)) then return nil, "api_fehlt" end
	local guid = UnitGUID("player")
	local dmg = Enum_("DamageMeterType", "DamageDone", 0)
	local function FromSession(fn, a)
		local ok, src = pcall(fn, a, dmg, guid)
		if not ok or type(src) ~= "table" or ns.Secret(src.totalAmount) then return nil end
		return src
	end
	local src
	local ok, list = pcall(C_DamageMeter.GetAvailableCombatSessions)
	if ok and type(list) == "table" and #list > 0 and C_DamageMeter.GetCombatSessionSourceFromID then
		local last = list[#list]
		if last and N(last.sessionID) then src = FromSession(C_DamageMeter.GetCombatSessionSourceFromID, last.sessionID) end
	end
	if not src and C_DamageMeter.GetCombatSessionSourceFromType then src = FromSession(C_DamageMeter.GetCombatSessionSourceFromType, Enum_("DamageMeterSessionType", "Current", 1)) end
	if not src then return nil, "nicht_lesbar" end
	local out, total = {}, 0
	for _, sp in ipairs(src.combatSpells or {}) do
		local id, amt = N(sp.spellID), N(sp.totalAmount)
		if id and amt then
			out[id] = (out[id] or 0) + amt
			total = total + amt
		end
	end
	return out, nil, total
end

local function Finish()
	if not cur then return end
	local f = cur
	cur = nil
	f.dauer = math.max(1, math.floor((GetTime() - f.start) * 10 + 0.5) / 10)
	f.start = nil
	C_Timer.After(0.8, function()
		local spells, err, total = ReadMeter()
		f.zauberSchaden = spells
		f.meterFehler = err
		f.schaden = total
		if total then f.dps = math.floor(total / f.dauer * 10 + 0.5) / 10 end
		local c = ns.Char()
		table.insert(c.fights, f)
		while #c.fights > ns.MAX_FIGHTS do table.remove(c.fights, 1) end
		c.diag.meter = err or "ok"
		if ns.UI then ns.UI.Refresh() end
	end)
end

table.insert(ns.inits, function()
	ns.On("PLAYER_REGEN_DISABLED", Start)
	ns.On("PLAYER_REGEN_ENABLED", Finish)
	ns.On("UNIT_SPELLCAST_SUCCEEDED", function(_, unit, _, spellID)
		if unit ~= "player" or not cur then return end
		local id = N(spellID)
		if id then cur.casts[id] = (cur.casts[id] or 0) + 1 end
	end)
	ns.On("UNIT_COMBAT", function(_, unit, action, flag)
		if unit ~= "target" or not cur then return end
		if ns.Secret(action) or ns.Secret(flag) then return end
		local z = cur.ziel
		if action == "WOUND" then
			z.treffer = z.treffer + 1
			if flag == "CRITICAL" then z.krits = z.krits + 1 end
			if flag == "GLANCING" then z.streif = z.streif + 1 end
		elseif action == "MISS" or action == "DODGE" or action == "PARRY" or action == "BLOCK" or action == "RESIST" or action == "EVADE" then
			z.verfehlt = z.verfehlt + 1
		end
	end)
end)
