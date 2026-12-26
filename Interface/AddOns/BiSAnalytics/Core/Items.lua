-- BiS Analytics: Item-Vorschläge im Spiel.
-- Kandidaten und Werte kommen aus dem Spielclient (Core/ItemData.lua), Fundorte aus QuestieDB, AtlasLoot und
-- Polestar. Bewertet wird für jede Skillung (Core/Specs.lua) gegen das, was du gerade trägst, oder als BiS-Liste
-- für jede Klasse und Stufe. Nichts wird aus dem Netz geladen.
local _, ns = ...
local N = ns.N

local I = {}
ns.Items = I

-- Item-Funktionen: neuere Clients haben sie nur noch unter C_Item
local function Api(name)
	return (C_Item and C_Item[name]) or _G[name]
end
local function InfoInstant(x)
	local f = Api("GetItemInfoInstant")
	if not f then return nil end
	local ok, id, _, _, equipLoc, _, classID, subID = pcall(f, x)
	if ok then return id, equipLoc, classID, subID end
	return nil
end
local function ItemInfo(x)
	local f = Api("GetItemInfo")
	if not f then return nil end
	local ok, name, link, quality, ilvl, minLevel, _, _, _, equipLoc, icon, _, classID, subID = pcall(f, x)
	if not ok then return nil end
	return name, link, quality, ilvl, minLevel, equipLoc, icon, classID, subID
end
I.ItemInfo = ItemInfo
function I.Icon(id)
	local f = Api("GetItemIconByID") or Api("GetItemIcon")
	if f then
		local ok, ic = pcall(f, id)
		if ok then return ic end
	end
	return select(7, ItemInfo(id))
end

-- Ausrüstungsort -> Platz(e)
local LOC = {
	INVTYPE_HEAD = { 1, "Kopf" }, INVTYPE_NECK = { 2, "Hals" }, INVTYPE_SHOULDER = { 3, "Schulter" },
	INVTYPE_CLOAK = { 15, "Rücken" }, INVTYPE_CHEST = { 5, "Brust" }, INVTYPE_ROBE = { 5, "Brust" },
	INVTYPE_WRIST = { 9, "Handgelenke" }, INVTYPE_HAND = { 10, "Hände" }, INVTYPE_WAIST = { 6, "Taille" },
	INVTYPE_LEGS = { 7, "Beine" }, INVTYPE_FEET = { 8, "Füße" }, INVTYPE_FINGER = { 11, "Finger", 12 },
	INVTYPE_TRINKET = { 13, "Schmuck", 14 }, INVTYPE_WEAPON = { 16, "Waffe" }, INVTYPE_WEAPONMAINHAND = { 16, "Waffe" },
	INVTYPE_2HWEAPON = { 16, "Waffe", nil, true }, INVTYPE_WEAPONOFFHAND = { 17, "Schildhand" },
	INVTYPE_HOLDABLE = { 17, "Schildhand" }, INVTYPE_SHIELD = { 17, "Schildhand" }, INVTYPE_RANGED = { 18, "Distanz" },
	INVTYPE_RANGEDRIGHT = { 18, "Distanz" }, INVTYPE_THROWN = { 18, "Distanz" }, INVTYPE_RELIC = { 18, "Relikt" },
}
I.LOC = LOC

-- Waffen-Unterklassen je Klasse (Classic)
local WEAPONS = {
	DRUID = { [4] = true, [5] = true, [6] = true, [10] = true, [13] = true, [15] = true },
	ROGUE = { [0] = true, [2] = true, [3] = true, [4] = true, [7] = true, [13] = true, [15] = true, [16] = true, [18] = true },
	HUNTER = { [0] = true, [1] = true, [2] = true, [3] = true, [6] = true, [7] = true, [8] = true, [10] = true, [13] = true, [15] = true, [18] = true },
	WARRIOR = { [0] = true, [1] = true, [2] = true, [3] = true, [4] = true, [5] = true, [6] = true, [7] = true, [8] = true, [10] = true, [13] = true, [15] = true, [16] = true, [18] = true },
	PALADIN = { [0] = true, [1] = true, [4] = true, [5] = true, [6] = true, [7] = true, [8] = true },
	SHAMAN = { [0] = true, [1] = true, [4] = true, [5] = true, [10] = true, [13] = true, [15] = true },
	PRIEST = { [4] = true, [10] = true, [15] = true, [19] = true },
	MAGE = { [7] = true, [10] = true, [15] = true, [19] = true },
	WARLOCK = { [7] = true, [10] = true, [15] = true, [19] = true },
}
local SHIELD = { WARRIOR = true, PALADIN = true, SHAMAN = true }
local RELIC = { DRUID = 8, PALADIN = 7, SHAMAN = 9 }

-- schwerste tragbare Rüstungsart (Unterklasse von Klasse 4: 1 Stoff, 2 Leder, 3 Kette, 4 Platte)
local function ArmorSub(class, lvl)
	if class == "DRUID" or class == "ROGUE" then return 2 end
	if class == "HUNTER" or class == "SHAMAN" then return lvl >= 40 and 3 or 2 end
	if class == "WARRIOR" or class == "PALADIN" then return lvl >= 40 and 4 or 3 end
	return 1
end

-- zwei Waffen: Schurke ab 10, Krieger und Jäger ab 20; andere nur, wenn das Spiel es für den eigenen Charakter sagt
function I.CanDual(class, lvl)
	if class == "ROGUE" then return lvl >= 10 end
	if class == "WARRIOR" or class == "HUNTER" then return lvl >= 20 end
	if CanDualWield and class == ns.Specs.Class() then
		local ok, r = pcall(CanDualWield)
		return ok and not ns.Secret(r) and r == true
	end
	return false
end
-- Kann eine Einhandwaffe dieser Skillung auch in die Schildhand?
local function DualSpec(spec, lvl) return lvl >= 20 and (spec.waffe == "beid" or spec.zweiWaffen) and true or false end

-- Kann die Klasse das tragen? Leichtere Rüstung ist erlaubt – ob sie sich lohnt, entscheidet die Bewertung.
function I.Fits(class, lvl, equipLoc, classID, subID)
	local L = LOC[equipLoc]
	if not L then return false end
	if equipLoc == "INVTYPE_WEAPONOFFHAND" and not I.CanDual(class, lvl) then return false end
	if classID == 2 then return (WEAPONS[class] or {})[subID] == true end
	if classID ~= 4 then return false end
	if equipLoc == "INVTYPE_CLOAK" or equipLoc == "INVTYPE_NECK" or equipLoc == "INVTYPE_FINGER" or equipLoc == "INVTYPE_TRINKET" then return true end
	if equipLoc == "INVTYPE_HOLDABLE" then return subID == 0 end
	if equipLoc == "INVTYPE_SHIELD" then return SHIELD[class] == true end
	if equipLoc == "INVTYPE_RELIC" then return RELIC[class] == subID end
	return type(subID) == "number" and subID >= 1 and subID <= ArmorSub(class, lvl)
end

-- Passt die Waffenart zur Skillung? (Schutz nur mit Schild, Waffen-Krieger Zweihand, Schurken zwei Waffen …)
function I.SpecFits(spec, lvl, equipLoc, classID, subID)
	local L = LOC[equipLoc]
	if not L then return false end
	local w = spec.waffe
	-- beidhändiges Kämpfen gibt es bei Schurken ab 10, bei Kriegern ab 20
	if w == "beid" and lvl < 20 then w = "egal" end
	if L[1] == 16 then
		if spec.dolch and lvl >= 20 and subID ~= 15 then return false end
		if w == "zwei" then return L[4] == true or lvl < 20 end
		if w == "schild" or w == "beid" then return not L[4] end
	elseif L[1] == 17 then
		if w == "zwei" then return lvl < 20 end
		if w == "schild" then return equipLoc == "INVTYPE_SHIELD" end
		if w == "beid" then return classID == 2 end
	end
	return true
end

-------------------------------------------------------------------------------
-- Gestalt des Druiden: Bär/Katze/Eule, ohne Gestalt Heiler; andere Klassen: nil
-------------------------------------------------------------------------------
function I.Form()
	if select(2, UnitClass("player")) ~= "DRUID" then return nil end
	local ok, idx = pcall(GetShapeshiftForm)
	if not ok or type(idx) ~= "number" or ns.Secret(idx) then return nil end
	if idx == 0 then return nil end -- ohne Gestalt entscheiden die Talente
	local ok2, id = pcall(GetShapeshiftFormID)
	if ok2 and type(id) == "number" and not ns.Secret(id) then
		if id == 31 then return "gleichgewicht" end
		if id == 1 then return "katze" end
		if id == 5 or id == 8 then return "baer" end
		return nil -- Reise-/Wassergestalt
	end
	local ok3, _, _, _, spell = pcall(GetShapeshiftFormInfo, idx)
	local n = ok3 and spell and ns.SpellName(spell) or ""
	if n:find("Mondkin") then return "gleichgewicht" end
	if n:find("Katze") then return "katze" end
	if n:find("Bär") then return "baer" end
	return nil
end

local function R2(x) return math.floor(x * 100 + 0.5) / 100 end

local scan
local function TooltipLines(link)
	local out = {}
	if C_TooltipInfo and C_TooltipInfo.GetHyperlink then
		local ok, data = pcall(C_TooltipInfo.GetHyperlink, link)
		if ok and type(data) == "table" and type(data.lines) == "table" then
			for _, l in ipairs(data.lines) do
				if type(l.leftText) == "string" and not ns.Secret(l.leftText) then out[#out + 1] = l.leftText end
			end
			if #out > 0 then return out end
		end
	end
	if not scan then
		scan = CreateFrame("GameTooltip", "BiSAnalyticsScanTip", nil, "GameTooltipTemplate")
		scan:SetOwner(WorldFrame, "ANCHOR_NONE")
	end
	scan:ClearLines()
	local ok = pcall(scan.SetHyperlink, scan, link)
	if not ok then return out end
	for i = 1, scan:NumLines() do
		local fs = _G["BiSAnalyticsScanTipTextLeft" .. i]
		local t = fs and fs:GetText()
		if type(t) == "string" then out[#out + 1] = t end
	end
	return out
end

local function Num(s)
	if not s then return nil end
	return tonumber((s:gsub(",", ".")))
end

function I.NewStats()
	return { str = 0, agi = 0, ap = 0, rap = 0, feral = 0, crit = 0, hit = 0, dps = 0, sta = 0, armor = 0, def = 0, dodge = 0, parry = 0, block = 0, blockWert = 0,
		int = 0, spi = 0, heal = 0, spdmg = 0, nat = 0, arc = 0, fire = 0, frost = 0, shadow = 0, holy = 0, mp5 = 0, scrit = 0, shit = 0 }
end

-- Item-Wert -> Gewicht (Heilung und Waffen-DPS rechnet I.Score selbst)
local WEIGHT = { str = "str", agi = "agi", ap = "ap", rap = "rap", feral = "feral", crit = "kritProzent", hit = "trefferProzent", sta = "sta", armor = "armor",
	def = "def", dodge = "dodge", parry = "parry", block = "block", blockWert = "blockWert", int = "int", spi = "spi", mp5 = "mp5", spdmg = "sp",
	nat = "nat", arc = "arc", fire = "fire", frost = "frost", shadow = "shadow", holy = "holy", scrit = "krit", shit = "hit" }
local SCHOOL = { natur = "nat", arkan = "arc", feuer = "fire", frost = "frost", schatten = "shadow", heilig = "holy" }

local function Prefix(global, default)
	local s = type(global) == "string" and global or default
	return (s:gsub("%%.*$", ""))
end

-- eine Tooltipzeile (lt = klein geschrieben) auf feste Werte prüfen
local function Parse(v, lt, fromStats)
	local spellLine = lt:find("zauber") ~= nil
	local h = lt:match("trefferchance um (%d+[,.]?%d*)%s*%%")
	-- „kritische Trefferchance um 1%“ ist kein Treffer
	if h and not spellLine and not lt:find("kritisch") then v.hit = v.hit + Num(h) end
	-- Zaubertreffer: „Trefferchance mit Zaubern um 1%“ / „Chance, mit Zaubern zu treffen, um 1%“
	if spellLine and lt:find("treff") and not lt:find("kritisch") then
		local sh = lt:match("um (%d+[,.]?%d*)%s*%%")
		if sh then v.shit = v.shit + Num(sh) end
	end
	local c = lt:match("kritischen treffer[^%d]-um (%d+[,.]?%d*)%s*%%") or lt:match("kritische trefferchance[^%d]-um (%d+[,.]?%d*)%s*%%")
	if c then
		if spellLine then v.scrit = v.scrit + Num(c) else v.crit = v.crit + Num(c) end
	end
	-- Zauberwerte (Classic-Tooltips)
	if not fromStats.spdmg then
		local sd = lt:match("schaden und heilung um bis zu (%d+)")
		if sd then v.spdmg = v.spdmg + Num(sd) end
	end
	if not fromStats.heal and not lt:find("schaden") then
		local hl = lt:match("heilung um bis zu (%d+)")
		if hl then v.heal = v.heal + Num(hl) end
	end
	if lt:find("schaden um bis zu") and not lt:find("heilung") then
		local x = lt:match("schaden um bis zu (%d+)")
		if x then
			for wort, k in pairs(SCHOOL) do
				if lt:find(wort) then v[k] = v[k] + Num(x) end
			end
		end
	end
	if not fromStats.mp5 then
		local m = lt:match("alle 5 sek%.? (%d+) punkt") or lt:match("(%d+) mana alle 5")
		if m then v.mp5 = v.mp5 + Num(m) end
	end
	if v.int == 0 then
		local ii = lt:match("^%+(%d+) intelligenz")
		if ii then v.int = Num(ii) end
	end
	if v.spi == 0 then
		local sw = lt:match("^%+(%d+) willenskraft")
		if sw then v.spi = Num(sw) end
	end
	if v.ap == 0 then
		local a = lt:match("angriffskraft um (%d+)%.?$") or lt:match("^%+(%d+) angriffskraft")
		if a and not lt:find("gestalt") and not lt:find("distanz") then v.ap = v.ap + Num(a) end
	end
	if not fromStats.rap and lt:find("distanzangriffskraft") then
		local a = lt:match("distanzangriffskraft um (%d+)") or lt:match("^%+(%d+) distanz")
		if a then v.rap = v.rap + Num(a) end
	end
	if v.feral == 0 and lt:find("gestalt") then
		local f = lt:match("angriffskraft um (%d+)")
		if f then v.feral = Num(f) end
	end
	if v.dps == 0 then
		local d = lt:match("%((%d+[,.]?%d*) schaden pro sekunde%)")
		if d then v.dps = Num(d) end
	end
	-- Tank-Werte (Forever: Ausweichen in Prozent, Verteidigung als Fertigkeit)
	local dg = lt:match("aus%a-weich[^%d]-um (%d+[,.]?%d*)%s*%%")
	if dg then v.dodge = v.dodge + Num(dg) end
	local pr = lt:match("parier[^%d]-um (%d+[,.]?%d*)%s*%%")
	if pr and not lt:find("verringert") then v.parry = v.parry + Num(pr) end
	local bl = lt:match("block[^%d]-um (%d+[,.]?%d*)%s*%%")
	if bl then v.block = v.block + Num(bl) end
	local bw = lt:match("blockwert[^%d]-um (%d+)") or lt:match("^(%d+) blocken")
	if bw and not bl then v.blockWert = v.blockWert + Num(bw) end
	if v.def == 0 then
		local df = lt:match("verteidigung[^%d]-um %+?(%d+)") or lt:match("^%+(%d+) verteidigung")
		if df then v.def = Num(df) end
	end
	if v.armor == 0 then
		local ar = lt:match("^(%d+) rüstung")
		if ar then v.armor = Num(ar) end
	end
	if v.sta == 0 then
		local sa = lt:match("^%+(%d+) ausdauer")
		if sa then v.sta = Num(sa) end
	end
end

-- Werte eines Items: Grundwerte aus GetItemStats, Prozent-Werte und Angriffskraft aus dem Tooltip
function I.Stats(link)
	local v = I.NewStats()
	local gs = (C_Item and C_Item.GetItemStats) or GetItemStats
	local ok, st = pcall(gs, link)
	if ok and type(st) == "table" then
		v.str = N(st.ITEM_MOD_STRENGTH_SHORT) or 0
		v.agi = N(st.ITEM_MOD_AGILITY_SHORT) or 0
		v.sta = N(st.ITEM_MOD_STAMINA_SHORT) or 0
		v.armor = N(st.RESISTANCE0_NAME) or 0
		v.def = N(st.ITEM_MOD_DEFENSE_SKILL_RATING_SHORT) or 0
		v.ap = N(st.ITEM_MOD_ATTACK_POWER_SHORT) or 0
		v.feral = N(st.ITEM_MOD_FERAL_ATTACK_POWER_SHORT) or 0
		v.dps = N(st.ITEM_MOD_DAMAGE_PER_SECOND_SHORT) or 0
		v.int = N(st.ITEM_MOD_INTELLECT_SHORT) or 0
		v.spi = N(st.ITEM_MOD_SPIRIT_SHORT) or 0
		v.spdmg = N(st.ITEM_MOD_SPELL_POWER_SHORT) or N(st.ITEM_MOD_SPELL_DAMAGE_DONE_SHORT) or 0
		v.heal = N(st.ITEM_MOD_SPELL_HEALING_DONE_SHORT) or 0
		v.mp5 = N(st.ITEM_MOD_POWER_REGEN0_SHORT) or N(st.ITEM_MOD_MANA_REGENERATION_SHORT) or 0
		v.rap = N(st.ITEM_MOD_RANGED_ATTACK_POWER_SHORT) or 0
		-- steht „Schaden und Heilung“ in beiden Feldern, zählt es nur einmal
		if v.heal > 0 and v.heal == v.spdmg then v.heal = 0 end
	end
	local fromStats = { spdmg = v.spdmg > 0, heal = v.heal > 0 or v.spdmg > 0 and st and N(st.ITEM_MOD_SPELL_HEALING_DONE_SHORT) ~= nil, mp5 = v.mp5 > 0, rap = v.rap > 0 }
	local pClass, pRace = Prefix(ITEM_CLASSES_ALLOWED, "Klassen: "), Prefix(ITEM_RACES_ALLOWED, "Völker: ")
	local lines, name, set = TooltipLines(link)
	for _, t in ipairs(lines) do
		local lt = t:lower()
		if t:sub(1, #pClass) == pClass then v.klassen = t:sub(#pClass + 1) end
		if t:sub(1, #pRace) == pRace then v.voelker = t:sub(#pRace + 1) end
		if lt:find("^benötigt ") and not lt:find("^benötigt stufe") and not lt:find("^benötigt level") then v.hinweis = t end
		-- Set-Boni, Benutzen- und Zufallseffekte sind keine festen Werte: nicht mitzählen
		if lt:find("^%(%d+%) ?set ?:") or lt:find("^set ?:") or lt:find("^benutzen:") or lt:find("^chance bei treffer") then lt = "" end
		name = name or t:match("^(.+) %(%d+/%d+%)$")
		if lt == "" and t:lower():find("^%(?%d*%)? ?set ?:") then set = true end
		-- „Heilung um bis zu 86 und Schaden um bis zu 29“: die 29 stecken schon in den 86
		local hh, dd = lt:match("heilung um bis zu (%d+) und .-schaden um bis zu (%d+)")
		if hh then
			hh, dd = Num(hh), Num(dd)
			if not fromStats.spdmg then v.spdmg, v.heal, fromStats.spdmg, fromStats.heal = dd, hh, true, true end
			if v.spdmg == dd and v.heal == hh then v.heal = math.max(0, hh - dd) end
			lt = ""
		end
		Parse(v, lt, fromStats)
	end
	if set and name then v.satz = I.ReadSet(link, name, lines) end
	return v
end


-- slot: 16 Waffenhand, 17 Schildhand, 18 Distanz (Waffen-DPS zählt je Platz verschieden)
function I.Score(v, w, slot)
	local dw = slot == 18 and w.fernDps or slot == 17 and w.nebenDps or slot ~= 18 and slot ~= 17 and w.waffenDps or 0
	local s = v.dps * dw
	for k, f in pairs(WEIGHT) do
		local x, y = v[k], w[f]
		if x and y and x ~= 0 then s = s + x * y end
	end
	-- Heilung zählt zusammen mit „Schaden und Heilung“
	return s + (v.heal + v.spdmg) * (w.heal or 0)
end

-- Darf die Klasse/das Volk das Teil tragen? (Zeilen „Klassen: …“ und „Völker: …“)
function I.Allowed(v, class, race)
	if v.klassen then
		local ok = false
		for _, t in ipairs({ LOCALIZED_CLASS_NAMES_MALE, LOCALIZED_CLASS_NAMES_FEMALE, ns.Specs.CLASS_NAME }) do
			local n = type(t) == "table" and t[class]
			if type(n) == "string" and v.klassen:find(n, 1, true) then ok = true end
		end
		if not ok then return false end
	end
	if race and v.voelker and not v.voelker:find(race, 1, true) then return false end
	return true
end

-- Angelegtes Teil ohne seine Verzauberung bewerten: die Verzauberung geht beim Tausch verloren bzw.
-- kommt neu aufs neue Teil, und ein Wetzstein/Öl ist nur geliehen – verglichen werden die Grundwerte.
function I.StripEnchant(link)
	if type(link) ~= "string" then return link end
	return (link:gsub("(item:%d+):%d*", "%1:"))
end

-------------------------------------------------------------------------------
-- Setboni. Texte und Stückzahlen kommen nur aus dem Tooltip des Spiels (Forever hat eigene Stufen).
-------------------------------------------------------------------------------
-- Effekte mit Bedingung, Chance oder nur für einzelne Zauber lassen sich nicht als fester Wert rechnen
local NOVALUE = { "chance beim", "chance bei ", "chance von", "chance auf", "chance, dass", "wenn ", "beim ", "bei ", "nach ", "jede[rsm]? ", "sek%. lang", "min%. lang", "verringert",
	"reduziert", "verkürzt", "%f[%a]dauer%f[%A]", "gegen ", "gruppe", "begleiter", "tier ", "totem", "siegel", "segen", "aura", "fluch", "energie", "wut", "zaubers ", "fähigkeit", "„", "\"", "'",
	"%f[%a]von [^z]" }
function I.BonusVec(text)
	local lt = text:lower()
	for _, p in ipairs(NOVALUE) do if lt:find(p) then return nil end end
	local v = I.NewStats()
	local hh, dd = lt:match("heilung um bis zu (%d+) und .-schaden um bis zu (%d+)")
	if hh then
		v.spdmg, v.heal = Num(dd), math.max(0, Num(hh) - Num(dd))
	else
		Parse(v, lt, {})
	end
	local function Plus(pat, ...)
		local x = lt:match(pat)
		if x then for _, k in ipairs({ ... }) do if v[k] == 0 then v[k] = Num(x) end end end
	end
	Plus("^%+(%d+) rüstung", "armor")
	Plus("^%+(%d+) stärke", "str")
	Plus("^%+(%d+) beweglichkeit", "agi")
	Plus("^erhöht %a* ?willenskraft um (%d+)%.?$", "spi")
	Plus("^verteidigung %+(%d+)", "def")
	Plus("^%+(%d+) zu allen werten", "str", "agi", "sta", "int", "spi")
	Plus("^%+(%d+) alle werte", "str", "agi", "sta", "int", "spi")
	local t = I.Vector(v)
	return next(t) and t or nil
end

I.sets = {} -- [Kennung] = { name, teile, boni = { { n, text, werte, geraten, hoch } } }; geraten = Stückzahl nur geschätzt
local setRead, setCount = {}, nil
local function SetId(link, name)
	local f = Api("GetItemInfo")
	local ok, id = false, nil
	if f then ok, id = pcall(function() return (select(16, f(link))) end) end
	return ok and type(id) == "number" and id > 0 and tostring(id) or "n:" .. name
end
function I.ReadSet(link, name, lines)
	local key = SetId(link, name)
	if setRead[key] then return key end
	local have, total
	local old = I.sets[key] or ns.db and ns.Char().setBoni and ns.Char().setBoni[key]
	local known = {}
	for _, b in ipairs(old and old.boni or {}) do known[b.text] = b end
	local boni, active, first = {}, {}, nil
	for _, t in ipairs(lines) do
		local h, g = t:match("^.+ %((%d+)/(%d+)%)$")
		if h and not have then have, total = tonumber(h), tonumber(g) end
		local n, text = t:match("^%((%d+)%)%s*[Ss]et%s*:%s*(.+)$")
		if n then
			boni[#boni + 1] = { n = tonumber(n), text = text }
			first = first or tonumber(n)
		else
			text = t:match("^[Ss]et%s*:%s*(.+)$")
			if text then
				local b = { text = text }
				boni[#boni + 1], active[#active + 1] = b, b
			end
		end
	end
	if #boni == 0 then return nil end
	-- Ein aktiver Bonus steht ohne Stückzahl da. Bekannt ist sie, wenn wir ihn schon einmal inaktiv gesehen haben;
	-- sonst: der erste ab 2 Teilen, die anderen so hoch wie möglich (höchstens so viele, wie je dafür gereicht haben).
	for i, b in ipairs(active) do
		local k = known[b.text]
		if k and not k.geraten then
			b.n = k.n
		else
			b.hoch = math.min(have or 2, k and k.hoch or 99, first or 99)
			b.n, b.geraten = i == 1 and 2 or math.max(2, b.hoch), b.hoch > 2 or nil
		end
	end
	for _, b in ipairs(boni) do b.werte = I.BonusVec(b.text) end
	I.sets[key] = { name = name, teile = total, boni = boni }
	setRead[key] = true
	if ns.db then
		local c = ns.Char()
		c.setBoni = c.setBoni or {}
		c.setBoni[key] = I.sets[key]
	end
	return key
end

local function VecScore(t, w)
	local s = 0
	for k, x in pairs(t or {}) do s = s + x * (w[k] or 0) end
	return s
end
-- Wert aller Boni eines Sets mit n Teilen
function I.SetValue(key, n, w)
	local s = 0
	for _, b in ipairs(I.sets[key] and I.sets[key].boni or {}) do
		if b.werte and b.n <= n then s = s + VecScore(b.werte, w) end
	end
	return s
end

-- Ist das angelegte Teil auf diesem Platz verzaubert? (dann nach dem Tausch neu verzaubern)
function I.WornEnchanted(equipLoc)
	local L = LOC[equipLoc]
	if not L then return false end
	local ok, link = pcall(GetInventoryItemLink, "player", L[1])
	if not ok or type(link) ~= "string" or ns.Secret(link) then return false end
	return (tonumber(link:match("item:%d+:(%d*)") or "") or 0) > 0
end

-- Werte des angelegten Teils (kurz gemerkt, damit die Suche nicht tausendmal denselben Tooltip liest)
local worn = {}
local function Worn(slot)
	local link = GetInventoryItemLink("player", slot)
	if type(link) ~= "string" or ns.Secret(link) then return nil end
	local e = worn[slot]
	if not e or e.link ~= link then
		local id, eq = InfoInstant(link)
		e = { link = link, id = id, loc = eq, v = I.Stats(I.StripEnchant(link)) }
		-- noch nicht geladene Teile nicht als „wertlos“ merken
		if ItemInfo(link) then worn[slot] = e end
	end
	return e
end
local function WornScore(slot, w)
	local e = Worn(slot)
	return e and I.Score(e.v, w, slot) or 0, e
end

-- Teile je Set, die gerade angelegt sind
local function SetCount()
	if setCount then return setCount end
	local t, full = {}, true
	for slot = 1, 18 do
		if slot ~= 4 then
			local e = Worn(slot)
			if e and not worn[slot] then full = false end
			if e and e.v.satz then t[e.v.satz] = (t[e.v.satz] or 0) + 1 end
		end
	end
	if full then setCount = t end
	return t
end
-- Änderungen, wenn auf den Plätzen `slots` neue Teile mit den Sets `neu` liegen: { [Kennung] = { vorher, nachher } }
local function SetMoves(neu, slots)
	local cnt, d
	for _, slot in ipairs(slots) do
		local e = Worn(slot)
		local k = e and e.v.satz
		if k then d = d or {} d[k] = (d[k] or 0) - 1 end
	end
	for i = 1, 2 do
		local k = neu[i]
		if k then d = d or {} d[k] = (d[k] or 0) + 1 end
	end
	if not d then return nil end
	cnt = SetCount()
	local out
	for k, x in pairs(d) do
		if x ~= 0 then out = out or {} out[k] = { cnt[k] or 0, (cnt[k] or 0) + x } end
	end
	return out
end
local function SetDelta(neu, slots, w)
	local s = 0
	for k, x in pairs(SetMoves(neu, slots) or {}) do s = s + I.SetValue(k, x[2], w) - I.SetValue(k, x[1], w) end
	return s
end
-- dieselben Änderungen als Liste für den Tooltip: { neu = gewonnen?, n, name, text, werte }
local function SetChanges(neu, slots)
	local out = {}
	for k, x in pairs(SetMoves(neu, slots) or {}) do
		for _, b in ipairs(I.sets[k] and I.sets[k].boni or {}) do
			local was, now = b.n <= x[1], b.n <= x[2]
			if was ~= now then out[#out + 1] = { neu = now, n = b.n, name = I.sets[k].name, text = b.text, werte = b.werte } end
		end
	end
	table.sort(out, function(a, b)
		if a.neu ~= b.neu then return b.neu end
		if a.n ~= b.n then return a.n < b.n end
		return a.text < b.text
	end)
	return out
end

-- Trägt der Charakter eine Zweihandwaffe?
local function Wears2H()
	local e = Worn(16)
	return e and e.loc == "INVTYPE_2HWEAPON" or false
end

-- Plus eines Items gegen das Angelegte (Ringe/Schmuck: gegen das schwächere Teil; Zweihänder: gegen beide Hände).
-- nil = einzeln nicht vergleichbar: Einhand oder Schildhand gegen eine angelegte Zweihandwaffe geht nur als Paar (I.PairPlus)
function I.PlusOf(v, equipLoc, w, spec)
	local L = LOC[equipLoc]
	if not L then return nil end
	local s, slot = I.Score(v, w, L[1]), L[1]
	if (L[1] == 16 or L[1] == 17) and not L[4] and Wears2H() then return nil end
	local new = { v.satz }
	local base, main = WornScore(L[1], w)
	if L[4] then return s - base - (WornScore(17, w)) + SetDelta(new, { 16, 17 }, w), s, slot end
	local plus = s - base + SetDelta(new, { L[1] }, w)
	if L[3] then
		local p = s - (WornScore(L[3], w)) + SetDelta(new, { L[3] }, w)
		if p > plus then plus, slot = p, L[3] end
	end
	-- Einhandwaffe bei zwei Waffen: vielleicht lohnt sie sich eher in der Schildhand
	if equipLoc == "INVTYPE_WEAPON" and spec and spec.waffe == "beid" and main then
		local o = I.Score(v, w, 17)
		local p = o - (WornScore(17, w)) + SetDelta(new, { 17 }, w)
		if p > plus then plus, s, slot = p, o, 17 end
	end
	return plus, s, slot
end
function I.Plus(link, equipLoc, w, spec)
	return I.PlusOf(I.Stats(link), equipLoc, w, spec)
end

-------------------------------------------------------------------------------
-- Waffen-Paare: Waffenhand + Schildhand zusammen gegen das, was in beiden Händen ist
-------------------------------------------------------------------------------
-- Teil in die Listen haupt/neben einer Skillung eintragen; r = Eintrag, der in der Liste stehen soll
local function AddHand(h, r, v, loc, w, spec, lvl)
	local L = LOC[loc]
	if L[4] then return end
	if L[1] == 16 then
		h.haupt[#h.haupt + 1] = { r = r, s = I.Score(v, w, 16) }
		if loc == "INVTYPE_WEAPON" and DualSpec(spec, lvl) then h.neben[#h.neben + 1] = { r = r, s = I.Score(v, w, 17) } end
	elseif L[1] == 17 then
		h.neben[#h.neben + 1] = { r = r, s = I.Score(v, w, 17) }
	end
end
-- die besten n mit bekanntem Fundort (ok(r) = Fundort eintragen, falsch = gibt es nicht)
local function TopHands(list, n, ok)
	table.sort(list, function(a, b)
		if a.s ~= b.s then return a.s > b.s end
		return a.r.id < b.r.id
	end)
	local out = {}
	for _, x in ipairs(list) do
		if x.s <= 0 or #out >= n then break end
		if ok(x.r) then out[#out + 1] = x end
	end
	return out
end
-- bestes Gegenstück; dasselbe Item nicht zweimal (viele Waffen sind einzigartig)
local function Partner(list, id)
	for _, x in ipairs(list) do if x.r.id ~= id then return x end end
end
local function Copy(t)
	local o = {}
	for k, x in pairs(t) do o[k] = x end
	return o
end
-- Listeneintrag für ein Paar: Felder der Waffenhand, dazu .zweit = Schildhand
local function PairEntry(a, b, place)
	local e = Copy(a)
	e.zweit, e.platz, e.werte, e.stufe = Copy(b), place, nil, math.max(a.stufe or 0, b.stufe or 0)
	e.zweit.spez, e.zweit.werte = nil, nil
	e.ersatz = a.ersatz or b.ersatz
	return e
end
I.SET = "Waffen-Set"

-- Paare für alle Skillungen; hands[key] = { haupt, neben } schon sortiert. Trägt man Zweihand: jede gute Waffe mit
-- ihrem besten Gegenstück. Trägt man schon zwei Teile: nur das Paar, bei dem beide besser sind (sonst reicht das Einzelteil).
local function Pairs(hands, specs, cur)
	local out, by = {}, {}
	local two = Wears2H()
	for _, s in ipairs(specs) do
		local k, h = s.spec.key, hands[s.spec.key]
		local w16, w17 = WornScore(16, s.w), WornScore(17, s.w)
		local function Put(a, b)
			local plus = a.s + b.s - w16 - w17 + SetDelta({ a.r.satz or b.r.satz, a.r.satz and b.r.satz }, { 16, 17 }, s.w)
			if plus <= 0.05 then return end
			local id = a.r.id .. ":" .. b.r.id
			local e = by[id]
			if not e then
				e = PairEntry(a.r, b.r, I.SET)
				e.spez, e.ort, e.neuVerzaubern = {}, "PAAR", I.WornEnchanted("INVTYPE_WEAPON") or nil
				by[id] = e
				out[#out + 1] = e
			end
			e.spez[k] = R2(plus)
		end
		if h and two then
			for _, a in ipairs(h.haupt) do
				local b = Partner(h.neben, a.r.id)
				if b then Put(a, b) end
			end
			for _, b in ipairs(h.neben) do
				local a = Partner(h.haupt, b.r.id)
				if a then Put(a, b) end
			end
		elseif h then
			local best
			for _, a in ipairs(h.haupt) do
				local b = Partner(h.neben, a.r.id)
				if b and a.s > w16 and b.s > w17 and (not best or a.s + b.s > best[1].s + best[2].s) then best = { a, b } end
			end
			if best then Put(best[1], best[2]) end
		end
	end
	for _, e in ipairs(out) do e.plus = e.spez[cur] or 0 end
	return out
end

-- Einzelnes Teil gegen eine angelegte Zweihandwaffe, ergänzt um das beste Gegenstück der letzten Suche.
-- -> Plus, Gegenstück; nil ohne bekanntes Gegenstück
function I.PairPlus(id, v, loc, w, spec)
	local L = LOC[loc]
	if not L or L[4] or (L[1] ~= 16 and L[1] ~= 17) or not Wears2H() then return nil end
	local su = ns.Char().itemSuche
	local p = su and su.phase == ns.ItemData.PhaseKey() and su.partner and su.partner[spec.key]
	local other = p and Partner(p[L[1] == 16 and "neben" or "haupt"] or {}, id)
	if not other then return nil end
	return I.Score(v, w, L[1]) + other.s - (WornScore(16, w)) + SetDelta({ v.satz or other.r.satz, v.satz and other.r.satz }, { 16, 17 }, w), other.r
end
local function FundPlace(loc) return LOC[loc][4] and "Zweihandwaffe" or LOC[loc][2] end

-------------------------------------------------------------------------------
-- Suchauftrag: läuft verteilt über viele Bilder
-------------------------------------------------------------------------------
local JUNK = { "^monster %-", "%f[%w]test%f[%W]", "deprecated", "^old ", "%[ph%]", "^qa", "unused", "^nur gm" }
local function Junk(name)
	local n = name:lower()
	for _, p in ipairs(JUNK) do if n:find(p) then return true end end
	return false
end

-- Stufenfenster; Teile ohne Stufenangabe (viele Quest-Belohnungen) nach Gegenstandsstufe
local function LevelOk(req, ilvl, lo, hi)
	if req and req > 0 then return req >= lo and req <= hi end
	if ilvl and ilvl > 0 then return ilvl >= lo and ilvl <= hi + 5 end
	return true
end

local runner, job
local D

local function Progress(j)
	local n = #j.phases
	local part = 0
	if j.phase == 1 then part = select(3, D.IndexCount())
	elseif j.phase == 4 and j.loader then part = (j.loader.ok + j.loader.failed) / math.max(1, #j.cands) end
	return (j.phase - 1 + part) / n
end
function I.Progress() return job and Progress(job), job and job.title end

local PHASES = {
	-- 1 Liste aller Items aus dem Client
	function(j, more) return D.BuildIndex(more) end,
	-- 2 Beutetabellen von AtlasLoot umdrehen
	function(j, more) return D.BuildAtlas(more) end,
	-- 3 Vorauswahl ohne Server-Abfrage
	function(j, more)
		local index = D.Index() or {}
		if not j.locs then
			j.locs = {}
			for loc in pairs(index) do j.locs[#j.locs + 1] = loc end
			table.sort(j.locs)
			j.li, j.pi = 1, 1
		end
		while j.li <= #j.locs do
			local loc = j.locs[j.li]
			local t = index[loc]
			while j.pi <= #t do
				local id, cs = t[j.pi], t[j.pi + 1]
				j.pi = j.pi + 2
				local cls, sub = math.floor(cs / 100), cs % 100
				j.diag.ids = j.diag.ids + 1
				if I.Fits(j.class, j.lvl, loc, cls, sub) then
					local fits = false
					for _, s in ipairs(j.specs) do if I.SpecFits(s, j.lvl, loc, cls, sub) then fits = true break end end
					if fits then
						local req, allow = D.Hint(id)
						local bit_ = D.CLASS_BIT[j.class]
						if (allow == 0 or bit.band(allow, bit_) ~= 0) and (not req or req == 0 or LevelOk(req, nil, j.lo, j.hi)) then
							j.cands[#j.cands + 1] = { id = id, loc = loc, cls = cls, sub = sub }
						end
					end
				end
				if not more() then return false end
			end
			j.li, j.pi = j.li + 1, 1
		end
		j.diag.art = #j.cands
		j.loader = D.NewLoader(j.cands)
		return true
	end,
	-- 4 Werte laden und bewerten
	function(j, more)
		j.loader:Pump(more)
		local r = j.loader.ready
		while #r > 0 and more() do
			local e = table.remove(r)
			local c, link = e[1], e[2]
			local name, quality, ilvl, req, v
			if link then
				local l
				name, l, quality, ilvl, req = ItemInfo(c.id)
				if LevelOk(req, ilvl, j.lo, j.hi) and (quality or 1) >= 1 then v = I.Stats(link) end
			else
				-- Client liefert nichts: Ersatzwerte (gekennzeichnet)
				local rec
				v, rec = D.PolestarStats(c.id)
				if v then
					local p = _G.Polestar
					local ok, n = pcall(p.ItemDB.ItemName, c.id)
					name, quality, ilvl, req = ok and n or ("Item " .. c.id), rec.quality, rec.ilvl, rec.req
					v.ersatz = true
					if not LevelOk(req, ilvl, j.lo, j.hi) or (quality or 1) < 1 then v = nil end
				else
					j.diag.ohneDaten = j.diag.ohneDaten + 1
				end
			end
			if v and name and not Junk(name) and I.Allowed(v, j.class, j.race) then
				j.diag.bewertet = j.diag.bewertet + 1
				j.each(c, v, name, quality, ilvl, req, j)
			end
		end
		return j.loader:Done()
	end,
	-- 5 Abschluss in Stücken (nur BiS-Listen)
	function(j, more) return not j.finish or j.finish(j, more) end,
}

local function Step()
	local j = job
	if not j then runner:Hide() return end
	-- im Kampf pausieren
	if InCombatLockdown and InCombatLockdown() then return end
	local stop = (debugprofilestop and debugprofilestop() or 0) + 8
	local function more() return not debugprofilestop or debugprofilestop() < stop end
	local ok, done = pcall(PHASES[j.phase], j, more)
	if not ok then
		job = nil
		runner:Hide()
		ns.Char().sucheFehler = "Schritt " .. j.phase .. ": " .. tostring(done)
		geterrorhandler()(done)
		return
	end
	if done then
		j.phase = j.phase + 1
		if j.phase > #PHASES then
			job = nil
			runner:Hide()
			local ok2, err = pcall(j.done, j)
			if not ok2 then ns.Char().sucheFehler = "Abschluss: " .. tostring(err) geterrorhandler()(err) else ns.Char().sucheFehler = nil end
		end
	end
	if ns.UI and ns.UI.Progress then ns.UI.Progress(job and Progress(job)) end
end

local function Start(j)
	D = ns.ItemData
	if job then return false end
	D.LoadHelpers()
	j.phase, j.phases, j.cands = 1, PHASES, {}
	j.diag = { ids = 0, art = 0, bewertet = 0, ohneDaten = 0, ohneQuelle = 0, spaeter = 0 }
	job = j
	if not runner then
		runner = CreateFrame("Frame")
		runner:SetScript("OnUpdate", Step)
	end
	runner:Show()
	return true
end
I.Start = Start

local function FactionMask()
	local faction = UnitFactionGroup and UnitFactionGroup("player")
	local masks = _G.LibQuestieDB and _G.LibQuestieDB.Enum and _G.LibQuestieDB.Enum.factionRaceMasks
	return masks and faction and masks[faction], faction
end

-- Quelle in einen Eintrag schreiben. Texte aus fremden Beutetabellen werden nicht gespeichert, nur die Art;
-- den genauen Fundort holt die Anzeige live (I.Where).
local function PutSource(e, src)
	e.quelle = src.art
	if src.fremd then e.fremd = true else e.text, e.gebiet, e.questLevel = src.text, src.ort, src.questLevel end
end
function I.Where(e)
	if not e.fremd or not e.id then return e.quelle, e.text, e.gebiet, e.questLevel end
	local mask, faction = FactionMask()
	local s = ns.ItemData.Source(e.id, e.klasse or ns.Specs.Class(), mask, faction)
	if s then return s.art, s.text, s.ort, s.questLevel end
	return e.quelle
end

-- Werte (nur was nicht 0 ist) fürs Windows-Tool
local function Compact(v)
	local t = {}
	for k, x in pairs(v) do if type(x) == "number" and x ~= 0 then t[k] = R2(x) end end
	return t
end

-------------------------------------------------------------------------------
-- Eigene Upgrades: alle Skillungen der eigenen Klasse gegen das Angelegte
-------------------------------------------------------------------------------
local function OwnSpecs()
	local class = ns.Specs.Class()
	local out = {}
	for _, s in ipairs(ns.Specs.LIST[class] or {}) do
		local w, own = ns.Specs.Weights(class, s.key)
		out[#out + 1] = { spec = s, w = w, own = own }
	end
	return out, class
end

-- Eintrag mit dem Plus je Skillung; best = größtes Plus
-- mit id: Einhand/Schildhand gegen eine angelegte Zweihandwaffe zusammen mit dem besten Gegenstück; mit[key] = Gegenstück
local function Rate(v, loc, cls, sub, specs, lvl, id)
	local plus, best, mit = {}, nil, {}
	for _, s in ipairs(specs) do
		if I.SpecFits(s.spec, lvl, loc, cls, sub) then
			local p = I.PlusOf(v, loc, s.w, s.spec)
			if not p and id then p, mit[s.spec.key] = I.PairPlus(id, v, loc, s.w, s.spec) end
			if p then
				plus[s.spec.key] = R2(p)
				if not best or p > best then best = p end
			end
		end
	end
	return plus, best, mit
end

local function SpecList(specs)
	local t = {}
	for i, s in ipairs(specs) do
		t[i] = { key = s.spec.key, name = s.spec.name, rolle = s.spec.rolle, einheit = ns.Specs.UNIT[s.spec.rolle], gemessen = s.own and true or false }
	end
	return t
end

local PER_SLOT = 8
-- Stand der Rechenregeln: ältere Suchen laufen einmal neu (2 = Setboni, Heilung nicht mehr doppelt)
I.RULES = 3

function I.Search(silent)
	if job then
		if not silent then ns.Print("Es läuft schon eine Item-Suche …") end
		return
	end
	if InCombatLockdown and InCombatLockdown() then
		I.pending = true
		if not silent then ns.Print("Item-Suche startet nach dem Kampf.") end
		return
	end
	I.pending = false
	local lvl = N(UnitLevel("player")) or 1
	local specs, class = OwnSpecs()
	local list = {}
	for i, s in ipairs(specs) do list[i] = s.spec end
	local mask, faction = FactionMask()
	local cur = ns.Specs.Current()
	local by = {} -- [platz][skillung] = Einträge
	local hands = {}
	for _, s in ipairs(specs) do hands[s.spec.key] = { haupt = {}, neben = {} } end
	Start({
		title = "Upgrades", class = class, specs = list, lvl = lvl, lo = math.max(1, lvl - 8), hi = lvl + 2,
		race = UnitRace and (UnitRace("player")) or nil,
		each = function(c, v, name, quality, ilvl, req)
			local L = LOC[c.loc]
			if (L[1] == 16 or L[1] == 17) and not L[4] then
				local r = { id = c.id, name = name, qualitaet = quality, stufe = req, icon = I.Icon(c.id), hinweis = v.hinweis, ersatz = v.ersatz, satz = v.satz }
				for _, s in ipairs(specs) do
					if I.SpecFits(s.spec, lvl, c.loc, c.cls, c.sub) then AddHand(hands[s.spec.key], r, v, c.loc, s.w, s.spec, lvl) end
				end
			end
			local plus, best = Rate(v, c.loc, c.cls, c.sub, specs, lvl)
			if not best or best <= 0.05 then return end
			local src, spaeter = ns.ItemData.Source(c.id, class, mask, faction)
			if not src then
				local d = spaeter and "spaeter" or "ohneQuelle"
				job.diag[d] = job.diag[d] + 1
				return
			end
			local e = { id = c.id, name = name, qualitaet = quality, platz = FundPlace(c.loc), ort = c.loc, stufe = req, icon = I.Icon(c.id),
				spez = plus, plus = plus[cur] or 0, neuVerzaubern = I.WornEnchanted(c.loc) or nil, hinweis = v.hinweis, ersatz = v.ersatz,
				werte = not v.ersatz and Compact(v) or nil, satz = v.satz }
			PutSource(e, src)
			by[e.platz] = by[e.platz] or {}
			table.insert(by[e.platz], e)
		end,
		done = function(j)
			local out, taken = {}, {}
			-- Waffen-Paare; dieselben Listen dienen später als Gegenstück für Quest-Belohnungen und Hergestelltes
			local known, partner = {}, {}
			local function Ok(r)
				if known[r] == nil then
					local src = ns.ItemData.Source(r.id, class, mask, faction)
					known[r] = src and true or false
					if src then PutSource(r, src) end
				end
				return known[r]
			end
			for k, h in pairs(hands) do
				h.haupt, h.neben = TopHands(h.haupt, PER_SLOT, Ok), TopHands(h.neben, PER_SLOT, Ok)
				partner[k] = { haupt = { h.haupt[1], h.haupt[2] }, neben = { h.neben[1], h.neben[2] } }
			end
			local sets = Pairs(hands, specs, cur)
			if #sets > 0 then by[I.SET] = sets end
			for _, arr in pairs(by) do
				for _, s in ipairs(specs) do
					local k = s.spec.key
					table.sort(arr, function(a, b)
						local x, y = a.spez[k] or -1e9, b.spez[k] or -1e9
						if x ~= y then return x > y end
						return a.id < b.id
					end)
					for i = 1, math.min(PER_SLOT, #arr) do
						local e = arr[i]
						if (e.spez[k] or 0) > 0.05 and not taken[e] then
							taken[e] = true
							out[#out + 1] = e
						end
					end
				end
			end
			local c = ns.Char()
			c.itemSuche = { lt = ns.LT(), t = time(), level = lvl, geprueft = j.diag.bewertet, quelle = "Spielclient", klasse = class,
				skillungen = SpecList(specs), funde = out, diag = j.diag,
				phase = ns.ItemData.PhaseKey(), regel = I.RULES, partner = partner }
			ns.Specs.Note()
			ns.Print(("Item-Suche fertig: %d Items bewertet, %d Verbesserungen über alle Skillungen."):format(j.diag.bewertet, #out))
			if j.diag.ohneQuelle > 0 or j.diag.ohneDaten > 0 then
				ns.Print(("Nicht gezeigt: %d bessere Items ohne bekannten Fundort, %d ohne Daten."):format(j.diag.ohneQuelle, j.diag.ohneDaten))
			end
			if j.diag.spaeter > 0 then ns.Print(("%d bessere Items ausgelassen, die es erst in einer späteren Phase gibt."):format(j.diag.spaeter)) end
			if ns.UI then ns.UI.Refresh() end
			-- BiS-Listen aller eigenen Skillungen gleich mit erstellen (Items sind jetzt schon geladen), höchstens einmal am Tag
			local old = false
			for _, s in ipairs(lvl >= 10 and list or {}) do
				local b = c.bisListen and c.bisListen[I.BisKey(class, s.key, lvl)]
				if not b or b.uebergang or not b.pool or b.regel ~= I.RULES or b.phase ~= ns.ItemData.PhaseKey() or time() - (b.t or 0) > 86400 then old = true end
			end
			if old then I.Bis(class, nil, lvl) end
		end,
	})
	if not silent then ns.Print(("Suche bessere Items für Level %d (%s, alle Skillungen) …"):format(lvl, ns.Specs.CLASS_NAME[class] or class)) end
end

-- Alte Funde und Listen in die aktuelle Phase übernehmen, bis die neue Suche fertig ist: späterer Loot fliegt raus.
-- Ohne das wäre die Seite leer, solange die Suche läuft (im Raid pausiert sie bei jedem Kampf).
local WEAPON = { ["Waffe"] = true, ["Schildhand"] = true, ["Zweihandwaffe"] = true, ["Waffen-Set"] = true }
local function StillOpen(e, class, mask, faction)
	if not e.id then return false end
	if e.gebiet and ns.ItemData.LaterZone(nil, e.gebiet) then return false end
	local src, spaeter = ns.ItemData.Source(e.id, class, mask, faction)
	return src ~= nil or not spaeter
end
function I.Carry()
	local c = ns.db and ns.Char()
	if not c then return end
	local phase = ns.ItemData.PhaseKey()
	local mask, faction = FactionMask()
	local su = c.itemSuche
	if su and su.skillungen and su.phase ~= phase then
		local keep = {}
		for _, f in ipairs(su.funde or {}) do
			-- vor 1.1.0 wurden Waffen einzeln verglichen: diese Zahlen stimmen nicht mehr
			if (su.phase or not WEAPON[f.platz]) and StillOpen(f, su.klasse, mask, faction)
				and (not f.zweit or StillOpen(f.zweit, su.klasse, mask, faction)) then keep[#keep + 1] = f end
		end
		su.funde, su.phase, su.uebergang = keep, phase, true
	end
	for _, l in pairs(c.bisListen or {}) do
		if l.phase ~= phase then
			local keep, n = {}, {}
			for _, e in ipairs(l.liste or {}) do
				if StillOpen(e, l.klasse, mask, faction) and (not e.zweit or StillOpen(e.zweit, l.klasse, mask, faction)) then
					n[e.platz] = (n[e.platz] or 0) + 1
					e.rang = n[e.platz]
					keep[#keep + 1] = e
				end
			end
			l.liste, l.pool, l.phase, l.uebergang = keep, nil, phase, true
		end
	end
end

-- Stand der Suche in einem Satz (Seite und /bisa status)
function I.SearchState()
	if job then
		local x = math.floor(Progress(job) * 100)
		if InCombatLockdown and InCombatLockdown() then return ("%s: %d %% – pausiert im Kampf, bitte kein /reload"):format(job.title or "Suche", x) end
		return ("%s: %d %% – bitte kein /reload, bis sie fertig ist"):format(job.title or "Suche", x)
	end
	if I.pending then return "Item-Suche startet nach dem Kampf" end
end

-- Funde aus Suche und Berufsfenstern für eine Skillung; .zeig = Plus dieser Skillung
function I.Merged(key)
	local c = ns.Char()
	key = key or ns.Specs.Current()
	local all, seen, per, out = {}, {}, {}, {}
	-- Funde einer anderen Phase zeigen wir nicht mehr
	local phase = ns.ItemData.PhaseKey()
	local su = c.itemSuche and c.itemSuche.phase == phase and c.itemSuche or nil
	for _, f in ipairs(su and su.funde or {}) do
		if not su.uebergang or not ns.ItemData.IsLater(f.id) then all[#all + 1] = f end
	end
	for _, b in pairs(c.itemBerufe or {}) do
		if b.phase == phase then for _, f in ipairs(b.funde or {}) do all[#all + 1] = f end end
	end
	local function P(f) return type(f.spez) == "table" and f.spez[key] or 0 end
	table.sort(all, function(a, b)
		if P(a) ~= P(b) then return P(a) > P(b) end
		return (a.id or 0) < (b.id or 0)
	end)
	for _, f in ipairs(all) do
		local id = f.id and (f.zweit and f.id .. ":" .. tostring(f.zweit.id) or f.id)
		if id and not seen[id] and P(f) > 0.05 then
			seen[id] = true
			local pl = f.platz or "?"
			per[pl] = (per[pl] or 0) + 1
			if per[pl] <= PER_SLOT then
				f.zeig = P(f)
				out[#out + 1] = f
			end
		end
	end
	return out, su, key
end

-------------------------------------------------------------------------------
-- BiS-Listen: beste Items je Platz für jede Klasse, Skillung und Stufe
-------------------------------------------------------------------------------
I.bis = {} -- volle Listen, nur für diese Sitzung
I.BIS_SAVE, I.BIS_LISTS = 5, 12 -- gespeichert (auch fürs Windows-Tool): Plätze 1–5, höchstens 12 Listen je Charakter
I.PLACES = { "Kopf", "Hals", "Schulter", "Rücken", "Brust", "Handgelenke", "Hände", "Taille", "Beine", "Füße", "Finger", "Schmuck",
	"Waffen gesamt", "Zweihandwaffe", "Waffenhand", "Schildhand", "Distanz", "Relikt" }
local function Place(loc)
	local L = LOC[loc]
	if L[1] == 16 then return L[4] and "Zweihandwaffe" or "Waffenhand" end
	return L[2]
end

function I.BisKey(class, spec, lvl) return class .. "/" .. spec .. "/" .. lvl end

-- Liste merken: eigene Wertung und Client-Daten. Fundorte aus fremden Addons bleiben draußen (nur die Art),
-- die Anzeige im Spiel holt sie wieder live (I.Where).
local function SaveBis(class, spec, lvl, r)
	local c = ns.Char()
	c.bisListen = c.bisListen or {}
	local l = {}
	for _, e in ipairs(r.liste) do
		if e.rang <= I.BIS_SAVE and not e.ersatz then
			l[#l + 1] = { id = e.id, name = e.name, qualitaet = e.qualitaet, platz = e.platz, rang = e.rang, wert = R2(e.wert), stufe = e.stufe, klasse = class,
				hinweis = e.hinweis, satz = e.satz, quelle = e.quelle, fremd = e.fremd, text = not e.fremd and e.text or nil, gebiet = not e.fremd and e.gebiet or nil,
				questLevel = not e.fremd and e.questLevel or nil }
			local z = e.zweit
			if z then
				l[#l].zweit = { id = z.id, satz = z.satz, name = z.name, qualitaet = z.qualitaet, quelle = z.quelle, fremd = z.fremd, klasse = class,
					text = not z.fremd and z.text or nil, gebiet = not z.fremd and z.gebiet or nil }
			end
		end
	end
	-- Vorrat mit Werten: daraus macht das Windows-Tool die Liste je Kampf (nur eigene Klasse)
	local pool, w
	if r.pool then
		pool, w = {}, {}
		for k, x in pairs(r.gewichte) do w[k] = math.floor(x * 10000 + 0.5) / 10000 end
		for i, e in ipairs(r.pool) do
			pool[i] = { id = e.id, name = e.name, qualitaet = e.qualitaet, platz = e.platz, stufe = e.stufe, quelle = e.quelle, fremd = e.fremd,
				text = not e.fremd and e.text or nil, gebiet = not e.fremd and e.gebiet or nil, werte = e.werte, satz = e.satz }
		end
	end
	c.bisListen[I.BisKey(class, spec.key, lvl)] = { pool = pool, gewichte = w, klasse = class, klasseName = ns.Specs.CLASS_NAME[class], spez = spec.key, spezName = spec.name, rolle = spec.rolle,
		einheit = ns.Specs.UNIT_LONG[spec.rolle], level = lvl, lt = ns.LT(), t = time(), gemessen = r.gemessen and true or false, diag = r.diag, phase = r.phase, regel = I.RULES, liste = l }
	-- älteste Listen fallen heraus
	local keys = {}
	for k in pairs(c.bisListen) do keys[#keys + 1] = k end
	table.sort(keys, function(a, b)
		local x, y = c.bisListen[a].t or 0, c.bisListen[b].t or 0
		if x ~= y then return x > y end
		return a < b
	end)
	for i = I.BIS_LISTS + 1, #keys do c.bisListen[keys[i]] = nil end
end

-- Liste dieser Sitzung, sonst die gespeicherte
function I.BisList(class, key, lvl)
	local k = I.BisKey(class, key, lvl)
	local c = ns.db and ns.Char()
	local l = I.bis[k] or c and c.bisListen and c.bisListen[k] or nil
	return l and l.phase == ns.ItemData.PhaseKey() and l or nil
end

-- Werte eines Items, nach Gewichten sortiert: Wertung = Summe(werte[k] * gewichte[k]) + dps * Waffengewicht des Platzes.
-- Damit rechnet das Windows-Tool die Liste für jeden Kampf mit dessen eigener Gewichtung neu.
function I.Vector(v)
	local t = {}
	local function Put(k, x) if x and x ~= 0 then t[k] = R2((t[k] or 0) + x) end end
	for k, f in pairs(WEIGHT) do Put(f, v[k]) end
	Put("heal", v.heal + v.spdmg)
	Put("dps", v.dps)
	return t
end

-- kurze, immer sortierte Bestenliste
local function Insert(list, e, s, cap)
	local n = #list
	if n >= cap and s <= list[n].s then return end
	local p = n + 1
	while p > 1 and (list[p - 1].s < s or list[p - 1].s == s and list[p - 1].e.id > e.id) do p = p - 1 end
	table.insert(list, p, { e = e, s = s })
	if n >= cap then list[cap + 1] = nil end
end

local SHOW, POOL, EXTRA = 10, 14, 3
-- key: eine Skillung oder nil = alle Skillungen der Klasse in einem Durchgang
function I.Bis(class, key, lvl)
	local specs = {}
	for _, s in ipairs(ns.Specs.LIST[class] or {}) do
		if not key or s.key == key then
			local w, own, n = ns.Specs.Weights(class, s.key, lvl)
			specs[#specs + 1] = { spec = s, w = w, own = own, n = n, by = {} }
		end
	end
	if #specs == 0 then return false end
	if InCombatLockdown and InCombatLockdown() then ns.Print("BiS-Liste geht erst nach dem Kampf.") return false end
	if job then ns.Print("Es läuft schon eine Suche – gleich noch einmal versuchen.") return false end
	local mine = class == ns.Specs.Class()
	local mask, faction = FactionMask()
	local list = {}
	for i, s in ipairs(specs) do list[i] = s.spec end
	-- Listen je Platz: nach allen Werten, dazu je Einzelwert (was in einem Kampf mit anderer Gewichtung vorn liegen kann)
	local function Add(s, place, slot, e)
		local total = I.Score(e.v, s.w, slot)
		if total <= 0 then return end
		local b = s.by[place]
		if not b then b = { all = {}, one = {} } s.by[place] = b end
		Insert(b.all, e, total, 40)
		-- Teile eines Sets mit nützlichem Bonus gehören in den Vorrat, auch wenn sie einzeln schwächer sind
		if mine and e.satz and I.SetValue(e.satz, 99, s.w) > 0 then b.satz = b.satz or {} Insert(b.satz, e, total, 40) end
		if mine then
			for k, x in pairs(e.vec) do
				local f = s.w[k]
				if k ~= "dps" and k ~= "armor" and f and f > 0 and x > 0 then
					b.one[k] = b.one[k] or {}
					Insert(b.one[k], e, x * f * 2 + total, 8)
				end
			end
		end
	end
	local src = {}
	local function Src(id, diag)
		local r = src[id]
		if r == nil then
			local a, spaeter = ns.ItemData.Source(id, class, mask, faction)
			r = a or false
			src[id] = r
			if not a then diag[spaeter and "spaeter" or "ohneQuelle"] = diag[spaeter and "spaeter" or "ohneQuelle"] + 1 end
		end
		return r or nil
	end
	local function Entry(x, place, from)
		local e = {}
		for k, y in pairs(x.e) do if k ~= "v" and k ~= "vec" then e[k] = y end end
		e.platz, e.wert, e.werte = place, x.s, x.e.vec
		e.quelle, e.text, e.gebiet, e.questLevel, e.fremd = from.art, from.text, from.ort, from.questLevel, from.fremd
		return e
	end
	local function Finish(s, diag)
		-- Zweihand gegen Waffenhand + Schildhand zusammen
		local rows = s.rows
		local z, h, n = rows["Zweihandwaffe"] and rows["Zweihandwaffe"][1], rows["Waffenhand"] or {}, rows["Schildhand"] or {}
		local best
		for i = 1, math.min(2, #h) do
			for k = 1, math.min(2, #n) do
				if h[i].id ~= n[k].id and (not best or h[i].wert + n[k].wert > best.wert) then
					best = PairEntry(h[i], n[k], "Waffen gesamt")
					best.wert = h[i].wert + n[k].wert
				end
			end
		end
		local all = {}
		if z then all[1] = Copy(z) all[1].platz = "Waffen gesamt" end
		if best then all[#all + 1] = best end
		table.sort(all, function(a, b) return a.wert > b.wert end)
		for i, e in ipairs(all) do e.rang = i end
		if #all > 0 then rows["Waffen gesamt"] = all end
		local out = {}
		for _, place in ipairs(I.PLACES) do for _, e in ipairs(rows[place] or {}) do out[#out + 1] = e end end
		local r = { phase = ns.ItemData.PhaseKey(), liste = out, pool = mine and s.pool or nil, diag = diag, gewichte = s.w, gemessen = s.own, t = time() }
		I.bis[I.BisKey(class, s.spec.key, lvl)] = r
		SaveBis(class, s.spec, lvl, r)
	end
	return Start({
		title = "BiS", class = class, specs = list, lvl = lvl, lo = lvl >= 60 and 48 or math.max(1, lvl - 12), hi = lvl,
		each = function(c, v, name, quality, ilvl, req, j)
			-- noch nicht im Spiel: gar nicht erst einsortieren
			if ns.ItemData.IsLater(c.id) then j.diag.spaeter = j.diag.spaeter + 1 return end
			local e = { id = c.id, name = name, qualitaet = quality, ilvl = ilvl, stufe = req, klasse = class, hinweis = v.hinweis, ersatz = v.ersatz,
				v = v, vec = I.Vector(v), satz = v.satz }
			local slot = LOC[c.loc][1]
			for _, s in ipairs(specs) do
				if I.SpecFits(s.spec, lvl, c.loc, c.cls, c.sub) then
					Add(s, Place(c.loc), slot, e)
					if c.loc == "INVTYPE_WEAPON" and DualSpec(s.spec, lvl) then Add(s, "Schildhand", 17, e) end
				end
			end
		end,
		-- Fundorte und Listen: stückweise, damit das Spiel nicht hängt
		finish = function(j, more)
			j.fs, j.fp = j.fs or 1, j.fp or 1
			while j.fs <= #specs do
				local s = specs[j.fs]
				s.rows, s.pool = s.rows or {}, s.pool or {}
				while j.fp <= #I.PLACES do
					local place = I.PLACES[j.fp]
					local b = s.by[place]
					j.fp = j.fp + 1
					if b then
						local rows, inPool, n = {}, {}, 0
						for _, x in ipairs(b.all) do
							if n >= (mine and POOL or SHOW) then break end
							local from = Src(x.e.id, j.diag)
							if from then
								n = n + 1
								local e = Entry(x, place, from)
								e.rang = n
								if n <= SHOW then rows[n] = e end
								if not e.ersatz then s.pool[#s.pool + 1] = e inPool[e.id] = true end
							end
						end
						if b.satz then b.one._satz = b.satz end
						for art, l in pairs(b.one) do
							local m = 0
							for _, x in ipairs(l) do
								if m >= (art == "_satz" and 40 or EXTRA) then break end
								local from = Src(x.e.id, j.diag)
								if from then
									m = m + 1
									if not inPool[x.e.id] and not x.e.ersatz then
										s.pool[#s.pool + 1] = Entry(x, place, from)
										inPool[x.e.id] = true
									end
								end
							end
						end
						s.rows[place] = rows
					end
					if not more() then return false end
				end
				Finish(s, j.diag)
				s.by = {}
				j.fs, j.fp = j.fs + 1, 1
				if not more() then return false end
			end
			return true
		end,
		done = function()
			if mine then ns.Print("BiS-Listen fertig. Für das Windows-Tool noch einmal /reload.") end
			if ns.UI then ns.UI.Refresh() end
		end,
	})
end

-------------------------------------------------------------------------------
-- Berufsfenster: Herstellbares mitbewerten
-------------------------------------------------------------------------------
local function ScanTradeSkill()
	if not GetNumTradeSkills or not GetTradeSkillItemLink then return end
	local prof = GetTradeSkillLine and GetTradeSkillLine() or "Beruf"
	if type(prof) ~= "string" or ns.Secret(prof) then return end
	local lvl = N(UnitLevel("player")) or 1
	local specs, class = OwnSpecs()
	local cur = ns.Specs.Current()
	local list = {}
	for i = 1, (GetNumTradeSkills() or 0) do
		local name, kind = GetTradeSkillInfo(i)
		if kind ~= "header" then
			local link = GetTradeSkillItemLink(i)
			if type(link) == "string" then
				local id = tonumber(link:match("item:(%d+)"))
				local _, equipLoc, classID, subID = InfoInstant(link)
				local req = select(5, ItemInfo(link)) or 0
				if equipLoc and I.Fits(class, lvl, equipLoc, classID, subID) and req <= lvl + 2 then
					local v = I.Stats(link)
					local plus, best, mit = Rate(v, equipLoc, classID, subID, specs, lvl, id)
					if best and best > 0.05 and I.Allowed(v, class) and not ns.ItemData.IsLater(id) then
						local text = prof .. (kind == "trivial" and " (grau)" or "")
						-- gegen eine Zweihandwaffe nur als Paar: je Gegenstück ein Eintrag
						local sets = {}
						for k, r in pairs(mit) do
							local e = sets[r.id]
							if not e then
								local a, b = { id = id, name = name, stufe = req, icon = I.Icon(id), quelle = "Hergestellt", text = text, hinweis = v.hinweis, satz = v.satz }, r
								if LOC[equipLoc][1] == 17 then a, b = b, a end
								e = PairEntry(a, b, I.SET)
								e.spez, e.ort, e.plus = {}, "PAAR", 0
								sets[r.id] = e
								list[#list + 1] = e
							end
							e.spez[k], plus[k] = plus[k], nil
							if k == cur then e.plus = e.spez[k] end
						end
						if next(plus) then list[#list + 1] = { id = id, name = name, platz = FundPlace(equipLoc), ort = equipLoc, stufe = req, icon = id and I.Icon(id),
							spez = plus, plus = plus[cur] or 0, neuVerzaubern = I.WornEnchanted(equipLoc) or nil, werte = Compact(v), satz = v.satz, hinweis = v.hinweis,
							quelle = "Hergestellt", text = text } end
					end
				end
			end
		end
	end
	table.sort(list, function(a, b)
		if a.plus ~= b.plus then return a.plus > b.plus end
		return (a.id or 0) < (b.id or 0)
	end)
	local c = ns.Char()
	c.itemBerufe = c.itemBerufe or {}
	c.itemBerufe[prof] = { lt = ns.LT(), t = time(), funde = list, phase = ns.ItemData.PhaseKey() }
	local top = list[1]
	if top and top.plus > 0.05 then
		local s = ns.Specs.Get(class, cur)
		ns.Print(("%s: %d herstellbare Verbesserungen, beste für %s: %s (+%s %s)."):format(prof, #list, s.name, top.name or "?", ns.Dec(top.plus, 1), ns.Specs.UNIT[s.rolle]))
	end
end

-------------------------------------------------------------------------------
-- Quest-Belohnungen beim Questgeber: Plus je Skillung im Chat
-------------------------------------------------------------------------------
local function RateQuestRewards()
	if not GetQuestItemLink then return end
	local specs, class = OwnSpecs()
	local lvl = N(UnitLevel("player")) or 1
	local cur = ns.Specs.Current()
	local best, bestPlus
	local out = {}
	for _, kind in ipairs({ "choice", "reward" }) do
		local n = (kind == "choice" and GetNumQuestChoices or GetNumQuestRewards)()
		for i = 1, (n or 0) do
			local link = GetQuestItemLink(kind, i)
			if type(link) == "string" and not ns.Secret(link) then
				local _, equipLoc, classID, subID = InfoInstant(link)
				if LOC[equipLoc] and I.Fits(class, lvl, equipLoc, classID, subID) then
					local plus, _, mit = Rate(I.Stats(link), equipLoc, classID, subID, specs, lvl, tonumber(link:match("item:(%d+)")))
					local parts = {}
					for _, s in ipairs(specs) do
						local x = plus[s.spec.key]
						if x then
							parts[#parts + 1] = (x >= 0 and "|cff4cd964+" or "|cffff6b6b") .. ns.Dec(x, 1) .. "|r " .. s.spec.name .. (mit[s.spec.key] and (" (mit " .. tostring(mit[s.spec.key].name) .. ")") or "")
						end
					end
					if #parts > 0 then out[#out + 1] = link .. " " .. table.concat(parts, " / ") end
					local v = plus[cur]
					if kind == "choice" and v and (not bestPlus or v > bestPlus) then best, bestPlus = link, v end
				end
			end
		end
	end
	if #out > 0 then
		local s = ns.Specs.Get(class, cur)
		ns.Print("Belohnung: " .. table.concat(out, ", ") .. (best and #out > 1 and (" – nimm " .. best .. " (" .. s.name .. ")") or ""))
	end
end

ns.On("TRADE_SKILL_SHOW", function() C_Timer.After(0.5, ScanTradeSkill) end)
ns.On("TRADE_SKILL_UPDATE", function() if I._tsPending then return end I._tsPending = true C_Timer.After(1, function() I._tsPending = false ScanTradeSkill() end) end)
-- Gestalt gewechselt: Vorschlagsliste neu zeigen
ns.On("UPDATE_SHAPESHIFT_FORM", function()
	if ns.Specs.Class() ~= "DRUID" or not ns.db then return end
	local p = ns.Specs.Current()
	if p ~= I._lastSpec then
		I._lastSpec = p
		if ns.UI and ns.UI.Refresh then ns.UI.Refresh() end
	end
end)
-------------------------------------------------------------------------------
-- Vergleich eines Items mit dem Angelegten (für den Tooltip)
-------------------------------------------------------------------------------
-- -> { key, name, einheit, plus, gegen = { Namen }, mit = Name des Gegenstücks, diff = { { key, wert } }, grund } oder nil
local function CompareSpec(id, v, loc, cls, sub, s, lvl)
	if not I.SpecFits(s.spec, lvl, loc, cls, sub) then return nil end
	local L = LOC[loc]
	local r = { key = s.spec.key, name = s.spec.name, einheit = ns.Specs.UNIT[s.spec.rolle], gegen = {} }
	local base, new = {}, { v }
	local function Take(slot)
		local e = Worn(slot)
		if e then base[#base + 1] = e.v r.gegen[#r.gegen + 1] = ItemInfo(e.link) or "?" end
	end
	local plus, _, at = I.PlusOf(v, loc, s.w, s.spec)
	local slots, sets = { at }, { v.satz }
	if plus then
		if L[4] then slots = { 16, 17 } end
		for _, slot in ipairs(slots) do Take(slot) end
	else
		local other
		plus, other = I.PairPlus(id, v, loc, s.w, s.spec)
		if not plus then r.grund = "Zweihandwaffe angelegt – Gegenstück noch unbekannt (Item-Suche abwarten)" return r end
		Take(16)
		r.mit = other.name
		new[2] = I.Stats("item:" .. other.id .. ":0")
		slots, sets = { 16, 17 }, { v.satz or other.satz, v.satz and other.satz }
	end
	r.plus = plus
	local d = {}
	for _, x in ipairs(new) do for k, y in pairs(I.Vector(x)) do d[k] = (d[k] or 0) + y end end
	for _, x in ipairs(base) do for k, y in pairs(I.Vector(x)) do d[k] = (d[k] or 0) - y end end
	r.satz = SetChanges(sets, slots)
	for _, x in ipairs(r.satz) do for k, y in pairs(x.werte or {}) do d[k] = (d[k] or 0) + (x.neu and y or -y) end end
	r.diff = {}
	for k, y in pairs(d) do
		if math.abs(y) >= 0.05 then r.diff[#r.diff + 1] = { key = k, wert = R2(y), g = math.abs(y * (k == "dps" and (s.w.waffenDps or 0) or s.w[k] or 0)) } end
	end
	table.sort(r.diff, function(a, b)
		if a.g ~= b.g then return a.g > b.g end
		return a.key < b.key
	end)
	return r
end

local cmp, cmpAt = {}, 0
-- link -> Liste je Skillung (die aktuelle zuerst) oder nil (nicht tragbar, selbst angelegt, noch nicht geladen)
function I.Compare(link)
	if type(link) ~= "string" or ns.Secret(link) or not ns.db then return nil end
	-- der Tooltip baut sich mehrmals je Sekunde neu auf
	local now = GetTime()
	if now - cmpAt > 10 then cmp, cmpAt = {}, now end
	local cur = ns.Specs.Current()
	local ck = tostring(cur) .. link
	if cmp[ck] ~= nil then return cmp[ck] or nil end
	local id, loc, cls, sub = InfoInstant(link)
	local lvl = N(UnitLevel("player"))
	local class = ns.Specs.Class()
	if not id or not LOC[loc] or not lvl or not I.Fits(class, lvl, loc, cls, sub) then cmp[ck] = false return nil end
	for _, slot in ipairs({ LOC[loc][1], LOC[loc][3] or LOC[loc][1], (LOC[loc][1] == 16 or LOC[loc][1] == 17) and 17 or LOC[loc][1] }) do
		local e = Worn(slot)
		if e and e.id == id then cmp[ck] = false return nil end
	end
	if not ItemInfo(link) then return nil end
	local v = I.Stats(I.StripEnchant(link))
	if not I.Allowed(v, class, UnitRace and (UnitRace("player")) or nil) then cmp[ck] = false return nil end
	local out = {}
	for _, s in ipairs((OwnSpecs())) do
		local r = CompareSpec(id, v, loc, cls, sub, s, lvl)
		if r then
			r.aktuell = s.spec.key == cur
			table.insert(out, r.aktuell and 1 or #out + 1, r)
		end
	end
	cmp[ck] = #out > 0 and out or false
	return cmp[ck] or nil
end

ns.On("PLAYER_EQUIPMENT_CHANGED", function()
	for k in pairs(worn) do worn[k] = nil end
	cmpAt = -100
	-- aktive Boni stehen jetzt vielleicht anders im Tooltip
	setCount = nil
	for k in pairs(setRead) do setRead[k] = nil end
	C_Timer.After(1, function() I.NoteWorn() end)
end)

-- Werte der angelegten Teile speichern: das Windows-Tool vergleicht damit in seinen Tooltips
function I.NoteWorn(try)
	if not ns.db then return end
	local out, open = {}, false
	for slot = 1, 18 do
		if slot ~= 4 then
			local e = Worn(slot)
			if e and e.id then
				local name = ItemInfo(e.link)
				if not name then open = true end
				out[tostring(slot)] = { id = e.id, name = name, ort = e.loc, werte = I.Vector(e.v), satz = e.v.satz }
			end
		end
	end
	if not open then
		ns.Char().angelegt = out
	elseif (try or 0) < 5 then
		-- noch nicht alles geladen: gleich noch einmal
		C_Timer.After(3, function() I.NoteWorn((try or 0) + 1) end)
	end
end
ns.On("PLAYER_ENTERING_WORLD", function() C_Timer.After(4, function() I.NoteWorn() end) end)
ns.On("QUEST_DETAIL", function() C_Timer.After(0.2, RateQuestRewards) end)
ns.On("QUEST_COMPLETE", function() C_Timer.After(0.2, RateQuestRewards) end)
-- fehlt eine BiS-Liste der eigenen Skillungen (oder ist sie von vor dem Vorrat je Kampf)?
function I.NeedBis(lvl)
	if lvl < 10 then return false end
	local class, c = ns.Specs.Class(), ns.Char()
	for _, s in ipairs(ns.Specs.LIST[class] or {}) do
		local b = c.bisListen and c.bisListen[I.BisKey(class, s.key, lvl)]
		if not b or not b.pool or b.regel ~= I.RULES or b.phase ~= ns.ItemData.PhaseKey() then return true end
	end
	return false
end
-- Automatisch: nach jedem Levelaufstieg; im Kampf erst danach; beim Einloggen, wenn die letzte Suche von einem kleineren Level ist
local function Auto()
	ns.Print("Suche bessere Items …")
	I.Search(true)
end
ns.On("PLAYER_LEVEL_UP", function() C_Timer.After(5, Auto) end)
ns.On("PLAYER_REGEN_ENABLED", function()
	if I.pending then C_Timer.After(2, Auto) end
end)
ns.On("PLAYER_ENTERING_WORLD", function()
	local ok, err = pcall(I.Carry)
	if not ok then geterrorhandler()(err) end
	C_Timer.After(15, function()
		local c = ns.db and ns.Char()
		local lvl = N(UnitLevel("player"))
		local su = c and c.itemSuche
		-- auch alte Suchen (vor BiS Analytics, ohne Skillungen) einmal erneuern
		if lvl and (not su or not su.skillungen or su.regel ~= I.RULES or su.uebergang or I.NeedBis(lvl) or su.phase ~= ns.ItemData.PhaseKey() or (su.level or 0) < lvl) then Auto() end
	end)
end)
