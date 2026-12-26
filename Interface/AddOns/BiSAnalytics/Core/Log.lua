-- BiS Analytics: Kampflog nur noch abfragen, nicht mehr selbst schalten.
-- Das Ein-/Ausschalten der Aufzeichnung übernimmt ab jetzt ein anderes Addon.
local _, ns = ...

local function IsLogging()
	if type(LoggingCombat) == "function" then
		local ok, on = pcall(LoggingCombat)
		if ok then return on and true or false end
	end
	if C_ChatInfo and C_ChatInfo.IsLoggingCombat then
		local ok, on = pcall(C_ChatInfo.IsLoggingCombat)
		if ok then return on and true or false end
	end
	return nil
end
ns.IsLogging = IsLogging

function ns.PrintStatus()
	local c = ns.Char()
	ns.Print("Kampflog: Aufzeichnung %s (geschaltet von einem anderen Addon)", tostring(IsLogging()))
	if BiSAnalyticsSync then
		ns.Print("Sync von BiS-Analytics.exe: %s, %d Kämpfe", tostring(BiSAnalyticsSync.erzeugtUtc), (BiSAnalyticsSync.gesamt and BiSAnalyticsSync.gesamt.kaempfe) or 0)
	else
		ns.Print("Keine Sync-Daten. BiS-Analytics.exe starten, dann /reload.")
	end
	ns.Print("Schadensmesser (im Spiel): %s; im Spiel erfasste Kämpfe: %d", tostring(c.diag.meter or "noch kein Kampf"), #c.fights)
	local t = {}
	for name, on in pairs(ns.ItemData.Helpers()) do t[#t + 1] = name .. (on and " ja" or " fehlt") end
	table.sort(t)
	local n, fertig = ns.ItemData.IndexCount()
	ns.Print("Items aus dem Spielclient: %s; Fundorte aus: %s", fertig and tostring(n) or "noch nicht eingelesen", table.concat(t, ", "))
	local key, src = ns.Specs.Current()
	local sp = ns.Specs.Get(ns.Specs.Class(), key)
	ns.Print("Skillung: %s (%s)", sp and sp.name or "?", tostring(src))
	ns.Print("Stat-Stand: %s", ns.currentStand and c.stands[ns.currentStand] and c.stands[ns.currentStand].label or "–")
end
