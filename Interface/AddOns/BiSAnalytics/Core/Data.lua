-- BiS Analytics: eine Datenquelle für die Oberfläche.
--   1. BiSAnalyticsSync (von BiS-Analytics.exe aus dem Kampflog, volle Zahlen)  -> bevorzugt
--   2. im Spiel erfasste Kämpfe (Schadensmesser + Zauberzähler)          -> Ersatz
-- Beide liefern dieselbe Form: { quelle, gesamt, letzterKampf, jeLevel, levelVerlauf, jeStand, standVerlauf, kaempfe }
local _, ns = ...

local function NewAgg()
	return { kaempfe = 0, dauer = 0, schaden = 0, faehigkeiten = {}, procs = {}, ziel = { treffer = 0, krits = 0, verfehlt = 0 } }
end

local function AddFight(g, f, map)
	g.kaempfe = g.kaempfe + 1
	g.dauer = g.dauer + (f.dauer or 0)
	g.schaden = g.schaden + (f.schaden or 0)
	for id, amt in pairs(f.zauberSchaden or {}) do
		local e = map[id] or { id = id, schaden = 0, zauber = 0 }
		map[id] = e
		e.schaden = e.schaden + amt
	end
	for id, n in pairs(f.casts or {}) do
		local e = map[id] or { id = id, schaden = 0, zauber = 0 }
		map[id] = e
		e.zauber = e.zauber + n
	end
	if f.ziel then
		g.ziel.treffer = g.ziel.treffer + (f.ziel.treffer or 0)
		g.ziel.krits = g.ziel.krits + (f.ziel.krits or 0)
		g.ziel.verfehlt = g.ziel.verfehlt + (f.ziel.verfehlt or 0)
	end
end

local function Finish(g, map)
	g.dps = g.dauer > 0 and math.floor(g.schaden / g.dauer * 10 + 0.5) / 10 or 0
	for id, e in pairs(map) do
		if e.schaden > 0 then
			e.name = ns.SpellName(id) or ("Zauber " .. id)
			e.anteil = g.schaden > 0 and e.schaden / g.schaden or 0
			e.dps = g.dauer > 0 and e.schaden / g.dauer or 0
			e.proZauber = e.zauber > 0 and e.schaden / e.zauber or nil
			e.art = id == 6603 and "nahkampf" or (e.zauber > 0 and "faehigkeit" or "proc")
			table.insert(g.faehigkeiten, e)
		end
	end
	table.sort(g.faehigkeiten, function(a, b) return a.schaden > b.schaden end)
	local z = g.ziel
	g.zielKritQuote = z.treffer > 0 and z.krits / z.treffer or nil
	return g
end

local function FromGame()
	local c = ns.Char()
	local total, tmap = NewAgg(), {}
	local lv, lmap, st, smap = {}, {}, {}, {}
	local kaempfe = {}
	for i = #c.fights, 1, -1 do
		local f = c.fights[i]
		AddFight(total, f, tmap)
		if f.level then
			local k = tostring(f.level)
			lv[k] = lv[k] or NewAgg(); lmap[k] = lmap[k] or {}
			AddFight(lv[k], f, lmap[k])
		end
		local sk = f.stand or "?"
		st[sk] = st[sk] or NewAgg(); smap[sk] = smap[sk] or {}
		AddFight(st[sk], f, smap[sk])
		local top
		for id, amt in pairs(f.zauberSchaden or {}) do
			if not top or amt > top.schaden then top = { id = id, name = ns.SpellName(id), schaden = amt } end
		end
		table.insert(kaempfe, {
			start = f.lt, dauer = f.dauer, level = f.level, stand = f.stand, schaden = f.schaden, dps = f.dps,
			faehigkeiten = { top },
		})
	end
	local d = { quelle = "spiel", gesamt = Finish(total, tmap), jeLevel = {}, levelVerlauf = {}, jeStand = {}, standVerlauf = {}, kaempfe = kaempfe }
	for k, g in pairs(lv) do
		d.jeLevel[k] = Finish(g, lmap[k])
		table.insert(d.levelVerlauf, { level = tonumber(k), dps = g.dps, kaempfe = g.kaempfe, schaden = g.schaden })
	end
	table.sort(d.levelVerlauf, function(a, b) return a.level < b.level end)
	for k, g in pairs(st) do
		d.jeStand[k] = Finish(g, smap[k])
		local s = c.stands[k]
		d.jeStand[k].id, d.jeStand[k].label = k, s and s.label or k
		table.insert(d.standVerlauf, { id = k, label = s and s.label or k, dps = g.dps, kaempfe = g.kaempfe, first = s and s.firstT or 0 })
	end
	table.sort(d.standVerlauf, function(a, b) return (a.first or 0) < (b.first or 0) end)
	local last = c.fights[#c.fights]
	if last then
		local g, m = NewAgg(), {}
		AddFight(g, last, m)
		d.letzterKampf = { start = last.lt, dauer = last.dauer, level = last.level, stand = last.stand, schaden = last.schaden, dps = last.dps, auswertung = Finish(g, m) }
	end
	return d
end

-- Sync enthält alle Charaktere: oben der zuletzt gespielte, die übrigen unter "andere" (nach Kurzname)
local function SyncFor(s)
	if type(s) ~= "table" then return nil end
	if type(s.charaktere) ~= "table" then return s end -- ältere Sync-Datei: nur ein Charakter
	-- eindeutig über die GUID (gleichnamige Twinks auf anderen Realms), sonst über den Namen
	local guid = ns.MyGuid and ns.MyGuid()
	if guid and s.spieler and s.spieler.guid then
		if s.spieler.guid == guid then return s end
		local o = type(s.andere) == "table" and s.andere[guid]
		if type(o) == "table" then
			o.charaktere = s.charaktere
			return o
		end
		return nil
	end
	local me = UnitName and UnitName("player")
	if type(me) ~= "string" or ns.Secret(me) then return s end
	local top = s.spieler and s.spieler.name
	if type(top) == "string" and top:match("^[^-]+") == me then return s end
	local o = type(s.andere) == "table" and s.andere[me]
	if type(o) == "table" then
		o.charaktere = s.charaktere
		return o
	end
	return nil -- für diesen Charakter gibt es noch keine Kampflog-Daten
end

function ns.Data()
	-- läuft noch das alte Tool, steht das Neuere in der alten Sync-Datei
	local a, b = BiSAnalyticsSync, WieDollHautSync
	if type(b) == "table" and (type(a) ~= "table" or tostring(b.erzeugtUtc or "") > tostring(a.erzeugtUtc or "")) then a = b end
	local s = SyncFor(a)
	if type(s) == "table" and type(s.gesamt) == "table" and (s.gesamt.kaempfe or 0) > 0 then
		s.quelle = "tool"
		s.jeLevel = s.jeLevel or {}
		s.jeStand = s.jeStand or {}
		s.levelVerlauf = s.levelVerlauf or {}
		s.standVerlauf = s.standVerlauf or {}
		s.kaempfe = s.kaempfe or {}
		return s
	end
	return FromGame()
end

-- Werte eines Stands (eigene Datenbank hat Vorrang, sonst was das Tool mitgeschickt hat)
function ns.StandInfo(id, agg)
	local c = ns.Char()
	return c.stands[id] or (agg and agg.stand ~= false and agg.stand) or nil
end
