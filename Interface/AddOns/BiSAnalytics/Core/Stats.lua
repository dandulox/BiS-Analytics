-- BiS Analytics: Stat-Stände. Ein Stand = alle kampfrelevanten Werte + Ausrüstung zu einem Zeitpunkt.
-- Gleiche Werte -> gleicher Stand (ID wird wiederverwendet). Jeder Wechsel kommt in die timeline,
-- damit BiS-Analytics.exe jeden Kampf aus dem Kampflog dem Stand zuordnen kann, der damals galt.
local _, ns = ...
local N = ns.N

local SLOTS = {
	[1] = "Kopf", [2] = "Hals", [3] = "Schulter", [5] = "Brust", [6] = "Taille", [7] = "Beine", [8] = "Füße",
	[9] = "Handgelenke", [10] = "Hände", [11] = "Finger 1", [12] = "Finger 2", [13] = "Schmuck 1", [14] = "Schmuck 2",
	[15] = "Rücken", [16] = "Waffenhand", [17] = "Schildhand", [18] = "Distanz",
}
local STAT_NAMES = { "strength", "agility", "stamina", "intellect", "spirit" }
ns.STAT_LABEL = {
	level = "Level", strength = "Stärke", agility = "Beweglichkeit", stamina = "Ausdauer", intellect = "Intelligenz",
	spirit = "Willenskraft", attackPower = "Angriffskraft", crit = "Krit %", hit = "Trefferwert", armor = "Rüstung",
	weaponMin = "Waffe min", weaponMax = "Waffe max", weaponSpeed = "Waffe Tempo", weaponDps = "Waffen-DPS",
}
ns.STAT_ORDER = { "level", "strength", "agility", "stamina", "intellect", "spirit", "attackPower", "crit", "hit",
	"armor", "weaponMin", "weaponMax", "weaponSpeed", "weaponDps" }

local function Try(fn, ...)
	if type(fn) ~= "function" then return false end
	return pcall(fn, ...)
end

local function ItemName(slot, id)
	local link = GetInventoryItemLink and GetInventoryItemLink("player", slot)
	if type(link) == "string" and not ns.Secret(link) then
		local n = link:match("%[(.-)%]")
		if n then return n end
	end
	local gi = GetItemInfo or (C_Item and C_Item.GetItemInfo)
	if gi then
		local ok, n = pcall(gi, id)
		if ok and type(n) == "string" then return n end
	end
	return nil
end

-- Symbol (Datei-ID) eines Gegenstands; nur Zahlen, damit das Webfenster das Blizzard-Bild laden kann
function ns.ItemIcon(id)
	local f = (C_Item and C_Item.GetItemIconByID) or GetItemIcon
	if not f then return nil end
	local ok, ic = pcall(f, id)
	if ok and type(ic) == "number" and not ns.Secret(ic) then return ic end
	return nil
end

local function FormId()
	local ok, idx = Try(GetShapeshiftForm)
	if not ok or ns.Secret(idx) or not idx or idx == 0 then return 0 end
	local ok2, id = Try(GetShapeshiftFormID)
	if ok2 and N(id) then return id end
	return idx
end

-- Aktuelle Werte lesen. Liefert nil, wenn wichtige Werte gerade nicht lesbar (geheim) sind.
function ns.ReadStats()
	local s = {}
	local lvl = N(UnitLevel("player"))
	if not lvl then return nil end
	s.level = lvl
	for i, n in ipairs(STAT_NAMES) do
		local ok, _, eff = Try(UnitStat, "player", i)
		if ok then s[n] = N(eff) end
	end
	local ok, base, pos, neg = Try(UnitAttackPower, "player")
	if ok and N(base) and N(pos) and N(neg) then s.attackPower = base + pos + neg end
	local okc, crit = Try(GetCritChance)
	if okc and N(crit) then s.crit = math.floor(crit * 100 + 0.5) / 100 end
	local okh, hit = Try(GetHitModifier)
	if okh and N(hit) then s.hit = hit end
	local oka, _, armor = Try(UnitArmor, "player")
	if oka then s.armor = N(armor) end
	local okd, mn, mx = Try(UnitDamage, "player")
	local oks, speed = Try(UnitAttackSpeed, "player")
	if okd and oks and N(mn) and N(mx) and N(speed) and speed > 0 then
		local dmin, dmax = math.max(math.floor(mn), 1), math.max(math.ceil(mx), 1)
		s.weaponMin, s.weaponMax = dmin, dmax
		s.weaponSpeed = math.floor(speed * 100 + 0.5) / 100
		-- wie im Charakterfenster: (min + max) / (2 * Tempo)
		s.weaponDps = math.floor((dmin + dmax) / (2 * speed) * 10 + 0.5) / 10
	end
	if not s.attackPower then return nil end
	-- Wertungen (Forever-Items haben Krit-/Trefferwertung): Punkte je 1 %, nur wenn das Spiel es verrät
	local function Per(cr)
		local ok1, r = Try(GetCombatRating, cr)
		local ok2, b = Try(GetCombatRatingBonus, cr)
		if ok1 and ok2 and N(r) and N(b) and r > 0 and b > 0 then return math.floor(r / b * 100 + 0.5) / 100 end
		return nil
	end
	s.critRatingPer = Per(CR_CRIT_MELEE or 9)
	s.hitRatingPer = Per(CR_HIT_MELEE or 6)
	return s
end

function ns.ReadGear()
	local g = {}
	for slot, label in pairs(SLOTS) do
		local id = GetInventoryItemID and GetInventoryItemID("player", slot)
		if id and not ns.Secret(id) then
			g[tostring(slot)] = { slot = label, id = id, name = ItemName(slot, id), icon = ns.ItemIcon(id) }
		end
	end
	return g
end

-- Dauerhafte Verzauberungen je Platz (Verzauberungs-ID aus dem Item-Link, 0 = keine)
function ns.ReadEnchants()
	local out = {}
	for slot in pairs(SLOTS) do
		local ok, link = pcall(GetInventoryItemLink, "player", slot)
		if ok and type(link) == "string" and not ns.Secret(link) then
			local e = tonumber(link:match("item:%d+:(%d*)") or "") or 0
			out[tostring(slot)] = e
		end
	end
	return out
end

-- Vorübergehende Waffenverzauberung (Wetz-/Gewichtsstein, Öl, Gift …) als Pseudo-Buff:
-- id = 9000000000 + Verzauberungs-ID (weit über allen Spell-IDs), Name aus dem Tooltip der Waffe ("Beschwert (+8 Schaden) (30 Min.)")
local tipScan
local function TempEnchantName(slot)
	if C_TooltipInfo and C_TooltipInfo.GetInventoryItem then
		local ok, data = pcall(C_TooltipInfo.GetInventoryItem, "player", slot)
		if ok and type(data) == "table" and type(data.lines) == "table" then
			for _, l in ipairs(data.lines) do
				local t = l.leftText
				if type(t) == "string" and not ns.Secret(t) and (t:find("%(%d+ Min") or t:find("%(%d+ Sek") or t:find("%(%d+ Std")) then return t end
			end
		end
	end
	tipScan = tipScan or CreateFrame("GameTooltip", "BiSAnalyticsEnchTip", nil, "GameTooltipTemplate")
	tipScan:SetOwner(WorldFrame, "ANCHOR_NONE")
	tipScan:ClearLines()
	if not pcall(tipScan.SetInventoryItem, tipScan, "player", slot) then return nil end
	for i = 1, tipScan:NumLines() do
		local fs = _G["BiSAnalyticsEnchTipTextLeft" .. i]
		local t = fs and fs:GetText()
		if type(t) == "string" and (t:find("%(%d+ Min") or t:find("%(%d+ Sek") or t:find("%(%d+ Std")) then return t end
	end
	return nil
end

function ns.ReadTempEnchants()
	local out = {}
	if not GetWeaponEnchantInfo then return out end
	local ok, hasMH, mhExp, _, mhId, hasOH, ohExp, _, ohId = pcall(GetWeaponEnchantInfo)
	if not ok then return out end
	local function Add(has, exp, id, slot, hand)
		if not has or ns.Secret(has) then return end
		local name = TempEnchantName(slot)
		name = name and name:gsub("%s*%(%d+ %a+%.?%)%s*$", "") or ("Verzauberung " .. tostring(id or "?"))
		out[#out + 1] = { id = 9000000000 + (N(id) or 0) + (hand == "Schildhand" and 100000 or 0), name = "Waffe: " .. name .. (hand == "Schildhand" and " (Schildhand)" or ""), dauer = N(exp) and N(exp) / 1000 or nil, waffe = true }
	end
	Add(hasMH, mhExp, mhId, 16, "Waffenhand")
	Add(hasOH, ohExp, ohId, 17, "Schildhand")
	return out
end

local function Signature(s, g, form)
	local p = { tostring(form) }
	for _, k in ipairs(ns.STAT_ORDER) do
		local v = s[k]
		p[#p + 1] = type(v) == "number" and string.format("%.2f", v) or "-"
	end
	for slot = 1, 18 do
		local e = g[tostring(slot)]
		p[#p + 1] = e and tostring(e.id) or "0"
	end
	return table.concat(p, "|")
end

local function Label(st)
	local s = st.stats
	local t = { "Lv" .. (s.level or "?") }
	if st.formName then t[#t + 1] = st.formName end
	t[#t + 1] = "AP " .. ns.Num(s.attackPower)
	if s.crit then t[#t + 1] = "Krit " .. ns.Dec(s.crit) .. "%" end
	if s.weaponDps then t[#t + 1] = "WDPS " .. ns.Dec(s.weaponDps) end
	if st.note then t[#t + 1] = "„" .. st.note .. "“" end
	return st.id .. " · " .. table.concat(t, " · ")
end

-- Unterschied zum vorherigen Stand als kurzer Text
local function Diff(a, b)
	if not a then return "erster Stand" end
	local out = {}
	for _, k in ipairs(ns.STAT_ORDER) do
		local x, y = a.stats[k], b.stats[k]
		if type(x) == "number" and type(y) == "number" and math.abs(x - y) > 0.001 then
			local d = y - x
			out[#out + 1] = (ns.STAT_LABEL[k] or k) .. " " .. (d > 0 and "+" or "") .. (math.floor(d) == d and tostring(d) or ns.Dec(d, 2))
		end
	end
	for slot = 1, 18 do
		local ea, eb = a.gear[tostring(slot)], b.gear[tostring(slot)]
		if (ea and ea.id) ~= (eb and eb.id) then
			out[#out + 1] = (SLOTS[slot] or slot) .. ": " .. ((ea and ea.name) or "–") .. " → " .. ((eb and eb.name) or "–")
		end
	end
	if a.form ~= b.form then out[#out + 1] = "Gestalt " .. (a.formName or "keine") .. " → " .. (b.formName or "keine") end
	return #out > 0 and table.concat(out, "; ") or "keine Änderung"
end

local function FormName()
	local ok, idx = Try(GetShapeshiftForm)
	if not ok or ns.Secret(idx) or not idx or idx == 0 then return nil end
	local ok2, _, active, _, spellId = Try(GetShapeshiftFormInfo, idx)
	if ok2 and N(spellId) then return ns.SpellName(spellId) end
	return nil
end

ns.currentStand = nil

-- Stand erfassen; liefert die Stand-ID (oder nil, wenn gerade nichts lesbar ist)
function ns.CaptureStand(reason)
	if not ns.db then return nil end
	local s = ns.ReadStats()
	if not s then return ns.currentStand end
	local c = ns.Char()
	local g = ns.ReadGear()
	c.verzauberungen = ns.ReadEnchants()
	local form = FormId()
	local sig = Signature(s, g, form)
	local id
	for sid, st in pairs(c.stands) do
		if st.signature == sig then id = sid break end
	end
	local lt = ns.LT()
	if not id then
		id = "S" .. c.nextStand
		c.nextStand = c.nextStand + 1
		local prev = ns.currentStand and c.stands[ns.currentStand]
		local st = {
			id = id, signature = sig, stats = s, gear = g, form = form, formName = FormName(),
			class = select(2, UnitClass("player")), firstLt = lt, firstT = time(), reason = reason,
		}
		st.change = Diff(prev, st)
		st.label = Label(st)
		c.stands[id] = st
		-- älteste Stände ohne Kampfbezug abbauen
		local n = 0
		for _ in pairs(c.stands) do n = n + 1 end
		if n > ns.MAX_STANDS then
			local oldest, ot
			for sid, x in pairs(c.stands) do
				if sid ~= id and not x.note and (not ot or (x.lastT or x.firstT or 0) < ot) then oldest, ot = sid, (x.lastT or x.firstT or 0) end
			end
			if oldest then c.stands[oldest] = nil end
		end
	end
	local st = c.stands[id]
	st.lastLt, st.lastT = lt, time()
	-- nicht Teil der Signatur: bei wiederverwendeten Ständen nachtragen
	for k, e in pairs(g) do
		local o = st.gear and st.gear[k]
		if o and o.id == e.id then
			o.icon = o.icon or e.icon
			o.name = o.name or e.name
		end
	end
	st.stats.critRatingPer = s.critRatingPer or st.stats.critRatingPer
	st.stats.hitRatingPer = s.hitRatingPer or st.stats.hitRatingPer
	st.class = st.class or select(2, UnitClass("player"))
	if not st.faction then
		local okf, f = Try(UnitFactionGroup, "player")
		if okf and type(f) == "string" and not ns.Secret(f) then st.faction = f end
	end
	if id ~= ns.currentStand then
		ns.currentStand = id
		c.current = id
		table.insert(c.timeline, { lt = lt, t = time(), id = id, level = s.level, reason = reason })
		while #c.timeline > ns.MAX_TIMELINE do table.remove(c.timeline, 1) end
		if ns.UI then ns.UI.Refresh() end
	end
	-- Level-Verlauf
	local lk = tostring(s.level)
	local L = c.levels[lk]
	if not L then
		L = { level = s.level, firstLt = lt, firstT = time(), firstStand = id }
		c.levels[lk] = L
	end
	L.lastLt, L.lastStand = lt, id
	return id
end

function ns.PrintStand(note)
	local id = ns.CaptureStand("befehl")
	if not id then ns.Print("Werte gerade nicht lesbar (im Kampf?).") return end
	local st = ns.Char().stands[id]
	if note then
		st.note = note
		st.label = Label(st)
	end
	ns.Print(st.label)
	ns.Print("Änderung zum vorherigen Stand: " .. (st.change or "–"))
end

-- Erfassen nach Ereignissen (gebündelt, außerhalb des Kampfes; zu Kampfbeginn sofort)
local pending = false
local function Schedule(reason)
	if pending then return end
	pending = true
	C_Timer.After(1.0, function()
		pending = false
		if not (InCombatLockdown and InCombatLockdown()) then ns.CaptureStand(reason) end
	end)
end

-------------------------------------------------------------------------------
-- Buff-Momentaufnahmen: welche Buffs liegen gerade auf mir? (für die Buff-Auswertung in BiS-Analytics.exe;
-- das Kampflog kennt Buffs, die schon vor dem Log-Start liefen, nicht)
-------------------------------------------------------------------------------
function ns.ReadBuffs()
	local out = {}
	local function Add(id, name, dur)
		id = N(id)
		if id and type(name) == "string" and not ns.Secret(name) then
			out[#out + 1] = { id = id, name = name, dauer = N(dur) }
		end
	end
	if C_UnitAuras and C_UnitAuras.GetAuraDataByIndex then
		for i = 1, 40 do
			local ok, a = pcall(C_UnitAuras.GetAuraDataByIndex, "player", i, "HELPFUL")
			if not ok or type(a) ~= "table" then break end
			Add(a.spellId, a.name, a.duration)
		end
	elseif UnitBuff then
		for i = 1, 40 do
			local ok, name, _, _, _, dur, _, _, _, id = pcall(UnitBuff, "player", i)
			if not ok or not name then break end
			Add(id, name, dur)
		end
	else
		return nil
	end
	for _, e in ipairs(ns.ReadTempEnchants()) do out[#out + 1] = e end
	table.sort(out, function(a, b) return a.id < b.id end)
	return out
end

-- Beschreibung der Buffs (Tooltip-Text) je Spell-ID, z. B. was „Lagervorteile“ gerade geben
local auraTip
local function AuraText(i)
	if C_TooltipInfo and C_TooltipInfo.GetUnitBuff then
		local ok, data = pcall(C_TooltipInfo.GetUnitBuff, "player", i)
		if ok and type(data) == "table" and type(data.lines) == "table" then
			local t = {}
			for k, l in ipairs(data.lines) do
				if k > 1 and type(l.leftText) == "string" and not ns.Secret(l.leftText) and l.leftText ~= "" then t[#t + 1] = l.leftText end
			end
			if #t > 0 then return table.concat(t, " ") end
		end
	end
	auraTip = auraTip or CreateFrame("GameTooltip", "BiSAnalyticsAuraTip", nil, "GameTooltipTemplate")
	auraTip:SetOwner(WorldFrame, "ANCHOR_NONE")
	auraTip:ClearLines()
	if not pcall(auraTip.SetUnitBuff, auraTip, "player", i) then return nil end
	local t = {}
	for k = 2, auraTip:NumLines() do
		local fs = _G["BiSAnalyticsAuraTipTextLeft" .. k]
		local s = fs and fs:GetText()
		if type(s) == "string" and s ~= "" then t[#t + 1] = s end
	end
	return #t > 0 and table.concat(t, " ") or nil
end

function ns.CaptureBuffTexts()
	if not ns.db then return end
	local c = ns.Char()
	c.buffText = c.buffText or {}
	for i = 1, 40 do
		local id
		if C_UnitAuras and C_UnitAuras.GetAuraDataByIndex then
			local ok, a = pcall(C_UnitAuras.GetAuraDataByIndex, "player", i, "HELPFUL")
			if not ok or type(a) ~= "table" then break end
			id = N(a.spellId)
		elseif UnitBuff then
			local ok, name, _, _, _, _, _, _, _, sid = pcall(UnitBuff, "player", i)
			if not ok or not name then break end
			id = N(sid)
		else
			break
		end
		if id then
			local t = AuraText(i)
			if t then
				t = t:gsub("%s*Noch %d+ %a+%.?$", ""):gsub("%s*%d+ %a+%. verbleibend$", "")
				if #t > 240 then t = t:sub(1, 240) end
				c.buffText[tostring(id)] = t
				-- alle bisher gesehenen Varianten (z. B. verschiedene Lagerboni je nach Lagerobjekten)
				c.buffTextHist = c.buffTextHist or {}
				local h = c.buffTextHist[tostring(id)] or {}
				c.buffTextHist[tostring(id)] = h
				if not h[t] then
					local n = 0
					for _ in pairs(h) do n = n + 1 end
					if n < 20 then h[t] = ns.LT() end
				end
			end
		end
	end
end

local lastBuffSig
function ns.CaptureBuffs(reason)
	if not ns.db then return end
	local list = ns.ReadBuffs()
	if not list then return end
	local ids = {}
	for i, b in ipairs(list) do ids[i] = tostring(b.id) end
	local sig = table.concat(ids, ",")
	local c = ns.Char()
	if sig == lastBuffSig then return end
	lastBuffSig = sig
	pcall(ns.CaptureBuffTexts)
	table.insert(c.buffTimeline, { lt = ns.LT(), t = time(), buffs = list, reason = reason })
	while #c.buffTimeline > ns.MAX_TIMELINE do table.remove(c.buffTimeline, 1) end
end

local buffPending = false
local function ScheduleBuffs(reason)
	if buffPending then return end
	buffPending = true
	C_Timer.After(1.0, function()
		buffPending = false
		ns.CaptureBuffs(reason)
	end)
end

table.insert(ns.inits, function()
	ns.On("UNIT_AURA", function(_, unit) if unit == "player" then ScheduleBuffs("aura") end end)
	-- Wetzstein/Öl auftragen oder ablaufen lassen ändert nur das Inventar
	ns.On("UNIT_INVENTORY_CHANGED", function(_, unit) if unit == "player" then ScheduleBuffs("waffe") end end)
	ns.On("PLAYER_REGEN_DISABLED", function() ns.CaptureBuffs("kampfbeginn") end)
	ns.On("PLAYER_ENTERING_WORLD", function() C_Timer.After(3, function() ns.CaptureBuffs("login") end) end)
end)

table.insert(ns.inits, function()
	ns.currentStand = ns.Char().current
	ns.On("PLAYER_ENTERING_WORLD", function() C_Timer.After(3, function() ns.CaptureStand("login") end) end)
	ns.On("PLAYER_REGEN_DISABLED", function() ns.CaptureStand("kampfbeginn") end)
	ns.On("PLAYER_LEVEL_UP", function() C_Timer.After(1.5, function() ns.CaptureStand("levelup") end) end)
	for _, ev in ipairs({ "PLAYER_EQUIPMENT_CHANGED", "UPDATE_SHAPESHIFT_FORM", "CHARACTER_POINTS_CHANGED", "PLAYER_REGEN_ENABLED" }) do
		ns.On(ev, function() Schedule(ev) end)
	end
	for _, ev in ipairs({ "UNIT_STATS", "UNIT_ATTACK_POWER", "UNIT_DAMAGE", "UNIT_ATTACK_SPEED" }) do
		ns.On(ev, function(_, unit) if unit == "player" then Schedule(ev) end end)
	end
end)
