-- BiS Analytics: alle Klassen und Skillungen mit ihren Stat-Gewichten.
-- Richtwerte werden aus einfachen Classic-Formeln gerechnet (14 AP = 1 Waffen-DPS, Zauberkraft / 3,5 s Zauberzeit,
-- Beweglichkeit/Intelligenz je 1 % Krit) und wachsen mit dem Level. Sobald das BiS-Analytics-Tool passende Kämpfe
-- deines Charakters ausgewertet hat, ersetzen dessen gemessene Gewichte die Richtwerte.
local _, ns = ...
local N = ns.N

local S = {}
ns.Specs = S

S.CLASSES = { "WARRIOR", "PALADIN", "HUNTER", "ROGUE", "PRIEST", "SHAMAN", "MAGE", "WARLOCK", "DRUID" }
S.CLASS_NAME = { WARRIOR = "Krieger", PALADIN = "Paladin", HUNTER = "Jäger", ROGUE = "Schurke", PRIEST = "Priester",
	SHAMAN = "Schamane", MAGE = "Magier", WARLOCK = "Hexenmeister", DRUID = "Druide" }

-- Grundwerte je Klasse auf Stufe 60: AP je Stärke/Beweglichkeit, Punkte je 1 % Krit (Classic)
local BASE = {
	WARRIOR = { apStr = 2, apAgi = 0, agiCrit = 20 },
	PALADIN = { apStr = 2, apAgi = 0, agiCrit = 20, intCrit = 54 },
	HUNTER = { apStr = 1, apAgi = 1, agiCrit = 53, intCrit = 60 },
	ROGUE = { apStr = 1, apAgi = 1, agiCrit = 29 },
	SHAMAN = { apStr = 2, apAgi = 0, agiCrit = 20, intCrit = 59.5 },
	DRUID = { apStr = 2, apAgi = 1, agiCrit = 20, intCrit = 60 },
	PRIEST = { intCrit = 59.2 }, MAGE = { intCrit = 59.5 }, WARLOCK = { intCrit = 60.6 },
}

-- rolle: nah | fern | zauber | heil | tank; tab = Talentbaum (Spalte)
-- waffe: zwei (nur Zweihand), beid (zwei Waffen), schild, egal
S.LIST = {
	WARRIOR = {
		{ key = "waffen", name = "Waffen", tab = 1, rolle = "nah", ap = 1.4, waffe = "zwei" },
		{ key = "furor", name = "Furor", tab = 2, rolle = "nah", ap = 1.6, waffe = "beid" },
		{ key = "schutz", name = "Schutz", tab = 3, rolle = "tank", waffe = "schild" },
	},
	PALADIN = {
		{ key = "heilig", name = "Heilig", tab = 1, rolle = "heil", waffe = "egal", int = 0.2, krit = 0.45, mp5 = 0.5, spi = 0.02 },
		{ key = "schutz", name = "Schutz", tab = 2, rolle = "tank", waffe = "schild", sp = 0.12, int = 0.12 },
		{ key = "vergeltung", name = "Vergeltung", tab = 3, rolle = "nah", ap = 1.2, waffe = "zwei", sp = 0.08, int = 0.02 },
	},
	HUNTER = {
		{ key = "tierherrschaft", name = "Tierherrschaft", tab = 1, rolle = "fern", ap = 1.1, waffe = "egal", zweiWaffen = true },
		{ key = "treffsicherheit", name = "Treffsicherheit", tab = 2, rolle = "fern", ap = 1.4, waffe = "egal", zweiWaffen = true },
		{ key = "ueberleben", name = "Überleben", tab = 3, rolle = "fern", ap = 1.3, waffe = "egal", zweiWaffen = true, agi = 1.15 },
	},
	ROGUE = {
		{ key = "meucheln", name = "Meucheln", tab = 1, rolle = "nah", ap = 1.4, waffe = "beid", dolch = true },
		{ key = "kampf", name = "Kampf", tab = 2, rolle = "nah", ap = 1.6, waffe = "beid" },
		{ key = "taeuschung", name = "Täuschung", tab = 3, rolle = "nah", ap = 1.4, waffe = "beid", agi = 1.1 },
	},
	PRIEST = {
		{ key = "disziplin", name = "Disziplin", tab = 1, rolle = "heil", waffe = "egal", int = 0.16, krit = 0.25, mp5 = 0.5, spi = 0.1 },
		{ key = "heilig", name = "Heilig", tab = 2, rolle = "heil", waffe = "egal", int = 0.12, krit = 0.25, mp5 = 0.5, spi = 0.16 },
		{ key = "schatten", name = "Schatten", tab = 3, rolle = "zauber", waffe = "egal", schule = { shadow = 1 }, kritF = 0.25, spi = 0.04 },
	},
	SHAMAN = {
		{ key = "elementar", name = "Elementar", tab = 1, rolle = "zauber", waffe = "egal", schule = { nat = 0.9, fire = 0.1 }, kritF = 1 },
		{ key = "verstaerkung", name = "Verstärkung", tab = 2, rolle = "nah", ap = 1.4, waffe = "egal", sp = 0.05 },
		{ key = "wiederherstellung", name = "Wiederherstellung", tab = 3, rolle = "heil", waffe = "egal", int = 0.13, krit = 0.2, mp5 = 0.55, spi = 0.03 },
	},
	MAGE = {
		{ key = "arkan", name = "Arkan", tab = 1, rolle = "zauber", waffe = "egal", schule = { arc = 0.6, frost = 0.4 }, kritF = 0.6, int = 0.03 },
		{ key = "feuer", name = "Feuer", tab = 2, rolle = "zauber", waffe = "egal", schule = { fire = 1 }, kritF = 0.9 },
		{ key = "frost", name = "Frost", tab = 3, rolle = "zauber", waffe = "egal", schule = { frost = 1 }, kritF = 1 },
	},
	WARLOCK = {
		{ key = "gebrechen", name = "Gebrechen", tab = 1, rolle = "zauber", waffe = "egal", schule = { shadow = 1 }, kritF = 0.3 },
		{ key = "daemonologie", name = "Dämonologie", tab = 2, rolle = "zauber", waffe = "egal", schule = { shadow = 0.8, fire = 0.2 }, kritF = 0.5, sta = 0.02 },
		{ key = "zerstoerung", name = "Zerstörung", tab = 3, rolle = "zauber", waffe = "egal", schule = { shadow = 0.75, fire = 0.25 }, kritF = 1 },
	},
	DRUID = {
		{ key = "gleichgewicht", name = "Gleichgewicht (Eule)", tab = 1, rolle = "zauber", waffe = "egal", schule = { nat = 0.5, arc = 0.5 }, kritF = 1 },
		{ key = "katze", name = "Wildheit (Katze)", tab = 2, rolle = "nah", ap = 1, waffe = "egal", tier = true },
		{ key = "baer", name = "Wildheit (Bär)", tab = 2, rolle = "tank", waffe = "egal", tier = true },
		{ key = "wiederherstellung", name = "Wiederherstellung", tab = 3, rolle = "heil", waffe = "egal", int = 0.12, krit = 0.2, mp5 = 0.5, spi = 0.12 },
	},
}
S.UNIT = { nah = "DPS", fern = "DPS", zauber = "DPS", heil = "HPS", tank = "Tank" }
S.UNIT_LONG = { nah = "DPS", fern = "DPS", zauber = "Zauber-DPS", heil = "HPS", tank = "Tank-Wert (1 = 1 Ausdauer)" }

function S.Class()
	return (select(2, UnitClass("player")))
end

function S.Get(class, key)
	for _, s in ipairs(S.LIST[class] or {}) do
		if s.key == key then return s end
	end
	return nil
end

-------------------------------------------------------------------------------
-- Richtwerte
-------------------------------------------------------------------------------
-- grober Schaden je Sekunde einer passend ausgerüsteten Figur; gebraucht für „+1 % Krit/Treffer“
function S.BaseDps(lvl)
	return 6 + 0.11 * (lvl ^ 1.85)
end
-- Punkte je 1 % Krit: auf kleinen Stufen reichen weniger
local function PerCrit(at60, lvl)
	return math.max(3, at60 * lvl / 60)
end

function S.Default(class, spec, lvl)
	lvl = math.max(1, math.min(60, lvl or 60))
	local b, dps = BASE[class] or {}, S.BaseDps(lvl)
	-- winziger Rüstungswert für alle: entscheidet nur bei sonst gleichen Teilen
	local w = { armor = 0.002, sta = spec.sta or 0.01 }
	if spec.rolle == "nah" or spec.rolle == "fern" then
		local ap = (spec.ap or 1.2) / 14
		w.ap = ap
		w.kritProzent = dps * 0.01
		w.trefferProzent = dps * 0.011
		w.str = (b.apStr or 0) * ap
		w.agi = ((b.apAgi or 0) * ap + w.kritProzent / PerCrit(b.agiCrit or 25, lvl)) * (spec.agi or 1)
		w.waffenDps = spec.tier and 0 or (spec.ap or 1.2)
		w.sp, w.int = spec.sp, spec.int
		if spec.waffe == "beid" then w.nebenDps = 0.55 * (spec.ap or 1.2) end
		if spec.tier then w.feral = ap end
		if spec.rolle == "fern" then
			-- Distanz: Stärke zählt nur im Nahkampf, Beweglichkeit gibt 2 Distanz-AP
			w.str, w.agi = 0.005, (2 * ap + w.kritProzent / PerCrit(b.agiCrit, lvl)) * (spec.agi or 1)
			w.rap, w.fernDps, w.waffenDps, w.nebenDps = ap, spec.ap, 0.03, 0.02
			w.int, w.mp5 = 0.02, 0.08
		end
	elseif spec.rolle == "zauber" then
		local sp = 0.27
		w.sp = sp
		for sch, share in pairs(spec.schule or {}) do w[sch] = sp * share end
		w.krit = dps * 0.01 * (spec.kritF or 0.5)
		w.hit = dps * 0.012
		w.int = w.krit / PerCrit(b.intCrit or 60, lvl) + 0.02 + (spec.int or 0)
		w.spi, w.mp5, w.fernDps = spec.spi or 0.02, 0.12, 0.1
	elseif spec.rolle == "heil" then
		w.heal, w.krit, w.mp5, w.int, w.spi = 0.1, spec.krit, spec.mp5, spec.int, spec.spi
	elseif spec.rolle == "tank" then
		w.sta, w.kritProzent, w.trefferProzent, w.ap = 1, 0.4, 0.8, 0.05
		if spec.tier then
			w.armor, w.agi, w.dodge, w.def, w.str, w.ap, w.feral, w.trefferProzent = 0.13, 0.3, 2.2, 0.4, 0.08, 0.04, 0.04, 0.6
			w.waffenDps = 0
		else
			w.armor, w.agi, w.str = 0.05, 0.2, 0.15
			w.def, w.dodge, w.parry, w.block, w.blockWert, w.waffenDps = 1, 2.8, 2.8, 1, 0.12, 0.4
			w.sp, w.int = spec.sp, spec.int
		end
	end
	return w
end

-------------------------------------------------------------------------------
-- Gewichte: gemessen (eigener Charakter, passende Rolle) vor Richtwert
-------------------------------------------------------------------------------
-- Gemessenes übernehmen; was das Tool nicht liefert, bleibt der Richtwert
local function Mix(def, g)
	local w = {}
	for k, v in pairs(def) do w[k] = v end
	for k, v in pairs(g) do if N(v) then w[k] = v end end
	return w
end

-- Liefert gemessene Gewichte für eine Skillung oder nil
local function Measured(class, spec, lvl)
	if class ~= S.Class() then return nil end
	-- nur passend zum eigenen Level: für eine 60er-Liste taugen Messwerte von Level 30 nicht
	local my = N(UnitLevel("player")) or lvl
	if math.abs(my - lvl) > 5 then return nil end
	local d = ns.Data and ns.Data()
	local b = d and d.quelle == "tool" and d.berater
	if type(b) ~= "table" then return nil end
	-- neues Tool: fertige Gewichte je Skillung/Rolle
	local sg = type(b.spezGewichte) == "table" and b.spezGewichte
	if sg then
		local e = sg[spec.key] or sg[spec.rolle]
		if type(e) == "table" and type(e.werte) == "table" and next(e.werte) then return e.werte, e.kaempfe end
		return nil
	end
	-- ältere Sync-Datei: nur für Druiden verlässlich
	if class ~= "DRUID" then return nil end
	local sp = b.statPrio
	if spec.key == "katze" then return sp and sp.tiergestalt and type(sp.gewichte) == "table" and sp.gewichte or nil end
	if spec.key == "wiederherstellung" then return b.heilung and b.heilung.gewichteWerte end
	if spec.key == "gleichgewicht" then return b.eule and b.eule.gewichteWerte end
	return nil
end

-- -> Gewichte, gemessen?, Anzahl Kämpfe
function S.Weights(class, key, lvl)
	local spec = S.Get(class, key)
	if not spec then return {}, false end
	lvl = lvl or N(UnitLevel("player")) or 60
	local def = S.Default(class, spec, lvl)
	local g, n = Measured(class, spec, lvl)
	if type(g) == "table" and next(g) then return Mix(def, g), true, n end
	return def, false
end

-- lesbare Reihenfolge der Werte einer Skillung
local LABEL = { str = "Stärke", agi = "Beweglichkeit", ap = "Angriffskraft", rap = "Distanz-AP", feral = "Wildheits-AP", kritProzent = "Krit (1 %)",
	trefferProzent = "Treffer (1 %)", waffenDps = "Waffen-DPS", nebenDps = "Schildhand-DPS", fernDps = "Distanz-DPS", sta = "Ausdauer", armor = "Rüstung",
	def = "Verteidigung", dodge = "Ausweichen (1 %)", parry = "Parieren (1 %)", block = "Blocken (1 %)", blockWert = "Blockwert", heal = "Heilung",
	sp = "Zauberschaden", nat = "Naturschaden", arc = "Arkanschaden", fire = "Feuerschaden", frost = "Frostschaden", shadow = "Schattenschaden",
	holy = "Heiligschaden", int = "Intelligenz", spi = "Willenskraft", mp5 = "Mana alle 5 s", krit = "Zauberkrit (1 %)", hit = "Zaubertreffer (1 %)" }
S.LABEL = LABEL
function S.Order(w)
	local t = {}
	for k, v in pairs(w) do
		if LABEL[k] and v >= 0.015 then t[#t + 1] = { key = k, stat = LABEL[k], wert = v } end
	end
	table.sort(t, function(a, b)
		if a.wert ~= b.wert then return a.wert > b.wert end
		return a.key < b.key
	end)
	return t
end

-------------------------------------------------------------------------------
-- Aktive Skillung: verteilte Talentpunkte je Baum (C_Traits, drei Spalten)
-------------------------------------------------------------------------------
local function Call(f, ...)
	if type(f) ~= "function" then return nil end
	local ok, r = pcall(f, ...)
	if ok and not ns.Secret(r) then return r end
	return nil
end

local function ConfigID()
	local si = C_SpecializationInfo
	local g = si and Call(si.GetActiveSpecGroup)
	local c = g and Call(si.GetCombatConfigIDForSpecGroup, g)
	return c or (C_ClassTalents and Call(C_ClassTalents.GetActiveConfigID))
end

-- Punkte je Baum oder nil (Talente nicht lesbar)
function S.TalentPoints()
	local cfg = C_Traits and ConfigID()
	local info = cfg and Call(C_Traits.GetConfigInfo, cfg)
	local tree = type(info) == "table" and type(info.treeIDs) == "table" and info.treeIDs[1]
	local nodes = tree and Call(C_Traits.GetTreeNodes, tree)
	if type(nodes) ~= "table" then return nil end
	local list, xs, seen = {}, {}, {}
	for _, id in ipairs(nodes) do
		local n = Call(C_Traits.GetNodeInfo, cfg, id)
		local x = type(n) == "table" and N(n.posX)
		if x and n.isVisible ~= false and (N(n.maxRanks) or 0) > 0 then
			list[#list + 1] = { x = x, r = N(n.ranksPurchased) or N(n.activeRank) or 0 }
			if not seen[x] then seen[x] = true xs[#xs + 1] = x end
		end
	end
	if #xs < 3 then return nil end
	table.sort(xs)
	-- die zwei größten Lücken trennen die drei Bäume
	local gaps = {}
	for i = 2, #xs do gaps[#gaps + 1] = { d = xs[i] - xs[i - 1], at = (xs[i] + xs[i - 1]) / 2 } end
	table.sort(gaps, function(a, b) return a.d > b.d end)
	local c1, c2 = math.min(gaps[1].at, gaps[2].at), math.max(gaps[1].at, gaps[2].at)
	local p = { 0, 0, 0 }
	for _, n in ipairs(list) do
		local i = n.x < c1 and 1 or n.x < c2 and 2 or 3
		p[i] = p[i] + n.r
	end
	return p
end

local FALLBACK = { WARRIOR = "waffen", PALADIN = "vergeltung", HUNTER = "tierherrschaft", ROGUE = "kampf", PRIEST = "schatten",
	SHAMAN = "verstaerkung", MAGE = "frost", WARLOCK = "gebrechen", DRUID = "katze" }

-- Skillung des eigenen Charakters: eigene Wahl > Gestalt (Druide) > Talente > Vorgabe. -> key, Herkunft
function S.Current()
	local class = S.Class()
	local c = ns.db and ns.Char()
	if c and c.spezWahl and S.Get(class, c.spezWahl) then return c.spezWahl, "gewählt" end
	if class == "DRUID" and ns.Items then
		local form = ns.Items.Form()
		if form then return form, "Gestalt" end
	end
	local p = S.TalentPoints()
	if p then
		local best = 1
		for i = 2, 3 do if p[i] > p[best] then best = i end end
		if p[best] > 0 then
			for _, s in ipairs(S.LIST[class] or {}) do
				if s.tab == best then return s.key, "Talente" end
			end
		end
	end
	return FALLBACK[class], "Vorgabe"
end

function S.Choose(key)
	ns.Char().spezWahl = key ~= "auto" and key or nil
	-- fürs Windows-Tool mitschreiben
	S.Note()
end

-- aktuelle Skillung speichern, damit das Tool die Kämpfe der richtigen Rolle zuordnet
function S.Note()
	if not ns.db then return end
	local key, src = S.Current()
	local s = S.Get(S.Class(), key)
	if s then ns.Char().spez = { key = key, name = s.name, rolle = s.rolle, herkunft = src, lt = ns.LT() } end
end
ns.On("PLAYER_ENTERING_WORLD", function() C_Timer.After(6, S.Note) end)
ns.On("TRAIT_CONFIG_UPDATED", function() C_Timer.After(1, S.Note) end)
