"use strict";
// DCMM's live view of a match. The game runs this once for each team of the
// bar at the top. It reads what the bar shows, and writes it into the game's
// console log, where DCMM on the same PC reads it. It changes nothing in the
// game and sends nothing anywhere.
(function () {
	var EVERY = 2;
	var team = $.GetContextPanel();
	var before = "";
	var quiet = 0;

	// What a label shows. "{s:gold}" is one that has no value yet.
	function shown(label) {
		var text = label && typeof label.text === "string" ? label.text : "";
		return text.indexOf("{") === -1 ? text : "";
	}

	function inside(panel, name, which) {
		var found = panel.FindChildrenWithClassTraverse(name);
		return shown(found && found[which || 0]);
	}

	function number(text) {
		var value = parseInt(text, 10);
		return isNaN(value) ? null : value;
	}

	function player(panel) {
		var marks = "";
		if (panel.BHasClass("LocalPlayer")) marks += "m";
		if (panel.BHasClass("Dead")) marks += "d";
		if (panel.BHasClass("Disconnected")) marks += "x";
		if (panel.BHasClass("SpectatorTarget")) marks += "s";
		return [
			inside(panel, "HeroName"),
			inside(panel, "PlayerName"),
			number(inside(panel, "HeroLevelLabel")),
			inside(panel, "SoulsValue"),
			number(inside(panel, "kills")),
			number(inside(panel, "deaths")),
			number(inside(panel, "assists")),
			number(inside(panel, "objDamageLabel", 1)),
			marks,
			number(inside(panel, "RespawnTimer")),
		];
	}

	function look() {
		if (!team.IsValid()) return;
		$.Schedule(EVERY, look);
		var bar = null;
		for (var panel = team; panel; panel = panel.GetParent()) {
			// There the bar is hidden, and lists those who stand around.
			if (panel.BHasClass("connectedToHideout")) return;
			if (panel.paneltype === "CitadelHudTopBar") bar = panel;
		}
		var list = team.FindChildTraverse("PlayersContainer");
		var players = [];
		for (var i = 0; list && i < list.GetChildCount(); i++) {
			var one = list.GetChild(i);
			if (one && one.paneltype === "CitadelHudTopBarPlayer") players.push(player(one));
		}
		if (!bar || players.length === 0) return;
		var score = bar.FindChildTraverse(team.id === "TeamEnemy" ? "TeamScoreEnemy" : "TeamScoreFriendly");
		// The game counts kills, deaths and assists on only while its
		// scoreboard is open: the first says whether they are right just now.
		var now = JSON.stringify([bar.BHasClass("gScoreboardOpen") ? 1 : 0, score ? inside(score, "ScoreLabel") : "", players]);
		// The same again now and then says that the match still goes on.
		if (now === before && ++quiet < 10) return;
		before = now;
		quiet = 0;
		$.Msg("DCMM-LIVE 1 " + team.id + " " + shown(bar.FindChildTraverse("GameTime")) + " " + now + "\n");
	}

	$.Schedule(EVERY, look);
})();
