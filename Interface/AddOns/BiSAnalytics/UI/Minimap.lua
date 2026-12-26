-- BiS Analytics: Minimap-Knopf (Linksklick: Fenster, Rechtsklick: Status, Ziehen: verschieben)
local _, ns = ...

local M = {}
ns.Minimap = M
local btn

local function Place()
	local angle = math.rad(ns.db.opt.minimapAngle or 235)
	local r = (Minimap:GetWidth() / 2) + 5
	btn:ClearAllPoints()
	btn:SetPoint("CENTER", Minimap, "CENTER", math.cos(angle) * r, math.sin(angle) * r)
end

local function Build()
	btn = CreateFrame("Button", "BiSAnalyticsMinimapButton", Minimap)
	btn:SetSize(31, 31)
	btn:SetFrameStrata("MEDIUM")
	btn:SetFrameLevel(8)
	btn:RegisterForClicks("LeftButtonUp", "RightButtonUp")
	btn:RegisterForDrag("LeftButton")
	btn:SetHighlightTexture("Interface\\Minimap\\UI-Minimap-ZoomButton-Highlight")

	local bg = btn:CreateTexture(nil, "BACKGROUND")
	bg:SetTexture("Interface\\Minimap\\UI-Minimap-Background")
	bg:SetSize(20, 20)
	bg:SetPoint("TOPLEFT", 7, -5)
	local icon = btn:CreateTexture(nil, "ARTWORK")
	icon:SetTexture("Interface\\Icons\\Ability_Druid_Rake")
	icon:SetSize(17, 17)
	icon:SetPoint("TOPLEFT", 7, -6)
	icon:SetTexCoord(0.05, 0.95, 0.05, 0.95)
	local border = btn:CreateTexture(nil, "OVERLAY")
	border:SetTexture("Interface\\Minimap\\MiniMap-TrackingBorder")
	border:SetSize(53, 53)
	border:SetPoint("TOPLEFT")

	btn:SetScript("OnClick", function(_, button)
		if button == "RightButton" then
			ns.PrintStatus()
		elseif ns.UI then
			ns.UI.Toggle()
		end
	end)
	btn:SetScript("OnDragStart", function(self)
		self:SetScript("OnUpdate", function()
			local mx, my = Minimap:GetCenter()
			local cx, cy = GetCursorPosition()
			local scale = Minimap:GetEffectiveScale()
			cx, cy = cx / scale, cy / scale
			ns.db.opt.minimapAngle = math.deg(math.atan2(cy - my, cx - mx)) % 360
			Place()
		end)
	end)
	btn:SetScript("OnDragStop", function(self)
		self:SetScript("OnUpdate", nil)
	end)
	btn:SetScript("OnEnter", function(self)
		GameTooltip:SetOwner(self, "ANCHOR_LEFT")
		GameTooltip:AddLine(ns.NAME, 1, 0.84, 0.48)
		GameTooltip:AddLine("Linksklick: Fenster öffnen/schließen", 0.7, 0.7, 0.7)
		GameTooltip:AddLine("Rechtsklick: Status", 0.7, 0.7, 0.7)
		GameTooltip:AddLine("Ziehen: verschieben", 0.7, 0.7, 0.7)
		GameTooltip:AddLine("/bisa minimap: Knopf aus-/einblenden", 0.7, 0.7, 0.7)
		GameTooltip:Show()
	end)
	btn:SetScript("OnLeave", GameTooltip_Hide)
end

function M.Update()
	if not ns.db then return end
	if ns.db.opt.minimap ~= false then
		if not btn then Build() end
		Place()
		btn:Show()
	elseif btn then
		btn:Hide()
	end
end

function M.Toggle()
	ns.db.opt.minimap = (ns.db.opt.minimap == false)
	M.Update()
	ns.Print("Minimap-Knopf %s.", ns.db.opt.minimap and "an" or "aus")
end

table.insert(ns.inits, M.Update)
