local _, ns = ...

-- Kopie des UI-Kits aus "Was letzte Preis?" (UI/Kit.lua, Stand 2.10.0), angepasst für „BiS Analytics“:
-- keine Übersetzungstabelle, Graph mit eigener Zahlen-/Achsenformatierung, eigener Menü-Name.

-------------------------------------------------------------------------------
-- Das UI-Kit: flache, dunkle Bausteine für alle Fenster und Seiten. Module bauen ihre Seiten nur hieraus,
-- damit alles gleich aussieht und sich an einer Stelle ändern lässt.
--   Kit.Backdrop(f, bg, border)  Kit.Text(parent, size, color)  Kit.Button(parent, text, w, onClick)
--   Kit.Toggle(parent, label, get, set)  Kit.Slider(parent, label, min, max, step, get, set)  Kit.Search(parent, onChange)
--   Kit.Scroll(parent)  Kit.List(parent, columns, opts)  Kit.StatGrid(parent, n, columns)  Kit.Graph(parent)
--   Kit.Bars(parent, rows)  Kit.Tiles(parent, n)  Kit.Header(parent, text)
-------------------------------------------------------------------------------
local Kit = {}
ns.Kit = Kit
local C, FONT, WHITE = ns.C, ns.FONT, ns.WHITE
local BT = BackdropTemplateMixin and "BackdropTemplate" or nil
Kit.BT = BT

function Kit.Backdrop(f, bg, border, alpha)
	if not f.SetBackdrop then Mixin(f, BackdropTemplateMixin) end
	f:SetBackdrop({ bgFile = WHITE, edgeFile = WHITE, edgeSize = 1 })
	bg = bg or C.bg
	border = border or C.line
	f:SetBackdropColor(bg[1], bg[2], bg[3], alpha or 0.96)
	f:SetBackdropBorderColor(border[1], border[2], border[3], 1)
end

function Kit.Text(parent, size, color, layer)
	local t = parent:CreateFontString(nil, layer or "OVERLAY")
	t:SetFont(FONT, size or 12, "")
	color = color or C.text
	t:SetTextColor(color[1], color[2], color[3])
	t:SetShadowOffset(1, -1)
	t:SetShadowColor(0, 0, 0, 0.8)
	t:SetWordWrap(false)
	return t
end

function Kit.Header(parent, text)
	local t = Kit.Text(parent, 13, C.gold)
	t:SetText(text)
	return t
end

function Kit.Line(parent, color)
	local l = parent:CreateTexture(nil, "ARTWORK")
	l:SetTexture(WHITE)
	color = color or C.line
	l:SetVertexColor(color[1], color[2], color[3], 1)
	l:SetHeight(1)
	return l
end

-------------------------------------------------------------------------------
-- Knöpfe und Eingaben
-------------------------------------------------------------------------------
function Kit.Button(parent, text, w, onClick)
	local b = CreateFrame("Button", nil, parent, BT)
	b:SetSize(w or 80, 20)
	Kit.Backdrop(b, C.panel, C.line, 1)
	b.t = Kit.Text(b, 11)
	b.t:SetPoint("CENTER")
	b.t:SetText(text or "")
	b:SetScript("OnEnter", function(self)
		self:SetBackdropBorderColor(C.gold[1], C.gold[2], C.gold[3], 1)
		if self.tip then
			GameTooltip:SetOwner(self, "ANCHOR_TOP")
			GameTooltip:AddLine(self.tip, 1, 1, 1, true)
			GameTooltip:Show()
		end
	end)
	b:SetScript("OnLeave", function(self)
		self:SetBackdropBorderColor(C.line[1], C.line[2], C.line[3], 1)
		GameTooltip:Hide()
	end)
	if onClick then b:SetScript("OnClick", onClick) end
	function b:SetLabel(s) self.t:SetText(s) end
	b:SetScript("OnDisable", function(self) self.t:SetTextColor(C.muted[1], C.muted[2], C.muted[3]) end)
	b:SetScript("OnEnable", function(self) self.t:SetTextColor(C.text[1], C.text[2], C.text[3]) end)
	return b
end

function Kit.Toggle(parent, label, get, set)
	local b = CreateFrame("Button", nil, parent)
	b:SetSize(260, 20)
	local box = CreateFrame("Frame", nil, b, BT)
	box:SetSize(14, 14)
	box:SetPoint("LEFT")
	Kit.Backdrop(box, C.panel, C.line, 1)
	local mark = box:CreateTexture(nil, "OVERLAY")
	mark:SetTexture(WHITE)
	mark:SetPoint("TOPLEFT", 3, -3)
	mark:SetPoint("BOTTOMRIGHT", -3, 3)
	mark:SetVertexColor(C.gold[1], C.gold[2], C.gold[3], 1)
	b.t = Kit.Text(b, 12)
	b.t:SetPoint("LEFT", box, "RIGHT", 8, 0)
	b.t:SetText(label)
	function b:Update() mark:SetShown(get() and true or false) end
	b:SetScript("OnClick", function(self)
		set(not get())
		self:Update()
	end)
	b:SetScript("OnEnter", function() box:SetBackdropBorderColor(C.gold[1], C.gold[2], C.gold[3], 1) end)
	b:SetScript("OnLeave", function() box:SetBackdropBorderColor(C.line[1], C.line[2], C.line[3], 1) end)
	b:Update()
	return b
end

function Kit.Slider(parent, label, min, max, step, get, set)
	local f = CreateFrame("Frame", nil, parent)
	f:SetSize(260, 34)
	f.t = Kit.Text(f, 12)
	f.t:SetPoint("TOPLEFT")
	f.v = Kit.Text(f, 12, C.gold)
	f.v:SetPoint("TOPRIGHT")
	local s = CreateFrame("Slider", nil, f, BT)
	s:SetPoint("BOTTOMLEFT", 0, 2)
	s:SetPoint("BOTTOMRIGHT", 0, 2)
	s:SetHeight(10)
	s:SetOrientation("HORIZONTAL")
	Kit.Backdrop(s, C.panel, C.line, 1)
	s:SetThumbTexture(WHITE)
	local th = s:GetThumbTexture()
	th:SetSize(8, 12)
	th:SetVertexColor(C.gold[1], C.gold[2], C.gold[3], 1)
	s:SetMinMaxValues(min, max)
	s:SetValueStep(step)
	if s.SetObeyStepOnDrag then s:SetObeyStepOnDrag(true) end
	f.t:SetText(label)
	local function Show(v) f.v:SetText(step < 1 and ("%.2f"):format(v) or tostring(math.floor(v + 0.5))) end
	function f:Update()
		local v = get() or min
		s:SetValue(v)
		Show(v)
	end
	s:SetScript("OnValueChanged", function(_, v, user)
		Show(v)
		if user ~= false then set(v) end
	end)
	f:Update()
	return f
end

function Kit.Search(parent, onChange, w)
	local e = CreateFrame("EditBox", nil, parent, BT)
	e:SetSize(w or 180, 20)
	Kit.Backdrop(e, C.panel, C.line, 1)
	e:SetFont(FONT, 12, "")
	e:SetTextColor(C.text[1], C.text[2], C.text[3])
	e:SetTextInsets(6, 6, 0, 0)
	e:SetAutoFocus(false)
	local ph = Kit.Text(e, 12, C.muted)
	ph:SetPoint("LEFT", 6, 0)
	ph:SetText("Suchen …")
	e:SetScript("OnTextChanged", function(self)
		ph:SetShown(self:GetText() == "")
		if onChange then onChange(self:GetText()) end
	end)
	e:SetScript("OnEscapePressed", function(self) self:ClearFocus() end)
	e:SetScript("OnEnterPressed", function(self) self:ClearFocus() end)
	e:SetScript("OnEditFocusGained", function(self) self:SetBackdropBorderColor(C.gold[1], C.gold[2], C.gold[3], 1) end)
	e:SetScript("OnEditFocusLost", function(self) self:SetBackdropBorderColor(C.line[1], C.line[2], C.line[3], 1) end)
	return e
end

-------------------------------------------------------------------------------
-- Ein schlanker Scrollbalken (für Kit.List und Kit.Scroll)
-------------------------------------------------------------------------------
local function ScrollBar(parent, onChange)
	local s = CreateFrame("Slider", nil, parent)
	s:SetWidth(6)
	s:SetOrientation("VERTICAL")
	s:SetMinMaxValues(0, 0)
	s:SetValueStep(1)
	if s.SetObeyStepOnDrag then s:SetObeyStepOnDrag(true) end
	local track = s:CreateTexture(nil, "BACKGROUND")
	track:SetAllPoints()
	track:SetColorTexture(0, 0, 0, 0.35)
	s:SetThumbTexture(WHITE)
	local th = s:GetThumbTexture()
	th:SetSize(6, 30)
	th:SetVertexColor(C.muted[1], C.muted[2], C.muted[3], 0.8)
	s:SetScript("OnValueChanged", function(_, v) onChange(math.floor(v + 0.5)) end)
	return s
end

-- Eine Fläche, die mit dem Mausrad scrollt: f.content ist das Kind, in das man baut (Höhe selbst setzen).
function Kit.Scroll(parent)
	local f = CreateFrame("ScrollFrame", nil, parent)
	local content = CreateFrame("Frame", nil, f)
	content:SetSize(10, 10)
	f:SetScrollChild(content)
	f.content = content
	local bar = ScrollBar(f, function(v) f:SetVerticalScroll(v) end)
	bar:SetPoint("TOPRIGHT", 0, 0)
	bar:SetPoint("BOTTOMRIGHT", 0, 0)
	local function Range()
		local max = math.max(0, content:GetHeight() - f:GetHeight())
		bar:SetMinMaxValues(0, max)
		bar:SetShown(max > 0)
		return max
	end
	f:SetScript("OnSizeChanged", function(self, w)
		content:SetWidth(math.max(10, w - 10))
		Range()
	end)
	f:EnableMouseWheel(true)
	f:SetScript("OnMouseWheel", function(self, d)
		local max = Range()
		bar:SetValue(math.max(0, math.min(max, self:GetVerticalScroll() - d * 40)))
	end)
	function f:Update() Range() end
	return f
end

-------------------------------------------------------------------------------
-- Die Liste: virtuell (nur die sichtbaren Zeilen gibt es als Frames), Spaltenköpfe mit Sortierung.
--   columns = { { key, label, width (oder nil = Rest), align = "LEFT"|"RIGHT", sort = fn(a,b) oder false,
--                 text = fn(item) -> Text [, r, g, b] } }
--   opts = { rowHeight, icon = fn(item) -> Textur, onClick = fn(item, button), tooltip = fn(item, owner),
--            link = fn(item) -> Link (Shift-Klick), selected = fn(item) -> bool, sortKey, sortDesc }
--   list:SetData(items)  list:Refresh()  list:Count()
-------------------------------------------------------------------------------
function Kit.List(parent, columns, opts)
	opts = opts or {}
	local RH = opts.rowHeight or 18
	local list = CreateFrame("Frame", nil, parent)
	local items, view = {}, {}
	local offset = 0
	local rows = {}
	local sortKey, sortDesc = opts.sortKey, opts.sortDesc
	list.columns = columns

	local head = CreateFrame("Frame", nil, list)
	head:SetPoint("TOPLEFT")
	head:SetPoint("TOPRIGHT", -8, 0)
	head:SetHeight(20)
	local hl = Kit.Line(head)
	hl:SetPoint("BOTTOMLEFT")
	hl:SetPoint("BOTTOMRIGHT")
	local body = CreateFrame("Frame", nil, list)
	body:SetPoint("TOPLEFT", head, "BOTTOMLEFT", 0, -2)
	body:SetPoint("BOTTOMRIGHT", -8, 0)
	local bar = ScrollBar(list, function(v)
		offset = v
		list:Draw()
	end)
	bar:SetPoint("TOPRIGHT", 0, -22)
	bar:SetPoint("BOTTOMRIGHT", 0, 0)

	-- Spaltenbreiten: feste Breiten, eine Spalte ohne Breite bekommt den Rest
	local function Layout(frame, cells, width)
		local fixed, flex = 0, nil
		for i, c in ipairs(columns) do
			if c.width then fixed = fixed + c.width + 6 else flex = i end
		end
		local x = opts.icon and 20 or 4
		for i, c in ipairs(columns) do
			local w = c.width or math.max(40, width - fixed - x - 6)
			local cell = cells[i]
			cell:ClearAllPoints()
			cell:SetPoint("LEFT", frame, "LEFT", x, 0)
			cell:SetWidth(w)
			cell:SetJustifyH(c.align or "LEFT")
			x = x + w + 6
		end
	end

	local heads = {}
	for i, c in ipairs(columns) do
		-- (der Text gehört zum Kopf und wird von Layout gesetzt; der Knopf hängt am Text, nicht umgekehrt)
		local b = CreateFrame("Button", nil, head)
		b:SetHeight(20)
		b.t = Kit.Text(head, 11, C.muted)
		b.t:SetText(c.label or "")
		heads[i] = b.t
		b:SetScript("OnClick", function()
			if c.sort == false then return end
			if sortKey == c.key then sortDesc = not sortDesc else sortKey, sortDesc = c.key, c.desc or false end
			list:Refresh()
		end)
		b:SetScript("OnEnter", function() b.t:SetTextColor(C.gold[1], C.gold[2], C.gold[3]) end)
		b:SetScript("OnLeave", function() list:Heads() end)
		c.button = b
	end
	function list:Heads()
		for i, c in ipairs(columns) do
			local on = c.key == sortKey
			local col = on and C.gold or C.muted
			heads[i]:SetTextColor(col[1], col[2], col[3])
			heads[i]:SetText((c.label or "") .. (on and (sortDesc and " ▼" or " ▲") or ""))
		end
	end

	local function Row(i)
		local r = rows[i]
		if r then return r end
		r = CreateFrame("Button", nil, body)
		r:SetHeight(RH)
		r:SetPoint("TOPLEFT", 0, -(i - 1) * RH)
		r:SetPoint("TOPRIGHT", 0, -(i - 1) * RH)
		r:RegisterForClicks("LeftButtonUp", "RightButtonUp")
		r.bg = r:CreateTexture(nil, "BACKGROUND")
		r.bg:SetAllPoints()
		r.bg:SetTexture(WHITE)
		r.icon = r:CreateTexture(nil, "ARTWORK")
		r.icon:SetSize(RH - 3, RH - 3)
		r.icon:SetPoint("LEFT", 2, 0)
		r.icon:SetTexCoord(0.08, 0.92, 0.08, 0.92)
		r.cells = {}
		for k in ipairs(columns) do r.cells[k] = Kit.Text(r, 12) end
		r:SetScript("OnEnter", function(self)
			self.bg:SetVertexColor(C.hover[1], C.hover[2], C.hover[3], 1)
			if self.item and opts.tooltip then
				GameTooltip:SetOwner(self, "ANCHOR_RIGHT")
				opts.tooltip(self.item, self)
				GameTooltip:Show()
			end
		end)
		r:SetScript("OnLeave", function(self)
			list:Paint(self)
			GameTooltip:Hide()
		end)
		r:SetScript("OnClick", function(self, button)
			if not self.item then return end
			if IsShiftKeyDown() and opts.link then
				local link = opts.link(self.item)
				if link and ChatEdit_InsertLink then ChatEdit_InsertLink(link) end
				return
			end
			if opts.onClick then opts.onClick(self.item, button) end
		end)
		r:EnableMouseWheel(true)
		r:SetScript("OnMouseWheel", function(_, d) bar:SetValue(offset - d * 3) end)
		rows[i] = r
		return r
	end

	function list:Paint(r)
		local sel = r.item and opts.selected and opts.selected(r.item)
		local c = sel and C.hover or (r.index and r.index % 2 == 0 and C.row or C.bg)
		r.bg:SetVertexColor(c[1], c[2], c[3], sel and 1 or 0.6)
	end

	function list:Visible() return math.max(1, math.floor(body:GetHeight() / RH)) end

	function list:Draw()
		local n = self:Visible()
		local max = math.max(0, #view - n)
		offset = math.max(0, math.min(offset, max))
		bar:SetMinMaxValues(0, max)
		bar:SetShown(max > 0)
		local w = body:GetWidth()
		Layout(head, heads, w)
		for i, c in ipairs(columns) do
			c.button:ClearAllPoints()
			c.button:SetPoint("TOPLEFT", heads[i], "TOPLEFT", 0, 4)
			c.button:SetPoint("BOTTOMRIGHT", heads[i], "BOTTOMRIGHT", 0, -4)
		end
		for i = 1, math.max(n, #rows) do
			local item = view[i + offset]
			if i <= n and item then
				local r = Row(i)
				r.item, r.index = item, i + offset
				Layout(r, r.cells, w)
				for k, c in ipairs(columns) do
					local text, cr, cg, cb = c.text(item)
					r.cells[k]:SetText(text or "")
					if cr then r.cells[k]:SetTextColor(cr, cg, cb) else r.cells[k]:SetTextColor(C.text[1], C.text[2], C.text[3]) end
				end
				if opts.icon then
					r.icon:SetTexture(opts.icon(item))
					r.icon:Show()
				else
					r.icon:Hide()
				end
				self:Paint(r)
				r:Show()
			elseif rows[i] then
				rows[i].item = nil
				rows[i]:Hide()
			end
		end
		if self.empty then self.empty:SetShown(#view == 0) end
	end

	function list:Refresh()
		wipe(view)
		for i = 1, #items do view[i] = items[i] end
		local col
		for _, c in ipairs(columns) do if c.key == sortKey then col = c end end
		if col and col.sort ~= false then
			local f = col.sort or function(a, b)
				local x, y = a[col.key], b[col.key]
				-- (Text-Schlüssel liefern die Seiten schon klein geschrieben: hier keine neuen Zeichenketten erzeugen)
				local tx, ty = type(x), type(y)
				if tx == "string" and ty == "string" then return x < y end
				if tx == "string" or ty == "string" then return tostring(x or "") < tostring(y or "") end
				return (x or 0) < (y or 0)
			end
			table.sort(view, function(a, b)
				if sortDesc then return f(b, a) end
				return f(a, b)
			end)
		end
		self:Heads()
		self:Draw()
	end

	function list:SetData(t)
		items = t or {}
		self:Refresh()
	end
	function list:Count() return #view end
	function list:Sort() return sortKey, sortDesc end

	list.empty = Kit.Text(body, 12, C.muted)
	list.empty:SetPoint("TOP", 0, -20)
	list.empty:SetText("Nichts gefunden.")
	list.empty:Hide()

	body:SetScript("OnSizeChanged", function() list:Draw() end)
	body:EnableMouseWheel(true)
	body:SetScript("OnMouseWheel", function(_, d) bar:SetValue(offset - d * 3) end)
	return list
end

-------------------------------------------------------------------------------
-- Statistik-Raster: Label klein grau, Wert darunter
-------------------------------------------------------------------------------
function Kit.StatGrid(parent, n, cols, cellH)
	local g = CreateFrame("Frame", nil, parent)
	cols, cellH = cols or 2, cellH or 32
	g.cells = {}
	for i = 1, n do
		local c = {}
		c.label = Kit.Text(g, 11, C.muted)
		c.value = Kit.Text(g, 13)
		g.cells[i] = c
	end
	function g:Layout()
		local w = self:GetWidth() / cols
		for i, c in ipairs(self.cells) do
			local col, line = (i - 1) % cols, math.floor((i - 1) / cols)
			c.label:ClearAllPoints()
			c.label:SetPoint("TOPLEFT", col * w, -line * cellH)
			c.label:SetWidth(w - 8)
			c.label:SetJustifyH("LEFT")
			c.value:ClearAllPoints()
			c.value:SetPoint("TOPLEFT", c.label, "BOTTOMLEFT", 0, -2)
			c.value:SetWidth(w - 8)
			c.value:SetJustifyH("LEFT")
		end
	end
	g:SetScript("OnSizeChanged", g.Layout)
	g:SetHeight(math.ceil(n / cols) * cellH)
	function g:Clear()
		for _, c in ipairs(self.cells) do c.label:SetText(""); c.value:SetText("") end
		self.i = 0
	end
	-- der nächste Eintrag
	function g:Add(label, value, color)
		self.i = (self.i or 0) + 1
		local c = self.cells[self.i]
		if not c then return end
		c.label:SetText(label)
		c.value:SetText(value or "–")
		color = color or C.text
		c.value:SetTextColor(color[1], color[2], color[3])
	end
	return g
end

-------------------------------------------------------------------------------
-- Kacheln (Übersicht): große Zahl, kleine Beschriftung
-------------------------------------------------------------------------------
function Kit.Tiles(parent, n, perRow)
	local t = CreateFrame("Frame", nil, parent)
	perRow = perRow or 4
	t.tiles = {}
	for i = 1, n do
		local f = CreateFrame("Button", nil, t, BT)
		Kit.Backdrop(f, C.panel, C.line, 1)
		f.v = Kit.Text(f, 16)
		f.v:SetPoint("TOPLEFT", 10, -10)
		f.v:SetPoint("RIGHT", -8, 0)
		f.v:SetJustifyH("LEFT")
		f.k = Kit.Text(f, 11, C.muted)
		f.k:SetPoint("BOTTOMLEFT", 10, 8)
		t.tiles[i] = f
	end
	function t:Layout()
		local gap = 8
		local w = (self:GetWidth() - gap * (perRow - 1)) / perRow
		for i, f in ipairs(self.tiles) do
			local col, line = (i - 1) % perRow, math.floor((i - 1) / perRow)
			f:ClearAllPoints()
			f:SetPoint("TOPLEFT", col * (w + gap), -line * 62)
			f:SetSize(w, 54)
			-- (feste Breite: lange Texte werden gekürzt statt in die Nachbar-Kachel zu laufen)
			f.v:SetWidth(math.max(10, w - 18))
			f.k:SetWidth(math.max(10, w - 18))
			f.k:SetJustifyH("LEFT")
		end
	end
	t:SetScript("OnSizeChanged", t.Layout)
	t:SetHeight(math.ceil(n / perRow) * 62)
	function t:Set(i, value, label, onClick)
		local f = self.tiles[i]
		if not f then return end
		f.v:SetText(value or "–")
		f.k:SetText(label or "")
		f:SetScript("OnClick", onClick)
	end
	return t
end

-------------------------------------------------------------------------------
-- Balken: { label, value, color, text }
-------------------------------------------------------------------------------
function Kit.Bars(parent, maxRows, labelW)
	local b = CreateFrame("Frame", nil, parent)
	labelW = labelW or 110
	b.rows = {}
	for i = 1, maxRows do
		local r = {}
		r.label = Kit.Text(b, 11)
		r.track = b:CreateTexture(nil, "BACKGROUND")
		r.track:SetColorTexture(C.panel[1], C.panel[2], C.panel[3], 1)
		r.fill = b:CreateTexture(nil, "ARTWORK")
		r.fill:SetTexture(WHITE)
		r.text = Kit.Text(b, 11, C.muted)
		r.text:SetJustifyH("RIGHT")
		b.rows[i] = r
	end
	b:SetHeight(maxRows * 16)
	function b:Set(entries)
		local w = self:GetWidth()
		local mx = 0
		for _, e in ipairs(entries) do mx = math.max(mx, math.abs(e.value or 0)) end
		if mx == 0 then mx = 1 end
		for i, r in ipairs(self.rows) do
			local e = entries[i]
			local y = -(i - 1) * 16
			if e then
				r.label:ClearAllPoints()
				r.label:SetPoint("TOPLEFT", 0, y)
				r.label:SetWidth(labelW - 4)
				r.label:SetJustifyH("LEFT")
				r.label:SetText(e.label)
				local bw = math.max(10, w - labelW - 90)
				r.track:ClearAllPoints()
				r.track:SetPoint("TOPLEFT", labelW, y - 2)
				r.track:SetSize(bw, 11)
				r.fill:ClearAllPoints()
				r.fill:SetPoint("TOPLEFT", labelW, y - 2)
				r.fill:SetSize(math.max(1, bw * math.abs(e.value or 0) / mx), 11)
				local c = e.color or C.gold
				r.fill:SetVertexColor(c[1], c[2], c[3], 1)
				r.text:ClearAllPoints()
				r.text:SetPoint("TOPRIGHT", 0, y)
				r.text:SetWidth(86)
				r.text:SetText(e.text or "")
				r.label:Show(); r.track:Show(); r.fill:Show(); r.text:Show()
			else
				r.label:Hide(); r.track:Hide(); r.fill:Hide(); r.text:Hide()
			end
		end
	end
	return b
end

-------------------------------------------------------------------------------
-- Der Preis-Graph: Marktpreis (gold) und günstigstes Angebot (grün) über die Zeit
--   g:Draw(h)  h = { { Markt, Zeit, Günstigstes, Anzahl }, ... }
-------------------------------------------------------------------------------
function Kit.Graph(parent)
	local g = CreateFrame("Frame", nil, parent)
	local bg = g:CreateTexture(nil, "BACKGROUND")
	bg:SetAllPoints()
	bg:SetColorTexture(0, 0, 0, 0.3)
	for k = 0, 4 do
		local line = g:CreateTexture(nil, "BORDER")
		line:SetColorTexture(1, 1, 1, 0.06)
		line:SetHeight(1)
		g["grid" .. k] = line
	end
	g:SetScript("OnSizeChanged", function(self, _, h)
		for k = 0, 4 do
			self["grid" .. k]:ClearAllPoints()
			self["grid" .. k]:SetPoint("TOPLEFT", 0, -h * k / 4)
			self["grid" .. k]:SetPoint("TOPRIGHT", 0, -h * k / 4)
		end
		if self.last then self:Draw(self.last) end
	end)
	g.top = Kit.Text(g, 10, C.muted)
	g.top:SetPoint("TOPRIGHT", g, "TOPLEFT", -4, 0)
	g.bottom = Kit.Text(g, 10, C.muted)
	g.bottom:SetPoint("BOTTOMRIGHT", g, "BOTTOMLEFT", -4, 0)
	g.from = Kit.Text(g, 10, C.muted)
	g.from:SetPoint("TOPLEFT", g, "BOTTOMLEFT", 0, -3)
	g.to = Kit.Text(g, 10, C.muted)
	g.to:SetPoint("TOPRIGHT", g, "BOTTOMRIGHT", 0, -3)
	g.empty = Kit.Text(g, 12, C.muted)
	g.empty:SetPoint("CENTER")
	g.empty:SetText("Noch zu wenige Daten.")
	g.lines, g.dots = {}, {}

	local function Line(i)
		local l = g.lines[i]
		if not l then
			if g.CreateLine then
				l = g:CreateLine(nil, "ARTWORK")
				l:SetThickness(1.6)
			else
				l = g:CreateTexture(nil, "ARTWORK")
				l:SetSize(2, 2)
			end
			g.lines[i] = l
		end
		l:Show()
		return l
	end
	local function Dot(i)
		local d = g.dots[i]
		if not d then
			d = g:CreateTexture(nil, "OVERLAY")
			d:SetSize(4, 4)
			g.dots[i] = d
		end
		d:Show()
		return d
	end

	-- Monotone Kurve (Fritsch-Carlson): weich, aber ohne Überschwingen über die gemessenen Preise hinaus.
	-- pts = { {x, y}, ... } nach x sortiert -> Steigungen je Punkt
	local function Tangents(pts)
		local n = #pts
		local d, m = {}, {}
		for k = 1, n - 1 do
			local dx = pts[k + 1][1] - pts[k][1]
			d[k] = dx > 0 and (pts[k + 1][2] - pts[k][2]) / dx or 0
		end
		m[1], m[n] = d[1] or 0, d[n - 1] or 0
		for k = 2, n - 1 do
			if d[k - 1] * d[k] <= 0 then m[k] = 0 else m[k] = (d[k - 1] + d[k]) / 2 end
		end
		for k = 1, n - 1 do
			if d[k] == 0 then
				m[k], m[k + 1] = 0, 0
			else
				local a, b = m[k] / d[k], m[k + 1] / d[k]
				local h = a * a + b * b
				if h > 9 then
					local t = 3 / math.sqrt(h)
					m[k], m[k + 1] = t * a * d[k], t * b * d[k]
				end
			end
		end
		return m
	end
	Kit.GraphTangents = Tangents   -- (für Tests)

	function g:Draw(h)
		self.last = h
		-- (alle alten Linien und Punkte ausblenden; pairs, weil die Listen Lücken haben können)
		for _, l in pairs(self.lines) do l:Hide() end
		for _, d in pairs(self.dots) do d:Hide() end
		h = type(h) == "table" and h or {}
		if #h < 2 then
			self.empty:Show()
			self.top:SetText(""); self.bottom:SetText(""); self.from:SetText(""); self.to:SetText("")
			return
		end
		self.empty:Hide()
		local lo, hi = math.huge, 0
		for _, v in ipairs(h) do
			for k = 1, 3, 2 do
				local p = v[k]
				if p and p > 0 then
					if p < lo then lo = p end
					if p > hi then hi = p end
				end
			end
		end
		if hi <= lo then hi = lo * 1.1 + 1 end
		local pad = (hi - lo) * 0.08
		lo, hi = math.max(0, lo - pad), hi + pad
		local t0, t1 = h[1][2], h[#h][2]
		if t1 <= t0 then t1 = t0 + 1 end
		local gw, gh = self:GetWidth(), self:GetHeight()
		local nl, nd = 0, 0
		for _, sdef in ipairs({ { 3, C.good }, { 1, C.gold } }) do
			local k, c = sdef[1], sdef[2]
			local pts = {}
			for _, v in ipairs(h) do
				if v[k] and v[k] > 0 then
					local x, y = (v[2] - t0) / (t1 - t0) * gw, (v[k] - lo) / (hi - lo) * gh
					-- (gleiche Zeit: nur der letzte Wert)
					if #pts > 0 and x - pts[#pts][1] < 0.5 then pts[#pts] = { x, y } else pts[#pts + 1] = { x, y } end
				end
			end
			for _, p in ipairs(pts) do
				nd = nd + 1
				local d = Dot(nd)
				d:SetColorTexture(c[1], c[2], c[3], 1)
				d:ClearAllPoints()
				d:SetPoint("CENTER", self, "BOTTOMLEFT", p[1], p[2])
			end
			if #pts >= 2 then
				local m = Tangents(pts)
				for i = 1, #pts - 1 do
					local x0, y0, x1, y1 = pts[i][1], pts[i][2], pts[i + 1][1], pts[i + 1][2]
					local dx = x1 - x0
					local steps = math.max(2, math.min(14, math.floor(dx / 6)))
					local px, py = x0, y0
					for s = 1, steps do
						local t = s / steps
						local t2, t3 = t * t, t * t * t
						local x = x0 + dx * t
						local y = (2 * t3 - 3 * t2 + 1) * y0 + (t3 - 2 * t2 + t) * dx * m[i]
							+ (-2 * t3 + 3 * t2) * y1 + (t3 - t2) * dx * m[i + 1]
						y = math.max(0, math.min(gh, y))
						nl = nl + 1
						local l = Line(nl)
						if l.SetStartPoint then
							l:SetColorTexture(c[1], c[2], c[3], 0.85)
							l:SetStartPoint("BOTTOMLEFT", self, px, py)
							l:SetEndPoint("BOTTOMLEFT", self, x, y)
						else
							l:Hide()
						end
						px, py = x, y
					end
				end
			end
		end
		self.top:SetText((self.fmt or ns.Num)(hi))
		self.bottom:SetText((self.fmt or ns.Num)(lo))
		self.from:SetText(self.xfmt and self.xfmt(t0) or date("%d.%m. %H:%M", t0))
		self.to:SetText(self.xfmt and self.xfmt(h[#h][2]) or date("%d.%m. %H:%M", h[#h][2]))
	end
	return g
end

-------------------------------------------------------------------------------
-- Säulendiagramm über Tage (Statistik-Board)
--   c:Set(series, opts)   series = { { label, value, value2, tip = { Zeilen } } }
--   opts = { pos = Farbe, neg = Farbe, second = Farbe, fmt = fn(Zahl) -> Text }
-- Positive Werte über, negative unter der Null-Linie; value2 als hellere zweite Säule obendrauf (z. B. Item-Wert).
-------------------------------------------------------------------------------
function Kit.Columns(parent)
	local c = CreateFrame("Frame", nil, parent)
	local bg = c:CreateTexture(nil, "BACKGROUND")
	bg:SetAllPoints()
	bg:SetColorTexture(0, 0, 0, 0.25)
	c.zero = c:CreateTexture(nil, "BORDER")
	c.zero:SetColorTexture(1, 1, 1, 0.25)
	c.zero:SetHeight(1)
	c.top = Kit.Text(c, 10, C.muted)
	c.top:SetPoint("TOPRIGHT", c, "TOPLEFT", -4, 0)
	c.bottom = Kit.Text(c, 10, C.muted)
	c.bottom:SetPoint("BOTTOMRIGHT", c, "BOTTOMLEFT", -4, 0)
	c.from = Kit.Text(c, 10, C.muted)
	c.from:SetPoint("TOPLEFT", c, "BOTTOMLEFT", 0, -3)
	c.mid = Kit.Text(c, 10, C.muted)
	c.mid:SetPoint("TOP", c, "BOTTOM", 0, -3)
	c.to = Kit.Text(c, 10, C.muted)
	c.to:SetPoint("TOPRIGHT", c, "BOTTOMRIGHT", 0, -3)
	c.empty = Kit.Text(c, 12, C.muted)
	c.empty:SetPoint("CENTER")
	c.bars = {}

	local function Bar(i)
		local b = c.bars[i]
		if b then return b end
		b = CreateFrame("Button", nil, c)
		b.main = b:CreateTexture(nil, "ARTWORK")
		b.main:SetTexture(ns.WHITE)
		b.second = b:CreateTexture(nil, "ARTWORK")
		b.second:SetTexture(ns.WHITE)
		b:SetScript("OnEnter", function(self)
			self.main:SetAlpha(0.7)
			if not self.entry then return end
			GameTooltip:SetOwner(self, "ANCHOR_TOP")
			GameTooltip:AddLine(self.entry.label or "", C.gold[1], C.gold[2], C.gold[3])
			for _, line in ipairs(self.entry.tip or {}) do GameTooltip:AddLine(line, 1, 1, 1) end
			GameTooltip:Show()
		end)
		b:SetScript("OnLeave", function(self)
			self.main:SetAlpha(1)
			GameTooltip:Hide()
		end)
		c.bars[i] = b
		return b
	end

	function c:Set(series, opts)
		self.last, self.lastOpts = series, opts
		opts = opts or {}
		for _, b in ipairs(self.bars) do b:Hide() end
		series = series or {}
		local hi, lo, any = 0, 0, false
		for _, e in ipairs(series) do
			local top = (e.value or 0) + math.max(0, e.value2 or 0)
			if top > hi then hi = top end
			if (e.value or 0) < lo then lo = e.value end
			if (e.value or 0) ~= 0 or (e.value2 or 0) ~= 0 then any = true end
		end
		self.empty:SetShown(not any)
		self.empty:SetText(opts.empty or "Noch keine Daten in diesem Zeitraum")
		local fmt = opts.fmt or tostring
		self.top:SetText(any and hi > 0 and fmt(hi) or "")
		self.bottom:SetText(any and lo < 0 and fmt(lo) or "")
		local n = #series
		self.from:SetText(n > 0 and series[1].short or "")
		self.mid:SetText(n > 2 and series[math.ceil(n / 2)].short or "")
		self.to:SetText(n > 1 and series[n].short or "")
		if not any or n == 0 then
			self.zero:Hide()
			return
		end
		local w, h = self:GetWidth(), self:GetHeight()
		local span = hi - lo
		if span <= 0 then span = 1 end
		local zeroY = -lo / span * h
		self.zero:ClearAllPoints()
		self.zero:SetPoint("BOTTOMLEFT", 0, zeroY)
		self.zero:SetPoint("BOTTOMRIGHT", 0, zeroY)
		self.zero:Show()
		local slot = w / n
		local bw = math.max(1, slot * 0.75)
		local pos, neg, sec = opts.pos or C.good, opts.neg or C.bad, opts.second or C.gold
		for i, e in ipairs(series) do
			local b = Bar(i)
			b.entry = e
			local x = (i - 1) * slot + (slot - bw) / 2
			b:ClearAllPoints()
			b:SetPoint("BOTTOMLEFT", x, 0)
			b:SetSize(math.max(1, slot), h)
			local v = e.value or 0
			local mh = math.abs(v) / span * h
			b.main:ClearAllPoints()
			b.main:SetSize(bw, math.max(v ~= 0 and 1 or 0.01, mh))
			local col = v >= 0 and pos or neg
			b.main:SetVertexColor(col[1], col[2], col[3], 1)
			b.main:SetPoint(v >= 0 and "BOTTOMLEFT" or "TOPLEFT", b, "BOTTOMLEFT", (slot - bw) / 2 * 0, v >= 0 and zeroY or zeroY)
			local v2 = math.max(0, e.value2 or 0)
			b.second:ClearAllPoints()
			if v2 > 0 then
				local base = zeroY + math.max(0, v) / span * h
				b.second:SetSize(bw, math.max(1, v2 / span * h))
				b.second:SetPoint("BOTTOMLEFT", b, "BOTTOMLEFT", 0, base)
				b.second:SetVertexColor(sec[1], sec[2], sec[3], 0.55)
				b.second:Show()
			else
				b.second:Hide()
			end
			b:Show()
		end
	end
	c:SetScript("OnSizeChanged", function(self) if self.last then self:Set(self.last, self.lastOpts) end end)
	return c
end

-------------------------------------------------------------------------------
-- Reiter (flach, goldene Linie unter dem aktiven) und ein Umschalter in Segmenten
--   t = Kit.Tabs(parent, { { key, label }, ... }, onSelect)  t:Select(key)  t:SetShownKey(key, bool)
-------------------------------------------------------------------------------
function Kit.Tabs(parent, defs, onSelect, size)
	local t = CreateFrame("Frame", nil, parent)
	t:SetHeight(24)
	t.buttons = {}
	local function Layout()
		local x = 0
		for _, d in ipairs(defs) do
			local b = t.buttons[d.key]
			if b:IsShown() then
				b:ClearAllPoints()
				b:SetPoint("LEFT", x, 0)
				x = x + b:GetWidth() + 16
			end
		end
	end
	for _, d in ipairs(defs) do
		local b = CreateFrame("Button", nil, t)
		b.t = Kit.Text(b, size or 13)
		b.t:SetPoint("LEFT")
		b.t:SetText(d.label)
		b:SetSize(b.t:GetStringWidth() + 4, 22)
		b.line = b:CreateTexture(nil, "OVERLAY")
		b.line:SetTexture(ns.WHITE)
		b.line:SetHeight(2)
		b.line:SetPoint("BOTTOMLEFT", 0, -1)
		b.line:SetPoint("BOTTOMRIGHT", 0, -1)
		b.line:SetVertexColor(C.gold[1], C.gold[2], C.gold[3], 1)
		b:SetScript("OnClick", function() t:Select(d.key, true) end)
		t.buttons[d.key] = b
	end
	function t:Select(key, user)
		self.current = key
		for k, b in pairs(self.buttons) do
			local on = k == key
			local c = on and C.text or C.muted
			b.t:SetTextColor(c[1], c[2], c[3])
			b.line:SetShown(on)
		end
		if user and onSelect then onSelect(key) end
	end
	function t:SetShownKey(key, shown)
		local b = self.buttons[key]
		if b then b:SetShown(shown) end
		Layout()
	end
	Layout()
	return t
end

function Kit.Segments(parent, defs, onSelect)
	local s = CreateFrame("Frame", nil, parent)
	s:SetHeight(20)
	s.buttons = {}
	local x = 0
	for _, d in ipairs(defs) do
		local b = Kit.Button(s, d.label, d.width or 44, function() s:Select(d.key, true) end)
		b:SetPoint("LEFT", x, 0)
		x = x + (d.width or 44) - 1
		s.buttons[d.key] = b
	end
	s:SetWidth(x + 1)
	function s:Select(key, user)
		self.current = key
		for k, b in pairs(self.buttons) do
			local on = k == key
			local bg = on and C.hover or C.panel
			b:SetBackdropColor(bg[1], bg[2], bg[3], 1)
			local c = on and C.gold or C.text
			b.t:SetTextColor(c[1], c[2], c[3])
		end
		if user and onSelect then onSelect(key) end
	end
	return s
end

-------------------------------------------------------------------------------
-- Auswahlliste (Dropdown), flach
--   d = Kit.Dropdown(parent, width, options, onSelect)
--   options = function() return { { key, label, color = {r,g,b} }, ... } end   (bei jedem Öffnen neu)
--   d:SetValue(key)   d:GetValue()
-------------------------------------------------------------------------------
local menu   -- ein gemeinsames Menü für alle Auswahllisten
local function Menu()
	if menu then return menu end
	menu = CreateFrame("Frame", "BiSAnalyticsDropdownMenu", UIParent, BT)
	menu:SetFrameStrata("FULLSCREEN_DIALOG")
	menu:SetClampedToScreen(true)
	menu:EnableMouse(true)
	Kit.Backdrop(menu, C.panel, C.gold, 0.98)
	menu.items = {}
	menu:Hide()
	tinsert(UISpecialFrames, "BiSAnalyticsDropdownMenu")
	return menu
end

function Kit.Dropdown(parent, width, options, onSelect)
	local d = Kit.Button(parent, "", width or 140)
	d.t:ClearAllPoints()
	d.t:SetPoint("LEFT", 8, 0)
	d.t:SetPoint("RIGHT", -18, 0)
	d.t:SetJustifyH("LEFT")
	d.arrow = Kit.Text(d, 10, C.muted)
	d.arrow:SetPoint("RIGHT", -6, 0)
	d.arrow:SetText("▼")

	local function Label(key)
		for _, o in ipairs(options()) do
			if o.key == key then return o end
		end
	end

	function d:SetValue(key)
		self.value = key
		local o = Label(key)
		self.t:SetText(o and o.label or tostring(key or ""))
		local c = o and o.color or C.text
		self.t:SetTextColor(c[1], c[2], c[3])
	end
	function d:GetValue() return self.value end

	local function Open()
		local m = Menu()
		if m:IsShown() and m.owner == d then
			m:Hide()
			return
		end
		m.owner = d
		for _, b in ipairs(m.items) do b:Hide() end
		local list = options()
		local w = d:GetWidth()
		for i, o in ipairs(list) do
			local b = m.items[i]
			if not b then
				b = CreateFrame("Button", nil, m)
				b:SetHeight(20)
				b.hl = b:CreateTexture(nil, "BACKGROUND")
				b.hl:SetAllPoints()
				b.hl:SetColorTexture(C.hover[1], C.hover[2], C.hover[3], 1)
				b.hl:Hide()
				b.t = Kit.Text(b, 12)
				b.t:SetPoint("LEFT", 8, 0)
				b.t:SetPoint("RIGHT", -8, 0)
				b.t:SetJustifyH("LEFT")
				b:SetScript("OnEnter", function(self) self.hl:Show() end)
				b:SetScript("OnLeave", function(self) self.hl:Hide() end)
				m.items[i] = b
			end
			b:ClearAllPoints()
			b:SetPoint("TOPLEFT", 1, -1 - (i - 1) * 20)
			b:SetPoint("RIGHT", m, "RIGHT", -1, 0)
			local sel = o.key == d.value
			b.t:SetText((sel and "• " or "") .. o.label)
			local c = o.color or (sel and C.gold) or C.text
			b.t:SetTextColor(c[1], c[2], c[3])
			b:SetScript("OnClick", function()
				m:Hide()
				d:SetValue(o.key)
				if onSelect then onSelect(o.key) end
			end)
			b:Show()
		end
		m:SetSize(math.max(w, 120), #list * 20 + 2)
		m:ClearAllPoints()
		m:SetPoint("TOPLEFT", d, "BOTTOMLEFT", 0, -2)
		m:Show()
	end
	d:SetScript("OnClick", Open)
	-- die Liste schließt, wenn ihr Knopf verschwindet (z. B. Fenster zu)
	d:SetScript("OnHide", function() if menu and menu.owner == d then menu:Hide() end end)
	return d
end
