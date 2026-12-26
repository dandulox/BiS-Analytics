-- BiS Analytics: Seiten „Items“ (eigene Upgrades je Skillung) und „BiS-Listen“ (jede Klasse, Skillung, Stufe).
local _, ns = ...
local Kit, C, S, I = ns.Kit, ns.C, ns.Specs, ns.Items
local PAGE = ns.UI.PAGE

local SRC_COL = { Quest = C.gold, Hergestellt = C.good, Drop = C.muted, Token = C.blue, ["Händler"] = C.blue }

local function PrioList(p)
	return Kit.List(p, {
		{ key = "stat", label = "Wert (wichtigster oben)", sort = false, text = function(i) return i.stat end },
		{ key = "wert", label = "je Punkt", width = 60, align = "RIGHT", sort = false, text = function(i) return ns.Dec(i.wert, 2) end },
	}, {})
end

local Both
local function Link(i) return i.id and (select(2, I.ItemInfo(i.id)) or ("item:" .. i.id)) end

local function ItemTip(i)
	local link = i.id and select(2, I.ItemInfo(i.id))
	if link then GameTooltip:SetHyperlink(link) else GameTooltip:AddLine(i.name or "", C.gold[1], C.gold[2], C.gold[3]) end
	GameTooltip:AddLine(" ")
	local art, text, ort, ql = I.Where(i)
	GameTooltip:AddLine((art or "") .. (text and (": " .. text) or ""), 1, 1, 1, true)
	if ort then GameTooltip:AddDoubleLine("Gebiet", ort, 0.7, 0.7, 0.7, 1, 1, 1) end
	if ql then GameTooltip:AddDoubleLine("Quest-Level", tostring(ql), 0.7, 0.7, 0.7, 1, 1, 1) end
	if i.hinweis then GameTooltip:AddLine(i.hinweis, 1, 0.8, 0.3, true) end
	if i.zweit then
		local z = i.zweit
		local a2, t2, o2 = I.Where(z)
		GameTooltip:AddLine(" ")
		GameTooltip:AddDoubleLine("Dazu in die Schildhand", z.name or "", 0.7, 0.7, 0.7, C.gold[1], C.gold[2], C.gold[3])
		GameTooltip:AddLine((a2 or "") .. (t2 and (": " .. t2) or "") .. (o2 and (" – " .. o2) or ""), 1, 1, 1, true)
	end
	if i.ersatz then GameTooltip:AddLine("Werte aus Polestar – der Spielclient hat keine geliefert.", 1, 0.8, 0.3, true) end
end

local function WhereText(i)
	local art, text, ort = I.Where(i)
	local q = SRC_COL[art] or C.text
	local s = (art or "") .. (ort and (" – " .. ort) or text and (" – " .. text) or "")
	if i.zweit then
		local a2, t2, o2 = I.Where(i.zweit)
		s = s .. " + " .. (o2 or t2 or a2 or "")
	end
	return s, q[1], q[2], q[3]
end

local function Top(p, h)
	local t = Kit.Text(p, 12)
	t:SetPoint("TOPLEFT", 0, -28)
	t:SetPoint("TOPRIGHT", 0, -28)
	t:SetHeight(h)
	t:SetJustifyH("LEFT")
	t:SetJustifyV("TOP")
	t:SetWordWrap(true)
	return t
end

-- Name; bei Waffen-Paaren beide Teile
function Both(i) return (i.name or ("Item " .. tostring(i.id))) .. (i.zweit and (" + " .. (i.zweit.name or "?")) or "") end

local function WeightsText(own, n)
	if own then return "|cff4cd964Gewichte aus deinen Kämpfen" .. (n and (" (" .. n .. ")") or "") .. "|r" end
	return "|cff8a94adRichtwerte – mit dem Windows-Tool und passenden Kämpfen werden daraus deine eigenen|r"
end

local function ProgressText()
	local s = I.SearchState()
	return s and ("|cffffd67a" .. s .. "|r") or nil
end

-------------------------------------------------------------------------------
-- Items: Upgrades für den eigenen Charakter
-------------------------------------------------------------------------------
PAGE.stats = {
	build = function(p)
		p.dd = Kit.Dropdown(p, 260, function()
			local key, src = S.Current()
			local class = S.Class()
			local cur = S.Get(class, key)
			local auto = not ns.Char().spezWahl
			local o = { { key = "auto", label = "Automatisch" .. (auto and cur and (": " .. cur.name .. " (" .. src .. ")") or "") } }
			for _, s in ipairs(S.LIST[class] or {}) do o[#o + 1] = { key = s.key, label = s.name } end
			return o
		end, function(k)
			S.Choose(k)
			ns.UI.Refresh(true)
		end)
		p.dd:SetPoint("TOPLEFT")
		p.find = Kit.Button(p, "Items suchen", 110, function() I.Search() ns.UI.Refresh(true) end)
		p.find:SetPoint("TOPRIGHT")
		p.tips = Top(p, 48)
		p.prio = PrioList(p)
		p.prio:SetPoint("TOPLEFT", p.tips, "BOTTOMLEFT", 0, -6)
		p.prio:SetPoint("BOTTOMLEFT")
		p.prio:SetWidth(220)
		p.list = Kit.List(p, {
			{ key = "name", label = "Bessere Items", text = function(i) return (i.platz or "") .. ": " .. Both(i) end },
			{ key = "zeig", label = "Plus", width = 50, align = "RIGHT", desc = true, text = function(i) return "+" .. ns.Dec(i.zeig, 1), C.good[1], C.good[2], C.good[3] end },
			{ key = "stufe", label = "ab", width = 28, align = "RIGHT", text = function(i) return i.stufe and i.stufe > 0 and tostring(i.stufe) or "" end },
			{ key = "quelle", label = "Wo", width = 210, sort = false, text = WhereText },
		}, { icon = function(i) return i.id and I.Icon(i.id) end, link = Link, tooltip = function(i)
			ItemTip(i)
			GameTooltip:AddLine(" ")
			for _, s in ipairs(S.LIST[S.Class()] or {}) do
				local x = type(i.spez) == "table" and i.spez[s.key]
				if x then
					local g = x > 0
					GameTooltip:AddDoubleLine(s.name, (g and "+" or "") .. ns.Dec(x, 2) .. " " .. S.UNIT[s.rolle], 0.7, 0.7, 0.7, g and 0.3 or 1, g and 1 or 0.4, 0.4)
				end
			end
			GameTooltip:AddLine("Verglichen mit den Grundwerten deines Teils (ohne Verzauberung/Wetzstein). Zweihandwaffen zählen gegen Waffenhand und Schildhand zusammen.", 0.6, 0.6, 0.6, true)
			if i.neuVerzaubern then GameTooltip:AddLine("Dein jetziges Teil ist verzaubert – das neue danach wieder verzaubern.", 1, 0.8, 0.3, true) end
		end })
		p.list:SetPoint("TOPLEFT", p.prio, "TOPRIGHT", 16, 0)
		p.list:SetPoint("BOTTOMRIGHT")
	end,
	refresh = function(p)
		p.dd:SetValue(ns.Char().spezWahl or "auto")
		local class, key = S.Class(), S.Current()
		local spec = S.Get(class, key)
		if not spec then return end
		local w, own, n = S.Weights(class, key)
		local list, su = I.Merged(key)
		p.prio:SetData(S.Order(w))
		p.list:SetData(list)
		local line = ProgressText()
			or su and ("Letzte Suche: Level %s, %s Items bewertet.%s"):format(tostring(su.level), ns.Num(su.geprueft),
				su.uebergang and " |cffffd67aNoch aus der alten Suche, die neue startet gleich.|r" or su.skillungen and "" or " |cffff6b6bAlte Suche – bitte neu suchen.|r")
			or "Noch keine Suche – Knopf rechts. Offene Berufsfenster bewerten Herstellbares."
		p.tips:SetText(("|cffffd67a%s|r, Plus in %s · %s\n%s\n|cff8a94adSetboni mit festen Werten zählen gegen dein Angelegtes mit. Nicht bewertet: Benutzen- und Zufallseffekte. Nur Beute der aktuellen Phase.|r"):format(
			spec.name, S.UNIT_LONG[spec.rolle], WeightsText(own, n), line))
	end,
}

-------------------------------------------------------------------------------
-- BiS-Listen
-------------------------------------------------------------------------------
local bc, bs, bl

PAGE.bis = {
	build = function(p)
		bc = bc or S.Class()
		bs = bs or S.Current()
		bl = bl or math.max(1, math.min(60, ns.N(UnitLevel("player")) or 60))
		p.cd = Kit.Dropdown(p, 140, function()
			local o = {}
			for _, c in ipairs(S.CLASSES) do
				local col = RAID_CLASS_COLORS and RAID_CLASS_COLORS[c]
				o[#o + 1] = { key = c, label = S.CLASS_NAME[c], color = col and { col.r, col.g, col.b } or nil }
			end
			return o
		end, function(k)
			bc, bs = k, S.LIST[k][1].key
			ns.UI.Refresh(true)
		end)
		p.cd:SetPoint("TOPLEFT")
		p.sd = Kit.Dropdown(p, 180, function()
			local o = {}
			for _, s in ipairs(S.LIST[bc]) do o[#o + 1] = { key = s.key, label = s.name } end
			return o
		end, function(k) bs = k ns.UI.Refresh(true) end)
		p.sd:SetPoint("LEFT", p.cd, "RIGHT", 8, 0)
		p.ld = Kit.Dropdown(p, 100, function()
			local o, seen = {}, {}
			local my = ns.N(UnitLevel("player")) or 60
			for _, l in ipairs({ my, 60, 55, 50, 45, 40, 35, 30, 25, 20, 15, 10 }) do
				if l <= 60 and not seen[l] then seen[l] = true o[#o + 1] = { key = l, label = "Stufe " .. l } end
			end
			return o
		end, function(k) bl = k ns.UI.Refresh(true) end)
		p.ld:SetPoint("LEFT", p.sd, "RIGHT", 8, 0)
		p.go = Kit.Button(p, "Liste erstellen", 120, function()
			I.Bis(bc, bs, bl)
			ns.UI.Refresh(true)
		end)
		p.go:SetPoint("LEFT", p.ld, "RIGHT", 8, 0)
		p.tips = Top(p, 34)
		p.prio = PrioList(p)
		p.prio:SetPoint("TOPLEFT", p.tips, "BOTTOMLEFT", 0, -6)
		p.prio:SetPoint("BOTTOMLEFT")
		p.prio:SetWidth(220)
		p.list = Kit.List(p, {
			{ key = "platz", label = "Platz", width = 90, sort = false, text = function(i)
				if i.rang == 1 then return i.platz, C.gold[1], C.gold[2], C.gold[3] end
				return ""
			end },
			{ key = "rang", label = "#", width = 18, align = "RIGHT", sort = false, text = function(i) return tostring(i.rang) end },
			{ key = "name", label = "Item", sort = false, text = function(i)
				local q = ITEM_QUALITY_COLORS and ITEM_QUALITY_COLORS[i.qualitaet or 1]
				if q then return Both(i), q.r, q.g, q.b end
				return Both(i)
			end },
			{ key = "wert", label = "Wertung", width = 56, align = "RIGHT", sort = false, text = function(i) return ns.Dec(i.wert, 1) end },
			{ key = "quelle", label = "Wo", width = 200, sort = false, text = WhereText },
		}, { icon = function(i) return I.Icon(i.id) end, link = Link, tooltip = ItemTip })
		p.list:SetPoint("TOPLEFT", p.prio, "TOPRIGHT", 16, 0)
		p.list:SetPoint("BOTTOMRIGHT")
	end,
	refresh = function(p)
		p.cd:SetValue(bc)
		p.sd:SetValue(bs)
		p.ld:SetValue(bl)
		local spec = S.Get(bc, bs)
		local w, own, n = S.Weights(bc, bs, bl)
		p.prio:SetData(S.Order(w))
		local r = I.BisList(bc, bs, bl)
		p.list:SetData(r and r.liste or {})
		local line = ProgressText()
		if not line then
			if r then
				line = ("%s Items bewertet"):format(ns.Num(r.diag.bewertet))
				if r.diag.ohneQuelle > 0 then line = line .. (", %d gute ohne bekannten Fundort ausgeblendet"):format(r.diag.ohneQuelle) end
				if r.diag.ohneDaten > 0 then line = line .. (", %d ohne Daten"):format(r.diag.ohneDaten) end
				if (r.diag.spaeter or 0) > 0 then line = line .. (", %d aus späteren Phasen ausgelassen"):format(r.diag.spaeter) end
				line = line .. ". Reihenfolge je Einzelteil; die beste Kombination mit Setboni zeigt das Windows-Tool. Benutzen-Effekte zählen nicht mit."
			else
				line = "„Liste erstellen“ drücken. Der erste Lauf je Sitzung dauert länger, weil alle Items eingelesen werden."
			end
		end
		p.tips:SetText(("Wertung in %s · %s\n%s"):format(S.UNIT_LONG[spec.rolle], WeightsText(own, n), line))
	end,
}

-------------------------------------------------------------------------------
-- Item-Tooltips im Spiel: Unterschied zum angelegten Teil (aus/an: /bisa tooltip)
-------------------------------------------------------------------------------
local function DiffText(diff)
	local t = {}
	for i = 1, math.min(8, #diff) do
		local d = diff[i]
		local n = d.key == "dps" and "Waffen-DPS" or S.LABEL[d.key] or d.key
		local pct
		n, pct = n:gsub(" %(1 %%%)$", "")
		t[#t + 1] = (d.wert > 0 and "|cff4cd964+" or "|cffff6b6b−") .. ns.Dec(math.abs(d.wert), d.wert % 1 == 0 and 0 or 1) .. (pct > 0 and " %" or "") .. "|r " .. n
	end
	return table.concat(t, ", ")
end

local function AddCompare(tt)
	if not ns.db or ns.db.opt.tooltip == false or not tt.GetItem then return end
	local _, link = tt:GetItem()
	if type(link) ~= "string" or ns.Secret(link) then return end
	-- derselbe Aufbau meldet sich manchmal zweimal
	if tt.__bisaLink == link then return end
	local list = I.Compare(link)
	if not list then return end
	local all = IsShiftKeyDown and IsShiftKeyDown()
	local shown
	for _, r in ipairs(list) do
		if r.aktuell or all then
			if not shown then
				shown = true
				tt:AddLine(" ")
				tt:AddLine("BiS Analytics", C.gold[1], C.gold[2], C.gold[3])
			end
			if r.grund then
				tt:AddDoubleLine(r.name, "?", 1, 1, 1, 0.7, 0.7, 0.7)
				tt:AddLine(r.grund, 0.6, 0.6, 0.6, true)
			else
				local g = r.plus > 0.05 and C.good or r.plus < -0.05 and C.bad or C.muted
				tt:AddDoubleLine(r.name, (r.plus > 0 and "+" or r.plus < 0 and "−" or "±") .. ns.Dec(math.abs(r.plus), 1) .. " " .. r.einheit, 1, 1, 1, g[1], g[2], g[3])
				if r.aktuell then
					tt:AddLine("gegen " .. (#r.gegen > 0 and table.concat(r.gegen, " + ") or "leeren Platz") .. (r.mit and (", zusammen mit " .. r.mit) or ""), 0.6, 0.6, 0.6, true)
					if #r.diff > 0 then tt:AddLine(DiffText(r.diff), 1, 1, 1, true) end
					for i = 1, math.min(5, #(r.satz or {})) do
						local x = r.satz[i]
						local g = x.neu and C.good or C.bad
						tt:AddLine(("%s Setbonus (%d): %s%s"):format(x.neu and "Neuer" or "Verlorener", x.n, x.text, x.werte and "" or " |cff8a94ad(ohne Zahl)|r"), g[1], g[2], g[3], true)
					end
				end
			end
		end
	end
	if shown then
		tt.__bisaLink = link
		if not all and #list > 1 then tt:AddLine("Shift: alle Skillungen", 0.5, 0.5, 0.5) end
		tt:Show()
	end
end

local function HookTip(tt)
	if not tt or not tt.HookScript then return end
	tt:HookScript("OnTooltipCleared", function(self) self.__bisaLink = nil end)
	return true
end
local TIPS = {}
for _, tt in pairs({ GameTooltip, ItemRefTooltip }) do if HookTip(tt) then TIPS[tt] = true end end
local function OnTip(tt)
	if not TIPS[tt] then return end
	local ok, err = pcall(AddCompare, tt)
	if not ok then geterrorhandler()(err) end
end
ns.UI.OnTip = OnTip
if TooltipDataProcessor and TooltipDataProcessor.AddTooltipPostCall and Enum and Enum.TooltipDataType and Enum.TooltipDataType.Item then
	TooltipDataProcessor.AddTooltipPostCall(Enum.TooltipDataType.Item, OnTip)
else
	for tt in pairs(TIPS) do
		if tt.HasScript and tt:HasScript("OnTooltipSetItem") then tt:HookScript("OnTooltipSetItem", OnTip) end
	end
end
