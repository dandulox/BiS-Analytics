-- BiS Analytics: Item-Daten aus mehreren Quellen.
--   Liste der Items : der Spielclient selbst (kennt jede Item-ID, auch neue Forever-Items)
--   Werte           : der Spielclient (Tooltip und Item-Werte); fehlt die Antwort, Polestar als Ersatz
--   Fundort         : QuestieDB, Polestar, AtlasLoot (auch Tier-Token)
-- Daten anderer Addons werden nur live gelesen: nichts davon landet in unseren SavedVariables oder in der Sync-Datei.
local _, ns = ...
local N = ns.N

local D = {}
ns.ItemData = D

D.MAX_ID = 310000 -- höchste bekannte Forever-ID liegt bei rund 290.000
local INFLIGHT, TRIES, WAIT = 150, 2, 3

-- neuere Clients haben die Item-Funktionen nur noch unter C_Item
local function Api(name) return (C_Item and C_Item[name]) or _G[name] end
D.Api = Api

local function Loaded(name)
	local f = C_AddOns and C_AddOns.IsAddOnLoaded or IsAddOnLoaded
	local ok, r = pcall(f, name)
	return ok and r and true or false
end

-------------------------------------------------------------------------------
-- 1. Item-Liste aus dem Client: je Ausrüstungsort alle IDs (einmal je Sitzung)
-------------------------------------------------------------------------------
local index, scanId, count = nil, 1, 0
local building = {}

-- arbeitet bis `more()` nein sagt; true = Liste fertig
function D.BuildIndex(more)
	if index then return true end
	local f = Api("GetItemInfoInstant")
	if not f then return true end
	while scanId <= D.MAX_ID do
		-- Zeit nur alle 50 IDs prüfen
		for id = scanId, math.min(scanId + 49, D.MAX_ID) do
			local ok, rid, _, _, loc, icon, cls, sub = pcall(f, id)
			if ok and rid and (cls == 2 or cls == 4) and type(loc) == "string" and ns.Items.LOC[loc] then
				local t = building[loc]
				if not t then t = {} building[loc] = t end
				t[#t + 1] = id
				t[#t + 1] = cls * 100 + (sub or 0)
				count = count + 1
			end
		end
		scanId = scanId + 50
		if not more() then break end
	end
	if scanId > D.MAX_ID then
		index = building
		return true
	end
	return false
end
function D.IndexCount() return count, index ~= nil, math.min(1, scanId / D.MAX_ID) end
function D.Index() return index end

-------------------------------------------------------------------------------
-- 2. Vorwissen ohne Server-Abfrage: Stufe und erlaubte Klassen
-------------------------------------------------------------------------------
local function Polestar()
	local p = _G.Polestar
	return type(p) == "table" and type(p.ItemDB) == "table" and p.ItemDB or nil
end

function D.PolestarGet(id)
	local p = Polestar()
	if not p or type(p.Get) ~= "function" then return nil end
	local ok, r = pcall(p.Get, id)
	return ok and type(r) == "table" and r or nil
end

-- -> Stufe oder nil (unbekannt), Klassenmaske (0 = alle)
function D.Hint(id)
	local r = D.PolestarGet(id)
	if r then return N(r.req), N(r.allow) or 0 end
	local q = _G.ItemDB
	if q and q.Get then
		local ok, rl = pcall(q.Get, id, "requiredLevel")
		if ok and N(rl) and rl > 0 then return rl, 0 end
	end
	return nil, 0
end

-- Ersatzwerte aus Polestar, falls der Client nach mehreren Versuchen nichts liefert
local MAP = { str = "str", agi = "agi", sta = "sta", int = "int", spi = "spi", armor = "armor", ap = "ap", rap = "rap", crit = "crit", hit = "hit",
	spellCrit = "scrit", spellHit = "shit", defense = "def", dodge = "dodge", parry = "parry", block = "block", blockValue = "blockWert", mp5 = "mp5",
	dps = "dps", sp = "spdmg", heal = "heal", spNature = "nat", spArcane = "arc", spFire = "fire", spFrost = "frost", spShadow = "shadow", spHoly = "holy" }
function D.PolestarStats(id)
	local r = D.PolestarGet(id)
	if not r or type(r.stats) ~= "table" then return nil end
	local v = ns.Items.NewStats()
	for k, x in pairs(r.stats) do
		if MAP[k] and N(x) then v[MAP[k]] = x end
	end
	-- „Schaden und Heilung“ steht dort in beiden Feldern
	if v.heal >= v.spdmg then v.heal = v.heal - v.spdmg end
	return v, r
end

-------------------------------------------------------------------------------
-- 3. Items vom Client laden: begrenzt gleichzeitig, mit Wiederholung
-------------------------------------------------------------------------------
local Loader = {}
Loader.__index = Loader

-- IDs ohne Antwort merken (gilt für diese Spielversion): sonst wartet jede neue Suche wieder minutenlang auf sie
local function Missing()
	if not ns.db then return {} end
	local build = GetBuildInfo and select(2, GetBuildInfo()) or "?"
	local o = ns.db.ohneDaten
	if type(o) ~= "table" or o.build ~= build then
		o = { build = build, ids = {} }
		ns.db.ohneDaten = o
	end
	return o.ids
end
-- Der Client meldet selbst, wenn es zu einer ID keine Daten gibt
local refused = {}
ns.On("ITEM_DATA_LOAD_RESULT", function(_, id, success)
	if ns.Secret(id) or ns.Secret(success) then return end
	if type(id) == "number" and success == false then refused[id] = true end
end)
local function Exists(id)
	local f = C_Item and C_Item.DoesItemExistByID
	if not f then return true end
	local ok, r = pcall(f, id)
	return not ok or ns.Secret(r) or r ~= false
end
function D.NewLoader(list)
	return setmetatable({ list = list, pos = 1, fly = {}, n = 0, ready = {}, ok = 0, failed = 0 }, Loader)
end

local function Ask(id)
	if C_Item and C_Item.RequestLoadItemDataByID then pcall(C_Item.RequestLoadItemDataByID, id) end
	local f = Api("GetItemInfo")
	if not f then return nil end
	local ok, name, link = pcall(f, id)
	return ok and type(name) == "string" and link or nil
end

-- schiebt die Warteschlange weiter; fertige Einträge liegen in .ready ({eintrag, link|nil})
function Loader:Pump(more)
	local now = GetTime()
	local missing = Missing()
	for id, e in pairs(self.fly) do
		if refused[id] then
			self.fly[id], self.n, self.failed = nil, self.n - 1, self.failed + 1
			self.ready[#self.ready + 1] = { e.item, nil }
			missing[id] = true
		elseif now >= e.nextTry then
			local link = Ask(id)
			if link then
				self.fly[id], self.n, self.ok = nil, self.n - 1, self.ok + 1
				self.ready[#self.ready + 1] = { e.item, link }
			elseif now >= e.till then
				e.tries = e.tries + 1
				if e.tries >= TRIES then
					self.fly[id], self.n, self.failed = nil, self.n - 1, self.failed + 1
					self.ready[#self.ready + 1] = { e.item, nil }
					missing[id] = true
				else
					e.till = now + WAIT
				end
			else
				e.nextTry = now + 0.25
			end
		end
		if not more() then return end
	end
	while self.n < INFLIGHT and self.pos <= #self.list and more() do
		local item = self.list[self.pos]
		self.pos = self.pos + 1
		local link = Ask(item.id)
		if link then
			self.ok = self.ok + 1
			self.ready[#self.ready + 1] = { item, link }
			missing[item.id] = nil
		elseif missing[item.id] or refused[item.id] or not Exists(item.id) then
			-- schon bekannt: nicht noch einmal warten (die Anfrage oben läuft trotzdem, vielleicht klappt es beim nächsten Mal)
			self.failed = self.failed + 1
			self.ready[#self.ready + 1] = { item, nil }
		else
			self.fly[item.id] = { item = item, tries = 0, till = now + WAIT, nextTry = now + 0.25 }
			self.n = self.n + 1
		end
	end
end
function Loader:Done() return self.pos > #self.list and self.n == 0 and #self.ready == 0 end

-------------------------------------------------------------------------------
-- 4. Fundorte
-------------------------------------------------------------------------------
local CLASS_BIT = { WARRIOR = 1, PALADIN = 2, HUNTER = 4, ROGUE = 8, PRIEST = 16, SHAMAN = 64, MAGE = 128, WARLOCK = 256, DRUID = 1024 }
D.CLASS_BIT = CLASS_BIT

local function AreaName(id)
	if type(id) ~= "number" or id <= 0 then return nil end
	if C_Map and C_Map.GetAreaInfo then
		local ok, n = pcall(C_Map.GetAreaInfo, id)
		if ok and type(n) == "string" and n ~= "" then return n end
	end
	return nil
end

-- Aktuelle Phase: Raids, die es in WoW Forever noch nicht gibt. Offen seit 9.12.2026: Onyxias Hort, Hyjalgipfel,
-- Tiefengrabhügel. Betritt der Charakter einen dieser Raids, gilt er ab dann von selbst als offen.
-- inst = Instanz-ID, area = Gebiets-ID, atlas = Seiten der Classic-Beute, ids = Item-Nummern dieses Inhalts (nur ab Stufe 55)
D.PHASE = "2026-12-09"
local LATER = {
	{ inst = 409, area = 2717, name = "Molten Core", atlas = { "MoltenCore", "HydraxianWaterlords" }, ids = { 16795, 16868 } },
	{ inst = 469, area = 2677, name = "Blackwing Lair", atlas = { "BlackwingLair" }, ids = { 16897, 16966, 19334, 19439 } },
	{ inst = 309, area = 1977, name = "Zul'Gurub", atlas = { "Zul'Gurub", "ZandalarTribe" }, ids = { 19440, 20300 } },
	{ inst = 509, area = 3429, name = "Ruins of Ahn'Qiraj", atlas = { "TheRuinsofAhnQiraj", "CenarionCircle" } },
	{ inst = 531, area = 3428, name = "Ahn'Qiraj", atlas = { "TheTempleofAhnQiraj", "BroodOfNozdormu" }, ids = { 20301, 22300 } },
	{ inst = 533, area = 3456, name = "Naxxramas", atlas = { "Naxxramas" }, ids = { 22301, 24999 } },
	-- keine Instanz: Weltbosse sind nicht angekündigt; die alten Rang-Waffen und -Sets sind durch neue ersetzt
	{ atlas = { "WorldBosses" } },
	{ atlas = { "Weapons", "Armor" }, ids = { 16391, 16580, 17562, 17625, 18825, 18877, 23243, 23323, 23451, 23469 } },
}
-- Materialien, die nur aus noch geschlossenen Raids kommen (Feuerkern, Lavakern, Kernleder …)
local MATS = { [17010] = 409, [17011] = 409, [17012] = 409, [11382] = 409, [17203] = 409, [18562] = 469, [19726] = 309, [19774] = 309,
	[19767] = 309, [19768] = 309, [20381] = 531, [22203] = 531, [22682] = 533 }

local function Opened(inst) return inst and ns.db and ns.db.raidsOffen and ns.db.raidsOffen[inst] or false end
function D.PhaseKey()
	local k = D.PHASE
	for _, r in ipairs(LATER) do if Opened(r.inst) then k = k .. "+" .. r.inst end end
	return k
end
local function LaterPage(key)
	for i, r in ipairs(LATER) do
		for _, a in ipairs(r.atlas) do if a == key then return i end end
	end
end
-- Liegt das Gebiet (ID oder Name) in einem noch geschlossenen Raid?
local function LaterZone(area, name)
	for _, r in ipairs(LATER) do
		if r.area and not Opened(r.inst) then
			if area == r.area then return true end
			if type(name) == "string" and (name == r.name or name == AreaName(r.area)) then return true end
		end
	end
	return false
end

-- a) QuestieDB -----------------------------------------------------------------
D.LaterZone = LaterZone

local function NpcInfo(id)
	local db = _G.NpcDB
	if not db then return nil end
	local n = db.Get(id, "name")
	if not n then return nil end
	return n, AreaName(db.Get(id, "zoneID"))
end

local function QuestOk(q, class, mask)
	local db = _G.QuestDB
	local races = db.Get(q, "requiredRaces")
	if mask and type(races) == "number" and races ~= 0 and bit.band(races, mask) == 0 then return false end
	local cls = db.Get(q, "requiredClasses")
	if type(cls) == "number" and cls ~= 0 and CLASS_BIT[class] and bit.band(cls, CLASS_BIT[class]) == 0 then return false end
	return true
end

local function FromQuestie(id, class, mask)
	local idb, qdb = _G.ItemDB, _G.QuestDB
	if not idb or not qdb or not idb.Get then return nil end
	local qr = idb.Get(id, "questRewards")
	local later
	if type(qr) == "table" then
		for _, q in ipairs(qr) do
			if LaterZone(qdb.Get(q, "zoneOrSort")) then
				later = true
			elseif QuestOk(q, class, mask) then
				local name = qdb.Get(q, "name") or ("Quest " .. q)
				local ort = AreaName(qdb.Get(q, "zoneOrSort"))
				if not ort then
					local sb = qdb.Get(q, "startedBy")
					local npc = type(sb) == "table" and type(sb[1]) == "table" and sb[1][1]
					if npc then
						local nn, z = NpcInfo(npc)
						ort = z
						if nn then name = name .. " (von " .. nn .. ")" end
					end
				end
				return { art = "Quest", text = name, ort = ort, quest = q, questLevel = qdb.Get(q, "questLevel") }
			end
		end
	end
	local vend = idb.Get(id, "vendors")
	if type(vend) == "table" and vend[1] then
		local n, z = NpcInfo(vend[1])
		return { art = "Händler", text = n or ("NPC " .. vend[1]), ort = z }
	end
	local drops = idb.Get(id, "npcDrops")
	if type(drops) == "table" then
		-- Gegner in geschlossenen Raids zählen nicht
		local open = {}
		for _, n in ipairs(drops) do
			if _G.NpcDB and LaterZone(_G.NpcDB.Get(n, "zoneID")) then later = true else open[#open + 1] = n end
		end
		drops = open
	end
	if type(drops) == "table" and #drops >= 1 then
		local n, z = NpcInfo(drops[1])
		if #drops <= 4 then
			return { art = "Drop", text = (n or ("NPC " .. drops[1])) .. (#drops > 1 and (" u. a. (" .. #drops .. ")") or ""), ort = z }
		end
		return { art = "Weltdrop", text = "von " .. #drops .. " Gegnern", schwach = true }
	end
	return nil, later
end

-- b) Polestar ------------------------------------------------------------------
local function FromPolestar(id, class, faction)
	local p = Polestar()
	if not p or type(p.Sources) ~= "function" then return nil end
	local ok, list = pcall(p.Sources, id)
	if not ok or type(list) ~= "table" then return nil end
	local side = faction == "Alliance" and 1 or faction == "Horde" and 2 or nil
	local later
	for _, s in ipairs(list) do
		if LaterZone(nil, s.zoneName) then
			later = true
		elseif s.kind == "quest" then
			local q = type(p.Quest) == "function" and select(2, pcall(p.Quest, s.quest))
			local rc = type(q) == "table" and N(q.reqClass) or 0
			local clsOk = rc == 0 or not CLASS_BIT[class] or bit.band(rc, CLASS_BIT[class]) ~= 0
			if clsOk and (not side or not s.side or s.side == 0 or s.side == 3 or s.side == side) then
				return { art = "Quest", text = s.name or ("Quest " .. tostring(s.quest)), ort = s.zoneName, quest = s.quest, questLevel = N(s.level) }
			end
		elseif s.kind == "drop" then
			return { art = "Drop", text = (s.npcName or "Gegner im Dungeon") .. (N(s.pct) and s.pct > 0 and (" (" .. ns.Dec(s.pct, 1) .. " %)") or ""), ort = s.zoneName }
		elseif s.kind == "craft" then
			return { art = "Hergestellt", text = tostring(s.profession or "Beruf") .. (N(s.skill) and (" (" .. s.skill .. ")") or "") }
		end
	end
	return nil, later
end

-- c) AtlasLoot: Beutetabellen einmal je Sitzung umdrehen (Item -> Boss); Token zeigen auf ihre Setteile ---------
local MODS = { AtlasLootContinued_DungeonsAndRaids = "Drop", AtlasLootContinued_Crafting = "Hergestellt",
	AtlasLootContinued_Factions = "Ruf", AtlasLootContinued_PvP = "PvP" }
local craftNow = {} -- [zauber] = true: Rezept steht auf einer Forever-Seite
local later = {} -- [id] = Nummer in LATER (Beute der noch geschlossenen Raids)
local atlas, tokenOf -- [id] = { art, modul, inhalt, boss }; [setteil] = token
local atlasQueue

local function AtlasRoot()
	local a = _G.AtlasLoot
	return type(a) == "table" and type(a.ItemDB) == "table" and type(a.ItemDB.Storage) == "table" and a or nil
end

local function AddToken(a, id)
	local T = a.Data and a.Data.Token
	if not T or not T.GetClassItemsForToken then return end
	for _, class in ipairs(ns.Specs.CLASSES) do
		local ok, items = pcall(T.GetClassItemsForToken, id, class)
		if ok and type(items) == "table" then
			for _, i in ipairs(items) do if type(i) == "number" and not tokenOf[i] then tokenOf[i] = id end end
		end
	end
end

-- lädt die nötigen Teile von AtlasLoot und Polestar (nur außerhalb des Kampfes)
function D.LoadHelpers()
	if InCombatLockdown and InCombatLockdown() then return end
	local p = Polestar()
	if p and p.Load then pcall(p.Load) end
	local a = AtlasRoot()
	if a and a.Loader and a.Loader.LoadModule then
		for m in pairs(MODS) do
			if not Loaded(m) then pcall(a.Loader.LoadModule, a.Loader, m) end
		end
	end
end

-- true = fertig (auch ohne AtlasLoot)
function D.BuildAtlas(more)
	if atlas then return true end
	local a = AtlasRoot()
	if not a then return true end
	if not atlasQueue then
		atlasQueue = { map = {} }
		tokenOf = {}
		for m, art in pairs(MODS) do
			local data = a.ItemDB.Storage[m]
			local ok, list = pcall(a.ItemDB.GetModuleList, a.ItemDB, m)
			if type(data) == "table" and ok and type(list) == "table" then
				for _, key in ipairs(list) do atlasQueue[#atlasQueue + 1] = { m = m, art = art, key = key, data = data } end
			end
		end
	end
	local map = atlasQueue.map
	while #atlasQueue > 0 do
		local q = table.remove(atlasQueue)
		local content = q.data[q.key]
		-- nur die Seiten von Forever: die Classic-Seiten kennen andere Beute
		-- (die Classic-Seiten der geschlossenen Raids sagen aber, was es noch nicht gibt)
		local now = type(content) == "table" and content.gameVersion == a.FOREVER_VERSION_NUM
		local page = type(content) == "table" and not now and LaterPage(q.key)
		if type(content) == "table" and type(content.items) == "table" and (now or page) then
			for b, boss in ipairs(content.items) do
				if type(boss) == "table" and (page or not boss.NoIndex and not boss.IgnoreAsSource) then
					-- Zusatzbosse der Tier-0,5-Reihe: im Spiel noch nicht bestätigt
					local soon = (N(boss.ContentPhase) or 0) >= 5 or nil
					for dif, tab in pairs(boss) do
						local art = type(tab) == "table" and (tab.TableType or boss.TableType or content.items.TableType or content.TableType or 1)
						local okF, form = pcall(q.data.GetItemTableType, q.data, art)
						local isItem = not okF or type(form) ~= "table" or form[1] == "Item"
						-- Berufsseiten nennen den Herstellungszauber statt des Items
						if now and not isItem and type(dif) == "number" and type(tab) == "table" and q.m == "AtlasLootContinued_Crafting" then
							for _, entry in ipairs(tab) do
								if type(entry) == "table" and type(entry[2]) == "number" then craftNow[entry[2]] = true end
							end
						end
						if type(dif) == "number" and type(tab) == "table" and isItem and not tab.OnRequest and not tab.__linkedInfo then
							for _, entry in ipairs(tab) do
								local id = type(entry) == "table" and entry[2]
								if type(id) == "number" and id < 900000 then
									if page then
										later[id] = page
									elseif not map[id] or (map[id].soon and not soon) then
										map[id] = { art = q.art, m = q.m, key = q.key, boss = b, soon = soon }
										AddToken(a, id)
									end
								end
							end
						end
					end
				end
			end
		end
		if not more() then return false end
	end
	atlas, atlasQueue = map, nil
	return true
end

local function AtlasText(e)
	local a = AtlasRoot()
	local c = a and a.ItemDB.Storage[e.m] and a.ItemDB.Storage[e.m][e.key]
	if type(c) ~= "table" then return nil end
	local ok, ort = pcall(c.GetName, c, true)
	local ok2, boss = pcall(c.GetNameForItemTable, c, e.boss, true)
	ort = ok and type(ort) == "string" and ort or tostring(e.key)
	return ok2 and type(boss) == "string" and boss or nil, ort
end

local function FromAtlas(id)
	if atlas then
		local e = atlas[id]
		if e then
			local boss, ort = AtlasText(e)
			return { art = e.art, text = boss or ort, ort = boss and ort or nil }
		end
		local t = tokenOf[id]
		if t and atlas[t] and not atlas[t].soon then
			local boss, ort = AtlasText(atlas[t])
			local name = Api("GetItemInfo") and Api("GetItemInfo")(t)
			return { art = "Token", text = (type(name) == "string" and name or "Tier-Token") .. (boss and (" – " .. boss) or ""), ort = ort }
		end
	end
	local a = AtlasRoot()
	local src = a and a.Addons and a.Addons.GetAddon and select(2, pcall(a.Addons.GetAddon, a.Addons, "Sources"))
	if type(src) == "table" and src.GetSourceDetail then
		local ok, text = pcall(src.GetSourceDetail, src, id)
		if ok and type(text) == "string" then return { art = "Drop/Quest", text = text } end
	end
	return nil
end

-- Hergestelltes: true = braucht Material, das es noch nicht gibt; false = Rezept ist im Spiel; nil = unbekannt
local function Crafted(id)
	local a = AtlasRoot()
	local P = a and a.Data and a.Data.Profession
	if not P or not P.GetCraftSpellForCreatedItem or not P.GetProfessionData then return nil end
	local ok, spell = pcall(P.GetCraftSpellForCreatedItem, id)
	local ok2, d = pcall(P.GetProfessionData, ok and spell or nil)
	local mats = ok and spell and ok2 and type(d) == "table" and d[6]
	if type(mats) ~= "table" then return nil end
	for _, m in ipairs(mats) do if MATS[m] and not Opened(MATS[m]) then return true end end
	if craftNow[spell] then return false end
	return nil
end

-- Gehört das Item zu Inhalt, der noch nicht offen ist?
function D.IsLater(id)
	local made = Crafted(id)
	if made ~= nil then return made end
	if atlas then
		-- die Forever-Seiten haben das letzte Wort: manches alte Raid-Teil gibt es dort schon woanders
		local e = atlas[id]
		if e then return e.soon == true end
		if tokenOf[id] and atlas[tokenOf[id]] then return atlas[tokenOf[id]].soon == true end
	end
	local p = later[id]
	if p and not Opened(LATER[p].inst) then return true end
	for _, r in ipairs(LATER) do
		if r.ids and not Opened(r.inst) then
			for i = 1, #r.ids, 2 do
				if id >= r.ids[i] and id <= r.ids[i + 1] then
					local req = D.Hint(id)
					return not req or req == 0 or req >= 55
				end
			end
		end
	end
	return false
end

-- Raid betreten, der hier noch als geschlossen gilt: ab jetzt offen
ns.On("PLAYER_ENTERING_WORLD", function()
	if not ns.db or not GetInstanceInfo then return end
	local ok, _, kind, _, _, _, _, _, inst = pcall(GetInstanceInfo)
	if not ok or kind ~= "raid" then return end
	for _, r in ipairs(LATER) do
		if r.inst and r.inst == inst and not Opened(inst) then
			ns.db.raidsOffen = ns.db.raidsOffen or {}
			ns.db.raidsOffen[inst] = true
		end
	end
end)

-- beste bekannte Quelle (nil, true = gibt es erst in einer späteren Phase); `fremd` = Text stammt nicht aus QuestieDB und wird deshalb nicht gespeichert
function D.Source(id, class, mask, faction)
	if D.IsLater(id) then return nil, true end
	local ok, q, l1 = pcall(FromQuestie, id, class, mask)
	q = ok and q or nil
	if q and not q.schwach then return q end
	local s, l2 = FromAtlas(id), nil
	if not s then s, l2 = FromPolestar(id, class, faction) end
	if s then s.fremd = true return s end
	return q, not q and (ok and l1 or l2) or nil
end

-- welche Helfer sind da? (für /bisa status)
function D.Helpers()
	return { QuestieDB = _G.ItemDB ~= nil and _G.QuestDB ~= nil, Polestar = Polestar() ~= nil, AtlasLoot = AtlasRoot() ~= nil }
end
