-- BiS Analytics: Namespace, Farben (wie "Was letzte Preis?"), Datenbank, Ereignisse, Befehle.
local ADDON, ns = ...
ns.ADDON = ADDON
ns.NAME = "BiS Analytics"
ns.VERSION = "1.2.1"
ns.FORMAT_VERSION = 1

ns.MAX_STANDS = 300
ns.MAX_TIMELINE = 3000
ns.MAX_FIGHTS = 300

-------------------------------------------------------------------------------
-- Farben und Schrift (aus WasLetztePreis/Core/Init.lua übernommen)
-------------------------------------------------------------------------------
ns.C = {
	bg     = { 0.055, 0.067, 0.086 },
	panel  = { 0.086, 0.106, 0.133 },
	row    = { 0.106, 0.129, 0.165 },
	hover  = { 0.133, 0.169, 0.212 },
	line   = { 0.149, 0.176, 0.216 },
	text   = { 0.902, 0.914, 0.933 },
	muted  = { 0.545, 0.584, 0.639 },
	gold   = { 1, 0.84, 0.48 },
	good   = { 0.298, 0.851, 0.392 },
	bad    = { 1, 0.353, 0.31 },
	blue   = { 0.4, 0.66, 1 },
}
ns.HEX_GOLD = "|cffe8c26a"
ns.HEX_MUTED = "|cff8b95a3"
ns.FONT = "Fonts\\ARIALN.TTF"
ns.WHITE = "Interface\\Buttons\\WHITE8x8"

function ns.Print(msg, ...)
	if select("#", ...) > 0 then msg = msg:format(...) end
	DEFAULT_CHAT_FRAME:AddMessage(ns.HEX_GOLD .. ns.NAME .. "|r " .. tostring(msg))
end

-------------------------------------------------------------------------------
-- Zahlen
-------------------------------------------------------------------------------
-- 1.234 (ganzzahlig, Tausenderpunkt)
function ns.Num(n)
	if type(n) ~= "number" then return "–" end
	n = math.floor(n + 0.5)
	local neg = n < 0
	local s = tostring(math.abs(n)):reverse():gsub("(%d%d%d)", "%1."):reverse():gsub("^%.", "")
	return (neg and "-" or "") .. s
end

-- 12,3 (eine Nachkommastelle)
function ns.Dec(n, digits)
	if type(n) ~= "number" then return "–" end
	local s = string.format("%." .. (digits or 1) .. "f", n)
	return (s:gsub("%.", ","))
end

-- 0.123 -> "12,3 %"
function ns.Pct(n)
	if type(n) ~= "number" then return "–" end
	return ns.Dec(n * 100) .. " %"
end

-------------------------------------------------------------------------------
-- Geheime Werte (moderne Engine): nie damit rechnen
-------------------------------------------------------------------------------
local issecret = issecretvalue
function ns.Secret(v)
	if not issecret then return false end
	local ok, r = pcall(issecret, v)
	return ok and r and true or false
end

-- Zahl oder nil (geheim / keine Zahl)
function ns.N(v)
	if v == nil or ns.Secret(v) or type(v) ~= "number" or v ~= v then return nil end
	return v
end

-- naive Ortszeit wie im Kampflog: "20261121201503"
function ns.LT()
	return date("%Y%m%d%H%M%S")
end

function ns.SpellName(id)
	if type(id) ~= "number" then return nil end
	if C_Spell and C_Spell.GetSpellName then
		local ok, n = pcall(C_Spell.GetSpellName, id)
		if ok and type(n) == "string" and not ns.Secret(n) then return n end
	end
	if GetSpellInfo then
		local ok, n = pcall(GetSpellInfo, id)
		if ok and type(n) == "string" and not ns.Secret(n) then return n end
	end
	return nil
end

function ns.SpellIcon(id)
	if type(id) ~= "number" then return nil end
	if id == 6603 then return "Interface\\Icons\\INV_Sword_04" end
	if C_Spell and C_Spell.GetSpellTexture then
		local ok, t = pcall(C_Spell.GetSpellTexture, id)
		if ok and t and not ns.Secret(t) then return t end
	end
	if GetSpellTexture then
		local ok, t = pcall(GetSpellTexture, id)
		if ok and t and not ns.Secret(t) then return t end
	end
	return "Interface\\Icons\\INV_Misc_QuestionMark"
end

-------------------------------------------------------------------------------
-- Datenbank
-------------------------------------------------------------------------------
function ns.MyGuid()
	local g = UnitGUID and UnitGUID("player")
	if type(g) == "string" and not ns.Secret(g) then return g end
	return nil
end

function ns.CharKey()
	local name = UnitName("player") or "?"
	-- Forever liefert für GetNormalizedRealmName einen leeren Text -> auf GetRealmName ausweichen
	local realm = GetNormalizedRealmName and GetNormalizedRealmName()
	if type(realm) ~= "string" or realm == "" then realm = GetRealmName and GetRealmName() end
	if type(realm) ~= "string" or realm == "" then
		-- kein Realm lesbar (Forever): gleichnamige Twinks auf anderen Realms über die GUID trennen
		local g = ns.MyGuid()
		realm = g and g:match("([^%-]+)$") or "?"
	end
	return name .. "-" .. realm
end

-- Alte, gemeinsam genutzte Daten ("Name-?" bzw. "Name-") dem richtigen Charakter geben:
-- Stände der eigenen Klasse wandern mit, fremde bleiben für den anderen Charakter liegen.
local function TakeOver(old, myClass)
	local c = { stands = {}, timeline = {}, levels = {}, fights = old.fights or {}, buffTimeline = old.buffTimeline or {},
		nextStand = old.nextStand or 1, diag = old.diag or {}, itemSuche = old.itemSuche, itemBerufe = old.itemBerufe, current = nil }
	local rest = 0
	for id, st in pairs(old.stands or {}) do
		if st.class == nil or st.class == myClass then
			c.stands[id] = st
			old.stands[id] = nil
		else
			rest = rest + 1
		end
	end
	local keep = {}
	for _, e in ipairs(old.timeline or {}) do
		if c.stands[e.id] then c.timeline[#c.timeline + 1] = e else keep[#keep + 1] = e end
	end
	old.timeline = keep
	for k, L in pairs(old.levels or {}) do
		if c.stands[L.firstStand or ""] or c.stands[L.lastStand or ""] then c.levels[k] = L end
	end
	return c, rest
end

local function InitDB()
	-- Umstieg von „Wie doll haut?“: Daten einmalig übernehmen (das alte Addon reicht sie nur noch durch).
	-- Seine eigene Datei bleibt unverändert als Sicherung liegen.
	if type(BiSAnalyticsDB) ~= "table" and type(WieDollHautDB) == "table" and type(WieDollHautDB.chars) == "table" then
		BiSAnalyticsDB = WieDollHautDB
		BiSAnalyticsDB.uebernommen = ns.LT()
		ns.takenOver = true
	end
	if type(BiSAnalyticsDB) ~= "table" then BiSAnalyticsDB = {} end
	local db = BiSAnalyticsDB
	if db.formatVersion and db.formatVersion ~= ns.FORMAT_VERSION then
		db.archiv = { formatVersion = db.formatVersion, chars = db.chars }
		db.chars = nil
	end
	db.formatVersion = ns.FORMAT_VERSION
	db.chars = db.chars or {}
	db.opt = db.opt or {}
	db.opt.log = nil -- Kampflog schaltet jetzt ein anderes Addon
	db.meta = db.meta or {}
	db.meta.addonVersion = ns.VERSION
	db.meta.hinweis = "Zeiten: lt = Ortszeit JJJJMMTTHHMMSS (wie im Kampflog), t = Unix-Zeit. Stände: chars[<Name-Realm>].stands, Wechsel: timeline."
	ns.db = db
end

function ns.Char()
	local key = ns.CharKey()
	local c = ns.db.chars[key]
	if not c then
		-- alte Daten unter "Name-" (Version 0.1.0) bzw. "Name-?" (ohne Realm) übernehmen
		c = {}
		local myClass = select(2, UnitClass("player"))
		for _, suffix in ipairs({ "-", "-?" }) do
			local okey = (UnitName("player") or "?") .. suffix
			local old = okey ~= key and ns.db.chars[okey]
			if old then
				local rest
				c, rest = TakeOver(old, myClass)
				if rest == 0 then ns.db.chars[okey] = nil end
				break
			end
		end
		ns.db.chars[key] = c
	end
	c.guid = c.guid or ns.MyGuid()
	c.buffTimeline = c.buffTimeline or {}
	c.stands = c.stands or {}
	c.timeline = c.timeline or {}
	c.levels = c.levels or {}
	c.fights = c.fights or {}
	c.nextStand = c.nextStand or 1
	c.diag = c.diag or {}
	return c, key
end

-------------------------------------------------------------------------------
-- Ereignisse
-------------------------------------------------------------------------------
local frame = CreateFrame("Frame")
local handlers = {}
function ns.On(event, fn)
	if not handlers[event] then
		handlers[event] = {}
		pcall(frame.RegisterEvent, frame, event)
	end
	table.insert(handlers[event], fn)
end
frame:SetScript("OnEvent", function(_, event, ...)
	local list = handlers[event]
	if not list then return end
	for i = 1, #list do
		local ok, err = pcall(list[i], event, ...)
		if not ok then geterrorhandler()(err) end
	end
end)

ns.inits = {}
ns.On("ADDON_LOADED", function(_, name)
	if name ~= ADDON then return end
	InitDB()
	for _, fn in ipairs(ns.inits) do
		local ok, err = pcall(fn)
		if not ok then geterrorhandler()(err) end
	end
end)

-- Nach dem Umstieg das alte Addon abschalten – erst wenn unsere Daten nachweislich gespeichert und wieder geladen wurden
ns.On("PLAYER_ENTERING_WORLD", function()
	if ns.takenOver then
		ns.Print("Daten aus „Wie doll haut?“ übernommen.")
	elseif ns.db and ns.db.uebernommen and type(WieDollHautDB) == "table" and C_AddOns and C_AddOns.DisableAddOn then
		pcall(C_AddOns.DisableAddOn, "WieDollHaut")
	end
end)

ns.On("PLAYER_LOGOUT", function()
	if not ns.db then return end
	ns.db.meta.savedLt = ns.LT()
	ns.db.meta.savedAt = time()
	ns.Char().sucheStand = ns.Items and ns.Items.SearchState and ns.Items.SearchState() or nil
end)

-------------------------------------------------------------------------------
-- Befehle
-------------------------------------------------------------------------------
local function Help()
	ns.Print("Befehle:")
	ns.Print("  /bisa               – Fenster öffnen/schließen")
	ns.Print("  /bisa stand [Notiz] – aktuellen Stat-Stand zeigen (mit Notiz: benennen)")
	ns.Print("  /bisa status        – Kampflog, Sync, Schadensmesser prüfen")
	ns.Print("  /bisa items        – bessere Items für dein Level suchen (alle Skillungen)")
	ns.Print("  /bisa tooltip       – Vergleich mit dem Angelegten im Item-Tooltip an/aus")
	ns.Print("  /bisa minimap       – Minimap-Knopf aus-/einblenden")
	ns.Print("  /bisa reset         – im Spiel erfasste Kämpfe löschen (Stände bleiben)")
end

SLASH_BISANALYTICS1 = "/bisa"
SLASH_BISANALYTICS2 = "/bisanalytics"
SLASH_BISANALYTICS3 = "/wdh" -- alter Befehl
SlashCmdList["BISANALYTICS"] = function(msg)
	msg = msg or ""
	local cmd, rest = msg:match("^%s*(%S*)%s*(.-)%s*$")
	cmd = (cmd or ""):lower()
	if cmd == "" then
		if ns.UI then ns.UI.Toggle() end
	elseif cmd == "stand" then
		ns.PrintStand(rest ~= "" and rest or nil)
	elseif cmd == "items" then
		ns.Items.Search()
	elseif cmd == "tooltip" then
		ns.db.opt.tooltip = ns.db.opt.tooltip == false
		ns.Print("Vergleich im Item-Tooltip: " .. (ns.db.opt.tooltip and "an" or "aus"))
	elseif cmd == "minimap" then
		ns.Minimap.Toggle()
	elseif cmd == "status" then
		ns.PrintStatus()
		local c = ns.Char()
		local su = c.itemSuche
		ns.Print("Item-Suche: " .. (ns.Items.SearchState() or (su and ("%d Funde%s"):format(#(su.funde or {}), su.uebergang and " (noch aus der alten Suche)" or "") or "noch keine")))
		if c.sucheFehler then ns.Print("|cffff6b6bLetzter Fehler der Item-Suche:|r " .. c.sucheFehler) end
	elseif cmd == "reset" then
		wipe(ns.Char().fights)
		ns.Print("Im Spiel erfasste Kämpfe gelöscht.")
		if ns.UI then ns.UI.Refresh() end
	else
		Help()
	end
end
