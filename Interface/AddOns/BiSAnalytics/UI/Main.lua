-- BiS Analytics: Hauptfenster im Stil von "Was letzte Preis?" (Kit-Bausteine).
-- Reiter: Übersicht, Fähigkeiten, Procs, Level, Stände, Kämpfe.
local _, ns = ...
local Kit, C = ns.Kit, ns.C
local UI = {}
ns.UI = UI

local W, H = 880, 560
local win, tabs, current
local pages = {}
local scope = "gesamt"
local cmpA, cmpB

local ART = { nahkampf = "Nahkampf", faehigkeit = "Fähigkeit", dot = "DoT", proc = "Proc", passiv = "passiv", begleiter = "Begleiter", schild = "Schild" }
local PROC_ART = { schaden = "Schaden", aura = "Aura", extraAngriff = "Extra-Angriff", energie = "Energie" }

-------------------------------------------------------------------------------
-- Hilfen
-------------------------------------------------------------------------------
local function D() return ns.Data() end

local function Agg(d)
	if scope == "letzter" and d.letzterKampf then return d.letzterKampf.auswertung end
	local l = scope:match("^L(%d+)$")
	if l and d.jeLevel[l] then return d.jeLevel[l] end
	local s = scope:match("^S:(.+)$")
	if s and d.jeStand[s] then return d.jeStand[s] end
	return d.gesamt
end

local function ScopeOptions()
	local d = D()
	local o = { { key = "gesamt", label = "Gesamt" } }
	if d.letzterKampf then o[#o + 1] = { key = "letzter", label = "Letzter Kampf" } end
	for _, l in ipairs(d.levelVerlauf) do o[#o + 1] = { key = "L" .. l.level, label = "Level " .. l.level } end
	for _, s in ipairs(d.standVerlauf) do o[#o + 1] = { key = "S:" .. s.id, label = s.label or s.id } end
	return o
end

local function Fill(f, parent, top, bottom)
	f:SetPoint("TOPLEFT", parent, "TOPLEFT", 0, top or 0)
	f:SetPoint("BOTTOMRIGHT", parent, "BOTTOMRIGHT", 0, bottom or 0)
end

local function ScopeBar(p, onChange)
	local dd = Kit.Dropdown(p, 260, ScopeOptions, function(k)
		scope = k
		UI.Refresh(true)
	end)
	dd:SetPoint("TOPLEFT", 0, 0)
	local info = Kit.Text(p, 11, C.muted)
	info:SetPoint("LEFT", dd, "RIGHT", 10, 0)
	p.scopeDD, p.scopeInfo = dd, info
end

local function UpdateScope(p, a)
	p.scopeDD:SetValue(scope)
	p.scopeInfo:SetText(string.format("%s Kämpfe · %s s · %s DPS", ns.Num(a.kaempfe), ns.Num(a.dauer), ns.Dec(a.dps)))
end

local function SpellTip(item)
	GameTooltip:AddLine(item.name or "?", C.gold[1], C.gold[2], C.gold[3])
	if item.id and item.id < 1000000000 then
		GameTooltip:AddLine("Zauber-ID " .. item.id, 0.6, 0.6, 0.65)
	end
	local function L(k, v) if v then GameTooltip:AddDoubleLine(k, v, 0.7, 0.7, 0.7, 1, 1, 1) end end
	L("Schaden", ns.Num(item.schaden))
	L("Treffer / Krits", item.anzahl and (ns.Num(item.anzahl) .. " / " .. ns.Num(item.krits)) or nil)
	L("Ø normal / Ø Krit", item.normalDurchschnitt and (ns.Dec(item.normalDurchschnitt) .. " / " .. ns.Dec(item.kritDurchschnitt)) or nil)
	L("Min – Max", item.min and (ns.Num(item.min) .. " – " .. ns.Num(item.max)) or nil)
	L("Verfehlt", item.verfehlt and ns.Num(item.verfehlt) or nil)
	if type(item.verfehltArten) == "table" then
		for k, v in pairs(item.verfehltArten) do L("  " .. k, ns.Num(v)) end
	end
	L("Gewirkt", item.zauber and item.zauber > 0 and ns.Num(item.zauber) or nil)
	L("Streifschläge", item.streifschlaege and item.streifschlaege > 0 and ns.Num(item.streifschlaege) or nil)
end

-------------------------------------------------------------------------------
-- Seiten
-------------------------------------------------------------------------------
local PAGE = {}
UI.PAGE = PAGE

PAGE.uebersicht = {
	build = function(p)
		p.tiles = Kit.Tiles(p, 8, 4)
		p.tiles:SetPoint("TOPLEFT")
		p.tiles:SetPoint("TOPRIGHT")
		p.head = Kit.Header(p, "Letzter Kampf")
		p.head:SetPoint("TOPLEFT", p.tiles, "BOTTOMLEFT", 0, -8)
		p.bars = Kit.Bars(p, 12, 170)
		p.bars:SetPoint("TOPLEFT", p.head, "BOTTOMLEFT", 0, -8)
		p.bars:SetPoint("RIGHT", p, "RIGHT", 0, 0)
		p.hint = Kit.Text(p, 11, C.muted)
		p.hint:SetPoint("BOTTOMLEFT", 0, 0)
		p.hint:SetPoint("BOTTOMRIGHT", 0, 0)
		p.hint:SetJustifyH("LEFT")
		p.hint:SetWordWrap(true)
	end,
	refresh = function(p)
		local d = D()
		local g, lk = d.gesamt, d.letzterKampf
		p.tiles:Set(1, ns.Dec(g.dps), "DPS gesamt")
		p.tiles:Set(2, ns.Num(g.schaden), "Schaden gesamt")
		p.tiles:Set(3, ns.Num(g.kaempfe), "Kämpfe")
		p.tiles:Set(4, ns.Num(g.dauer) .. " s", "Kampfzeit")
		p.tiles:Set(5, lk and ns.Dec(lk.dps) or "–", "DPS letzter Kampf")
		p.tiles:Set(6, tostring((lk and lk.level) or UnitLevel("player") or "?"), lk and lk.gegenstandsstufe and ("Level · Gegenstandsstufe " .. lk.gegenstandsstufe) or "Level")
		p.tiles:Set(7, lk and lk.angriffskraft and ns.Num(lk.angriffskraft) or "–", "Angriffskraft")
		local st = ns.currentStand and ns.Char().stands[ns.currentStand]
		p.tiles:Set(8, ns.currentStand or "–", st and ("Stand: " .. (st.change or "")) or "Stat-Stand")
		local rows = {}
		if lk and lk.auswertung then
			p.head:SetText(string.format("Letzter Kampf – %s · %s s%s", tostring(lk.start or ""), ns.Dec(lk.dauer),
				lk.ziele and lk.ziele[1] and (" · " .. lk.ziele[1]) or ""))
			for i, f in ipairs(lk.auswertung.faehigkeiten) do
				if i > 12 then break end
				rows[#rows + 1] = { label = f.name, value = f.schaden, text = ns.Num(f.schaden) .. " · " .. ns.Pct(f.anteil),
					color = f.art == "proc" and C.blue or (f.art == "nahkampf" and C.muted or C.gold) }
			end
		else
			p.head:SetText("Noch kein Kampf erfasst")
		end
		p.bars:Set(rows)
		if d.quelle == "tool" then
			p.hint:SetText("Daten aus dem Kampflog (BiS-Analytics.exe), Stand " .. tostring(d.erzeugtUtc or "?") .. ". Neue Kämpfe erscheinen nach /reload.")
		else
			p.hint:SetText("Nur Spiel-Daten (Schadensmesser, ohne Treffer/Krits je Fähigkeit). Für alle Zahlen BiS-Analytics.exe starten – danach /reload.")
		end
	end,
}

PAGE.faehigkeiten = {
	build = function(p)
		ScopeBar(p)
		p.list = Kit.List(p, {
			{ key = "name", label = "Fähigkeit", text = function(i) return i.name end },
			{ key = "art", label = "Art", width = 62, text = function(i) return ART[i.art] or i.art or "", C.muted[1], C.muted[2], C.muted[3] end },
			{ key = "schaden", label = "Schaden", width = 64, align = "RIGHT", desc = true, text = function(i) return ns.Num(i.schaden) end },
			{ key = "anteil", label = "Anteil", width = 50, align = "RIGHT", desc = true, text = function(i) return ns.Pct(i.anteil) end },
			{ key = "anzahl", label = "Treffer", width = 46, align = "RIGHT", desc = true, text = function(i) return ns.Num(i.anzahl) end },
			{ key = "kritQuote", label = "Krit %", width = 50, align = "RIGHT", desc = true, text = function(i) return ns.Pct(i.kritQuote) end },
			{ key = "durchschnitt", label = "Ø", width = 46, align = "RIGHT", desc = true, text = function(i) return ns.Dec(i.durchschnitt) end },
			{ key = "min", label = "Min", width = 40, align = "RIGHT", text = function(i) return ns.Num(i.min) end },
			{ key = "max", label = "Max", width = 40, align = "RIGHT", desc = true, text = function(i) return ns.Num(i.max) end },
			{ key = "zauber", label = "Gewirkt", width = 48, align = "RIGHT", desc = true, text = function(i) return ns.Num(i.zauber) end },
			{ key = "dps", label = "DPS", width = 44, align = "RIGHT", desc = true, text = function(i) return ns.Dec(i.dps) end },
		}, {
			sortKey = "schaden", sortDesc = true,
			icon = function(i) return ns.SpellIcon(i.id) end,
			tooltip = function(i) SpellTip(i) end,
		})
		Fill(p.list, p, -28, 0)
	end,
	refresh = function(p)
		local a = Agg(D())
		UpdateScope(p, a)
		p.list:SetData(a.faehigkeiten or {})
	end,
}

PAGE.procs = {
	build = function(p)
		ScopeBar(p)
		p.list = Kit.List(p, {
			{ key = "name", label = "Proc", text = function(i) return i.name end },
			{ key = "art", label = "Art", width = 80, text = function(i) return PROC_ART[i.art] or i.art or "", C.muted[1], C.muted[2], C.muted[3] end },
			{ key = "anzahl", label = "Anzahl", width = 54, align = "RIGHT", desc = true, text = function(i) return ns.Num(i.anzahl) end },
			{ key = "proTreffer", label = "pro Treffer", width = 70, align = "RIGHT", desc = true, text = function(i) return ns.Pct(i.proTreffer) end },
			{ key = "proMinute", label = "pro Minute", width = 70, align = "RIGHT", desc = true, text = function(i) return ns.Dec(i.proMinute) end },
			{ key = "schaden", label = "Schaden", width = 64, align = "RIGHT", desc = true, text = function(i) return ns.Num(i.schaden) end },
			{ key = "durchschnitt", label = "Ø", width = 50, align = "RIGHT", desc = true, text = function(i) return ns.Dec(i.durchschnitt) end },
		}, { sortKey = "anzahl", sortDesc = true, icon = function(i) return ns.SpellIcon(i.id) end })
		Fill(p.list, p, -28, 22)
		p.hint = Kit.Text(p, 11, C.muted)
		p.hint:SetPoint("BOTTOMLEFT", 0, 2)
	end,
	refresh = function(p)
		local a = Agg(D())
		UpdateScope(p, a)
		p.list:SetData(a.procs or {})
		if D().quelle == "tool" then
			p.hint:SetText(string.format("Grundlage: %s Nahkampftreffer (automatische Schläge + körperliche Fähigkeiten).", ns.Num(a.nahkampfTreffer)))
		else
			p.hint:SetText("Procs gibt es nur mit BiS-Analytics.exe (Kampflog).")
		end
	end,
}

PAGE.level = {
	build = function(p)
		p.head = Kit.Header(p, "DPS je Level")
		p.head:SetPoint("TOPLEFT")
		p.chart = Kit.Columns(p)
		p.chart:SetPoint("TOPLEFT", p.head, "BOTTOMLEFT", 40, -8)
		p.chart:SetPoint("RIGHT", p, "RIGHT", 0, 0)
		p.chart:SetHeight(150)
		p.list = Kit.List(p, {
			{ key = "level", label = "Level", text = function(i) return "Level " .. i.level end },
			{ key = "kaempfe", label = "Kämpfe", width = 60, align = "RIGHT", text = function(i) return ns.Num(i.kaempfe) end },
			{ key = "schaden", label = "Schaden", width = 80, align = "RIGHT", text = function(i) return ns.Num(i.schaden) end },
			{ key = "dps", label = "DPS", width = 60, align = "RIGHT", text = function(i) return ns.Dec(i.dps) end },
			{ key = "top", label = "Stärkste Fähigkeit", width = 220, sort = false, text = function(i) return i.top or "" end },
		}, { sortKey = "level", sortDesc = true })
		p.list:SetPoint("TOPLEFT", p.chart, "BOTTOMLEFT", -40, -24)
		p.list:SetPoint("BOTTOMRIGHT")
	end,
	refresh = function(p)
		local d = D()
		local series, rows = {}, {}
		for _, l in ipairs(d.levelVerlauf) do
			local g = d.jeLevel[tostring(l.level)]
			local top = g and g.faehigkeiten and g.faehigkeiten[1]
			series[#series + 1] = { label = "Level " .. l.level, value = l.dps, short = tostring(l.level),
				tip = { ns.Dec(l.dps) .. " DPS", ns.Num(l.kaempfe) .. " Kämpfe" } }
			rows[#rows + 1] = { level = l.level, kaempfe = l.kaempfe, schaden = l.schaden, dps = l.dps,
				top = top and (top.name .. " (Ø " .. ns.Dec(top.durchschnitt) .. ")") or nil }
		end
		p.chart:Set(series, { pos = C.gold, fmt = function(v) return ns.Dec(v) end, empty = "Noch keine Kämpfe" })
		p.list:SetData(rows)
	end,
}

PAGE.staende = {
	build = function(p)
		p.chart = Kit.Columns(p)
		p.chart:SetPoint("TOPLEFT", 40, 0)
		p.chart:SetPoint("RIGHT", p, "RIGHT", 0, 0)
		p.chart:SetHeight(110)
		local function opts()
			local o = {}
			for _, s in ipairs(D().standVerlauf) do o[#o + 1] = { key = s.id, label = s.label or s.id } end
			return o
		end
		local la = Kit.Text(p, 11, C.muted)
		la:SetText("Vorher")
		la:SetPoint("TOPLEFT", p.chart, "BOTTOMLEFT", -40, -22)
		p.ddA = Kit.Dropdown(p, 300, opts, function(k) cmpA = k; UI.Refresh(true) end)
		p.ddA:SetPoint("LEFT", la, "RIGHT", 6, 0)
		local lb = Kit.Text(p, 11, C.muted)
		lb:SetText("Nachher")
		lb:SetPoint("LEFT", p.ddA, "RIGHT", 12, 0)
		p.ddB = Kit.Dropdown(p, 300, opts, function(k) cmpB = k; UI.Refresh(true) end)
		p.ddB:SetPoint("LEFT", lb, "RIGHT", 6, 0)
		p.change = Kit.Text(p, 11, C.muted)
		p.change:SetPoint("TOPLEFT", la, "BOTTOMLEFT", 0, -10)
		p.change:SetPoint("RIGHT", p, "RIGHT", 0, 0)
		p.change:SetJustifyH("LEFT")
		p.list = Kit.List(p, {
			{ key = "label", label = "Wert", sort = false, text = function(i) return i.label end },
			{ key = "a", label = "Vorher", width = 90, align = "RIGHT", sort = false, text = function(i) return i.fmt(i.a) end },
			{ key = "b", label = "Nachher", width = 90, align = "RIGHT", sort = false, text = function(i) return i.fmt(i.b) end },
			{ key = "d", label = "Änderung", width = 90, align = "RIGHT", sort = false, text = function(i)
				if type(i.a) ~= "number" or type(i.b) ~= "number" then return "–", C.muted[1], C.muted[2], C.muted[3] end
				local v = i.b - i.a
				local col = v > 0.0001 and C.good or (v < -0.0001 and C.bad or C.muted)
				return (v > 0 and "+" or "") .. i.fmt(v), col[1], col[2], col[3]
			end },
		}, { icon = function(i) return i.icon end, rowHeight = 18 })
		p.list:SetPoint("TOPLEFT", p.change, "BOTTOMLEFT", 0, -8)
		p.list:SetPoint("BOTTOMRIGHT")
	end,
	refresh = function(p)
		local d = D()
		local S = d.standVerlauf
		local series = {}
		for _, s in ipairs(S) do
			series[#series + 1] = { label = s.label or s.id, value = s.dps, short = s.id, tip = { ns.Dec(s.dps) .. " DPS", ns.Num(s.kaempfe) .. " Kämpfe" } }
		end
		p.chart:Set(series, { pos = C.gold, fmt = function(v) return ns.Dec(v) end, empty = "Noch keine Kämpfe mit Stat-Stand" })
		if #S == 0 then p.list:SetData({}); p.change:SetText(""); return end
		if not (cmpA and d.jeStand[cmpA]) then cmpA = (S[#S - 1] or S[#S]).id end
		if not (cmpB and d.jeStand[cmpB]) then cmpB = S[#S].id end
		p.ddA:SetValue(cmpA)
		p.ddB:SetValue(cmpB)
		local A, B = d.jeStand[cmpA], d.jeStand[cmpB]
		local sa, sb = ns.StandInfo(cmpA, A), ns.StandInfo(cmpB, B)
		p.change:SetText("Änderung: " .. ((sb and sb.change) or "–"))
		local rows = {}
		local function R(label, a, b, fmt, icon) rows[#rows + 1] = { label = label, a = a, b = b, fmt = fmt or ns.Dec, icon = icon } end
		R("DPS", A.dps, B.dps)
		R("Kämpfe", A.kaempfe, B.kaempfe, ns.Num)
		local xa, xb = sa and sa.stats or {}, sb and sb.stats or {}
		for _, k in ipairs(ns.STAT_ORDER) do
			if xa[k] or xb[k] then R(ns.STAT_LABEL[k] or k, xa[k], xb[k], (k == "crit" or k == "weaponDps" or k == "weaponSpeed") and function(v) return ns.Dec(v, 2) end or ns.Num) end
		end
		-- Fähigkeiten: Ø pro Treffer
		local seen = {}
		for _, list in ipairs({ A.faehigkeiten or {}, B.faehigkeiten or {} }) do
			for _, f in ipairs(list) do
				if not seen[f.id] then
					seen[f.id] = true
					local fa, fb
					for _, x in ipairs(A.faehigkeiten or {}) do if x.id == f.id then fa = x end end
					for _, x in ipairs(B.faehigkeiten or {}) do if x.id == f.id then fb = x end end
					local ka = fa and (fa.durchschnitt or fa.proZauber)
					local kb = fb and (fb.durchschnitt or fb.proZauber)
					R("Ø " .. (f.name or "?"), ka, kb, ns.Dec, ns.SpellIcon(f.id))
				end
			end
		end
		p.list:SetData(rows)
	end,
}

PAGE.kaempfe = {
	build = function(p)
		p.list = Kit.List(p, {
			{ key = "start", label = "Start", width = 130, text = function(i) return tostring(i.start or "") end },
			{ key = "dauer", label = "Dauer", width = 50, align = "RIGHT", text = function(i) return ns.Dec(i.dauer) .. " s" end },
			{ key = "ziel", label = "Ziel", text = function(i) return i.ziele and i.ziele[1] or "" end },
			{ key = "level", label = "Lv", width = 30, align = "RIGHT", text = function(i) return tostring(i.level or "?") end },
			{ key = "stand", label = "Stand", width = 70, text = function(i) return tostring(i.stand or "") end },
			{ key = "schaden", label = "Schaden", width = 64, align = "RIGHT", desc = true, text = function(i) return ns.Num(i.schaden) end },
			{ key = "dps", label = "DPS", width = 50, align = "RIGHT", desc = true, text = function(i) return ns.Dec(i.dps) end },
			{ key = "top", label = "Stärkste Fähigkeit", width = 150, sort = false, text = function(i)
				local t = i.faehigkeiten and i.faehigkeiten[1]
				return t and t.name or ""
			end },
		}, { sortKey = "start", sortDesc = true })
		Fill(p.list, p)
	end,
	refresh = function(p) p.list:SetData(D().kaempfe or {}) end,
}

-- Berater: Tipps, Stat-Gewichte, Priorität (nur mit Kampflog-Daten)
PAGE.berater = {
	build = function(p)
		p.tips = Kit.Text(p, 12)
		p.tips:SetPoint("TOPLEFT")
		p.tips:SetPoint("TOPRIGHT")
		p.tips:SetHeight(150)
		p.tips:SetJustifyH("LEFT")
		p.tips:SetJustifyV("TOP")
		p.tips:SetWordWrap(true)
		p.stats = Kit.List(p, {
			{ key = "stat", label = "Wert", text = function(i) return i.stat .. " (" .. (i.schritt or "") .. ")" end },
			{ key = "dpsPlus", label = "+DPS", width = 50, align = "RIGHT", sort = false, text = function(i) return ns.Dec(i.dpsPlus, 2) end },
			{ key = "apAequivalent", label = "= AP", width = 50, align = "RIGHT", sort = false, text = function(i) return ns.Dec(i.apAequivalent, 1) end },
		}, { tooltip = function(i) GameTooltip:AddLine(i.stat, C.gold[1], C.gold[2], C.gold[3]); GameTooltip:AddLine(i.quelle or "", 1, 1, 1, true) end })
		p.stats:SetPoint("TOPLEFT", p.tips, "BOTTOMLEFT", 0, -8)
		p.stats:SetPoint("BOTTOMLEFT", 0, 0)
		p.stats:SetWidth(330)
		p.prio = Kit.List(p, {
			{ key = "name", label = "Fähigkeit (Priorität)", text = function(i) return i.name end },
			{ key = "kosten", label = "Kosten", width = 50, align = "RIGHT", sort = false, text = function(i) return ns.Num(i.kosten) .. " " .. (i.ressource == "Wut" and "W" or (i.ressource == "Mana" and "M" or "E")) end },
			{ key = "schadenProZauber", label = "Ø/Druck", width = 56, align = "RIGHT", sort = false, text = function(i) return ns.Num(i.schadenProZauber) end },
			{ key = "schadenProEnergie", label = "pro Punkt", width = 60, align = "RIGHT", sort = false, text = function(i) return ns.Dec(i.schadenProEnergie, 2) end },
		}, { icon = function(i) return ns.SpellIcon(i.id) end })
		p.prio:SetPoint("TOPLEFT", p.stats, "TOPRIGHT", 16, 0)
		p.prio:SetPoint("BOTTOMRIGHT")
	end,
	refresh = function(p)
		local b = D().berater
		if not b then
			p.tips:SetText("Den Berater gibt es nur mit Kampflog-Daten: BiS-Analytics.exe starten, kämpfen, dann /reload.")
			p.stats:SetData({}); p.prio:SetData({})
			return
		end
		local t = {}
		for i, s in ipairs(b.tipps or {}) do t[#t + 1] = "|cffffd67a•|r " .. s end
		p.tips:SetText(table.concat(t, "\n"))
		p.stats:SetData(b.statGewichte or {})
		p.prio:SetData(b.prioritaet or {})
	end,
}

-- Seiten „Items“ und „BiS-Listen“: UI/Items.lua

-- Buffs: Laufzeit, mit/ohne, Lagerfeuer-Rat (aus dem Kampflog-Tool)
local BUFF_ART = { eigen = "eigener", fremd = "von anderen", proc = "Proc/Talent", unbekannt = "?" }
PAGE.buffs = {
	build = function(p)
		p.tips = Kit.Text(p, 12)
		p.tips:SetPoint("TOPLEFT")
		p.tips:SetPoint("TOPRIGHT")
		p.tips:SetHeight(96)
		p.tips:SetJustifyH("LEFT")
		p.tips:SetJustifyV("TOP")
		p.tips:SetWordWrap(true)
		p.camp = Kit.List(p, {
			{ key = "name", label = "Lagerfeuer: vor dem Kampf holen", text = function(i)
				if i.passtZumLevel == false then return i.name .. " (ab " .. tostring(i.abLevel) .. ")", C.muted[1], C.muted[2], C.muted[3] end
				if i.gesehen then return i.name, C.good[1], C.good[2], C.good[3] end
				return i.name
			end },
			{ key = "dpsPlus", label = "+DPS", width = 50, align = "RIGHT", sort = false, text = function(i) return ns.Dec(i.dpsPlus, 2) end },
		}, { tooltip = function(i)
			GameTooltip:AddLine(i.name, C.gold[1], C.gold[2], C.gold[3])
			GameTooltip:AddLine((i.art or "") .. ": " .. (i.werte or ""), 1, 1, 1, true)
			GameTooltip:AddLine("Classic-Werte – im Spiel im Tooltip prüfen.", 0.7, 0.7, 0.7, true)
		end })
		p.camp:SetPoint("TOPLEFT", p.tips, "BOTTOMLEFT", 0, -6)
		p.camp:SetPoint("BOTTOMLEFT")
		p.camp:SetWidth(300)
		p.list = Kit.List(p, {
			{ key = "name", label = "Buff in deinen Kämpfen", text = function(i) return i.name end },
			{ key = "laufzeit", label = "Laufzeit", width = 56, align = "RIGHT", desc = true, text = function(i) return ns.Pct(i.laufzeit) end },
			{ key = "dpsMit", label = "DPS mit", width = 56, align = "RIGHT", desc = true, text = function(i) return ns.Dec(i.dpsMit) end },
			{ key = "dpsOhne", label = "ohne", width = 50, align = "RIGHT", desc = true, text = function(i) return ns.Dec(i.dpsOhne) end },
		}, { sortKey = "laufzeit", sortDesc = true, icon = function(i) return ns.SpellIcon(i.id) end, tooltip = function(i)
			GameTooltip:AddLine(i.name, C.gold[1], C.gold[2], C.gold[3])
			GameTooltip:AddDoubleLine("Art", BUFF_ART[i.art] or tostring(i.art), 0.7, 0.7, 0.7, 1, 1, 1)
			if i.von then GameTooltip:AddDoubleLine("von", i.von, 0.7, 0.7, 0.7, 1, 1, 1) end
			GameTooltip:AddDoubleLine("bei Kampfbeginn aktiv", ns.Num(i.beiKampfbeginn), 0.7, 0.7, 0.7, 1, 1, 1)
			GameTooltip:AddDoubleLine("Kämpfe mit / ohne", ns.Num(i.kaempfeMit) .. " / " .. ns.Num(i.kaempfeOhne), 0.7, 0.7, 0.7, 1, 1, 1)
			if type(i.effektProzent) == "number" then GameTooltip:AddDoubleLine("Unterschied", ns.Pct(i.effektProzent), 0.7, 0.7, 0.7, 1, 1, 1) end
			GameTooltip:AddLine("Level, Gegner usw. sind nicht herausgerechnet.", 0.7, 0.7, 0.7, true)
		end })
		p.list:SetPoint("TOPLEFT", p.camp, "TOPRIGHT", 16, 0)
		p.list:SetPoint("BOTTOMRIGHT")
	end,
	refresh = function(p)
		local d = D()
		local b = d.buffs
		local lf = d.berater and d.berater.lagerfeuer
		if not b and not lf then
			p.tips:SetText("Buff-Auswertung gibt es nur mit Kampflog-Daten: BiS-Analytics.exe starten, kämpfen, dann /reload.")
			p.camp:SetData({}); p.list:SetData({})
			return
		end
		local t = {}
		for _, s in ipairs((b and b.tipps) or {}) do t[#t + 1] = "|cffffd67a•|r " .. s end
		for _, s in ipairs((lf and lf.tipps) or {}) do t[#t + 1] = "|cffffd67a•|r " .. s end
		p.tips:SetText(table.concat(t, "\n"))
		p.camp:SetData((lf and lf.optionen) or {})
		p.list:SetData((b and b.liste) or {})
	end,
}

-- Gruppe: Schaden aller Mitglieder während deiner Kämpfe
PAGE.gruppe = {
	build = function(p)
		ScopeBar(p)
		p.list = Kit.List(p, {
			{ key = "name", label = "Name", text = function(i)
				local n = (i.name or ""):gsub("%-.*$", "")
				if i.ich then return n, C.gold[1], C.gold[2], C.gold[3] end
				return n .. (i.begleiter and " (Begleiter)" or "")
			end },
			{ key = "schaden", label = "Schaden", width = 70, align = "RIGHT", desc = true, text = function(i) return ns.Num(i.schaden) end },
			{ key = "dps", label = "DPS", width = 56, align = "RIGHT", desc = true, text = function(i) return ns.Dec(i.dps) end },
			{ key = "anteil", label = "Anteil", width = 56, align = "RIGHT", desc = true, text = function(i) return ns.Pct(i.anteil) end },
			{ key = "kritQuote", label = "Krit %", width = 56, align = "RIGHT", desc = true, text = function(i) return ns.Pct(i.kritQuote) end },
			{ key = "top", label = "Stärkste Fähigkeit", width = 200, sort = false, text = function(i) return i.top and i.top[1] and i.top[1].name or "" end },
		}, { sortKey = "schaden", sortDesc = true })
		Fill(p.list, p, -28, 22)
		p.hint = Kit.Text(p, 11, C.muted)
		p.hint:SetPoint("BOTTOMLEFT", 0, 2)
		p.hint:SetText("Gezählt wird nur während deiner eigenen Kämpfe. Abschalten: BiS-Analytics.exe --keine-gruppe")
	end,
	refresh = function(p)
		local a = Agg(D())
		UpdateScope(p, a)
		p.list:SetData(a.gruppe or {})
	end,
}

-- Verlauf: Level -> Level und Ausrüstungswechsel
local function DeltaText(a, b, pct)
	if type(a) ~= "number" or type(b) ~= "number" then return "–" end
	local d = b - a
	local col = d > 0 and "|cff4cd964" or (d < 0 and "|cffff5a4f" or "|cff8b95a3")
	return col .. (d > 0 and "+" or "") .. (pct and ns.Pct(d) or ns.Dec(d)) .. "|r"
end

PAGE.verlauf = {
	build = function(p)
		p.list = Kit.List(p, {
			{ key = "was", label = "Veränderung", sort = false, text = function(i) return i.was end },
			{ key = "dps", label = "DPS vorher → nachher", width = 150, align = "RIGHT", sort = false, text = function(i)
				return (i.dpsVorher and ns.Dec(i.dpsVorher) or "–") .. " → " .. (i.dpsNachher and ns.Dec(i.dpsNachher) or "–")
			end },
			{ key = "delta", label = "Änderung", width = 70, align = "RIGHT", sort = false, text = function(i)
				if type(i.deltaProzent) ~= "number" then return "–", C.muted[1], C.muted[2], C.muted[3] end
				local c = i.deltaProzent > 0 and C.good or (i.deltaProzent < 0 and C.bad or C.muted)
				return (i.deltaProzent > 0 and "+" or "") .. ns.Pct(i.deltaProzent), c[1], c[2], c[3]
			end },
			{ key = "k", label = "Kämpfe", width = 60, align = "RIGHT", sort = false, text = function(i) return ns.Num(i.kaempfeVorher) .. "/" .. ns.Num(i.kaempfeNachher) end },
		}, { rowHeight = 20, tooltip = function(i)
			GameTooltip:AddLine(i.was, C.gold[1], C.gold[2], C.gold[3])
			for _, c in ipairs(i.aenderungen or {}) do GameTooltip:AddLine(c, 1, 1, 1, true) end
			for _, w in ipairs(i.werte or {}) do
				if type(w.delta) == "number" and w.delta ~= 0 then GameTooltip:AddDoubleLine(w.stat, DeltaText(w.vorher, w.nachher), 0.7, 0.7, 0.7) end
			end
			GameTooltip:AddLine(" ")
			for _, f in ipairs(i.faehigkeiten or {}) do
				GameTooltip:AddDoubleLine("Ø " .. (f.name or "?"), (f.vorher and ns.Dec(f.vorher) or "–") .. " → " .. (f.nachher and ns.Dec(f.nachher) or "–") .. "  " .. DeltaText(0, f.deltaProzent, true), 0.7, 0.7, 0.7, 1, 1, 1)
			end
			if (i.kaempfeVorher or 0) < 5 or (i.kaempfeNachher or 0) < 5 then GameTooltip:AddLine("Weniger als 5 Kämpfe – noch unsicher.", 1, 0.6, 0.3, true) end
		end })
		Fill(p.list, p, 0, 22)
		p.hint = Kit.Text(p, 11, C.muted)
		p.hint:SetPoint("BOTTOMLEFT", 0, 2)
		p.hint:SetText("Maus über eine Zeile: Werte- und Fähigkeiten-Änderungen. Level und Ausrüstung kommen aus dem Addon (nach /reload).")
	end,
	refresh = function(p)
		local d = D()
		local rows = {}
		for _, w in ipairs(d.wechsel or {}) do
			local x = {}
			for k, v in pairs(w) do x[k] = v end
			x.was = "Ausrüstung " .. tostring(w.zeit or "") .. ": " .. table.concat(w.aenderungen or {}, "; ")
			rows[#rows + 1] = x
		end
		for i = #(d.levelVergleich or {}), 1, -1 do
			local l = d.levelVergleich[i]
			local x = {}
			for k, v in pairs(l) do x[k] = v end
			x.was = "Level " .. tostring(l.von) .. " → " .. tostring(l.nach)
			rows[#rows + 1] = x
		end
		p.list:SetData(rows)
	end,
}

local DEFS = {
	{ key = "uebersicht", label = "Übersicht" }, { key = "faehigkeiten", label = "Fähigkeiten" }, { key = "procs", label = "Procs" },
	{ key = "berater", label = "Berater" }, { key = "stats", label = "Items" }, { key = "bis", label = "BiS-Listen" }, { key = "buffs", label = "Buffs" }, { key = "gruppe", label = "Gruppe" }, { key = "level", label = "Level" },
	{ key = "verlauf", label = "Verlauf" }, { key = "staende", label = "Stat-Stände" }, { key = "kaempfe", label = "Kämpfe" },
}

-------------------------------------------------------------------------------
-- Fenster
-------------------------------------------------------------------------------
local function Open(key)
	current = key
	tabs:Select(key)
	for k, p in pairs(pages) do p:SetShown(k == key) end
	local p = pages[key]
	if not p then
		p = CreateFrame("Frame", nil, win.content)
		p:SetAllPoints()
		PAGE[key].build(p)
		pages[key] = p
	end
	p:Show()
	local ok, err = pcall(PAGE[key].refresh, p)
	if not ok then geterrorhandler()(err) end
	ns.db.opt.tab = key
end

local function Create()
	win = CreateFrame("Frame", "BiSAnalyticsMain", UIParent, Kit.BT)
	win:SetSize(W, H)
	win:SetFrameStrata("HIGH")
	win:SetToplevel(true)
	win:SetClampedToScreen(true)
	win:EnableMouse(true)
	win:SetMovable(true)
	win:RegisterForDrag("LeftButton")
	win:SetScript("OnDragStart", win.StartMoving)
	win:SetScript("OnDragStop", function(self)
		self:StopMovingOrSizing()
		local pt, _, rp, x, y = self:GetPoint()
		ns.db.opt.pos = { pt, rp, x, y }
	end)
	local pos = ns.db.opt.pos
	if pos then win:SetPoint(pos[1], UIParent, pos[2], pos[3], pos[4]) else win:SetPoint("CENTER") end
	Kit.Backdrop(win, C.bg, C.line)
	tinsert(UISpecialFrames, "BiSAnalyticsMain")

	local head = CreateFrame("Frame", nil, win)
	head:SetPoint("TOPLEFT", 1, -1)
	head:SetPoint("TOPRIGHT", -1, -1)
	head:SetHeight(32)
	local hb = head:CreateTexture(nil, "BACKGROUND")
	hb:SetAllPoints()
	hb:SetColorTexture(C.panel[1], C.panel[2], C.panel[3], 1)
	local icon = head:CreateTexture(nil, "ARTWORK")
	icon:SetSize(18, 18)
	icon:SetPoint("LEFT", 10, 0)
	icon:SetTexture("Interface\\Icons\\Ability_Druid_Rake")
	icon:SetTexCoord(0.08, 0.92, 0.08, 0.92)
	local title = Kit.Text(head, 14, C.gold)
	title:SetPoint("LEFT", icon, "RIGHT", 8, 0)
	title:SetText("BiS Analytics")
	win.src = Kit.Text(head, 11, C.muted)
	win.src:SetPoint("LEFT", title, "RIGHT", 12, 0)
	local close = Kit.Button(head, "×", 22, function() win:Hide() end)
	close:SetPoint("RIGHT", -6, 0)
	local hl = Kit.Line(win)
	hl:SetPoint("TOPLEFT", head, "BOTTOMLEFT")
	hl:SetPoint("TOPRIGHT", head, "BOTTOMRIGHT")

	tabs = Kit.Tabs(win, DEFS, function(k) Open(k) end)
	tabs:SetPoint("TOPLEFT", head, "BOTTOMLEFT", 14, -6)
	tabs:SetPoint("RIGHT", win, "RIGHT", -14, 0)
	local tl = Kit.Line(win)
	tl:SetPoint("TOPLEFT", tabs, "BOTTOMLEFT", -14, -2)
	tl:SetPoint("RIGHT", win, "RIGHT", -1, 0)

	win.content = CreateFrame("Frame", nil, win)
	win.content:SetPoint("TOPLEFT", tabs, "BOTTOMLEFT", 0, -12)
	win.content:SetPoint("BOTTOMRIGHT", -14, 30)

	win.foot = Kit.Text(win, 11, C.muted)
	win.foot:SetPoint("BOTTOMLEFT", 14, 10)
	win.foot:SetPoint("BOTTOMRIGHT", -14, 10)
	win.foot:SetJustifyH("LEFT")
	win:SetScript("OnShow", function() UI.Refresh(true) end)
end

local queued = false
local function DoRefresh()
	queued = false
	if not (win and win:IsShown() and current and pages[current]) then return end
	local d = D()
	win.src:SetText(d.quelle == "tool" and "Quelle: Kampflog (BiS-Analytics.exe)" or "Quelle: nur Spiel-Daten")
	win.foot:SetText(string.format("Stat-Stand: %s   ·   Kampflog: %s   ·   /bisa status",
		tostring(ns.currentStand or "–"), ns.IsLogging and (ns.IsLogging() and "an" or "aus") or "?"))
	local ok, err = pcall(PAGE[current].refresh, pages[current])
	if not ok then geterrorhandler()(err) end
end

-- Fortschritt der Item-Suche: höchstens dreimal je Sekunde neu zeichnen
local lastProgress = 0
function UI.Progress()
	if current ~= "stats" and current ~= "bis" then return end
	local t = GetTime()
	if t - lastProgress < 0.33 then return end
	lastProgress = t
	DoRefresh()
end

function UI.Refresh(now)
	if now then DoRefresh() return end
	if queued then return end
	queued = true
	C_Timer.After(0.5, DoRefresh)
end

function UI.Toggle()
	if not win then
		Create()
		win:Show()
		Open(PAGE[ns.db.opt.tab] and ns.db.opt.tab or "uebersicht")
		return
	end
	if win:IsShown() then win:Hide() else win:Show() end
end
